//! Protocol-only interpretation of complete, saved tool calls. The owner
//! authorizes reads of both originals separately. These values carry neither
//! authority to execute a tool nor permission to send the next request.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq)]
pub struct ToolIntent {
    pub owner: SourceId,
    pub response_id: String,
    pub ordinal: usize,
    pub call_id: String,
    pub name: String,
    pub arguments: String,
}

#[derive(Clone, PartialEq, Eq)]
pub struct ToolResult {
    pub owner: SourceId,
    pub response_id: String,
    pub ordinal: usize,
    pub call_id: String,
    pub content: String,
}

impl std::fmt::Debug for ToolIntent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolIntent")
            .field("ordinal", &self.ordinal)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for ToolResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolResult")
            .field("ordinal", &self.ordinal)
            .finish_non_exhaustive()
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && id.bytes().all(|b| b.is_ascii_graphic())
}

// Only this bounded subset can be checked locally. Reject unsupported
// assertions before encoding instead of silently skipping validation.
pub(super) fn schema_supported(schema: &Value) -> bool {
    let Some(fields) = schema.as_object() else {
        return false;
    };
    let Some(kind) = schema["type"].as_str() else {
        return false;
    };
    if !fields.iter().all(|(key, value)| match key.as_str() {
        "type" => true,
        "description" => value.is_string(),
        "enum" => value.as_array().is_some_and(|v| !v.is_empty()),
        "properties" => {
            kind == "object"
                && value
                    .as_object()
                    .is_some_and(|p| p.values().all(schema_supported))
        }
        "required" if kind == "object" => {
            let mut seen = BTreeSet::new();
            value.as_array().is_some_and(|a| {
                a.iter().all(|entry| {
                    entry
                        .as_str()
                        .is_some_and(|k| seen.insert(k) && schema["properties"].get(k).is_some())
                })
            })
        }
        "additionalProperties" => kind == "object" && value.is_boolean(),
        "items" => kind == "array" && schema_supported(value),
        _ => false,
    }) {
        return false;
    }
    match kind {
        "object" => fields.contains_key("properties"),
        "array" => fields.contains_key("items"),
        "string" | "boolean" | "integer" | "number" | "null" => true,
        _ => false,
    }
}

fn conforms(schema: &Value, value: &Value) -> bool {
    if schema["enum"]
        .as_array()
        .is_some_and(|choices| !choices.contains(value))
    {
        return false;
    }
    match schema["type"].as_str() {
        Some("object") => value.as_object().is_some_and(|object| {
            schema["required"].as_array().is_none_or(|required| {
                required
                    .iter()
                    .all(|key| key.as_str().is_some_and(|k| object.contains_key(k)))
            }) && object
                .iter()
                .all(|(key, field)| match schema["properties"].get(key) {
                    Some(sub) => conforms(sub, field),
                    None => schema["additionalProperties"] != false,
                })
        }),
        Some("array") => value
            .as_array()
            .is_some_and(|items| items.iter().all(|item| conforms(&schema["items"], item))),
        Some("string") => value.is_string(),
        Some("boolean") => value.is_boolean(),
        Some("integer") => value.is_i64() || value.is_u64(),
        Some("number") => value.is_number(),
        Some("null") => value.is_null(),
        _ => false,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fragment {
    index: usize,
    id: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    function: Function,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    name: Option<String>,
    arguments: Option<String>,
}

fn append(
    data: &[u8],
    owner: &SourceId,
    response_id: &str,
    calls: &mut Vec<ToolIntent>,
) -> Option<()> {
    if data == b"[DONE]" {
        return Some(());
    }
    let chunk = json::decode(data).ok()?;
    let delta = &chunk["choices"][0]["delta"];
    if !delta["refusal"].is_null() || !delta["function_call"].is_null() {
        return None;
    }
    if delta["tool_calls"].is_null() {
        return Some(());
    }
    let mut previous = None;
    for item in delta["tool_calls"].as_array()? {
        let piece: Fragment = serde_json::from_value(item.clone()).ok()?;
        if piece.kind.as_deref().is_some_and(|kind| kind != "function")
            || previous.is_some_and(|index| piece.index <= index)
        {
            return None;
        }
        previous = Some(piece.index);
        if piece.index == calls.len() {
            let call_id = piece.id?;
            let name = piece.function.name?;
            if !valid_id(&call_id) || !valid_name(&name) {
                return None;
            }
            calls.push(ToolIntent {
                owner: owner.clone(),
                response_id: response_id.to_owned(),
                ordinal: piece.index,
                call_id,
                name,
                arguments: piece.function.arguments.unwrap_or_default(),
            });
        } else {
            let call = calls.get_mut(piece.index)?;
            if piece.id.is_some() || piece.function.name.is_some() {
                return None;
            }
            call.arguments.push_str(&piece.function.arguments?);
        }
    }
    Some(())
}

fn arguments(call: &ToolIntent) -> Result<Value> {
    let args = json::decode(call.arguments.as_bytes()).map_err(|_| Error::Invalid)?;
    if !args.is_object() {
        return Err(Error::Invalid);
    }
    Ok(args)
}

/// Validate the *whole* response before returning any intent. Malformed
/// arguments invalidate consumption while leaving saved evidence intact.
pub fn tool_intents(snapshot: &Snapshot, wire: &[u8], original: &[u8]) -> Result<Vec<ToolIntent>> {
    native_calls(snapshot, wire, original)?
        .into_iter()
        .map(|(call, valid)| valid.then_some(call).ok_or(Error::Invalid))
        .collect()
}

/// Only a complete group with unambiguous pairing may be corrected in-band.
/// The flag is schema validity, never an authorization or permission to run.
pub(crate) fn native_calls(
    snapshot: &Snapshot,
    wire: &[u8],
    original: &[u8],
) -> Result<Vec<(ToolIntent, bool)>> {
    let saved = snapshot.saved.as_ref().ok_or(Error::Invalid)?;
    if snapshot.state != CallState::Saved
        || saved.stop != Stop::Tools
        || saved.native_stop.as_deref() != Some("tool_calls")
        || snapshot.current_attempt.as_ref() != Some(&saved.attempt_id)
        || saved.response_id.is_empty()
        || saved.attempt_id.is_empty()
        || snapshot.slot.owner.0.is_empty()
        || wire.len() > MAX_WIRE
        || original.len() > MAX_WIRE
        || digest(wire) != snapshot.wire_digest
        || digest(original) != saved.original_digest
    {
        return Err(Error::Invalid);
    }
    let Outcome::Complete {
        stop,
        native_stop,
        output,
        remote_id,
        model,
        usage,
    } = transport::probe_stream(original)
    else {
        return Err(Error::Invalid);
    };
    if stop != saved.stop
        || native_stop != saved.native_stop
        || digest(&output) != saved.output_digest
        || remote_id != saved.remote_id
        || model != saved.model
        || usage != saved.usage
    {
        return Err(Error::Invalid);
    }

    let request: Decoded<'_> = serde_json::from_slice(wire).map_err(|_| Error::Invalid)?;
    let raw = request.tools.ok_or(Error::Invalid)?.get().as_bytes();
    let definitions = json::decode(raw).map_err(|_| Error::Invalid)?;
    let defs = sorted_definitions(definitions.as_array().ok_or(Error::Invalid)?)?;
    if request.model != MODEL || serde_json::to_vec(&defs).map_err(|_| Error::Invalid)? != raw {
        return Err(Error::Invalid);
    }
    let mut calls = Vec::new();
    transport::events(original, &mut Vec::new(), |data| {
        append(data, &snapshot.slot.owner, &saved.response_id, &mut calls)
    })
    .ok_or(Error::Invalid)?;
    if calls.is_empty() {
        return Err(Error::Invalid);
    }
    let mut ids = BTreeSet::new();
    calls
        .into_iter()
        .map(|call| {
            if !ids.insert(call.call_id.clone()) {
                return Err(Error::Invalid);
            }
            let args = arguments(&call)?;
            let valid = defs
                .binary_search_by(|d| d["function"]["name"].as_str().cmp(&Some(&call.name)))
                .is_ok_and(|i| conforms(&defs[i]["function"]["parameters"], &args));
            Ok((call, valid))
        })
        .collect()
}

fn paired(calls: &[ToolIntent], results: &[ToolResult]) -> Result<()> {
    let first = calls.first().ok_or(Error::Invalid)?;
    if first.owner.0.is_empty() || first.response_id.is_empty() || calls.len() != results.len() {
        return Err(Error::Invalid);
    }
    let mut ids = BTreeSet::new();
    for (i, (call, result)) in calls.iter().zip(results).enumerate() {
        if call.owner != first.owner
            || call.response_id != first.response_id
            || call.ordinal != i
            || !valid_name(&call.name)
            || !valid_id(&call.call_id)
            || !ids.insert(&call.call_id)
            || result.owner != call.owner
            || result.response_id != call.response_id
            || result.ordinal != i
            || result.call_id != call.call_id
        {
            return Err(Error::Invalid);
        }
        arguments(call)?;
    }
    Ok(())
}

pub fn encode_tool_group(calls: &[ToolIntent], results: &[ToolResult]) -> Result<Vec<u8>> {
    paired(calls, results)?;
    let entries: Vec<_> = calls
        .iter()
        .map(|call| {
            json!({
                "id": call.call_id, "type": "function",
                "function": {"name":call.name,"arguments":call.arguments}
            })
        })
        .collect();
    let mut messages = vec![json!({"role":"assistant","tool_calls":entries})];
    messages.extend(
        results
            .iter()
            .map(|r| json!({"role":"tool","tool_call_id":r.call_id,"content":r.content})),
    );
    let wire = serde_json::to_vec(&messages).map_err(|_| Error::Invalid)?;
    inspect_tool_group(calls, results, &wire)?;
    Ok(wire)
}

pub fn inspect_tool_group(calls: &[ToolIntent], results: &[ToolResult], wire: &[u8]) -> Result<()> {
    paired(calls, results)?;
    if wire.len() > MAX_WIRE {
        return Err(Error::Range);
    }
    let data = json::decode(wire).map_err(|_| Error::Invalid)?;
    let messages = data.as_array().ok_or(Error::Invalid)?;
    let head = messages.first().ok_or(Error::Invalid)?;
    let entries = head["tool_calls"].as_array().ok_or(Error::Invalid)?;
    if messages.len() != results.len() + 1
        || head["role"] != "assistant"
        || head.as_object().is_none_or(|m| m.len() != 2)
        || entries.len() != calls.len()
    {
        return Err(Error::Invalid);
    }
    for (entry, call) in entries.iter().zip(calls) {
        let function = &entry["function"];
        if entry.as_object().is_none_or(|obj| obj.len() != 3)
            || entry["type"] != "function"
            || entry["id"] != call.call_id
            || function.as_object().is_none_or(|obj| obj.len() != 2)
            || function["name"] != call.name
            || function["arguments"] != call.arguments
        {
            return Err(Error::Invalid);
        }
    }
    for (message, result) in messages[1..].iter().zip(results) {
        if message.as_object().is_none_or(|obj| obj.len() != 3)
            || message["role"] != "tool"
            || message["tool_call_id"] != result.call_id
            || message["content"] != result.content
        {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}
