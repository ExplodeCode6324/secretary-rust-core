//! WP06 #16 S1 admission of the a51 `log_read` shape, ST1–ST5.
//!
//! Independent test author: Claude Code. Frozen expectations come from
//! docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §3 E18, §5.17 ST1–ST5, and
//! plan.zh-CN.md "全部实试的准入与停发" items 1–4, at b9b061b. They were written
//! before the S1 runtime existed and are not adjusted to the product.
//!
//! Evidence lines (reported separately):
//! - Actual encoding: bodies received by the shared loopback `Peer` through
//!   `Runtime::advance`, decoded here independently of the encoder.
//! - Offline codec: production `encode` / `inspect` / `step_estimate` on plans
//!   whose sources come from a real Store. Negative wire inputs are byte splices
//!   of the real frozen wire, never fabricated bodies.
//! - Catalog: offline `step_capabilities` and an authenticated
//!   `fetch_step_capabilities` against a one-shot loopback catalog server.
//!
//! Nothing leaves 127.0.0.1. No real credential, no live model. Refusal cases
//! never script a reply and assert zero arrivals.
//!
//! Open items (reported to the coordinator):
//! - ST2 independently counts the 1214 template structure from
//!   DeepSeek-V4.1-Flash-1214 encoding/encoding.py @8108c1f (BOS, role and
//!   generation markers, 13 tool-template specials, Python default-spaced
//!   ensure_ascii=False JSON definitions, DSML call/invoke/parameter tags,
//!   and merged <tool_result> user blocks). Only the exact byte length of the
//!   fixed < 1 KiB instruction boilerplate prose is not pasted in this
//!   isolated snapshot and is omitted from the independent lower bound.
use super::fixture::{KEY, Peer, answer, claim, limits, open, seed, settings, tool};
use crate::call::provider::{
    CatalogError, capabilities, encode, fetch_capabilities, fetch_step_capabilities, inspect,
    prefix, step_capabilities, step_estimate, verify_step_model,
};
use crate::call::{
    Budget, Calls, Endpoint, Frozen, Layout, Limit, Limits, ModelLimits, RequestPlan, Resolved,
    Saved, Stop, Usage, now_ms, set_test_time,
};
use crate::log::{Author, Entry, InputRef, Span};
use crate::runtime::{
    Mode, NativeGroup, NativeResult, Runtime, Settings, StepContext, StepRef, Yield,
};
use crate::{Error, SourceId, Store};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub(super) const MODEL: &str = "deepseek-v4.1-flash";
const BASE_URL: &str = "https://opencode.ai/inference/openai/v1";
const CATALOG_PATH: &str = "/inference/v1/models";
/// The fixed input submitted by `fixture::claim`.
const INPUT: &str = "Ask for the code";
pub(super) const O: u64 = 2_048;
pub(super) const G: u64 = 512;
pub(super) const S: u64 = 512;
/// Seeded original for the system path: JSON escapes and multi-byte text.
const ORIGINAL: &str = "MK-ADM-ORIG code 7731 中文🙂 \"quoted\" back\\slash tab\tnew\nline";
const ANSWER: &str = "MK-ADM-ANSWER The code is 7731.";
const RULES: &str = "MK-ADM-RULE Answer briefly. Use log_read for stored text.";
const TRUSTED: &str = "MK-ADM-HOST Host state: clock 2026-12-24, revision 1.";
const CURRENT: &str = "MK-ADM-CUR What is the stored code?";
/// Host-issued candidate reference used in offline groups. Opaque to encode.
const REF: &str = "6f1c0e3a-8d2b-4c47-9a5e-2b7d4f1e9c30";
/// Pair 1 carries JSON escapes, pair 2 multi-byte text. Pair 0 is recorded a
/// second time under distinct sources to exercise repeated expansion.
const PAIRS: [(&str, &str); 5] = [
    (
        "MK-ADM-Q0 What is the ledger total?",
        "MK-ADM-A0 The ledger total is 42.",
    ),
    (
        "MK-ADM-Q1 Quote \"x\" at C:\\tmp\\a\tnow?",
        "MK-ADM-A1 Line one\nline two \"done\".",
    ),
    ("MK-ADM-Q2 中文问题🙂 是什么？", "MK-ADM-A2 答案是七🙂。"),
    (
        "MK-ADM-Q3 Which account is largest?",
        "MK-ADM-A3 Account seven.",
    ),
    (
        "MK-ADM-Q4 Is a transfer pending?",
        "MK-ADM-A4 One transfer of 9 units.",
    ),
];
const REPEAT: usize = 5;
const PAGES: [&str; 2] = [
    "MK-ADM-PAGE0 The code is 4417.",
    "MK-ADM-PAGE1 引号\"q\" 反斜杠\\ 换行\n表情🙂 end",
];

// ------------------------------------------------------------------ helpers

/// Resets the thread-local test clock even when an assertion fails.
pub(super) struct Clock;

impl Clock {
    pub(super) fn at(ms: u64) -> Self {
        set_test_time(Some(ms));
        Clock
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

fn workspace() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("wp06-admission-")
        .tempdir()
        .expect("private workspace")
}

pub(super) fn span(source: &SourceId, text: &str) -> Span {
    Span {
        source: source.clone(),
        rev: 1,
        start: 0,
        end: text.len(),
    }
}

pub(super) fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(super) fn freeze(r: &Resolved, what: &str) -> Frozen {
    encode(r).unwrap_or_else(|e| panic!("{what}: encode refused a valid plan: {e:?}"))
}

/// A real Store with closed history pairs, page originals and one current
/// input, closed before returning so a Queue can own the domain.
struct Offline {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    token: String,
    grant_rev: u64,
    input: InputRef,
    pairs: Vec<[(Span, String); 2]>,
    pages: Vec<(Span, String)>,
}

fn offline() -> Offline {
    let ws = workspace();
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let mut texts = PAIRS.to_vec();
    texts.push(PAIRS[0]);
    let mut pairs = Vec::new();
    for (i, (q, a)) in texts.iter().enumerate() {
        let rq = store
            .record_input(&creds.p, &format!("adm-hq-{i}"), q)
            .expect("record history question");
        let answer = Entry {
            text: (*a).to_owned(),
            author: Author::Model,
            ..Entry::default()
        };
        let ra = store
            .append_events(&creds.p, &format!("adm-ha-{i}"), &[answer])
            .expect("append model answer");
        pairs.push([
            (span(&rq.source_id, q), (*q).to_owned()),
            (span(&ra.source_id, a), (*a).to_owned()),
        ]);
    }
    let mut pages = Vec::new();
    for (i, p) in PAGES.iter().enumerate() {
        let r = store
            .record_input(&creds.p, &format!("adm-page-{i}"), p)
            .expect("record page original");
        pages.push((span(&r.source_id, p), (*p).to_owned()));
    }
    store
        .record_input(&creds.p, "adm-cur", CURRENT)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("authenticate owner")
        .input("adm-cur")
        .expect("input lookup")
        .expect("input recorded");
    let grant_rev = store.status().expect("status").grant_revision;
    drop(store);
    Offline {
        _ws: ws,
        dir,
        token: creds.p.clone(),
        grant_rev,
        input,
        pairs,
        pages,
    }
}

/// Controlled rev-2 limits from the shared fixture with fixed native limits,
/// so that the configured input of `step_budget` is the binding term.
pub(super) fn step_limits(port: u16) -> ModelLimits {
    let mut m = limits(port);
    m.native = Limits {
        window: Limit::Known(16_384),
        input: Limit::Known(18_000),
        output: Limit::Known(8_192),
    };
    m
}

pub(super) fn step_budget() -> Budget {
    Budget {
        configured: Limits {
            window: Limit::Unbounded,
            input: Limit::Known(14_000),
            output: Limit::Unbounded,
        },
        output: O,
        reasoning: 0,
        growth: G,
        safety: S,
    }
}

fn call(id: &str, args: &str) -> Value {
    json!({ "id": id, "type": "function", "function": { "name": "log_read", "arguments": args } })
}

fn ref_args() -> String {
    json!({ "ref": REF }).to_string()
}

/// One closed group: a single log_read call and its page result, whose source
/// interval is the recorded original of exactly that content.
fn group(o: &Offline, page: usize, id: &str) -> NativeGroup {
    let (source, text) = &o.pages[page];
    NativeGroup {
        calls: vec![call(id, &ref_args())],
        results: vec![NativeResult {
            content: text.clone(),
            call_id: id.into(),
            source: Some(source.clone()),
        }],
    }
}

/// A step plan under the frozen S1 parameters: output 2048, reasoning 0,
/// credit 1, retry_limit 0, positive safety. The ordinal equals the number of
/// carried groups.
fn step_plan(
    o: &Offline,
    pairs: &[usize],
    groups: Vec<NativeGroup>,
    tools: &[Value],
    lim: ModelLimits,
) -> Resolved {
    let (mut history, mut texts) = (Vec::new(), Vec::new());
    for &i in pairs {
        for (s, t) in &o.pairs[i] {
            history.push(s.clone());
            texts.push(t.clone());
        }
    }
    Resolved {
        plan: RequestPlan {
            step: Some(StepContext {
                ordinal: groups.len() as u64,
                groups,
            }),
            input: o.input.clone(),
            history,
            instructions: RULES.into(),
            trusted: TRUSTED.into(),
            tools: tools.to_vec(),
            limits: lim,
            budget: step_budget(),
            settings_rev: 1,
            context_rev: 1,
            grant_rev: o.grant_rev,
            credit: 1,
            timeout_ms: 60_000,
            retry_limit: 0,
            backoff_ms: 10,
        },
        history: texts,
        current: CURRENT.into(),
    }
}

/// The WP05 first-run legacy shape: one closed pair, no tools, max_tokens=128,
/// credit 1, retry_limit 0, no step.
fn legacy_plan(o: &Offline, lim: ModelLimits) -> Resolved {
    let mut r = step_plan(o, &[0], Vec::new(), &[], lim);
    r.plan.step = None;
    r.plan.budget.output = 128;
    r.plan.budget.configured.output = Limit::Known(128);
    r
}

/// The production log_read definition, read from the first request body the
/// runtime actually sends. A text-only reply before any successful read is
/// parked by Main with MissingRead and zero reads. Offline plans reuse the
/// captured tool definitions verbatim.
fn production_tools() -> Vec<Value> {
    let ws = workspace();
    let path = ws.path().join("d");
    let (token, source) = seed(&path, ORIGINAL);
    let peer = Peer::new();
    let q = open(&path);
    let step = claim(&q, &token, &source, "adm-tools", settings(&peer));
    peer.reply(answer(ANSWER));
    match Runtime::new(&q, &token).advance(&step, KEY.into()) {
        Ok(Yield::Wait(w)) if w == "MissingRead" => {}
        other => panic!("definition probe: want Wait(\"MissingRead\"), got {other:?}"),
    }
    let view = q
        .turn(&token, &step.owner)
        .expect("definition probe: turn view");
    assert!(view.reads.is_empty(), "definition probe: zero reads");
    assert_eq!(view.output, None, "definition probe: no output published");
    assert_eq!(
        view.parked.as_deref(),
        Some("MissingRead"),
        "definition probe: parked reason"
    );
    let bodies = peer.bodies();
    assert_eq!(bodies.len(), 1, "definition probe: exactly one arrival");
    bodies[0]["tools"]
        .as_array()
        .cloned()
        .expect("the first S1 request carries a tools array")
}

// ------------------------------------------------- independent wire decoding

#[derive(Deserialize)]
struct Messages<'a> {
    #[serde(borrow)]
    messages: Vec<&'a RawValue>,
}

/// Byte ranges of the top-level message elements in the frozen wire.
pub(super) fn elems(wire: &[u8]) -> Vec<(usize, usize)> {
    let m: Messages<'_> = serde_json::from_slice(wire).expect("wire has a messages array");
    m.messages
        .iter()
        .map(|raw| {
            let start = raw.get().as_ptr() as usize - wire.as_ptr() as usize;
            (start, start + raw.get().len())
        })
        .collect()
}

/// Rebuilds the wire with the message elements in `order`, keeping the
/// encoder's own bytes before, between and after them.
pub(super) fn splice(wire: &[u8], e: &[(usize, usize)], order: &[usize]) -> Vec<u8> {
    let sep = &wire[e[0].1..e[1].0];
    let mut out = wire[..e[0].0].to_vec();
    for (k, &i) in order.iter().enumerate() {
        if k > 0 {
            out.extend_from_slice(sep);
        }
        out.extend_from_slice(&wire[e[i].0..e[i].1]);
    }
    out.extend_from_slice(&wire[e[e.len() - 1].1..]);
    out
}

pub(super) fn no_content(m: &Value) -> bool {
    m.get("content").is_none_or(|c| c.is_null() || c == "")
}

/// Frozen request parameters of the new shape (ST3), on any decoded body.
pub(super) fn check_params(v: &Value, what: &str) {
    assert_eq!(v["model"], json!(MODEL), "{what}: model");
    assert_eq!(v["stream"], json!(true), "{what}: stream");
    assert_eq!(
        v["stream_options"],
        json!({ "include_usage": true }),
        "{what}: stream_options"
    );
    assert_eq!(
        v["thinking"],
        json!({ "type": "disabled" }),
        "{what}: thinking"
    );
    assert_eq!(v["max_tokens"], json!(O), "{what}: max_tokens");
}

/// Every object schema is closed with an explicit `additionalProperties: false`.
pub(super) fn closed(schema: &Value, at: &str) {
    if schema["type"] == "object" {
        assert_eq!(
            schema.get("additionalProperties"),
            Some(&json!(false)),
            "{at}: object schema not closed"
        );
        for (k, sub) in schema["properties"].as_object().expect("properties") {
            closed(sub, &format!("{at}.{k}"));
        }
    }
    if let Some(items) = schema.get("items") {
        closed(items, &format!("{at}[]"));
    }
}

/// S1 exposes exactly log_read. Only `ref` is required; `offset` is the sole
/// optional parameter.
fn check_log_read(tools: &Value) {
    let defs = tools.as_array().expect("tools array");
    assert_eq!(defs.len(), 1, "S1 exposes only log_read");
    let d = &defs[0];
    assert_eq!(d["type"], json!("function"), "definition type");
    let f = &d["function"];
    assert_eq!(f["name"], json!("log_read"), "tool name");
    let p = &f["parameters"];
    assert_eq!(p["type"], json!("object"), "parameters type");
    assert_eq!(p["required"], json!(["ref"]), "only ref is required");
    assert_eq!(p["properties"]["ref"]["type"], json!("string"), "ref type");
    for (k, sub) in p["properties"].as_object().expect("properties") {
        match k.as_str() {
            "ref" => {}
            "offset" => assert!(
                matches!(sub["type"].as_str(), Some("integer" | "number")),
                "offset must be numeric"
            ),
            other => panic!("unexpected log_read parameter {other:?}"),
        }
    }
    closed(p, "log_read.parameters");
}

/// The complete frozen layout re-read from the bytes: rules, closed history,
/// one trailing trusted system block, the current input, then each closed
/// group as assistant(tool_calls) followed by its ordered tool results.
pub(super) fn check_step_wire(r: &Resolved, wire: &[u8]) {
    let v: Value = serde_json::from_slice(wire).expect("frozen wire is JSON");
    check_params(&v, "offline");
    let mut defs = r.plan.tools.clone();
    defs.sort_by(|a, b| {
        a["function"]["name"]
            .as_str()
            .cmp(&b["function"]["name"].as_str())
    });
    assert_eq!(v["tools"], Value::Array(defs), "tool definitions, sorted");
    let msgs = v["messages"].as_array().expect("messages array");
    let mut i = 0;
    let mut next = |role: &str| {
        let m = msgs.get(i).unwrap_or_else(|| panic!("message {i} missing"));
        assert_eq!(m["role"], json!(role), "role of message {i}");
        i += 1;
        m
    };
    assert_eq!(next("system")["content"], json!(r.plan.instructions));
    for (k, t) in r.history.iter().enumerate() {
        let role = if k % 2 == 0 { "user" } else { "assistant" };
        assert_eq!(next(role)["content"], json!(t), "history text {k}");
    }
    assert_eq!(next("system")["content"], json!(r.plan.trusted));
    assert_eq!(next("user")["content"], json!(r.current));
    let groups = &r.plan.step.as_ref().expect("step plan").groups;
    for (g, group) in groups.iter().enumerate() {
        let a = next("assistant");
        assert_eq!(a["tool_calls"], json!(group.calls), "group {g} calls");
        assert!(
            no_content(a),
            "group {g}: assistant(tool_calls) carries text"
        );
        for res in &group.results {
            let t = next("tool");
            assert_eq!(t["tool_call_id"], json!(res.call_id), "group {g} pairing");
            assert_eq!(t["content"], json!(res.content), "group {g} result");
        }
    }
    assert_eq!(i, msgs.len(), "no further messages");
    let systems = msgs.iter().filter(|m| m["role"] == "system").count();
    assert_eq!(systems, 2, "rules and exactly one trusted block");
}

/// stable_end lies at the end of the stable history, before the dynamic
/// trusted block. Each tool result has a WireSpan inside its own element that
/// keeps the host source interval.
pub(super) fn check_positions(r: &Resolved, f: &Frozen) {
    let e = elems(&f.wire);
    let h = r.history.len();
    let stable = f.inspection.stable_end;
    assert!(
        e[h].1 <= stable && stable <= e[h + 1].0,
        "stable_end {stable} not between the stable history end {} and the trusted block {}",
        e[h].1,
        e[h + 1].0
    );
    let mut tool_elems = Vec::new();
    let mut results = Vec::new();
    let mut k = h + 3;
    for g in &r.plan.step.as_ref().expect("step plan").groups {
        k += 1;
        for res in &g.results {
            tool_elems.push(e[k]);
            results.push(res);
            k += 1;
        }
    }
    let spans: Vec<_> = f
        .inspection
        .spans
        .iter()
        .filter(|s| s.role == "tool")
        .collect();
    assert_eq!(spans.len(), results.len(), "one WireSpan per tool result");
    for ((s, el), res) in spans.iter().zip(&tool_elems).zip(&results) {
        assert!(
            el.0 <= s.start && s.end <= el.1,
            "tool span outside its element"
        );
        assert_eq!(s.source, res.source, "tool span source interval");
    }
}

/// UTF-8 byte length of Python's `json.dumps(v, ensure_ascii=False)` with
/// default separators `(", ", ": ")`.
fn py_json_len(v: &Value) -> u64 {
    match v {
        Value::String(s) => serde_json::to_string(s).expect("json string").len() as u64,
        Value::Object(map) => {
            let mut n = 2u64; // {}
            for (i, (k, val)) in map.iter().enumerate() {
                if i > 0 {
                    n += 2; // ", "
                }
                n += serde_json::to_string(k).expect("json key").len() as u64;
                n += 2; // ": "
                n += py_json_len(val);
            }
            n
        }
        Value::Array(items) => {
            let mut n = 2u64; // []
            for (i, val) in items.iter().enumerate() {
                if i > 0 {
                    n += 2; // ", "
                }
                n += py_json_len(val);
            }
            n
        }
        _ => v.to_string().len() as u64,
    }
}

/// Independent 1214 template count for one closed group: DSML calls wrapper,
/// invoke/parameter tags (raw strings else Python-spaced JSON), and merged
/// `<tool_result>` blocks in the next user turn.
pub(super) fn group_1214_ref(g: &NativeGroup) -> (u64, u64) {
    // Assistant EOS (1) + DSML function_calls open/close (2).
    let mut special = 3u64;
    let mut text = ("function_calls>\n".len() + "\n</function_calls>".len()) as u64;
    for c in &g.calls {
        let f = &c["function"];
        let name = f["name"].as_str().expect("call name");
        let args: Value =
            serde_json::from_str(f["arguments"].as_str().expect("args")).expect("args json");
        special += 2; // invoke open/close
        text += ("invoke name=\"\">\n".len() + "</invoke>\n".len()) as u64 + name.len() as u64;
        for (k, v) in args.as_object().expect("args object") {
            special += 2; // parameter open/close
            let (flag_len, val_len) = match v.as_str() {
                Some(s) => ("true".len() as u64, s.len() as u64),
                None => ("false".len() as u64, py_json_len(v)),
            };
            text += ("parameter name=\"\" string=\"\">".len() + "</parameter>\n".len()) as u64
                + flag_len
                + k.len() as u64
                + val_len;
        }
    }
    // Tool results merged into one user turn (1 role + 2 generation markers).
    special += 3;
    for (i, res) in g.results.iter().enumerate() {
        if i > 0 {
            text += 2; // "\n\n" between blocks
        }
        text += ("<tool_result>".len() + "</tool_result>".len()) as u64 + res.content.len() as u64;
    }
    (text, special)
}

/// Independent 1214 template reference count `(text_bytes, special_tokens)`
/// derived from DeepSeek-V4.1-Flash-1214 encoding/encoding.py @8108c1f.
/// Excludes only the unseen < 1 KiB fixed tool-instruction prose, so any
/// underestimation of rendered content or control tokens is caught.
pub(super) fn template_1214_ref(r: &Resolved) -> (u64, u64) {
    // One BOS + 13 specials from the once-injected 1214 tool template.
    let mut special = 1u64 + 13;
    let mut text = 0u64;
    for t in &r.plan.tools {
        text += py_json_len(&t["function"]) + 1; // JSON function + LF
    }
    // First system (rules).
    special += 1;
    text += r.plan.instructions.len() as u64;
    // Closed history pairs: each user is followed by assistant (+1 +2), each assistant has EOS (+1).
    for (i, h) in r.history.iter().enumerate() {
        special += if i % 2 == 0 { 3 } else { 1 };
        text += h.len() as u64;
    }
    // Trusted system block.
    special += 1;
    text += r.plan.trusted.len() as u64;
    // Current user (followed by assistant tool_calls or trailing): 1 + 2 markers.
    special += 3;
    text += r.current.len() as u64;
    for g in &r.plan.step.as_ref().expect("step plan").groups {
        let (gt, gk) = group_1214_ref(g);
        text += gt;
        special += gk;
    }
    (text, special)
}

/// ST2: B is the exact wire length, T and K dominate the independent 1214
/// template counts, and E = max(B, T + K) without overflow. Returns (B, T, K, E).
pub(super) fn check_estimate(r: &Resolved, f: &Frozen, what: &str) -> (u64, u64, u64, u64) {
    let est = step_estimate(&f.wire)
        .unwrap_or_else(|e| panic!("{what}: step_estimate refused a frozen wire: {e:?}"));
    assert_eq!(
        est.bytes,
        f.wire.len() as u64,
        "{what}: B is the UTF-8 byte length"
    );
    let (ref_t, ref_k) = template_1214_ref(r);
    assert!(
        est.template >= ref_t,
        "{what}: T={} underestimates independent 1214 template bytes {ref_t}",
        est.template
    );
    assert!(
        est.special >= ref_k,
        "{what}: K={} underestimates independent 1214 specials {ref_k}",
        est.special
    );
    let tk = est
        .template
        .checked_add(est.special)
        .unwrap_or_else(|| panic!("{what}: T + K overflows"));
    assert_eq!(est.estimate, est.bytes.max(tk), "{what}: E = max(B, T + K)");
    assert!(
        est.estimate >= est.bytes.max(ref_t + ref_k),
        "{what}: E={} underestimates independent bound {}",
        est.estimate,
        est.bytes.max(ref_t + ref_k)
    );
    let b = &f.inspection.budget;
    assert_eq!(b.estimate, est.estimate, "{what}: admitted estimate is E");
    assert_eq!(b.length, f.wire.len(), "{what}: evidence length");
    assert_eq!(
        b.digest,
        sha256(&f.wire),
        "{what}: evidence digest is the wire SHA-256"
    );
    assert_eq!(b.unit, "tokens", "{what}: unit");
    for (label, n) in [("T", est.template), ("K", est.special)] {
        assert!(
            b.method.contains(&n.to_string()),
            "{what}: method does not retain the {label} bound {n}"
        );
    }
    (est.bytes, est.template, est.special, est.estimate)
}

/// Starts a fresh domain, accepts the fixed input and tries to claim and
/// advance one step with tweaked settings and no scripted reply. Returns the
/// first refusal: Ok(error) or Err(wait reason). Panics on any arrival.
fn refuse(label: &str, tweak: impl FnOnce(&mut Settings)) -> Result<Error, String> {
    let ws = workspace();
    let path = ws.path().join("d");
    let (token, source) = seed(&path, ORIGINAL);
    let peer = Peer::new();
    let q = open(&path);
    let receipt = q
        .main_accept(&token, &format!("{label}-accept"), INPUT, &source)
        .unwrap_or_else(|e| panic!("{label}: main_accept: {e:?}"));
    let mut s = settings(&peer);
    tweak(&mut s);
    let out = match q.main_claim(&token, &format!("{label}-claim"), &receipt.source_id, s) {
        Err(e) => Ok(e),
        Ok(step) => match Runtime::new(&q, &token).advance(&step, KEY.into()) {
            Err(e) => Ok(e),
            Ok(Yield::Wait(w)) => Err(w),
            Ok(Yield::Next(_)) => panic!("{label}: advance produced a next step"),
            Ok(Yield::Output(_)) => panic!("{label}: advance produced an output"),
        },
    };
    assert!(
        peer.bodies().is_empty(),
        "{label}: a refused request arrived"
    );
    if let Ok(view) = q.turn(&token, &receipt.source_id) {
        assert_eq!(view.used, 0, "{label}: allowance debited without a send");
    }
    out
}

pub(super) fn saved(model: Option<&str>) -> Saved {
    Saved {
        response_id: "adm-response-1".into(),
        attempt_id: "adm-attempt-1".into(),
        original_digest: sha256(b"adm-original"),
        output_digest: sha256(b""),
        native_stop: Some("tool_calls".into()),
        stop: Stop::Tools,
        remote_id: Some("chatcmpl-adm-1".into()),
        model: model.map(str::to_owned),
        usage: Usage::default(),
    }
}

// ------------------------------------------------------ loopback P1 catalog

fn step_entry(id: &str) -> Value {
    json!({
        "id": id,
        "object": "model",
        "type": "chat",
        "name": "DeepSeek V4.1 Flash 1214",
        "limit": { "context": 1_000_000, "output": 384_000 },
        "modalities": { "input": ["text"], "output": ["text"] },
        "capabilities": {
            "system_updates": true,
            "reasoning": { "supported": true, "toggle": true },
            "tools": { "supported": true }
        },
        "api": {
            "chat-completions": {
                "base_url": BASE_URL,
                "capabilities": {
                    "system_updates": true,
                    "reasoning": { "toggle": true },
                    "tools": { "supported": true }
                }
            }
        }
    })
}

/// The free variant comes first so that only the exact paid ID can match.
fn step_catalog() -> Value {
    json!({ "object": "list", "data": [step_entry("deepseek-v4.1-flash-free"), step_entry(MODEL)] })
}

pub(super) fn target(v: &mut Value) -> &mut Value {
    &mut v["data"][1]
}

pub(super) fn api_caps(v: &mut Value) -> &mut Value {
    &mut v["data"][1]["api"]["chat-completions"]["capabilities"]
}

pub(super) fn remove(v: &mut Value, key: &str) {
    v.as_object_mut().expect("object").remove(key);
}

type Mutation = (&'static str, fn(&mut Value));

pub(super) fn catalog_bytes(f: fn(&mut Value)) -> Vec<u8> {
    let mut v = step_catalog();
    f(&mut v);
    serde_json::to_vec(&v).expect("catalog bytes")
}

/// Answers every GET with one fixed JSON body and records the request lines.
pub(super) struct CatalogServer {
    pub(super) port: u16,
    arrivals: Arc<AtomicUsize>,
    lines: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl CatalogServer {
    pub(super) fn start(body: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let lines = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (a, l, s) = (arrivals.clone(), lines.clone(), stop.clone());
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let response = [head.into_bytes(), body].concat();
        let worker = thread::spawn(move || {
            for conn in listener.incoming() {
                if s.load(SeqCst) {
                    break;
                }
                let Ok(stream) = conn else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                if reader.read_line(&mut first).unwrap_or(0) == 0 {
                    continue;
                }
                loop {
                    let mut line = String::new();
                    match reader.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) if line == "\r\n" || line == "\n" => break,
                        Ok(_) => {}
                    }
                }
                a.fetch_add(1, SeqCst);
                l.lock().expect("lines").push(first.trim_end().to_owned());
                let mut w = &stream;
                let _ = w.write_all(&response);
                let _ = w.flush();
                let _ = stream.shutdown(Shutdown::Write);
            }
        });
        Self {
            port,
            arrivals,
            lines,
            stop,
            worker: Some(worker),
        }
    }

    pub(super) fn arrivals(&self) -> usize {
        self.arrivals.load(SeqCst)
    }
}

impl Drop for CatalogServer {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

// -------------------------------------------------------------- ST1 actual

/// ST1/ST3 actual encoding. One log_read round through Runtime::advance: two
/// arrivals, both with the frozen parameters and only log_read. The second
/// body keeps the stable messages, re-emits one trusted block and the current
/// input, then carries exactly the scripted call and its paired page result.
#[test]
fn st1_new_shape_a51_advance_actual_wire_log_read_c_normal_wp06() {
    let ws = workspace();
    let path = ws.path().join("d");
    let (token, source) = seed(&path, ORIGINAL);
    let peer = Peer::new();
    let q = open(&path);
    let step0: StepRef = claim(&q, &token, &source, "adm-wire", settings(&peer));
    assert_eq!(step0.role, "Main", "claimed role");
    let view = q.turn(&token, &step0.owner).expect("authorized turn read");
    let args = json!({ "ref": view.candidate }).to_string();
    peer.reply(tool("call-adm-1", &args));
    peer.reply(answer(ANSWER));

    let rt = Runtime::new(&q, &token);
    let step1 = match rt.advance(&step0, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        Ok(Yield::Output(_)) => panic!("a tool response was published as output"),
        Ok(Yield::Wait(w)) => panic!("tool step parked with {w}"),
        Err(e) => panic!("tool step failed: {e:?}"),
    };
    assert_eq!(step1.owner, step0.owner, "same turn owner");
    assert!(step1.ordinal > step0.ordinal, "the step position advanced");
    match rt.advance(&step1, KEY.into()) {
        Ok(Yield::Output(_)) => {}
        Ok(Yield::Next(_)) => panic!("a text answer produced a next step"),
        Ok(Yield::Wait(w)) => panic!("answer step parked with {w}"),
        Err(e) => panic!("answer step failed: {e:?}"),
    }

    let bodies = peer.bodies();
    assert_eq!(bodies.len(), 2, "exactly one arrival per step");
    for (k, b) in bodies.iter().enumerate() {
        check_params(b, &format!("body {k}"));
    }
    check_log_read(&bodies[0]["tools"]);
    assert_eq!(bodies[0]["tools"], bodies[1]["tools"], "stable tool block");

    let first = bodies[0]["messages"].as_array().expect("messages 0");
    let second = bodies[1]["messages"].as_array().expect("messages 1");
    let n = first.len();
    let systems: Vec<usize> = (0..n).filter(|&i| first[i]["role"] == "system").collect();
    assert_eq!(
        systems,
        vec![0, n - 2],
        "rules first, one trusted block before the input"
    );
    assert_eq!(first[n - 1]["role"], json!("user"), "current input last");
    assert_eq!(first[n - 1]["content"], json!(INPUT), "current input text");
    assert!(
        first
            .iter()
            .all(|m| m["role"] != "tool" && m.get("tool_calls").is_none()),
        "the first step carries no tool group"
    );
    assert!(
        first
            .iter()
            .filter(|m| m["role"] == "system")
            .any(|m| m["content"]
                .as_str()
                .is_some_and(|c| c.contains(&view.candidate))),
        "the host-issued candidate is not in a trusted system block"
    );

    assert_eq!(
        second.len(),
        n + 2,
        "one assistant(tool_calls) and one tool result added"
    );
    assert_eq!(second[..n - 2], first[..n - 2], "stable messages unchanged");
    assert_eq!(
        second[n - 2]["role"],
        json!("system"),
        "trusted block position"
    );
    assert_eq!(second[n - 1], first[n - 1], "current input unchanged");
    let a = &second[n];
    assert_eq!(a["role"], json!("assistant"), "group head role");
    assert_eq!(
        a["tool_calls"],
        json!([call("call-adm-1", &args)]),
        "saved call re-emitted"
    );
    assert!(no_content(a), "assistant(tool_calls) carries text");
    let t = &second[n + 1];
    assert_eq!(t["role"], json!("tool"), "result role");
    assert_eq!(t["tool_call_id"], json!("call-adm-1"), "result pairing");
    let content = t["content"].as_str().expect("result content");
    let escaped = serde_json::to_string(ORIGINAL).expect("escaped original");
    assert!(
        content.contains(ORIGINAL) || content.contains(&escaped[1..escaped.len() - 1]),
        "the tool result does not carry the page read"
    );
    assert_eq!(
        second.iter().filter(|m| m["role"] == "system").count(),
        2,
        "exactly one trusted block in the next request"
    );
}

// -------------------------------------------------------------- ST1 offline

/// ST1 offline. The rev-2 step shape encodes deterministically, re-inspects
/// to the same evidence and matches the independent layout. Old capability
/// proofs and cross-revision bodies are refused. Malformed groups are Invalid.
/// Byte splices of the real wire that move the trusted block or break a group
/// are rejected by inspect.
#[test]
fn st1_new_shape_a51_encode_revision_and_group_layout_c_normal_wp06() {
    let tools = production_tools();
    let o = offline();
    let lim = step_limits(9);
    assert_eq!(lim.adapter_rev, 2, "controlled limits are revision 2");
    assert_eq!(lim.evidence, "controlled-v2", "controlled evidence label");
    assert!(
        matches!(lim.endpoint, Endpoint::Loopback(p) if p > 0),
        "loopback target"
    );
    assert!(
        lim.tools && lim.no_truncation,
        "controlled capability booleans"
    );
    assert_eq!(lim.layout, Layout::AfterHistory, "trusted layout");
    assert_eq!(lim.model, MODEL, "model");

    let s0 = step_plan(&o, &[0], Vec::new(), &tools, lim.clone());
    let s1 = step_plan(&o, &[0], vec![group(&o, 0, "call-1")], &tools, lim.clone());
    let mut frozen = Vec::new();
    for (what, r) in [("first_step", &s0), ("one_group", &s1)] {
        let f = freeze(r, what);
        let again = freeze(r, what);
        assert!(
            again.wire == f.wire && again.inspection == f.inspection,
            "{what}: encode is deterministic"
        );
        assert_eq!(
            inspect(r, &f.wire),
            Ok(f.inspection.clone()),
            "{what}: inspect"
        );
        check_step_wire(r, &f.wire);
        check_positions(r, &f);
        frozen.push(f);
    }
    let (f0, f1) = (&frozen[0], &frozen[1]);
    let b = f0.inspection.stable_end;
    assert_eq!(f1.inspection.stable_end, b, "same history, same stable end");
    assert!(
        prefix(&f0.wire, &f1.wire, b).is_ok_and(|l| l >= b),
        "adding a group changed bytes before the stable end"
    );

    // Old capability proofs and unknown revisions.
    type LimitTweak = (&'static str, fn(&mut ModelLimits));
    let proofs: [LimitTweak; 4] = [
        ("adapter_rev_1", |m| m.adapter_rev = 1),
        ("adapter_rev_3", |m| m.adapter_rev = 3),
        ("controlled_v1_evidence", |m| {
            m.evidence = "controlled-v1".into()
        }),
        ("legacy_controlled_limits", |m| {
            m.adapter_rev = 1;
            m.evidence = "controlled-v1".into();
        }),
    ];
    for (variant, tweak) in proofs {
        let mut r = s1.clone();
        tweak(&mut r.plan.limits);
        assert_eq!(
            encode(&r).err(),
            Some(Error::Unsupported),
            "{variant}: encode"
        );
        assert!(
            inspect(&r, &f1.wire).is_err(),
            "{variant}: rev-2 body re-read"
        );
    }

    // A legacy body never passes as a step body and the reverse.
    let mut legacy_lim = lim.clone();
    legacy_lim.adapter_rev = 1;
    legacy_lim.evidence = "controlled-v1".into();
    let legacy = legacy_plan(&o, legacy_lim);
    let lf = freeze(&legacy, "legacy control");
    assert!(
        inspect(&s0, &lf.wire).is_err(),
        "legacy body read as a step body"
    );
    assert!(
        inspect(&legacy, &f0.wire).is_err(),
        "step body read as a legacy body"
    );
    let mut legacy_rev2 = legacy_plan(&o, lim.clone());
    legacy_rev2.plan.budget = step_budget();
    assert_eq!(
        encode(&legacy_rev2).err(),
        Some(Error::Unsupported),
        "a step-free plan under revision 2 evidence"
    );

    // Malformed groups and step-ordinal / source-span invariants.
    type GroupTweak = (&'static str, fn(&mut NativeGroup));
    let malformed: [GroupTweak; 7] = [
        ("result_missing", |g| g.results.clear()),
        ("call_id_mismatch", |g| {
            g.results[0].call_id = "call-other".into()
        }),
        ("args_not_object", |g| {
            g.calls[0]["function"]["arguments"] = json!("[]")
        }),
        ("args_not_json", |g| {
            g.calls[0]["function"]["arguments"] = json!("{\"ref\":")
        }),
        ("invalid_tool_name", |g| {
            g.calls[0]["function"]["name"] = json!("")
        }),
        ("span_len_mismatch", |g| {
            g.results[0].source.as_mut().expect("span").end -= 1
        }),
        ("duplicate_call_id", |g| {
            g.calls.push(g.calls[0].clone());
            g.results.push(g.results[0].clone());
        }),
    ];
    for (variant, tweak) in malformed {
        let mut r = s1.clone();
        tweak(&mut r.plan.step.as_mut().expect("step").groups[0]);
        assert_eq!(encode(&r).err(), Some(Error::Invalid), "{variant}");
    }
    let mut over_ordinal = s1.clone();
    over_ordinal.plan.step.as_mut().expect("step").ordinal = 0;
    assert_eq!(
        encode(&over_ordinal).err(),
        Some(Error::Invalid),
        "groups_exceed_ordinal"
    );
    // A corrective group for an unlisted tool name (source: None) is valid for replay.
    let mut corrective = s1.clone();
    let cg = &mut corrective.plan.step.as_mut().expect("step").groups[0];
    cg.calls[0]["function"]["name"] = json!("log_write");
    cg.results[0].source = None;
    cg.results[0].content = r#"{"error":"UnlistedTool"}"#.into();
    freeze(&corrective, "corrective unlisted tool replay");

    // Splices: 0 rules, 1 question, 2 answer, 3 trusted, 4 current,
    // 5 assistant(tool_calls), 6 tool.
    let w = &f1.wire;
    let e = elems(w);
    assert_eq!(e.len(), 7, "one pair, one group");
    assert!(
        splice(w, &e, &[0, 1, 2, 3, 4, 5, 6]) == *w,
        "splice is lossless"
    );
    let mutants: [(&str, &[usize]); 7] = [
        ("trusted_after_group", &[0, 1, 2, 4, 5, 6, 3]),
        ("trusted_twice", &[0, 1, 2, 3, 3, 4, 5, 6]),
        ("group_before_input", &[0, 1, 2, 3, 5, 6, 4]),
        ("result_before_call", &[0, 1, 2, 3, 4, 6, 5]),
        ("result_dropped", &[0, 1, 2, 3, 4, 5]),
        ("group_dropped", &[0, 1, 2, 3, 4]),
        ("group_twice", &[0, 1, 2, 3, 4, 5, 6, 5, 6]),
    ];
    for (variant, order) in mutants {
        let m = splice(w, &e, order);
        assert!(
            serde_json::from_slice::<Value>(&m).is_ok(),
            "{variant}: valid JSON"
        );
        assert!(m != *w, "{variant}: changed nothing");
        assert!(inspect(&s1, &m).is_err(), "{variant}: inspect accepted");
    }
}

// ---------------------------------------------------------------------- ST2

/// ST2 estimate on each a51 shape: first step, one group, escapes and
/// multi-byte text, long history with two groups. Repeated history pairs and
/// repeated groups are each counted again in T. Malformed wires are Invalid.
#[test]
fn st2_budget_a51_step_estimate_shapes_c_normal_wp06() {
    let tools = production_tools();
    let o = offline();
    let lim = step_limits(9);
    let plan = |pairs: &[usize], groups: Vec<NativeGroup>| {
        step_plan(&o, pairs, groups, &tools, lim.clone())
    };
    let mut numeric_group = group(&o, 0, "call-num");
    numeric_group.calls[0]["function"]["arguments"] =
        json!(json!({ "ref": REF, "offset": 0 }).to_string());
    let shapes = [
        ("first_step", plan(&[0], Vec::new())),
        ("one_group", plan(&[0], vec![group(&o, 0, "call-1")])),
        ("numeric_arg", plan(&[0], vec![numeric_group])),
        (
            "escaped_multibyte",
            plan(&[1, 2], vec![group(&o, 1, "call-1")]),
        ),
        (
            "long_history_two_groups",
            plan(
                &[0, 1, 2, 3, 4],
                vec![group(&o, 0, "call-1"), group(&o, 1, "call-2")],
            ),
        ),
    ];
    let mut estimates = Vec::new();
    for (what, r) in &shapes {
        let f = freeze(r, what);
        estimates.push(check_estimate(r, &f, what));
        if *what == "escaped_multibyte" {
            let text = std::str::from_utf8(&f.wire).expect("UTF-8 wire");
            assert!(
                f.wire.len() > text.chars().count(),
                "B counts bytes, not chars"
            );
        }
    }
    assert!(
        estimates[4].3 > estimates[0].3,
        "a longer body must not have a smaller estimate"
    );

    // Repeated expansion: same text under distinct sources counts twice.
    let single = plan(&[0], Vec::new());
    let repeated = plan(&[0, REPEAT], Vec::new());
    let (_, t1, k1, _) = check_estimate(&single, &freeze(&single, "single"), "single");
    let (_, t2, k2, _) = check_estimate(&repeated, &freeze(&repeated, "repeated"), "repeated");
    let pair = (PAIRS[0].0.len() + PAIRS[0].1.len()) as u64;
    assert!(
        t2 >= t1 + pair,
        "repeated pair not counted again: {t1} -> {t2}"
    );
    assert!(
        k2 >= k1 + 4,
        "repeated pair specials not counted again: {k1} -> {k2}"
    );

    let g_ref = group(&o, 0, "call-2");
    let (extra_t, extra_k) = group_1214_ref(&g_ref);
    let one = plan(&[0], vec![group(&o, 0, "call-1")]);
    let two = plan(&[0], vec![group(&o, 0, "call-1"), g_ref]);
    let (_, g1, gk1, _) = check_estimate(&one, &freeze(&one, "one"), "one");
    let (_, g2, gk2, _) = check_estimate(&two, &freeze(&two, "two"), "two");
    assert!(
        g2 >= g1 + extra_t,
        "repeated group T not counted again: {g1} -> {g2}"
    );
    assert!(
        gk2 >= gk1 + extra_k,
        "repeated group K not counted again: {gk1} -> {gk2}"
    );

    let f = freeze(&shapes[1].1, "malformed base");
    let malformed: [(&str, &[u8]); 5] = [
        ("empty", b""),
        ("not_json", b"not json"),
        ("root_array", b"[]"),
        (
            "messages_not_array",
            br#"{"model":"deepseek-v4.1-flash","messages":{}}"#,
        ),
        ("truncated", &f.wire[..f.wire.len() / 2]),
    ];
    for (variant, bytes) in malformed {
        assert_eq!(
            step_estimate(bytes).err(),
            Some(Error::Invalid),
            "{variant}"
        );
    }
}

/// ST2 boundary on the production encoder: the estimate is fixed by the wire
/// and the configured input moves so that U = E + 1, E, E − 1. Only U < E is
/// refused, as Capacity(E), at encode and at inspect.
#[test]
fn st2_budget_a51_encode_capacity_boundary_c_normal_wp06() {
    let tools = production_tools();
    let o = offline();
    let base = step_plan(
        &o,
        &[0, 1],
        vec![group(&o, 0, "call-1")],
        &tools,
        step_limits(9),
    );
    let f0 = freeze(&base, "probe");
    let e = f0.inspection.budget.estimate;
    let eq = e + G + S;
    assert!(eq + 1 < 16_384 - O, "precondition: configured input binds");
    let at = |input: u64| {
        let mut r = base.clone();
        r.plan.budget.configured.input = Limit::Known(input);
        r
    };
    for (variant, input, u) in [("above", eq + 1, e + 1), ("equal", eq, e)] {
        let r = at(input);
        let f = freeze(&r, variant);
        assert!(f.wire == f0.wire, "{variant}: limits changed the wire");
        assert_eq!(f.inspection.budget.estimate, e, "{variant}: estimate");
        assert_eq!(f.inspection.budget.usable, u as i64, "{variant}: U");
        assert_eq!(inspect(&r, &f.wire), Ok(f.inspection), "{variant}: inspect");
    }
    let below = at(eq - 1);
    let want = Some(Error::Capacity(e as usize));
    assert_eq!(encode(&below).err(), want, "E = U + 1 at encode");
    assert_eq!(
        inspect(&below, &f0.wire).err(),
        want,
        "E = U + 1 at inspect"
    );
}

/// ST2 system path: a step whose estimate exceeds U is refused as Capacity
/// before any intent. Zero arrivals and zero allowance use.
#[test]
fn st2_budget_a51_advance_over_window_zero_arrival_c_normal_wp06() {
    let r = refuse("adm-capacity", |s| {
        s.budget.configured.input = Limit::Known(s.budget.growth + s.budget.safety + 1);
    });
    assert!(
        matches!(&r, Ok(Error::Capacity(_))) || matches!(&r, Err(w) if w == "Capacity"),
        "over-window step not refused as Capacity: {r:?}"
    );
}

// ---------------------------------------------------------------------- ST3

/// ST3 frozen parameters. Settings defaults match the plan. Each out-of-range
/// value is refused as Unsupported offline and on the system path before any
/// arrival.
#[test]
fn st3_parameters_a51_defaults_and_out_of_range_c_normal_wp06() {
    let s = Settings::new(limits(9));
    assert!(matches!(s.mode, Mode::Default), "default mode");
    assert_eq!(
        (s.allowance, s.timeout_ms, s.page_bytes, s.retained_groups),
        (8, 60_000, 4_096, 4),
        "allowance, timeout, page size, retained groups"
    );
    assert_eq!(
        (s.budget.output, s.budget.reasoning),
        (O, 0),
        "output and reasoning"
    );
    assert!(s.budget.safety > 0, "positive safety margin");

    let tools = production_tools();
    let o = offline();
    let base = step_plan(
        &o,
        &[0],
        vec![group(&o, 0, "call-1")],
        &tools,
        step_limits(9),
    );
    let control = freeze(&base, "control");
    type Tweak = (&'static str, fn(&mut Resolved));
    let tweaks: [Tweak; 9] = [
        ("output_2047", |r| r.plan.budget.output = 2_047),
        ("output_2049", |r| r.plan.budget.output = 2_049),
        ("output_128", |r| r.plan.budget.output = 128),
        ("output_zero", |r| r.plan.budget.output = 0),
        ("reasoning_1", |r| r.plan.budget.reasoning = 1),
        ("safety_zero", |r| r.plan.budget.safety = 0),
        ("credit_zero", |r| r.plan.credit = 0),
        ("credit_2", |r| r.plan.credit = 2),
        ("retry_limit_1", |r| r.plan.retry_limit = 1),
    ];
    for (variant, tweak) in tweaks {
        let mut r = base.clone();
        tweak(&mut r);
        assert_eq!(
            encode(&r).err(),
            Some(Error::Unsupported),
            "{variant}: encode"
        );
        assert!(inspect(&r, &control.wire).is_err(), "{variant}: inspect");
    }

    type SettingsTweak = (&'static str, fn(&mut Settings));
    let system: [SettingsTweak; 4] = [
        ("adm-output-2049", |s| s.budget.output = 2_049),
        ("adm-output-128", |s| s.budget.output = 128),
        ("adm-reasoning-1", |s| s.budget.reasoning = 1),
        ("adm-safety-zero", |s| s.budget.safety = 0),
    ];
    for (variant, tweak) in system {
        assert_eq!(refuse(variant, tweak), Ok(Error::Unsupported), "{variant}");
    }
}

// ---------------------------------------------------------------------- ST4

/// ST4 offline catalog parser. The complete rev-2 entry maps to tools,
/// AfterHistory and revision 2. Missing, contradictory or invalid evidence is
/// Unsupported. Parse-only limits never admit a step plan.
#[test]
fn st4_capability_a51_step_catalog_offline_parse_c_normal_wp06() {
    let until = now_ms().expect("clock") + 500_000;
    let bytes = catalog_bytes(|_| {});
    let m = step_capabilities(&bytes, until).expect("complete rev-2 catalog");
    assert_eq!(m.endpoint, Endpoint::OpenCode, "target is fixed");
    assert_eq!(m.model, MODEL, "model");
    assert_eq!(
        m.version.as_deref(),
        Some("DeepSeek V4.1 Flash 1214"),
        "pinned 1214 version"
    );
    assert_eq!(m.adapter_rev, 2, "new shape revision");
    assert!(m.tools, "tools.supported=true");
    assert_eq!(m.layout, Layout::AfterHistory, "system_updates=true");
    assert_eq!(m.valid_until_ms, until, "host deadline");
    assert_eq!(m.native.window, Limit::Known(1_000_000), "limit.context");
    assert_eq!(m.native.output, Limit::Known(384_000), "limit.output");
    let with_input = catalog_bytes(|v| target(v)["limit"]["input"] = json!(900_000));
    let mi = step_capabilities(&with_input, until).expect("limit.input present");
    assert_eq!(mi.native.input, Limit::Known(900_000), "limit.input");
    let legacy = capabilities(&bytes, until).expect("legacy parser on the same bytes");
    assert_eq!(legacy.adapter_rev, 1, "legacy parser keeps revision 1");

    let unsupported: [Mutation; 22] = [
        ("model_name_mismatch", |v| {
            target(v)["name"] = json!("DeepSeek V4.1 Flash")
        }),
        ("tools_absent", |v| {
            remove(&mut target(v)["capabilities"], "tools");
            remove(api_caps(v), "tools");
        }),
        ("tools_false", |v| {
            target(v)["capabilities"]["tools"]["supported"] = json!(false);
            api_caps(v)["tools"]["supported"] = json!(false);
        }),
        ("tools_model_true_api_false", |v| {
            api_caps(v)["tools"]["supported"] = json!(false)
        }),
        ("tools_model_false_api_true", |v| {
            target(v)["capabilities"]["tools"]["supported"] = json!(false)
        }),
        ("tools_not_object", |v| {
            target(v)["capabilities"]["tools"] = json!(true)
        }),
        ("tools_supported_string", |v| {
            target(v)["capabilities"]["tools"]["supported"] = json!("true")
        }),
        ("system_updates_absent", |v| {
            remove(&mut target(v)["capabilities"], "system_updates");
            remove(api_caps(v), "system_updates");
        }),
        ("system_updates_false", |v| {
            target(v)["capabilities"]["system_updates"] = json!(false);
            api_caps(v)["system_updates"] = json!(false);
        }),
        ("system_updates_contradiction", |v| {
            target(v)["capabilities"]["system_updates"] = json!(false)
        }),
        ("reasoning_toggle_false", |v| {
            target(v)["capabilities"]["reasoning"]["toggle"] = json!(false);
            api_caps(v)["reasoning"]["toggle"] = json!(false);
        }),
        ("reasoning_absent", |v| {
            remove(&mut target(v)["capabilities"], "reasoning");
            remove(api_caps(v), "reasoning");
        }),
        ("model_missing", |v| {
            target(v)["id"] = json!("deepseek-v4.1-pro")
        }),
        ("model_duplicate", |v| {
            let copy = v["data"][1].clone();
            v["data"].as_array_mut().expect("data").push(copy);
        }),
        ("type_not_chat", |v| target(v)["type"] = json!("embedding")),
        ("base_url_other", |v| {
            target(v)["api"]["chat-completions"]["base_url"] = json!("https://opencode.ai/zen/v1")
        }),
        ("input_no_text", |v| {
            target(v)["modalities"]["input"] = json!(["image"])
        }),
        ("context_absent", |v| {
            remove(&mut target(v)["limit"], "context")
        }),
        ("context_zero", |v| target(v)["limit"]["context"] = json!(0)),
        ("context_overflow", |v| {
            target(v)["limit"]["context"] = json!(i64::MAX as u64 + 1)
        }),
        ("output_absent", |v| {
            remove(&mut target(v)["limit"], "output")
        }),
        ("catalog_expired", |v| {
            target(v)["valid_until_ms"] = json!(1)
        }),
    ];
    for (variant, f) in unsupported {
        assert_eq!(
            step_capabilities(&catalog_bytes(f), until).err(),
            Some(Error::Unsupported),
            "{variant}"
        );
    }
    let raws: [(&str, &[u8]); 3] = [
        ("empty", b""),
        ("not_json", b"not json"),
        ("root_array", b"[]"),
    ];
    for (variant, raw) in raws {
        assert!(step_capabilities(raw, until).is_err(), "{variant}");
    }
    assert!(step_capabilities(&bytes, 0).is_err(), "zero host deadline");
    assert!(
        step_capabilities(&bytes, i64::MAX as u64 + 1).is_err(),
        "host deadline outside the signed range"
    );

    let tools = production_tools();
    let o = offline();
    let mut parsed = m.clone();
    parsed.native.input = Limit::Known(18_000);
    let r = step_plan(&o, &[0], vec![group(&o, 0, "call-1")], &tools, parsed);
    assert_eq!(
        encode(&r).err(),
        Some(Error::Unsupported),
        "parse-only limits admitted"
    );
}

/// ST4 authenticated P1. One GET per fetch. The fresh rev-2 snapshot admits
/// the step shape until its deadline. Tampering, a legacy snapshot, missing or
/// contradictory tool evidence are refused. On a live snapshot the returned
/// model must be known and equal to the catalog model.
#[test]
fn st4_capability_a51_step_catalog_authenticated_fetch_c_normal_wp06() {
    let body = catalog_bytes(|_| {});
    let server = CatalogServer::start(body.clone());
    let snap = fetch_step_capabilities(Endpoint::Loopback(server.port), KEY)
        .unwrap_or_else(|e| panic!("authenticated rev-2 fetch refused: {e:?}"));
    assert_eq!(server.arrivals(), 1, "one GET");
    assert_eq!(
        server.lines.lock().expect("lines")[0],
        format!("GET {CATALOG_PATH} HTTP/1.1"),
        "catalog target"
    );
    assert!(snap.raw == body, "snapshot keeps the received bytes");
    let lim = snap.limits.clone();
    assert_eq!(lim.adapter_rev, 2, "revision 2");
    assert_eq!(
        lim.version.as_deref(),
        Some("DeepSeek V4.1 Flash 1214"),
        "pinned version"
    );
    assert_eq!(
        lim.endpoint,
        Endpoint::Loopback(server.port),
        "bound target"
    );
    assert!(lim.tools, "tools");
    assert!(
        !lim.evidence.is_empty() && lim.evidence != "controlled-v2",
        "authenticated evidence is not the controlled label"
    );

    let tools = production_tools();
    let o = offline();
    let r = step_plan(&o, &[0], vec![group(&o, 0, "call-1")], &tools, lim.clone());
    let f = freeze(&r, "authenticated control");
    check_step_wire(&r, &f.wire);
    {
        let _clock = Clock::at(lim.valid_until_ms - 1);
        assert!(encode(&r).is_ok(), "one ms before the deadline");
    }
    for at in [lim.valid_until_ms, lim.valid_until_ms + 1] {
        let _clock = Clock::at(at);
        assert_eq!(
            encode(&r).err(),
            Some(Error::Unsupported),
            "expired at {at}"
        );
    }

    let other = if server.port == u16::MAX {
        server.port - 1
    } else {
        server.port + 1
    };
    let tampered: [(&str, ModelLimits); 6] = [
        (
            "extend_deadline",
            ModelLimits {
                valid_until_ms: lim.valid_until_ms + 1,
                ..lim.clone()
            },
        ),
        (
            "adapter_rev_1",
            ModelLimits {
                adapter_rev: 1,
                ..lim.clone()
            },
        ),
        (
            "tools_false",
            ModelLimits {
                tools: false,
                ..lim.clone()
            },
        ),
        (
            "truncation_uncontrolled",
            ModelLimits {
                no_truncation: false,
                ..lim.clone()
            },
        ),
        (
            "head_only",
            ModelLimits {
                layout: Layout::HeadOnly,
                ..lim.clone()
            },
        ),
        (
            "other_target",
            ModelLimits {
                endpoint: Endpoint::Loopback(other),
                ..lim.clone()
            },
        ),
    ];
    for (variant, m) in tampered {
        let mut t = r.clone();
        t.plan.limits = m;
        assert_eq!(encode(&t).err(), Some(Error::Unsupported), "{variant}");
    }

    let old = fetch_capabilities(Endpoint::Loopback(server.port), KEY)
        .unwrap_or_else(|e| panic!("legacy fetch refused: {e:?}"));
    assert_eq!(old.limits.adapter_rev, 1, "legacy snapshot revision");
    let mut stale = r.clone();
    stale.plan.limits = old.limits.clone();
    assert_eq!(
        encode(&stale).err(),
        Some(Error::Unsupported),
        "legacy proof for a step"
    );
    let cross = legacy_plan(&o, lim.clone());
    assert_eq!(
        encode(&cross).err(),
        Some(Error::Unsupported),
        "rev-2 proof for legacy"
    );
    assert_eq!(server.arrivals(), 2, "admission fetched nothing");

    let refused: [Mutation; 2] = [
        ("tools_absent", |v| {
            remove(&mut target(v)["capabilities"], "tools");
            remove(api_caps(v), "tools");
        }),
        ("tools_contradiction", |v| {
            api_caps(v)["tools"]["supported"] = json!(false)
        }),
    ];
    for (variant, f) in refused {
        let s = CatalogServer::start(catalog_bytes(f));
        assert_eq!(
            fetch_step_capabilities(Endpoint::Loopback(s.port), KEY).err(),
            Some(CatalogError::Unsupported),
            "{variant}"
        );
        assert_eq!(s.arrivals(), 1, "{variant}: one GET, no retry");
    }

    // Non-loopback endpoint rejects missing model; both pinned 1214 aliases match.
    let live = ModelLimits {
        endpoint: Endpoint::OpenCode,
        ..lim.clone()
    };
    assert!(
        verify_step_model(&live, &saved(None)).is_err(),
        "live model unknown"
    );
    assert!(
        verify_step_model(&live, &saved(Some("deepseek-v4.1-flash-free"))).is_err(),
        "live model mismatch"
    );
    assert!(
        verify_step_model(&live, &saved(Some(MODEL))).is_ok(),
        "live model match"
    );
    assert!(
        verify_step_model(&live, &saved(Some("deepseek-v4.1-flash-1214"))).is_ok(),
        "live pinned 1214 model match"
    );
    // Loopback permits omitted model but still rejects mismatched models.
    assert!(
        verify_step_model(&lim, &saved(None)).is_ok(),
        "loopback may omit model"
    );
    assert!(
        verify_step_model(&lim, &saved(Some("deepseek-v4.1-flash-free"))).is_err(),
        "loopback model mismatch"
    );
    assert!(
        verify_step_model(&lim, &saved(Some(MODEL))).is_ok(),
        "loopback model match"
    );
    assert!(
        verify_step_model(&lim, &saved(Some("deepseek-v4.1-flash-1214"))).is_ok(),
        "loopback pinned 1214 model match"
    );
}

/// ST4 unprovable shapes on controlled limits. Each missing or contradictory
/// premise is refused as Unsupported at encode and inspect, including copied
/// legacy booleans, implicit unbounded limits, arithmetic overflow and an
/// expired capture. Scripted loopback may omit the returned model.
#[test]
fn st4_capability_a51_encode_unprovable_shape_refused_c_normal_wp06() {
    let tools = production_tools();
    let o = offline();
    let lim = step_limits(9);
    let base = step_plan(&o, &[0], vec![group(&o, 0, "call-1")], &tools, lim.clone());
    let control = freeze(&base, "control");
    type Tweak = (&'static str, fn(&mut Resolved));
    let shapes: [Tweak; 16] = [
        ("tools_false", |r| r.plan.limits.tools = false),
        ("layout_head_only", |r| {
            r.plan.limits.layout = Layout::HeadOnly
        }),
        ("layout_metadata", |r| {
            r.plan.limits.layout = Layout::Metadata
        }),
        ("layout_user_text", |r| {
            r.plan.limits.layout = Layout::UserText
        }),
        ("layout_weak_priority", |r| {
            r.plan.limits.layout = Layout::WeakPriority
        }),
        ("layout_fake_result", |r| {
            r.plan.limits.layout = Layout::FakeResult
        }),
        ("layout_unknown", |r| r.plan.limits.layout = Layout::Unknown),
        ("truncation_uncontrolled", |r| {
            r.plan.limits.no_truncation = false
        }),
        ("other_model", |r| {
            r.plan.limits.model = "deepseek-v4.1-flash-free".into()
        }),
        ("version_mismatch", |r| {
            r.plan.limits.version = Some("DeepSeek V4.1 Flash".into())
        }),
        ("evidence_missing", |r| {
            r.plan.limits.evidence = String::new()
        }),
        ("copied_legacy_booleans", |r| {
            r.plan.limits.adapter_rev = 1;
            r.plan.limits.evidence = "controlled-v1".into();
            r.plan.limits.tools = true;
            r.plan.limits.no_truncation = true;
        }),
        ("implicit_unbounded", |r| {
            r.plan.limits.native.window = Limit::Unbounded;
            r.plan.limits.native.input = Limit::Unbounded;
            r.plan.budget.configured.window = Limit::Unbounded;
            r.plan.budget.configured.input = Limit::Unbounded;
        }),
        ("input_unknown", |r| {
            r.plan.limits.native.input = Limit::Unknown
        }),
        ("growth_overflow", |r| r.plan.budget.growth = u64::MAX),
        ("window_overflow", |r| {
            r.plan.limits.native.window = Limit::Known(i64::MAX as u64 + 1)
        }),
    ];
    for (variant, tweak) in shapes {
        let mut r = base.clone();
        tweak(&mut r);
        assert_eq!(
            encode(&r).err(),
            Some(Error::Unsupported),
            "{variant}: encode"
        );
        assert!(inspect(&r, &control.wire).is_err(), "{variant}: inspect");
    }
    {
        let _clock = Clock::at(lim.valid_until_ms - 1);
        assert!(encode(&base).is_ok(), "fresh controlled capture");
    }
    for at in [lim.valid_until_ms, 0] {
        let _clock = Clock::at(at);
        assert_eq!(
            encode(&base).err(),
            Some(Error::Unsupported),
            "capture at {at}"
        );
    }

    assert!(
        verify_step_model(&lim, &saved(None)).is_ok(),
        "scripted may omit model"
    );
    assert!(
        verify_step_model(&lim, &saved(Some(MODEL))).is_ok(),
        "scripted match"
    );
    assert!(
        verify_step_model(&lim, &saved(Some("deepseek-v4.1-flash-1214"))).is_ok(),
        "scripted pinned 1214 match"
    );
    assert!(
        verify_step_model(&lim, &saved(Some("deepseek-v4.1-flash-free"))).is_err(),
        "scripted mismatch"
    );
}

// ---------------------------------------------------------------------- ST5

/// ST5 legacy regression. On an authenticated revision-1 snapshot the old
/// encoder still admits only the WP05 first-run shape and keeps refusing
/// tools, longer history, other outputs, credits, retries and a step context.
/// The public Calls interface refuses a plan with a step: no slot, no arrival.
#[test]
fn st5_legacy_a51_old_interface_limits_unchanged_c_normal_wp06() {
    let server = CatalogServer::start(catalog_bytes(|_| {}));
    let old = fetch_capabilities(Endpoint::Loopback(server.port), KEY)
        .unwrap_or_else(|e| panic!("legacy fetch refused: {e:?}"));
    assert_eq!(old.limits.adapter_rev, 1, "legacy revision");
    assert!(old.limits.tools, "the catalog declares tools");

    let tools = production_tools();
    let o = offline();
    let control = legacy_plan(&o, old.limits.clone());
    freeze(&control, "legacy first-run shape");
    type Tweak = (&'static str, fn(&mut Resolved, &Offline, &[Value]));
    let rows: [Tweak; 6] = [
        ("with_tools", |r, _, t| r.plan.tools = t.to_vec()),
        ("two_pairs", |r, o, _| {
            for (s, text) in &o.pairs[3] {
                r.plan.history.push(s.clone());
                r.history.push(text.clone());
            }
        }),
        ("output_2048", |r, _, _| {
            r.plan.budget.output = O;
            r.plan.budget.configured.output = Limit::Unbounded;
        }),
        ("credit_2", |r, _, _| r.plan.credit = 2),
        ("retry_limit_1", |r, _, _| r.plan.retry_limit = 1),
        ("with_step", |r, _, _| {
            r.plan.step = Some(StepContext {
                ordinal: 0,
                groups: Vec::new(),
            })
        }),
    ];
    for (variant, tweak) in rows {
        let mut r = control.clone();
        tweak(&mut r, &o, &tools);
        assert_eq!(encode(&r).err(), Some(Error::Unsupported), "{variant}");
    }
    assert_eq!(server.arrivals(), 1, "admission fetched nothing");

    let peer = Peer::new();
    let plan = step_plan(&o, &[0], Vec::new(), &tools, step_limits(peer.port())).plan;
    let q = open(&o.dir);
    assert!(
        q.prepare_call(&o.token, "adm-legacy-prep", plan.clone())
            .is_err(),
        "legacy prepare_call accepted a step"
    );
    assert!(
        q.begin_send(&o.token, "adm-legacy-begin", plan.clone(), KEY.into())
            .is_err(),
        "legacy begin_send issued a permit for a step"
    );
    assert_eq!(q.call_snapshot(&o.token, &plan.slot()), Ok(None), "no slot");
    assert!(peer.bodies().is_empty(), "a refused legacy request arrived");
}
