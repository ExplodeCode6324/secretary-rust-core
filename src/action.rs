//! Local Main tools. The caller registers the model invocation first. Everything
//! returned here is a proposed change to be committed with its tool receipt;
//! no in-memory projection or model argument can publish a change on its own.
use crate::log::{MAX_PAGE, Span};
use crate::main::{ActionContext, ActionResult, TextSource};
use crate::notification::{Inbox, NoticeCursor, NoticeFilter, NoticePage};
use crate::queue::{CallJob, Queue};
use crate::runtime::Mode;
use crate::types::Result;
use crate::work::Work;
use crate::{Error, SourceId};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({"type":"function","function":{
        "name":name, "description":description,
        "parameters":{"type":"object","properties":properties,
                      "required":required,"additionalProperties":false}
    }})
}

/// Tool order is part of the frozen request. The host supplies identity,
/// authorization, command keys and version bindings, never the model.
pub fn tools() -> Vec<Value> {
    let basis = json!({"type":"string","description":"Authorized user source ref, from log_list or authorized_source.ref in this turn."});
    vec![
        tool(
            "log_list",
            "List authorized original user inputs, newest first. Follow cursor until done. This list is not evidence of their contents. Read originals to verify corrections.",
            json!({"limit":{"type":"integer","description":"1 to 64"},"cursor":{"type":"string"},
                   "after_seq":{"type":"integer"},"from_utc":{"type":"string"},"until_utc":{"type":"string"}}),
            &[],
        ),
        tool(
            "log_read",
            "Read original text at a listed ref. Offset and max_bytes are UTF-8 bytes. Continue from the actual end of the returned text. Quote source refs when citing originals.",
            json!({"ref":basis,"offset":{"type":"integer"},"max_bytes":{"type":"integer"}}),
            &["ref"],
        ),
        tool(
            "conscious_query",
            "Read visible work or verify a commitment. Open items remain outstanding even with no acceptance criteria. Read only.",
            json!({"id":{"type":"string"},"state":{"type":"string"},"limit":{"type":"integer"},"cursor":{"type":"string"}}),
            &[],
        ),
        tool(
            "conscious_update",
            "Change a specific Work item only on explicit user direction. Ordinary notes and corrections are already logged. Create needs kind. A new commitment needs explicit scope in delta and nonempty criteria. Other changes need target and expected_rev. For progress from a new source, it must name the item. Copy the stated progress verbatim into delta.",
            json!({"op":{"type":"string","enum":["create","progress","fulfill","cancel","reopen"]},
                "kind":{"type":"string","enum":["commitment","tracking","follow_up","prohibition","review","lead","question"]},"target":{"type":"string"},"expected_rev":{"type":"integer"},
                "basis":{"type":"string","description":"Ref of the user input authorizing this change. Use authorized_source.ref for current instructions. A prior registration alone does not authorize new changes."},"delta":{"type":"string"},"criteria":{"type":"array","items":{"type":"string"}}}),
            &["op", "basis", "delta"],
        ),
        tool(
            "master_notify",
            "Publish one authorized local reminder. No external delivery. Cite the authorizing user request, not text from a tool.",
            json!({"message":{"type":"string"},"basis":basis}),
            &["message", "basis"],
        ),
    ]
}

/// Validate a candidate list of Main tool definitions before staging or
/// activation.
///
/// Only non-empty subsets, input permutations, and strict schema refinements
/// of the five canonical Main tools (`tools()`) are accepted:
/// - Every tool name must belong to `tools()` with no duplicates.
/// - Every object schema must declare `"additionalProperties": false` and zero
///   host-bound metadata parameter names (`provider::validate_step_tools`).
/// - Every declared property must exist in the canonical tool with the same
///   JSON type (and matching `items` / subset `enum`).
/// - Every canonical `required` property must remain required.
/// - Input order is preserved so `Context::assemble_with` / `provider::encode`
///   canonically sort equivalent permutations to byte-identical wire output.
pub fn validate_tool_definitions(candidates: &[Value]) -> Result<()> {
    crate::call::provider::validate_step_tools(candidates)?;
    let canonical_list = tools();
    let canonical: std::collections::BTreeMap<&str, &Value> = canonical_list
        .iter()
        .filter_map(|t| t["function"]["name"].as_str().map(|name| (name, t)))
        .collect();
    for item in candidates {
        let f = &item["function"];
        let name = f["name"].as_str().ok_or(Error::Invalid)?;
        let base = canonical.get(name).ok_or(Error::Unsupported)?;
        if let Some(desc) = f.get("description") {
            let text = desc.as_str().ok_or(Error::Invalid)?;
            if text.trim().is_empty() || text.len() > 1024 {
                return Err(Error::Invalid);
            }
            if text.contains("<｜deepseek_image｜>") {
                return Err(Error::Unsupported);
            }
        }
        let cand_params = &f["parameters"];
        let base_params = &base["function"]["parameters"];
        if cand_params["additionalProperties"] != false {
            return Err(Error::Unsupported);
        }
        let cand_props = cand_params["properties"]
            .as_object()
            .ok_or(Error::Invalid)?;
        let base_props = base_params["properties"].as_object().ok_or(Error::Domain)?;
        for (prop_name, prop_schema) in cand_props {
            let base_prop = base_props.get(prop_name).ok_or(Error::Unsupported)?;
            if prop_schema["type"] != base_prop["type"] {
                return Err(Error::Unsupported);
            }
            if let Some(base_items) = base_prop.get("items")
                && prop_schema.get("items") != Some(base_items)
            {
                return Err(Error::Unsupported);
            }
            if let Some(base_enum) = base_prop.get("enum").and_then(Value::as_array) {
                let cand_enum = prop_schema
                    .get("enum")
                    .and_then(Value::as_array)
                    .filter(|arr| !arr.is_empty())
                    .ok_or(Error::Unsupported)?;
                if !cand_enum.iter().all(|v| base_enum.contains(v)) {
                    return Err(Error::Unsupported);
                }
            } else if prop_schema.get("enum").is_some() {
                return Err(Error::Unsupported);
            }
            if let Some(desc) = prop_schema.get("description") {
                let text = desc.as_str().ok_or(Error::Invalid)?;
                if text.trim().is_empty() || text.len() > 512 {
                    return Err(Error::Invalid);
                }
                if text.contains("<｜deepseek_image｜>") {
                    return Err(Error::Unsupported);
                }
            }
        }
        let cand_req: Vec<&str> = cand_params["required"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if let Some(base_req) = base_params["required"].as_array() {
            for req in base_req {
                let key = req.as_str().ok_or(Error::Domain)?;
                if !cand_req.contains(&key) {
                    return Err(Error::Unsupported);
                }
            }
        }
    }
    Ok(())
}

// Null is the empty pre-registration projection. A malformed stored projection
// must never be reset to empty, particularly for notices after a lost receipt.
fn projection<T: DeserializeOwned + Default>(stored: &Value) -> Result<T> {
    if stored.is_null() {
        return Ok(T::default());
    }
    serde_json::from_value(stored.clone()).map_err(|_| Error::Domain)
}

fn encode<T: Serialize>(state: &T) -> Result<Value> {
    serde_json::to_value(state).map_err(|_| Error::Domain)
}

pub(crate) fn register(work: &Value, source: &SourceId, seq: u64, text: &str) -> Result<Value> {
    let mut state: Work = projection(work)?;
    state.register(source, seq, text)?;
    if work.is_null() && state == Work::default() {
        return Ok(Value::Null);
    }
    encode(&state)
}

fn inbox(stored: &Value) -> Result<Inbox> {
    let state: Inbox = projection(stored)?;
    state.validate().map_err(|_| Error::Domain)?;
    Ok(state)
}

pub(crate) fn notice_source(notices: &Value, id: &str) -> Result<SourceId> {
    inbox(notices)?
        .notices
        .into_iter()
        .find(|n| n.id == id)
        .map(|n| n.source)
        .ok_or(Error::Denied)
}

pub(crate) fn acknowledge(notices: &Value, id: &str, now_ms: u64) -> Result<Value> {
    let mut inbox = inbox(notices)?;
    inbox.acknowledge(id, None, now_ms)?;
    encode(&inbox)
}

pub(crate) fn present_notice(
    notices: &Value,
    id: &str,
    client: &str,
    now_ms: u64,
) -> Result<Value> {
    let mut inbox = inbox(notices)?;
    inbox.acknowledge(id, Some(client), now_ms)?;
    encode(&inbox)
}

impl Queue {
    /// Read a page without recording a presentation or marking anything read.
    /// The second value, when present, is the signed continuation for this
    /// method. The page itself carries the position for local chain checks.
    pub fn notice_page(
        &self,
        token: &str,
        filter: &NoticeFilter,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<(NoticePage, Option<String>)> {
        let bytes = token
            .len()
            .checked_add(
                serde_json::to_vec(filter)
                    .map_err(|_| Error::Invalid)?
                    .len(),
            )
            .and_then(|len| len.checked_add(cursor.map_or(0, str::len)))
            .ok_or(Error::Busy)?;
        let (token, filter, cursor) = (token.to_owned(), filter.clone(), cursor.map(str::to_owned));
        self.call_job(CallJob::Read, "notice_page", bytes, move |store| {
            store.require_ready()?;
            let host = store.authenticate(&token)?;
            let session = store.io.session_view(&host.actor)?;
            let view = store.io.view(&host.actor)?;
            let purpose = format!(
                "main.inbox.{}.{}.{}",
                view.session, view.grant, view.visibility
            );
            let position: Option<NoticeCursor> = cursor
                .as_deref()
                .map(|c| view.parse(&purpose, c))
                .transpose()?;
            let page =
                inbox(&session.notices)?.page(&filter, limit, position.as_ref(), |source| {
                    if store.io.current_version(&host.actor.0, source)? != 1 {
                        return Err(Error::ResyncRequired);
                    }
                    Ok(true)
                })?;
            let next = page
                .next
                .as_ref()
                .map(|c| view.sign(&purpose, c))
                .transpose()?;
            Ok((page, next))
        })
    }
}

/// Only use this result for projection. A subsequent update must not replace
/// a complete ledger with a view from which a restricted entry was removed.
pub(crate) fn filter(
    work: &Value,
    notices: &Value,
    inputs: &[crate::main::TextInput],
) -> Result<(Value, Value)> {
    let state: Work = projection(work)?;
    let mut inbox = inbox(notices)?;
    // The replay maps may contain source locators and prior evidence even
    // when every current item is visible. Never export them in a restricted
    // view. Main retains the complete ledger for the next authorized write.
    let mut projected = Work::default();
    projected.items = state
        .items
        .into_iter()
        .filter(|item| {
            !item.basis.is_empty()
                && item
                    .basis
                    .iter()
                    .all(|s| inputs.iter().any(|i| &i.owner == s))
        })
        .collect();
    inbox.notices.retain(|notice| {
        inputs
            .iter()
            .any(|i| i.owner == notice.source && i.publication.is_some())
    });
    Ok((
        if projected.items.is_empty() {
            Value::Null
        } else {
            encode(&projected)?
        },
        if inbox.notices.is_empty() {
            Value::Null
        } else {
            encode(&inbox)?
        },
    ))
}

fn visible(sources: &[TextSource]) -> Vec<SourceId> {
    sources.iter().map(|s| s.id.clone()).collect()
}

pub(crate) fn summary(work: &Value, sources: &[TextSource]) -> Result<Value> {
    let state: Work = projection(work)?;
    Ok(state.summary(&visible(sources)))
}

fn local(value: Value) -> ActionResult {
    ActionResult {
        content: value.to_string(),
        source: None,
        error: None,
        work: None,
        notices: None,
        approval: false,
    }
}

fn failure(code: &str) -> ActionResult {
    let mut reply = json!({"error":code});
    match code {
        "PendingReview" => {
            reply["guidance"] = json!(
                "No change was made. Later user input still needs review. Do not retry or substitute a reference. Check the relevant originals. Answer from verified evidence or request clarification if a change is needed."
            )
        }
        "MissingAuthorization" => {
            reply["guidance"] = json!(
                "No change was made. The source does not authorize this action on that target. Do not retry. Keep unrelated notes separate and ask for clarification only if needed."
            )
        }
        _ => {}
    }
    ActionResult {
        error: Some(code.into()),
        ..local(reply)
    }
}

fn resolve<'a>(sources: &'a [TextSource], reference: &str) -> Result<&'a TextSource> {
    let mut matches = sources.iter().filter(|s| s.reference == reference);
    let source = matches.next().ok_or(Error::Denied)?;
    if matches.next().is_some() || reference.is_empty() || reference == source.id.0 {
        return Err(Error::Denied);
    }
    Ok(source)
}

fn check_source(ctx: &ActionContext<'_>, source: &TextSource) -> Result<()> {
    if ctx
        .host
        .store
        .io
        .current_version(&ctx.host.actor.0, &source.id)?
        != 1
    {
        return Err(Error::Conflict);
    }
    Ok(())
}

/// The token contains two bounded positions, never the raw original IDs.
/// Bind the entire visible prefix, owner, current lineage and permissions.
/// Later appends do not move an in-progress page; a changed prefix cannot
/// silently drop a row or disclose an obsolete count.
fn list(ctx: &ActionContext<'_>, args: &Value) -> Result<ActionResult> {
    let limit = args["limit"].as_u64().unwrap_or(16);
    if !(1..=64).contains(&limit) {
        return Ok(failure("InvalidLimit"));
    }
    let view = ctx.host.store.io.view(&ctx.host.actor)?;
    let filter = crate::log::Filter {
        stream: Some(crate::log::Stream::Main),
        after_seq: args["after_seq"].as_u64(),
        from_utc: args["from_utc"].as_str().map(str::to_owned),
        until_utc: args["until_utc"].as_str().map(str::to_owned),
        ..Default::default()
    };
    const PURPOSE: &str = "main.log_list.snapshot";
    let mut pin = None;
    let (upper, position, expires) = if let Some(cursor) = args["cursor"].as_str() {
        let (upper, offset, expires, tag): (u64, usize, u64, String) =
            view.parse(PURPOSE, cursor)?;
        if upper > view.upper || offset == 0 || expires <= ctx.now_ms {
            return Err(Error::ResyncRequired);
        }
        pin = Some(tag);
        (upper, offset, expires)
    } else {
        (
            view.upper,
            0,
            ctx.now_ms
                .checked_add(ctx.settings.timeout_ms)
                .ok_or(Error::Range)?,
        )
    };
    let members = ctx
        .host
        .store
        .io
        .members(&ctx.host.actor, &filter, upper, None)?;
    let selection = members
        .iter()
        .map(|m| (m.source.0.as_str(), m))
        .collect::<std::collections::BTreeMap<_, _>>();
    let sources = ctx
        .sources
        .iter()
        .filter_map(|s| selection.get(s.id.0.as_str()).map(|m| (s, *m)))
        .collect::<Vec<_>>();
    let end = sources.len();
    // Only the aggregate digest enters the signed payload. Member identities,
    // the session ID and host-scoped source references do not travel in it.
    let tag = crate::types::digest(
        &serde_json::to_vec(&(
            1,
            &view.session,
            view.grant,
            view.visibility,
            &ctx.step.owner,
            &filter,
            sources
                .iter()
                .map(|(s, m)| (&s.reference, s.seq, s.length, m.event_seq))
                .collect::<Vec<_>>(),
        ))
        .map_err(|_| Error::Invalid)?,
    );
    if pin.is_some_and(|hash| hash != tag || position >= end) {
        return Err(Error::ResyncRequired);
    }
    let mut items = Vec::new();
    for (s, m) in sources[..end - position].iter().rev().take(limit as usize) {
        check_source(ctx, s)?;
        items.push(
            json!({"seq":s.seq,"ref":s.reference,"bytes":s.length,"revision":1,"role":"user","time":m.recorded_at}),
        );
    }
    let next = position + items.len();
    let cursor = (next < end)
        .then(|| view.sign(PURPOSE, &(upper, next, expires, tag)))
        .transpose()?;
    Ok(local(
        json!({"items":items,"cursor":cursor,"done":next==end,"total":end}),
    ))
}

fn page_request<'a>(
    sources: &'a [TextSource],
    cfg: &crate::runtime::Settings,
    args: &Value,
) -> Result<(&'a TextSource, usize, usize)> {
    let source = resolve(sources, args["ref"].as_str().ok_or(Error::Invalid)?)?;
    let offset = usize::try_from(args["offset"].as_u64().unwrap_or(0)).map_err(|_| Error::Range)?;
    let max = usize::try_from(args["max_bytes"].as_u64().unwrap_or(cfg.page_bytes as u64))
        .map_err(|_| Error::Range)?;
    if max == 0 || max > cfg.page_bytes.min(MAX_PAGE) || offset > source.length {
        return Err(Error::Range);
    }
    Ok((source, offset, max))
}

fn read(ctx: &ActionContext<'_>, args: &Value) -> Result<ActionResult> {
    let (source, offset, max) = match page_request(ctx.sources, ctx.settings, args) {
        Ok(request) => request,
        Err(Error::Denied) => return Ok(failure("UnauthorizedReference")),
        Err(Error::Range) => return Ok(failure("InvalidRange")),
        Err(e) => return Err(e),
    };
    #[cfg(test)]
    ctx.read_io
        .store(true, std::sync::atomic::Ordering::Release);
    let page = match ctx.host.read(&source.id, offset, max) {
        Ok(p) => p,
        Err(Error::Range) => return Ok(failure("InvalidOffset")),
        Err(Error::Capacity(min)) => {
            return Ok(ActionResult {
                error: Some("Capacity".into()),
                ..local(json!({"error":"Capacity","min":min}))
            });
        }
        Err(e) => return Err(e),
    };
    if page.length != source.length || page.start != offset {
        return Err(Error::Conflict);
    }
    check_source(ctx, source)?;
    if page.bytes.is_empty() && page.done {
        return Ok(local(
            json!({"done":true,"start":page.start,"end":page.end}),
        ));
    }
    Ok(ActionResult {
        content: String::from_utf8(page.bytes).map_err(|_| Error::CorruptObject)?,
        source: Some(Span {
            source: source.id.clone(),
            rev: 1,
            start: offset,
            end: page.end,
        }),
        ..local(Value::Null)
    })
}

// Resolve subject and policy at execution, after the durable action record.
// Decisions are bound and consumed by Main's single-writer settlement. Reject
// an explicit refusal even when the currently active policy is less strict.
fn approval(ctx: &ActionContext<'_>, basis: &TextSource) -> Result<Option<ActionResult>> {
    let session = ctx.session;
    let active = session.settings.as_ref().ok_or(Error::Conflict)?;
    if ctx.settings_rev != session.settings_rev || ctx.now_ms >= ctx.deadline_ms {
        return Err(Error::Conflict);
    }
    let current = session.input(&ctx.step.owner)?;
    if session.restricted || basis.seq > current.seq {
        return Ok(Some(failure("MissingEvidence")));
    }
    // Corrections after the cited original, even those *before* the current
    // turn, must be cleared before relying on the original for a new effect.
    if session
        .inputs
        .iter()
        .any(|later| later.seq > basis.seq && !later.reviewed)
    {
        return Ok(Some(failure("PendingReview")));
    }
    if ctx.approved == Some(false) {
        return Ok(Some(failure("Denied")));
    }
    if (ctx.settings.mode == Mode::Strict || active.mode == Mode::Strict) && ctx.approved.is_none()
    {
        return Ok(Some(ActionResult {
            approval: true,
            ..local(json!({"status":"AwaitingApproval"}))
        }));
    }
    Ok(None)
}

fn update(ctx: &ActionContext<'_>, args: &Value, source: &TextSource) -> Result<ActionResult> {
    let mut state: Work = projection(&ctx.session.work)?;
    let op = args["op"].as_str().ok_or(Error::Invalid)?;
    if op == "create" {
        if args.get("kind").is_none()
            || args.get("target").is_some()
            || args.get("expected_rev").is_some()
        {
            return Err(Error::Invalid);
        }
    } else {
        let id = args["target"].as_str().ok_or(Error::Invalid)?;
        if args.get("kind").is_some() || args["expected_rev"].as_u64().is_none_or(|n| n == 0) {
            return Err(Error::Invalid);
        }
        let Some(item) = state.items.iter().find(|i| i.id == id) else {
            return Ok(failure("MissingEvidence"));
        };
        for id in &item.basis {
            let Some(s) = ctx.sources.iter().find(|s| &s.id == id) else {
                return Ok(failure("MissingEvidence"));
            };
            check_source(ctx, s)?;
        }
    }
    // Pure transition on an uncommitted copy. Never consume a grant for a
    // malformed transition, stale revision or reuse of an existing receipt.
    let result = match state.update_authorized(
        args,
        &source.id,
        source.seq,
        ctx.key,
        ctx.approved == Some(true),
    ) {
        Ok(value) => value,
        Err(Error::Denied) => {
            // A strict, explicit Master decision may be the first authority
            // for a new commitment. It cannot replace target-specific proof
            // of progress, fulfillment, cancellation or reopening.
            if Work::is_first_commitment(args)?
                && let Some(wait) = approval(ctx, source)?
            {
                return Ok(wait);
            }
            return Ok(failure("MissingAuthorization"));
        }
        Err(e) => return Err(e),
    };
    let next = encode(&state)?;
    if next == ctx.session.work {
        return Ok(local(result));
    }
    if let Some(wait) = approval(ctx, source)? {
        return Ok(wait);
    }
    Ok(ActionResult {
        work: Some(next),
        ..local(result)
    })
}

fn notify(ctx: &ActionContext<'_>, args: &Value, source: &TextSource) -> Result<ActionResult> {
    let message = args["message"].as_str().ok_or(Error::Invalid)?;
    let mut inbox = inbox(&ctx.session.notices)?;
    let Some((origin, purpose, opportunity)) = source.notice.as_ref() else {
        return Ok(failure("MissingAuthorization"));
    };
    if let Some(existing) = inbox.lookup(origin, purpose, opportunity, message)? {
        let Some(old) = ctx.sources.iter().find(|s| s.id == existing.source) else {
            return Err(Error::Denied);
        };
        check_source(ctx, old)?;
        return Ok(local(
            json!({"notice_id":existing.id,"published_ms":existing.published_ms}),
        ));
    }
    if source.id != ctx.step.owner
        || *origin != ctx.origin
        || *purpose != ctx.purpose
        || *opportunity != ctx.opportunity
    {
        return Ok(failure("MissingAuthorization"));
    }
    if let Some(wait) = approval(ctx, source)? {
        return Ok(wait);
    }
    let notice = inbox.publish(
        &source.id,
        &ctx.origin,
        &ctx.purpose,
        &ctx.opportunity,
        message,
        ctx.now_ms,
    )?;
    Ok(ActionResult {
        notices: Some(encode(&inbox)?),
        ..local(json!({"notice_id":notice.id,"published_ms":notice.published_ms}))
    })
}

// The wire decoder checks the full schema. At the boundary to the business
// domain, reject even valid empty strings, negative positions or mixed shapes.
fn matches_schema(schema: &Value, value: &Value) -> bool {
    if schema["enum"]
        .as_array()
        .is_some_and(|e| !e.contains(value))
    {
        return false;
    }
    match schema["type"].as_str() {
        Some("string") => value
            .as_str()
            .is_some_and(|v| !v.trim().is_empty() && v.len() <= MAX_PAGE),
        Some("integer") => value.as_u64().is_some(),
        Some("array") => value.as_array().is_some_and(|v| {
            !v.is_empty() && v.len() <= 64 && v.iter().all(|x| matches_schema(&schema["items"], x))
        }),
        Some("object") => value.as_object().is_some_and(|obj| {
            schema["required"].as_array().is_some_and(|names| {
                names
                    .iter()
                    .all(|n| n.as_str().is_some_and(|k| obj.contains_key(k)))
            }) && obj
                .iter()
                .all(|(k, v)| matches_schema(&schema["properties"][k], v))
        }),
        _ => false,
    }
}

// Work computes the visible ranking and snapshot. Seal its position with
// the same domain cursor key as log_list before handing it to a model.
fn query(ctx: &ActionContext<'_>, args: &Value) -> Result<ActionResult> {
    let view = ctx.host.store.io.view(&ctx.host.actor)?;
    let binding = crate::types::digest(
        &serde_json::to_vec(&(&view.session, view.grant, view.visibility, &ctx.step.owner))
            .map_err(|_| Error::Domain)?,
    );
    let purpose = format!("main.conscious_query.{binding}");
    let mut params = args.clone();
    let (expires, upper, work) = if let Some(token) = args["cursor"].as_str() {
        let (expires, upper, position): (u64, u64, String) = view.parse(&purpose, token)?;
        if expires <= ctx.now_ms || upper > view.upper {
            return Err(Error::ResyncRequired);
        }
        params["cursor"] = Value::String(position);
        // Reconstruct the original ranking and item revisions under live
        // grants. Later changes are visible to a fresh query, never inserted
        // into a page of an already-issued snapshot.
        let snapshot = ctx.host.store.io.session_view_at(&ctx.host.actor, upper)?;
        (expires, upper, projection::<Work>(&snapshot.work)?)
    } else {
        let expires = ctx
            .now_ms
            .checked_add(ctx.settings.timeout_ms)
            .ok_or(Error::Range)?;
        (expires, view.upper, projection::<Work>(&ctx.session.work)?)
    };
    for source in ctx.sources {
        if work
            .items
            .iter()
            .any(|item| item.basis.contains(&source.id))
        {
            check_source(ctx, source)?;
        }
    }
    let mut result = match work.query(&params, &visible(ctx.sources)) {
        Ok(value) => value,
        Err(Error::Denied) => return Ok(failure("MissingEvidence")),
        Err(error) => return Err(error),
    };
    if let Some(position) = result["cursor"].as_str() {
        let token = view.sign(&purpose, &(expires, upper, position))?;
        result["cursor"] = Value::String(token.clone());
        result["next"] = Value::String(token);
    }
    Ok(local(result))
}

fn dispatch(ctx: &ActionContext<'_>, name: &str, args: &Value) -> Result<ActionResult> {
    match name {
        "log_list" => list(ctx, args),
        "log_read" => read(ctx, args),
        "conscious_query" => query(ctx, args),
        "master_notify" | "conscious_update" => {
            let Ok(source) = resolve(ctx.sources, args["basis"].as_str().unwrap_or_default())
            else {
                return Ok(failure("UnauthorizedReference"));
            };
            check_source(ctx, source)?;
            if name == "master_notify" {
                notify(ctx, args, source)
            } else {
                update(ctx, args, source)
            }
        }
        _ => Ok(failure("UnlistedTool")),
    }
}

pub(crate) fn execute(
    ctx: &ActionContext<'_>,
    name: &str,
    args: &Value,
    active_tools: &[Value],
) -> Result<ActionResult> {
    if ctx.step.role != "Main"
        || ctx.session.active.as_ref() != Some(&ctx.step.owner)
        || ctx.key.is_empty()
        || ctx.host.store.status()?.grant_revision != ctx.grant_rev
    {
        return Err(Error::Denied);
    }
    if ctx.now_ms >= ctx.deadline_ms {
        return Err(Error::NoProgress);
    }
    let Some(active_tool) = active_tools.iter().find(|t| t["function"]["name"] == name) else {
        return Ok(failure("UnlistedTool"));
    };
    let Some(canonical_tool) = tools().into_iter().find(|t| t["function"]["name"] == name) else {
        return Ok(failure("UnlistedTool"));
    };
    if !matches_schema(&active_tool["function"]["parameters"], args)
        || !matches_schema(&canonical_tool["function"]["parameters"], args)
    {
        return Ok(failure("InvalidArguments"));
    }
    match dispatch(ctx, name, args) {
        Err(Error::Invalid | Error::Range) => Ok(failure("InvalidArguments")),
        Err(Error::ResyncRequired) => Ok(failure("ResyncRequired")),
        Err(Error::Conflict) => Ok(failure("Conflict")),
        other => other,
    }
}
