//! Shared WP06 S2 text-ingress fixture and helpers (m-api.md, cases §5.5, §5.15).
//!
//! Common entry for `text_trial` and sibling S2 tests. Business state is built
//! strictly through production entries (`Store::create`, `Queue::accept_text`,
//! `Queue::settings_stage`/`settings_activate`, `Queue::claim_text`,
//! `Queue::configure_fixture`/`set_fixture_output_capture`, `Fixture::open`,
//! and `Runtime::advance`). No direct SQL, no fabricated receipts/permits/steps,
//! and no helper that synthesizes role decisions or bypasses seals.
#![allow(dead_code)]

pub(super) use super::fixture::{KEY, MODEL, Peer, WAIT, answer, calls, limits, open, ref_args};
use crate::call::{CallSlot, Calls, Limit, Limits, ModelLimits, Snapshot, now_ms};
use crate::log::{MAX_PAGE, Span};
use crate::main::{self, SessionView};
use crate::observation::Fixture;
use crate::queue::Queue;
use crate::runtime::{Runtime, Settings, StepRef, TurnView, Yield};
use crate::trace::{Isolation, Ready};
use crate::types::{digest, random_id};
use crate::{Credentials, Error, Receipt, SourceId, Store};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The five S2 tools exposed to Main (cases §2, m-api.md).
pub(super) const FIVE_TOOLS: [&str; 5] = [
    "log_list",
    "log_read",
    "conscious_query",
    "conscious_update",
    "master_notify",
];

/// Host-bound field names that must never appear in any tool's model-supplied
/// parameter schema (fields-store host assignment, cases §5.2 H1).
pub(super) const FORBIDDEN_TOOL_FIELDS: [&str; 15] = [
    "author",
    "route",
    "command",
    "command_id",
    "key",
    "principal",
    "session",
    "scope",
    "tool_key",
    "source_id",
    "source",
    "correlation",
    "owner",
    "turn",
    "domain_id",
];

/// Pinned live model version for adapter_rev 2.
pub(super) const LIVE_VERSION: &str = "DeepSeek V4.1 Flash 1214";
/// Accepted returned model identities for Saved responses.
pub(super) const RETURNED_MODELS: [&str; 2] = [MODEL, "deepseek-v4.1-flash-1214"];
pub(super) const MAX_TOKENS: u64 = 2048;

// ------------------------------------------------------------------ domain

/// Initializes an empty isolated domain through `Store::create` (no seeded
/// original required for S2 `accept_text`).
pub(super) fn init_domain(path: &Path) -> Credentials {
    let (store, creds) = Store::create(path).expect("Store::create");
    drop(store);
    creds
}

/// Isolated offline S2 domain with its own temporary directory, credentials,
/// and controlled loopback `Peer`.
pub(super) struct TextDomain {
    pub dir: PathBuf,
    pub creds: Credentials,
    pub peer: Peer,
    _tmp: tempfile::TempDir,
}

impl TextDomain {
    pub(super) fn new() -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-s2-")
            .tempdir()
            .expect("temporary directory");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        Self {
            dir,
            creds,
            peer: Peer::new(),
            _tmp: tmp,
        }
    }

    pub(super) fn token(&self) -> &str {
        &self.creds.p
    }

    pub(super) fn open_queue(&self) -> Queue {
        open(&self.dir)
    }

    pub(super) fn default_settings(&self) -> Settings {
        text_settings(limits(self.peer.port()))
    }
}

// ------------------------------------------------------------------ S2 API

/// Normal S2 Main settings: `Settings::new(limits)` with normal text
/// instructions from `crate::main::instructions()`.
pub(super) fn text_settings(model_limits: ModelLimits) -> Settings {
    let mut cfg = Settings::new(model_limits);
    cfg.instructions = main::instructions();
    cfg
}

/// Eviction settings with generous window/budget so 5 tool schemas, Chinese
/// instructions, Work summary, and read pages never stall on test harness
/// tightness, while `retained_groups` deterministically retires older pairs.
pub(super) fn eviction_settings(
    model_limits: ModelLimits,
    window: u64,
    retained: usize,
) -> Settings {
    let mut cfg = text_settings(model_limits);
    cfg.retained_groups = retained;
    cfg.allowance = 12;
    cfg.budget.configured = Limits {
        window: Limit::Known(window),
        input: cfg.limits.native.input,
        output: Limit::Known(MAX_TOKENS),
    };
    cfg.budget.output = MAX_TOKENS;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = 512;
    cfg
}

/// Stages and activates `settings` via production `settings_stage` +
/// `settings_activate`. Returns `(stage_receipt, activate_receipt)`.
pub(super) fn stage_and_activate(
    q: &Queue,
    token: &str,
    key_prefix: &str,
    settings: Settings,
) -> Result<(Receipt, Receipt), Error> {
    let staged = q.settings_stage(token, &format!("{key_prefix}-stage"), settings)?;
    let activated =
        q.settings_activate(token, &format!("{key_prefix}-activate"), &staged.source_id)?;
    Ok((staged, activated))
}

/// Accepts user text and claims the turn under the currently activated settings.
pub(super) fn accept_and_claim(
    q: &Queue,
    token: &str,
    key_prefix: &str,
    text: &str,
) -> Result<(Receipt, StepRef), Error> {
    let receipt = q.accept_text(token, &format!("{key_prefix}-accept"), text)?;
    let step = q.claim_text(token, &format!("{key_prefix}-claim"), &receipt.source_id)?;
    Ok((receipt, step))
}

/// Reads the full immutable original text for `source` through the authorized
/// owner queue read entry.
pub(super) fn read_original_text(
    q: &Queue,
    token: &str,
    source: &SourceId,
) -> Result<String, Error> {
    let mut offset = 0usize;
    let mut out = Vec::new();
    loop {
        let page = q.read(token, source, offset, MAX_PAGE, WAIT)?;
        out.extend_from_slice(&page.bytes);
        if page.done {
            break;
        }
        offset = page.next.ok_or(Error::CorruptObject)?;
    }
    String::from_utf8(out).map_err(|_| Error::CorruptObject)
}

/// Configures host-verified `Isolation` proof on an isolated domain and toggles
/// fixture output capture. Must be re-run after each cold reopen because no
/// proof or grant survives a new boot.
pub(super) fn enable_fixture_isolation(
    q: &Queue,
    owner_token: &str,
    revision: u64,
    output_capture: bool,
) -> Result<Ready, Error> {
    let until_ms = now_ms()?.saturating_add(3_600_000);
    let proof = Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms,
        revision,
    };
    let _ = q.configure_fixture(owner_token, Some(proof))?;
    q.set_fixture_output_capture(owner_token, output_capture)
}

/// Opens an observation `Fixture<'a>` with distinct speaker and observer tokens.
/// Requires an active host isolation proof on `q`.
pub(super) fn open_fixture<'a>(
    q: &'a Queue,
    owner_token: &'a str,
    speaker: &str,
    observer: &str,
    output: bool,
) -> Result<Fixture<'a>, Error> {
    Fixture::open(q, owner_token, speaker, observer, output)
}

/// Mints fresh, distinct opaque tokens for fixture speaker and observer roles.
pub(super) fn fixture_tokens() -> (String, String) {
    (
        format!("fx-speaker-{}", random_id()),
        format!("fx-observer-{}", random_id()),
    )
}

// --------------------------------------------------------- turn execution

#[derive(Debug)]
pub(super) enum TurnEnd {
    Output(String),
    Wait(String),
    Error(Error),
    /// Guard: `Runtime::advance` returned a slot that was already advanced.
    Repeat,
    Exhausted,
}

pub(super) struct StepRecord {
    pub slot: CallSlot,
    pub elapsed_ms: u64,
    pub snap: Option<Snapshot>,
    pub wire: Option<Vec<u8>>,
    pub original_digest: Option<String>,
    pub body: Option<Value>,
    pub sse: Option<Sse>,
    pub error: Option<String>,
}

pub(super) struct TurnRun {
    pub owner: SourceId,
    pub steps: Vec<StepRecord>,
    pub end: TurnEnd,
}

/// Drives one claimed turn through `Runtime::advance`, at most once per slot,
/// with no automatic retries. `on_step` is an optional hook called right before
/// advancing each step (used only on loopback `c` to queue the next scripted
/// Peer reply; never used on `l`).
pub(super) fn drive_turn(
    q: &Queue,
    token: &str,
    step0: StepRef,
    credential: &str,
    allowance: u64,
    ev_dir: Option<&Path>,
    ev_prefix: &str,
    mut on_step: Option<&mut dyn FnMut(usize, &StepRef)>,
) -> TurnRun {
    let owner = step0.owner.clone();
    let rt = Runtime::new(q, token);
    let mut advanced: Vec<(CallSlot, u64)> = Vec::new();
    let mut current = step0;
    let end = loop {
        if advanced.len() as u64 >= allowance {
            break TurnEnd::Exhausted;
        }
        let slot = current.slot();
        if advanced.iter().any(|(s, _)| *s == slot) {
            break TurnEnd::Repeat;
        }
        if let Some(hook) = on_step.as_deref_mut() {
            hook(advanced.len(), &current);
        }
        let t = Instant::now();
        let res = rt.advance(&current, credential.to_owned());
        let elapsed = u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX);
        advanced.push((slot, elapsed));
        match res {
            Ok(Yield::Next(next)) => current = next,
            Ok(Yield::Output(id)) => break TurnEnd::Output(id),
            Ok(Yield::Wait(why)) => break TurnEnd::Wait(why),
            Err(e) => break TurnEnd::Error(e),
        }
    };
    drop(rt);

    let reader = Runtime::new(q, token);
    let steps = advanced
        .iter()
        .enumerate()
        .map(|(i, (slot, elapsed_ms))| {
            collect_step(q, &reader, token, ev_dir, ev_prefix, i, slot, *elapsed_ms)
        })
        .collect();
    drop(reader);
    TurnRun { owner, steps, end }
}

pub(super) fn collect_step(
    q: &Queue,
    reader: &Runtime<'_>,
    token: &str,
    ev_dir: Option<&Path>,
    ev_prefix: &str,
    i: usize,
    slot: &CallSlot,
    elapsed_ms: u64,
) -> StepRecord {
    let mut s = StepRecord {
        slot: slot.clone(),
        elapsed_ms,
        snap: None,
        wire: None,
        original_digest: None,
        body: None,
        sse: None,
        error: None,
    };
    match q.call_snapshot(token, slot) {
        Ok(snap) => s.snap = snap,
        Err(e) => s.error = Some(format!("call_snapshot: {e:?}")),
    }
    if let Some(snap) = &s.snap {
        match reader.role.originals(snap) {
            Ok((wire, original)) => {
                if let Some(dir) = ev_dir {
                    if let Err(e) =
                        write_new(&dir.join(format!("wire-{ev_prefix}-{i}.json")), &wire)
                        && s.error.is_none()
                    {
                        s.error = Some(format!("write wire-{ev_prefix}-{i}.json: {e}"));
                    }
                    if let Err(e) = write_new(
                        &dir.join(format!("original-{ev_prefix}-{i}.sse")),
                        &original,
                    ) && s.error.is_none()
                    {
                        s.error = Some(format!("write original-{ev_prefix}-{i}.sse: {e}"));
                    }
                }
                s.original_digest = Some(digest(&original));
                match serde_json::from_slice(&wire) {
                    Ok(v) => s.body = Some(v),
                    Err(e) if s.error.is_none() => s.error = Some(format!("wire json: {e}")),
                    Err(_) => {}
                }
                match parse_sse(&original) {
                    Ok(v) => s.sse = Some(v),
                    Err(e) if s.error.is_none() => s.error = Some(format!("parse_sse: {e}")),
                    Err(_) => {}
                }
                s.wire = Some(wire);
            }
            Err(e) => s.error = Some(format!("role.originals: {e:?}")),
        }
    }
    s
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
}

// ------------------------------------------------------ Work & view checks

/// Extracts `Work.items` from `SessionView.work`.
pub(super) fn work_items(work: &Value) -> &[Value] {
    work.get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

/// Returns all protected items in `SessionView.work`.
pub(super) fn protected_work_items(work: &Value) -> Vec<&Value> {
    work_items(work)
        .iter()
        .filter(|it| it.get("protected").and_then(Value::as_bool) == Some(true))
        .collect()
}

/// Redacted JSON representation of `SessionView` (no plaintext originals, no
/// secrets, digests only for variable payloads and evicted owner manifest).
pub(super) fn session_json(s: &SessionView) -> Value {
    let inputs: Vec<Value> = s
        .inputs
        .iter()
        .map(|i| {
            json!({
                "owner_digest": digest(i.owner.0.as_bytes()),
                "seq": i.seq,
                "len": i.len,
                "claimed": i.claimed,
                "parked": i.parked,
                "answered": i.answered,
                "has_output": i.output.is_some(),
                "reviewed": i.reviewed,
                "closed": i.closed,
            })
        })
        .collect();
    let history: Vec<Value> = s
        .history
        .iter()
        .map(|(u, a)| json!({ "input": span_json(u), "output": span_json(a) }))
        .collect();
    let evicted_digests: Vec<String> = s.evicted.iter().map(|id| digest(id.0.as_bytes())).collect();
    json!({
        "revision": s.revision,
        "settings_rev": s.settings_rev,
        "active_digest": s.active.as_ref().map(|id| digest(id.0.as_bytes())),
        "has_settings": s.settings.is_some(),
        "inputs": inputs,
        "history": history,
        "evicted_count": s.evicted.len(),
        "evicted_digests": evicted_digests,
        "work_items_count": work_items(&s.work).len(),
        "protected_count": protected_work_items(&s.work).len(),
        "work_sha256": digest(s.work.to_string().as_bytes()),
        "notices_sha256": digest(s.notices.to_string().as_bytes()),
        "consumed": s.consumed,
    })
}

fn span_json(sp: &Span) -> Value {
    json!({
        "source_digest": digest(sp.source.0.as_bytes()),
        "rev": sp.rev,
        "start": sp.start,
        "end": sp.end,
    })
}

/// Redacted JSON representation of `TurnView` (no plaintext or raw candidate).
pub(super) fn turn_json(v: &TurnView) -> Value {
    let reads: Vec<Value> = v
        .reads
        .iter()
        .map(|r| {
            json!({
                "response_id": r.response_id,
                "ordinal": r.ordinal,
                "call_id": r.call_id,
                "command_id": r.command_id,
                "attempts": r.attempts,
                "paired": r.paired,
                "result": r.result.as_ref().map(|n| json!({
                    "call_id": n.call_id,
                    "source": n.source.as_ref().map(span_json),
                    "content_len": n.content.len(),
                    "content_sha256": digest(n.content.as_bytes()),
                })),
            })
        })
        .collect();
    let groups: Vec<Value> = v
        .groups
        .iter()
        .map(|g| {
            json!({
                "calls": g.calls.iter().map(|c| json!({
                    "id": c["id"],
                    "name": c["function"]["name"],
                    "args_sha256": digest(c["function"]["arguments"].as_str().unwrap_or_default().as_bytes()),
                })).collect::<Vec<_>>(),
                "results": g.results.iter().map(|n| json!({
                    "call_id": n.call_id,
                    "source": n.source.as_ref().map(span_json),
                    "content_len": n.content.len(),
                    "content_sha256": digest(n.content.as_bytes()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "step": {
            "owner_digest": digest(v.step.owner.0.as_bytes()),
            "ordinal": v.step.ordinal,
            "generation": v.step.generation,
            "revision": v.step.revision,
            "role": v.step.role,
        },
        "candidate_sha256": digest(v.candidate.as_bytes()),
        "used": v.used,
        "reads": reads,
        "groups": groups,
        "output_len": v.output.as_ref().map(String::len),
        "output_sha256": v.output.as_ref().map(|o| digest(o.as_bytes())),
        "parked": v.parked,
        "revision": v.revision,
    })
}

// --------------------------------------------------- five-tool H1 checker

/// Verifies H1 on an encoded S2 request: exact five-tool surface, closed
/// object schemas (`additionalProperties: false`), no host-bound field names.
pub(super) fn check_five_tools(body: &Value) -> Result<(), String> {
    let tools = body["tools"].as_array().ok_or("tools missing")?;
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for def in tools {
        if def["type"] != "function" {
            return Err("non-function tool exposed".into());
        }
        let name = def["function"]["name"]
            .as_str()
            .ok_or("tool missing function.name")?;
        if !seen.insert(name) {
            return Err(format!("duplicate tool definition: {name}"));
        }
        let params = &def["function"]["parameters"];
        if params["type"] != "object" {
            return Err(format!("tool {name}: parameters.type is not object"));
        }
        if !strict_objects(params) {
            return Err(format!(
                "tool {name}: object schema missing additionalProperties=false"
            ));
        }
        let mut props = Vec::new();
        property_names(params, &mut props);
        for p in &props {
            if FORBIDDEN_TOOL_FIELDS.contains(&p.as_str()) {
                return Err(format!("tool {name}: exposes host-bound field {p}"));
            }
        }
    }
    let expected: BTreeSet<&str> = FIVE_TOOLS.into_iter().collect();
    if seen != expected {
        return Err(format!(
            "tool surface mismatch: got {seen:?}, expected {expected:?}"
        ));
    }
    Ok(())
}

pub(super) fn strict_objects(v: &Value) -> bool {
    match v {
        Value::Object(o) => {
            let is_obj = o.get("type").is_some_and(|t| {
                t == "object"
                    || t.as_array()
                        .is_some_and(|a| a.iter().any(|x| x == "object"))
            });
            (!is_obj || o.get("additionalProperties") == Some(&Value::Bool(false)))
                && o.values().all(strict_objects)
        }
        Value::Array(a) => a.iter().all(strict_objects),
        _ => true,
    }
}

pub(super) fn property_names(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if let Some(Value::Object(p)) = o.get("properties") {
                out.extend(p.keys().cloned());
            }
            o.values().for_each(|x| property_names(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| property_names(x, out)),
        _ => {}
    }
}

/// Checks that an encoded wire request uses stateless Chat Completions
/// transport with no reusable remote history/session state fields.
pub(super) fn check_stateless_wire(body: &Value) -> Result<(), String> {
    let obj = body.as_object().ok_or("wire body is not a JSON object")?;
    for key in [
        "previous_response_id",
        "conversation_id",
        "conversation",
        "thread_id",
        "session_id",
        "assistant_id",
        "store",
    ] {
        if let Some(v) = obj.get(key) {
            if key == "store" && v == &Value::Bool(false) {
                continue;
            }
            if !v.is_null() {
                return Err(format!(
                    "non-stateless transport field {key} present in wire"
                ));
            }
        }
    }
    Ok(())
}

// --------------------------------------------------------- stream parsing

#[derive(Default, Clone)]
pub(super) struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: String,
    pub conflict: bool,
}

#[derive(Default)]
pub(super) struct Sse {
    pub frames: usize,
    pub ids: BTreeSet<String>,
    pub models: BTreeSet<String>,
    pub content: String,
    pub finish: Vec<String>,
    pub usage: Vec<Value>,
    pub reasoning: bool,
    pub errors: usize,
    pub done: bool,
    pub calls: BTreeMap<u64, ToolCall>,
}

impl Sse {
    pub(super) fn observation(&self) -> Value {
        json!({
            "frames": self.frames,
            "response_ids": self.ids.len(),
            "models": self.models,
            "finish": self.finish,
            "content_len": self.content.len(),
            "content_sha256": digest(self.content.as_bytes()),
            "calls": self.calls.values().map(|c| json!({
                "id": c.id,
                "name": c.name,
                "args_sha256": digest(c.args.as_bytes()),
                "conflict": c.conflict,
            })).collect::<Vec<_>>(),
            "reasoning_content_seen": self.reasoning,
            "error_frames": self.errors,
            "done": self.done,
            "usage_frames": self.usage,
        })
    }
}

/// Independent Chat Completions SSE parser (including streamed `tool_calls`).
pub(super) fn parse_sse(raw: &[u8]) -> Result<Sse, String> {
    let text = std::str::from_utf8(raw)
        .map_err(|_| "stream is not UTF-8".to_owned())?
        .replace("\r\n", "\n");
    let mut s = Sse::default();
    for event in text.split("\n\n") {
        let data: Vec<&str> = event
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(|d| d.strip_prefix(' ').unwrap_or(d))
            .collect();
        if data.is_empty() {
            continue;
        }
        if s.done {
            return Err("data after [DONE]".into());
        }
        let payload = data.join("\n");
        if payload == "[DONE]" {
            s.done = true;
            continue;
        }
        let v: Value = serde_json::from_str(&payload)
            .map_err(|_| format!("frame {} is not JSON", s.frames))?;
        s.frames += 1;
        if v.get("error").is_some_and(|e| !e.is_null()) {
            s.errors += 1;
        }
        if let Some(id) = v["id"].as_str() {
            s.ids.insert(id.to_owned());
        }
        if let Some(m) = v["model"].as_str() {
            s.models.insert(m.to_owned());
        }
        if let Some(choices) = v["choices"].as_array() {
            if choices.len() > 1 {
                return Err("more than one choice in frame".into());
            }
            for c in choices {
                if c["index"].as_u64() != Some(0) {
                    return Err("a choice other than index 0".into());
                }
                let delta = &c["delta"];
                if delta
                    .get("role")
                    .and_then(Value::as_str)
                    .is_some_and(|r| r != "assistant")
                {
                    return Err("non-assistant delta role".into());
                }
                if let Some(t) = delta["content"].as_str() {
                    s.content.push_str(t);
                }
                if ["reasoning_content", "reasoning"]
                    .into_iter()
                    .any(|k| delta.get(k).is_some_and(|r| !r.is_null() && r != ""))
                {
                    s.reasoning = true;
                }
                for t in delta["tool_calls"].as_array().into_iter().flatten() {
                    let call = s.calls.entry(t["index"].as_u64().unwrap_or(0)).or_default();
                    if let Some(id) = t["id"].as_str().filter(|x| !x.is_empty()) {
                        if call.id.is_empty() {
                            call.id = id.to_owned();
                        } else if call.id != id {
                            call.conflict = true;
                        }
                    }
                    if let Some(n) = t["function"]["name"].as_str().filter(|x| !x.is_empty()) {
                        if call.name.is_empty() {
                            call.name = n.to_owned();
                        } else if call.name != n {
                            call.conflict = true;
                        }
                    }
                    if let Some(a) = t["function"]["arguments"].as_str() {
                        call.args.push_str(a);
                    }
                }
                if let Some(f) = c["finish_reason"].as_str() {
                    s.finish.push(f.to_owned());
                }
            }
        }
        if v.get("usage").is_some_and(|u| !u.is_null()) {
            if v.pointer("/usage/completion_tokens_details/reasoning_tokens")
                .and_then(Value::as_u64)
                .is_some_and(|n| n > 0)
            {
                s.reasoning = true;
            }
            s.usage.push(v["usage"].clone());
        }
    }
    Ok(s)
}
