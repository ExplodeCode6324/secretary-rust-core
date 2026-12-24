//! Revision two. The role supplies the exact closed groups from its committed
//! position. Incoming text and model arguments cannot manufacture source spans.
//! The authenticated catalog proves route capability, not a bound on a prompt.
use super::*;

pub(super) const REV: u64 = 2;
pub(super) const VERSION: &str = "DeepSeek V4.1 Flash 1214";

/// The exact five tools admitted on WP06 Main role-owned steps.
pub(crate) const MAIN_TOOLS: [&str; 5] = [
    "conscious_query",
    "conscious_update",
    "log_list",
    "log_read",
    "master_notify",
];

/// Host-bound metadata names that must never appear as model tool parameters.
const FORBIDDEN_HOST_PARAMS: [&str; 9] = [
    "author",
    "command_id",
    "domain_id",
    "grant_rev",
    "principal",
    "restore_epoch",
    "route",
    "takeover_id",
    "tool_key",
];

pub(crate) fn is_main_tool(name: &str) -> bool {
    MAIN_TOOLS.contains(&name)
}

// The catalog uses per-field inheritance. In particular, the endpoint's
// tools object can specify choices only, inheriting support from the model.
// For this pinned profile reject contradictory declarations at either level.
pub(super) fn validate_catalog(model: &Value, api: &Value) -> Checked<()> {
    if model["id"] != MODEL
        || model["name"] != VERSION
        || model
            .get("canonical_id")
            .is_some_and(|v| v != "deepseek/deepseek-v4.1-flash-1214")
    {
        return Err(fault("/name", "unrecognized_version"));
    }
    for item in [model, api] {
        if item
            .get("version")
            .is_some_and(|v| v != "1214" && v != "deepseek-v4.1-flash-1214")
        {
            return Err(fault("/version", "unrecognized_version"));
        }
        let c = &item["capabilities"];
        if c.get("tools").is_some_and(|t| !t.is_object()) {
            return Err(fault("/tools", "expected_object"));
        }
        if c.pointer("/tools/choice").is_some_and(|v| {
            v.as_array()
                .is_none_or(|a| !a.iter().any(|choice| choice == "auto"))
        }) {
            return Err(fault("/tools/choice", "no_auto"));
        }
        for path in [
            "/tools/supported",
            "/system_updates",
            "/reasoning/toggle",
            "/reasoning/supported",
            "/stream_usage",
        ] {
            if c.pointer(path).is_some_and(|v| v != true) {
                return Err(fault(path, "disabled_or_conflicting"));
            }
        }
        for path in ["/truncation", "/auto_truncate"] {
            if c.pointer(path).is_some_and(|v| v != false)
                || item["compatibility"]
                    .pointer(path)
                    .is_some_and(|v| v != false)
            {
                return Err(fault(path, "unbounded_truncation"));
            }
        }
    }
    if api["capabilities"]
        .pointer("/tools/supported")
        .or_else(|| model["capabilities"].pointer("/tools/supported"))
        .is_none()
    {
        return Err(fault("/tools/supported", "missing"));
    }
    Ok(())
}

/// Bind returned identity before giving text or tool calls to the role.
/// Protocol receipts must remain readable after the original P1 has expired.
pub(crate) fn verify_step_model(limits: &ModelLimits, saved: &Saved) -> Result<()> {
    if limits.adapter_rev != REV || limits.model != MODEL {
        return Err(Error::Unsupported);
    }
    #[cfg(test)]
    if matches!(limits.endpoint, Endpoint::Loopback(_)) && saved.model.is_none() {
        return Ok(());
    }
    match saved.model.as_deref() {
        Some(MODEL | "deepseek-v4.1-flash-1214") => Ok(()),
        _ => Err(Error::Unsupported),
    }
}

pub(super) fn admit(plan: &RequestPlan, size: usize, now: u64) -> Result<()> {
    let l = &plan.limits;
    if l.layout != Layout::AfterHistory
        || !l.no_truncation
        || l.adapter_rev != REV
        || l.model != MODEL
        || !l.tools
        || plan.tools.is_empty()
        || l.version
            .as_deref()
            .is_some_and(|version| version != VERSION)
        || now == 0
        || now >= l.valid_until_ms
        || plan.budget.output != 2048
        || plan.budget.reasoning != 0
        || plan.budget.safety == 0
        || plan.retry_limit != 0
        || plan.credit != 1
    {
        return Err(Error::Unsupported);
    }
    validate_step_tools(&plan.tools)?;
    if size > MAX_WIRE {
        return Err(Error::Capacity(size));
    }
    #[cfg(test)]
    if scripted(l) {
        return Ok(());
    }
    let proof = authenticated(l, None, now)?;
    if let Some(bound) = proof.entry.pointer("/limit/request_bytes") {
        let cap = bound
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or(Error::Unsupported)?;
        if size as u64 > cap {
            return Err(Error::Capacity(size));
        }
    }
    Ok(())
}

fn closed(schema: &Value) -> bool {
    match schema["type"].as_str() {
        Some("object") => {
            schema["additionalProperties"] == false
                && schema["properties"]
                    .as_object()
                    .is_some_and(|props| props.values().all(closed))
        }
        Some("array") => closed(&schema["items"]),
        _ => true,
    }
}

fn no_forbidden_host_params(schema: &Value) -> bool {
    match schema["type"].as_str() {
        Some("object") => schema["properties"].as_object().is_some_and(|props| {
            props.iter().all(|(k, sub)| {
                !FORBIDDEN_HOST_PARAMS.contains(&k.as_str()) && no_forbidden_host_params(sub)
            })
        }),
        Some("array") => no_forbidden_host_params(&schema["items"]),
        _ => true,
    }
}

/// Validate and canonically sort tool definitions for a WP06 Main step.
/// Syntax/schema errors return `Invalid`; unlisted, unclosed, or host-bound
/// tool schemas return `Unsupported`.
pub(crate) fn validate_step_tools(tools: &[Value]) -> Result<Vec<&Value>> {
    if tools.is_empty() {
        return Err(Error::Unsupported);
    }
    let defs = sorted_definitions(tools)?;
    for tool in &defs {
        let name = tool["function"]["name"].as_str().ok_or(Error::Invalid)?;
        let params = &tool["function"]["parameters"];
        if !is_main_tool(name) || !closed(params) || !no_forbidden_host_params(params) {
            return Err(Error::Unsupported);
        }
    }
    Ok(defs)
}

/// Validate one closed tool group independently of wire serialization.
/// Only `log_read` may attach an authorized original `Span`; all other tool
/// outcomes and error settlements are non-source results (`source: None`).
pub(crate) fn validate_group(group: &crate::runtime::NativeGroup) -> Result<()> {
    if group.calls.is_empty() || group.calls.len() != group.results.len() {
        return Err(Error::Invalid);
    }
    let mut ids = std::collections::BTreeSet::new();
    for (call, result) in group.calls.iter().zip(&group.results) {
        let function = &call["function"];
        let Some(name) = function["name"].as_str().filter(|n| tools::valid_name(n)) else {
            return Err(Error::Invalid);
        };
        let Some(args) = function["arguments"].as_str() else {
            return Err(Error::Invalid);
        };
        if !json::decode(args.as_bytes()).is_ok_and(|v| v.is_object())
            || !ids.insert(&result.call_id)
            || !tools::valid_id(&result.call_id)
            || call["id"] != result.call_id
            || call["type"] != "function"
            || call.as_object().is_none_or(|v| v.len() != 3)
            || function.as_object().is_none_or(|v| v.len() != 2)
        {
            return Err(Error::Invalid);
        }
        if let Some(span) = &result.source
            && (name != "log_read"
                || span.source.0.is_empty()
                || span.rev != 1
                || span.start >= span.end
                || span.end > i64::MAX as usize
                || span.end.checked_sub(span.start) != Some(result.content.len()))
        {
            return Err(Error::Invalid);
        }
    }
    Ok(())
}

pub(super) fn messages(plan: &RequestPlan) -> Result<Vec<Value>> {
    let mut messages = Vec::new();
    let Some(step) = &plan.step else {
        return Ok(messages);
    };
    for group in &step.groups {
        messages.push(json!({"role":"assistant","tool_calls":group.calls}));
        messages.extend(group.results.iter().map(
            |result| json!({"role":"tool","tool_call_id":result.call_id,"content":result.content}),
        ));
    }
    Ok(messages)
}

// Compare the actual, ordered bytes to the role checkpoint, not just the
// tool IDs. A schema error can itself have a paired corrective result.
pub(super) fn inspect_groups(
    plan: &RequestPlan,
    raw: &[&RawValue],
    wire: &[u8],
    spans: &mut Vec<WireSpan>,
) -> Result<()> {
    let step = plan.step.as_ref().ok_or(Error::Invalid)?;
    if step.groups.len() as u64 > step.ordinal {
        return Err(Error::Invalid);
    }
    let mut rows = raw.iter();
    let mut take =
        |expected: Value, role: &str, content: &[u8], source: Option<Span>| -> Result<()> {
            let raw = rows.next().ok_or(Error::Invalid)?.get();
            if raw.as_bytes() != serde_json::to_vec(&expected).map_err(|_| Error::Invalid)? {
                return Err(Error::Invalid);
            }
            let start = raw.as_ptr() as usize - wire.as_ptr() as usize;
            spans.push(WireSpan {
                start,
                end: start + raw.len(),
                role: role.to_owned(),
                source,
                content_digest: digest(content),
                transform: if role == "assistant" {
                    "native-tool-calls-v2"
                } else {
                    "json-string-utf8-v1"
                }
                .into(),
            });
            Ok(())
        };
    for group in &step.groups {
        validate_group(group)?;
        take(
            json!({"role":"assistant","tool_calls":group.calls}),
            "assistant",
            &serde_json::to_vec(&group.calls).map_err(|_| Error::Invalid)?,
            None,
        )?;
        for result in &group.results {
            take(
                json!({"role":"tool","tool_call_id":result.call_id,"content":result.content}),
                "tool",
                result.content.as_bytes(),
                result.source.clone(),
            )?;
        }
    }
    if rows.next().is_some() {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StepEstimate {
    pub bytes: u64,
    pub template: u64,
    pub special: u64,
    pub estimate: u64,
}

pub(super) fn budget(plan: &RequestPlan, wire: &[u8]) -> Result<BudgetEvidence> {
    let count = step_estimate(wire)?;
    let usable = usable_with_reasoning(&plan.limits.native, &plan.budget, Reasoning::Disabled)
        .map_err(|_| Error::Unsupported)?;
    if !fits(usable, count.estimate).map_err(|_| Error::Unsupported)? {
        return Err(Error::Capacity(
            count.estimate.try_into().map_err(|_| Error::Unsupported)?,
        ));
    }
    Ok(BudgetEvidence {
        binding: digest(&serde_json::to_vec(plan).map_err(|_| Error::Invalid)?),
        unit: "tokens".into(),
        estimate: count.estimate,
        usable,
        method: format!(
            "1214-8108c1f-max-wire-template:B={},T={},K={}",
            count.bytes, count.template, count.special
        ),
        method_rev: REV,
        length: wire.len(),
        digest: digest(wire),
    })
}

// Conservative envelope of the text-only, thinking-disabled 1214 encoder
// (deepseek-ai/DeepSeek-V4.1-Flash-1214@8108c1f, encoding/encoding.py).
// Normal text costs at most one token per UTF-8 byte. Count every injected
// control separately. The full wire length remains a lower bound on E.
#[derive(Default)]
struct Expansion {
    template: u64,
    special: u64,
}

impl Expansion {
    fn add(&mut self, text: u64, markers: u64) -> Result<()> {
        self.template = self.template.checked_add(text).ok_or(Error::Unsupported)?;
        self.special = self
            .special
            .checked_add(markers)
            .ok_or(Error::Unsupported)?;
        Ok(())
    }

    fn text(&mut self, text: &str) -> Result<()> {
        if text.contains("<｜deepseek_image｜>") {
            return Err(Error::Unsupported);
        }
        // The encoder may mark grounding controls inside assistant text.
        // Their bytes already dominate each one-token marker. Over-count
        // them explicitly as well, including occurrences in argument text.
        self.add(text.len() as u64, text.matches("<｜").count() as u64)
    }

    // The pinned encoder serializes non-string arguments and definitions
    // with Unicode preserved and spaces after separators. Charge both the
    // complete compact serialization and a separator allowance. Bound
    // numeric rendering independently of the host's shortest float spelling.
    fn json(&mut self, value: &Value) -> Result<()> {
        match value {
            Value::String(s) => {
                let quoted = serde_json::to_string(s).map_err(|_| Error::Invalid)?;
                self.text(&quoted)
            }
            Value::Object(obj) => {
                self.add(2, 0)?;
                for (key, v) in obj {
                    self.text(&serde_json::to_string(key).map_err(|_| Error::Invalid)?)?;
                    self.add(4, 0)?; // ": " and ", "
                    self.json(v)?;
                }
                Ok(())
            }
            Value::Array(items) => {
                self.add(2, 0)?;
                for v in items {
                    self.add(2, 0)?;
                    self.json(v)?;
                }
                Ok(())
            }
            Value::Number(n) if n.is_f64() => self.add(32, 0),
            _ => self.add(value.to_string().len() as u64, 0),
        }
    }

    fn calls(&mut self, calls: &[Value]) -> Result<()> {
        // Block pair and leading breaks. Each opening/closing tag includes
        // one DSML marker, with the rest of the tag charged in ordinary bytes.
        self.add(24, 2)?;
        for call in calls {
            let f = &call["function"];
            self.add(40, 2)?; // invoke pair, quoted name and line breaks
            self.text(f["name"].as_str().ok_or(Error::Invalid)?)?;
            let args = f["arguments"].as_str().ok_or(Error::Invalid)?;
            // A schema rejection is still paired on the next request. An
            // oversized integer in such an argument may have been rounded
            // to f64 locally while the template's parser keeps every digit.
            // Also reserve its original digit run in that case.
            for digits in args.as_bytes().split(|b| !b.is_ascii_digit()) {
                if digits.len() >= 19 {
                    self.add(digits.len() as u64, 0)?;
                }
            }
            let args = json::decode(args.as_bytes()).map_err(|_| Error::Invalid)?;
            for (name, value) in args.as_object().ok_or(Error::Invalid)? {
                self.add(56, 2)?; // parameter pair, key and string flag
                self.text(name)?;
                if let Some(s) = value.as_str() {
                    self.text(s)?
                } else {
                    self.json(value)?
                }
            }
        }
        Ok(())
    }
}

/// Recompute the estimate for an encoded step. This does not itself validate
/// authorization, ordering, source binding or the signed catalog.
pub fn step_estimate(wire: &[u8]) -> Result<StepEstimate> {
    if wire.len() > MAX_WIRE {
        return Err(Error::Capacity(wire.len()));
    }
    let body = json::decode(wire).map_err(|_| Error::Invalid)?;
    let tools = body["tools"]
        .as_array()
        .filter(|t| !t.is_empty())
        .ok_or(Error::Invalid)?;
    let messages = body["messages"]
        .as_array()
        .filter(|m| !m.is_empty())
        .ok_or(Error::Invalid)?;
    let mut count = Expansion::default();
    count.add(0, 1)?; // BOS
    // render_tools: fixed instructions and example below 1 KiB, nine
    // DSML markers and four thinking markers. Schema lines follow once.
    count.add(1024, 13)?;
    for tool in tools {
        count.json(tool.get("function").ok_or(Error::Invalid)?)?;
        count.add(1, 0)?;
    }
    for message in messages {
        let text = || message["content"].as_str().ok_or(Error::Invalid);
        match message["role"].as_str() {
            Some("system") => {
                count.add(0, 1)?;
                count.text(text()?)?;
            }
            // Charge a user marker and the assistant generation header
            // (assistant, thinking end) even for non-final user messages.
            Some("user") => {
                count.add(0, 3)?;
                count.text(text()?)?;
            }
            Some("assistant") => {
                count.add(0, 1)?; // EOS
                if let Some(calls) = message.get("tool_calls") {
                    count.calls(calls.as_array().ok_or(Error::Invalid)?)?;
                } else {
                    count.text(text()?)?;
                }
            }
            // Adjacent results can be merged by the template. Charging each
            // as a separate user with its own header covers both shapes.
            Some("tool") => {
                count.add(29, 3)?;
                count.text(text()?)?;
            }
            _ => return Err(Error::Unsupported),
        }
    }
    let bytes = wire.len() as u64;
    let expanded = count
        .template
        .checked_add(count.special)
        .ok_or(Error::Unsupported)?;
    Ok(StepEstimate {
        bytes,
        template: count.template,
        special: count.special,
        estimate: bytes.max(expanded),
    })
}

/// Deterministic rev-2 budget estimate from a `RequestPlan` and exact UTF-8
/// source byte lengths, reusing the same 1214 expansion envelope as
/// `step_estimate` without allocating buffers for large source texts.
pub(crate) fn estimate_plan(
    plan: &RequestPlan,
    history_lens: &[usize],
    current_len: usize,
) -> Result<StepEstimate> {
    if !history_lens.len().is_multiple_of(2)
        || plan.instructions.is_empty()
        || plan.trusted.is_empty()
        || current_len == 0
    {
        return Err(Error::Invalid);
    }
    let defs = validate_step_tools(&plan.tools)?;
    let native = messages(plan)?;
    let base_messages = [
        WireMessage::Plain(Message {
            role: "system",
            content: plan.instructions.as_str().into(),
        }),
        WireMessage::Plain(Message {
            role: "system",
            content: plan.trusted.as_str().into(),
        }),
        WireMessage::Plain(Message {
            role: "user",
            content: "".into(),
        }),
    ]
    .into_iter()
    .chain(native.into_iter().map(WireMessage::Native))
    .collect();
    let envelope = serde_json::to_vec(&Request {
        model: &plan.limits.model,
        tools: defs.clone(),
        messages: base_messages,
        max_tokens: plan.budget.output,
        stream: true,
        stream_options: json!({"include_usage":true}),
        thinking: json!({"type":"disabled"}),
    })
    .map_err(|_| Error::Invalid)?;

    // Account for `current` bytes plus each closed (user, assistant) pair's
    // JSON message object framing (`{"role":"user","content":""},` = 29 B,
    // `{"role":"assistant","content":""},` = 34 B) without allocating copies.
    let mut bytes = (envelope.len() as u64)
        .checked_add(current_len as u64)
        .ok_or(Error::Unsupported)?;
    for (i, &len) in history_lens.iter().enumerate() {
        let framing = if i % 2 == 0 { 29u64 } else { 34u64 };
        bytes = bytes
            .checked_add(framing)
            .and_then(|n| n.checked_add(len as u64))
            .ok_or(Error::Unsupported)?;
    }

    let mut count = Expansion::default();
    count.add(0, 1)?; // BOS
    count.add(1024, 13)?; // render_tools
    for tool in defs {
        count.json(tool.get("function").ok_or(Error::Invalid)?)?;
        count.add(1, 0)?;
    }
    count.add(0, 1)?;
    count.text(&plan.instructions)?;
    for (i, &len) in history_lens.iter().enumerate() {
        count.add(len as u64, if i % 2 == 0 { 3 } else { 1 })?;
    }
    count.add(0, 1)?;
    count.text(&plan.trusted)?;
    count.add(current_len as u64, 3)?;
    if let Some(step) = &plan.step {
        for group in &step.groups {
            validate_group(group)?;
            count.add(0, 1)?;
            count.calls(&group.calls)?;
            for result in &group.results {
                count.add(29, 3)?;
                count.text(&result.content)?;
            }
        }
    }
    let expanded = count
        .template
        .checked_add(count.special)
        .ok_or(Error::Unsupported)?;
    Ok(StepEstimate {
        bytes,
        template: count.template,
        special: count.special,
        estimate: bytes.max(expanded),
    })
}
