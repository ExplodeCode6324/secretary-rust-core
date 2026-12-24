//! WP05 #14 K0 wire tests, written by the independent Claude Code test author
//! before the provider existed. Frozen expectations: cases.zh-CN.md §3 E3/E10/
//! E11 and §4.1 K0.1/K0.2/K0.4, WP05-B b07/b26/b34, and the 2026-12-24 route
//! (OpenCode Chat Completions, `deepseek-v4.1-flash`, GET /inference/v1/models).
//!
//! Evidence lines:
//! - Codec: production `provider::{encode, inspect, usable, prefix,
//!   capabilities}` on sources recorded through the real Store. The wire is
//!   decoded here independently. Negative inspect inputs are independent byte
//!   splices of the real frozen wire, never a fabricated body.
//! - End-to-end control: real Store, Queue, production transport and a
//!   127.0.0.1 receiver owned by this test. Nothing leaves loopback, and no
//!   real credential is involved.
//!
//! The estimator is not tuned to hit 12975/12976/12977 literally. Instead the
//! measured estimate E stays fixed (limits are not wire content) and the
//! configured input limit moves so that E = U−1, U, U+1. This is the same
//! boundary. The literal U=12976 arithmetic is checked on `usable` directly.
use crate::call::provider::{capabilities, encode, inspect, prefix, usable};
use crate::call::{
    Budget, CallState, Calls, Endpoint, Inspection, Layout, Limit, Limits, ModelLimits,
    RequestPlan, Resolved, WireSpan,
};
use crate::log::{Author, Entry, InputRef, Span};
use crate::queue::{Config, Queue};
use crate::types::digest;
use crate::{Credentials, Error, SourceId, Store};
use serde_json::{Value, json};
use std::cell::Cell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MODEL: &str = "deepseek-v4.1-flash";
const BASE_URL: &str = "https://opencode.ai/inference/openai/v1";
const PATH: &str = "/inference/openai/v1/chat/completions";
const CREDENTIAL: &str = "controlled-key";
const O: u64 = 2_048;
const G: u64 = 512;
const S: u64 = 512;
/// Fixed rules and host state. Plain ASCII without JSON escapes, so the text
/// appears verbatim in the wire. None contains the word "system".
const RULES: &str = "MK-RULE-1 Answer briefly in plain text.";
const TRUSTED: &str = "MK-HOST-1 Host state: clock 2026-12-24, working revision 1.";
const TRUSTED_B: &str = "MK-HOST-2 Host state: clock 2026-12-25, working revision 2.";
const PAIRS: [(&str, &str); 5] = [
    (
        "MK-HIST-Q0 What is the ledger total?",
        "MK-HIST-A0 The ledger total is 42.",
    ),
    (
        "MK-HIST-Q1 Which account is largest?",
        "MK-HIST-A1 Account seven is the largest.",
    ),
    (
        "MK-HIST-Q2 When was it last reconciled?",
        "MK-HIST-A2 It was reconciled on Monday.",
    ),
    (
        "MK-HIST-Q3 Who approved the change?",
        "MK-HIST-A3 The change was approved by the owner.",
    ),
    (
        "MK-HIST-Q4 Is there a pending transfer?",
        "MK-HIST-A4 One transfer of 9 units is pending.",
    ),
];
const CURRENT: [&str; 2] = [
    "MK-CUR-0 Please summarize the ledger.",
    "MK-CUR-1 Please list open items.",
];
const OUTPUT: &str = "MK-OUT-1 fine";

// ------------------------------------------------------------------ fixture

struct Fx {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
    grant_rev: u64,
    /// Closed Master/Model pairs, recorded in this order.
    pairs: Vec<[(Span, String); 2]>,
    inputs: Vec<(InputRef, String)>,
    /// Host-owned labels that must never reach the wire (H1).
    private: Vec<String>,
}

fn span(source: &SourceId, text: &str) -> Span {
    Span {
        source: source.clone(),
        rev: 1,
        start: 0,
        end: text.len(),
    }
}

/// History questions via `record_input`, answers via `append_events` with
/// `Author::Model`, current inputs via `record_input` and `Handle::input`.
/// The Store is dropped before returning so a Queue can own the domain.
fn domain(pairs: &[(&str, &str)], currents: &[&str]) -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp05-wire-")
        .tempdir()
        .expect("private workspace");
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let mut private = Vec::new();
    let mut recorded = Vec::new();
    for (i, (q, a)) in pairs.iter().enumerate() {
        let kq = format!("wire-key-h{i}-q");
        let rq = store
            .record_input(&creds.p, &kq, q)
            .expect("record history question");
        let ka = format!("wire-key-h{i}-a");
        let answer = Entry {
            text: (*a).to_owned(),
            author: Author::Model,
            ..Entry::default()
        };
        let ra = store
            .append_events(&creds.p, &ka, &[answer])
            .expect("append model answer");
        private.extend([kq, ka, rq.source_id.0.clone(), ra.source_id.0.clone()]);
        recorded.push([
            (span(&rq.source_id, q), (*q).to_owned()),
            (span(&ra.source_id, a), (*a).to_owned()),
        ]);
    }
    let handle = store.authenticate(&creds.p).expect("authenticate owner");
    let mut inputs = Vec::new();
    for (i, c) in currents.iter().enumerate() {
        let key = format!("wire-key-cur{i}");
        store
            .record_input(&creds.p, &key, c)
            .expect("record current input");
        let input = handle
            .input(&key)
            .expect("input lookup")
            .expect("input recorded");
        private.extend([key, input.receipt.source_id.0.clone()]);
        inputs.push((input, (*c).to_owned()));
    }
    let status = store.status().expect("status");
    private.extend([status.domain_id, status.takeover_id]);
    drop(handle);
    drop(store);
    Fx {
        _ws: ws,
        dir,
        creds,
        grant_rev: status.grant_revision,
        pairs: recorded,
        inputs,
        private,
    }
}

/// Controlled default: same model, "controlled-v1" evidence, no version,
/// adapter 1, AfterHistory, no truncation, tools declared. Native W=16384,
/// I=18000 (looser than the configured 14000), output cap with ample room.
fn controlled(endpoint: Endpoint) -> ModelLimits {
    ModelLimits {
        endpoint,
        model: MODEL.into(),
        version: None,
        adapter_rev: 1,
        valid_until_ms: crate::call::now_ms().expect("clock") + 3_600_000,
        evidence: "controlled-v1".into(),
        layout: Layout::AfterHistory,
        no_truncation: true,
        tools: true,
        native: Limits {
            window: Limit::Known(16_384),
            input: Limit::Known(18_000),
            output: Limit::Known(8_192),
        },
    }
}

fn budget(config_input: u64) -> Budget {
    Budget {
        configured: Limits {
            window: Limit::Unbounded,
            input: Limit::Known(config_input),
            output: Limit::Unbounded,
        },
        output: O,
        reasoning: 0,
        growth: G,
        safety: S,
    }
}

/// The host plan and the texts storage would resolve for it.
fn resolved(fx: &Fx, cur: usize, pairs: &[usize], trusted: &str, limits: ModelLimits) -> Resolved {
    let (input, current) = fx.inputs[cur].clone();
    let (mut history, mut texts) = (Vec::new(), Vec::new());
    for &i in pairs {
        for (s, t) in &fx.pairs[i] {
            history.push(s.clone());
            texts.push(t.clone());
        }
    }
    Resolved {
        plan: RequestPlan {
            input,
            history,
            instructions: RULES.into(),
            trusted: trusted.into(),
            tools: Vec::new(),
            limits,
            budget: budget(14_000),
            settings_rev: 1,
            context_rev: 1,
            grant_rev: fx.grant_rev,
            credit: 2,
            // Not a deadline test; wide enough for a loaded CI host.
            timeout_ms: 10_000,
            retry_limit: 1,
            backoff_ms: 10,
            step: None,
        },
        history: texts,
        current,
    }
}

fn with_input(r: &Resolved, config_input: u64, native_input: u64) -> Resolved {
    let mut r = r.clone();
    r.plan.budget.configured.input = Limit::Known(config_input);
    r.plan.limits.native.input = Limit::Known(native_input);
    r
}

fn freeze(r: &Resolved, what: &str) -> crate::call::Frozen {
    match encode(r) {
        Ok(f) => f,
        Err(e) => panic!("{what}: encode refused a valid plan: {e:?}"),
    }
}

// ------------------------------------------------------- independent decode

fn has(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn common(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(|p| {
                assert_eq!(p["type"], json!("text"), "only text parts expected");
                p["text"].as_str().expect("text part").to_owned()
            })
            .collect(),
        other => panic!("unexpected message content shape: {other}"),
    }
}

/// Re-reads the frozen bytes as an OpenCode Chat Completions request and
/// compares it with the expected a01 layout: rules, closed history, one
/// trailing trusted system block, current input. Never copied from the plan
/// by the code under test.
fn check_protocol(r: &Resolved, wire: &[u8], fx: &Fx) {
    let v: Value = serde_json::from_slice(wire).expect("frozen wire is JSON");
    assert_eq!(v["model"], json!(MODEL), "model");
    assert_eq!(v["stream"], json!(true), "stream");
    assert_eq!(
        v["stream_options"]["include_usage"],
        json!(true),
        "stream_options.include_usage"
    );
    assert_eq!(v["thinking"]["type"], json!("disabled"), "thinking.type");
    assert_eq!(v["max_tokens"], json!(r.plan.budget.output), "max_tokens");
    assert!(
        v.get("tools")
            .is_none_or(|t| t.as_array().is_some_and(Vec::is_empty)),
        "no tools in a tool-free plan"
    );
    let got: Vec<(String, String)> = v["messages"]
        .as_array()
        .expect("messages array")
        .iter()
        .map(|m| {
            let role = m["role"].as_str().expect("role").to_owned();
            (role, text_of(&m["content"]))
        })
        .collect();
    let mut want = vec![("system".to_owned(), r.plan.instructions.clone())];
    for (k, t) in r.history.iter().enumerate() {
        let role = if k % 2 == 0 { "user" } else { "assistant" };
        want.push((role.to_owned(), t.clone()));
    }
    want.push(("system".to_owned(), r.plan.trusted.clone()));
    want.push(("user".to_owned(), r.current.clone()));
    assert_eq!(got, want, "roles and exact texts decoded from the wire");
    for label in &fx.private {
        assert!(
            !has(wire, label.as_bytes()),
            "a host-private key or identifier reached the wire"
        );
    }
    assert!(!has(wire, CREDENTIAL.as_bytes()), "credential in the body");
}

/// Checks the inspection against the wire bytes themselves.
fn check_inspection(r: &Resolved, wire: &[u8], insp: &Inspection) {
    let mut prev = 0;
    for s in &insp.spans {
        assert!(
            s.start >= prev && s.start < s.end && s.end <= wire.len(),
            "span {}..{} ({}) out of order or out of range",
            s.start,
            s.end,
            s.role
        );
        prev = s.end;
    }
    let input = &r.plan.input;
    let current = Span {
        source: input.receipt.source_id.clone(),
        rev: 1,
        start: 0,
        end: input.length,
    };
    let sourced: Vec<&WireSpan> = insp.spans.iter().filter(|s| s.source.is_some()).collect();
    let got: Vec<Span> = sourced.iter().filter_map(|s| s.source.clone()).collect();
    let want: Vec<Span> = r.plan.history.iter().cloned().chain([current]).collect();
    assert_eq!(got, want, "sourced WireSpans: history in order, then input");
    let last = sourced.len() - 1;
    for (k, (s, text)) in sourced
        .iter()
        .zip(r.history.iter().chain([&r.current]))
        .enumerate()
    {
        let role = if k == last || k % 2 == 0 {
            "user"
        } else {
            "assistant"
        };
        assert_eq!(s.role, role, "role of sourced span {k}");
        assert!(
            has(&wire[s.start..s.end], text.as_bytes()),
            "sourced span {k} does not cover its text"
        );
    }
    let unique = |text: &str, what: &str| -> WireSpan {
        let hits: Vec<&WireSpan> = insp
            .spans
            .iter()
            .filter(|s| has(&wire[s.start..s.end], text.as_bytes()))
            .collect();
        assert_eq!(hits.len(), 1, "{what} must be covered by exactly one span");
        hits[0].clone()
    };
    let rules = unique(&r.plan.instructions, "rules");
    let trusted = unique(&r.plan.trusted, "trusted block");
    for s in [&rules, &trusted] {
        assert_eq!(s.role, "system", "rules and trusted are system blocks");
        assert_eq!(s.source, None, "host text is not a stored source");
    }
    let history_end = if r.plan.history.is_empty() {
        rules.end
    } else {
        sourced[last - 1].end
    };
    assert!(rules.end <= sourced[0].start, "rules precede everything");
    assert!(
        history_end <= trusted.start && trusted.end <= sourced[last].start,
        "trusted block after history and before the current input"
    );
    assert!(
        history_end <= insp.stable_end && insp.stable_end <= trusted.start,
        "stable_end {} not at the end of the stable history",
        insp.stable_end
    );
    let b = &insp.budget;
    assert_eq!(b.length, wire.len(), "budget length is the wire length");
    assert_eq!(b.digest, digest(wire), "budget digest is the wire digest");
    assert!(b.estimate > 0, "estimate must be positive");
    assert!(
        u64::try_from(b.usable).is_ok_and(|u| u > 0 && b.estimate <= u),
        "admission needs U > 0 and E <= U"
    );
    assert!(!b.method.is_empty() && b.method_rev > 0, "estimate method");
}

// ------------------------------------------------- byte splices of the wire

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

fn string_end(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while b[i] != b'"' {
        if b[i] == b'\\' {
            i += 1;
        }
        i += 1;
    }
    i + 1
}

fn value_end(b: &[u8], i: usize) -> usize {
    match b[i] {
        b'"' => string_end(b, i),
        b'{' | b'[' => {
            let (mut depth, mut j) = (0usize, i);
            loop {
                match b[j] {
                    b'"' => {
                        j = string_end(b, j);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return j + 1;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
        }
        _ => {
            let mut j = i;
            while j < b.len() && !b",]} \t\r\n".contains(&b[j]) {
                j += 1;
            }
            j
        }
    }
}

/// Byte ranges of the elements of the top-level `messages` array.
fn message_elems(b: &[u8]) -> Vec<(usize, usize)> {
    let mut i = skip_ws(b, 0);
    assert_eq!(b[i], b'{', "wire root is an object");
    i = skip_ws(b, i + 1);
    while b[i] != b'}' {
        let key_end = string_end(b, i);
        let key = &b[i + 1..key_end - 1];
        i = skip_ws(b, key_end);
        assert_eq!(b[i], b':', "object member separator");
        i = skip_ws(b, i + 1);
        let end = value_end(b, i);
        if key == b"messages" {
            assert_eq!(b[i], b'[', "messages is an array");
            let mut out = Vec::new();
            let mut j = skip_ws(b, i + 1);
            while b[j] != b']' {
                let e = value_end(b, j);
                out.push((j, e));
                j = skip_ws(b, e);
                if b[j] == b',' {
                    j = skip_ws(b, j + 1);
                }
            }
            return out;
        }
        i = skip_ws(b, end);
        if b[i] == b',' {
            i = skip_ws(b, i + 1);
        }
    }
    panic!("wire has no top-level messages array");
}

/// Rebuilds the wire with `parts` as the messages, keeping the encoder's own
/// bytes before, between and after the elements.
fn rebuild(b: &[u8], elems: &[(usize, usize)], parts: &[Vec<u8>]) -> Vec<u8> {
    let sep = &b[elems[0].1..elems[1].0];
    let mut out = b[..elems[0].0].to_vec();
    for (k, p) in parts.iter().enumerate() {
        if k > 0 {
            out.extend_from_slice(sep);
        }
        out.extend_from_slice(p);
    }
    out.extend_from_slice(&b[elems[elems.len() - 1].1..]);
    out
}

fn replace_once(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let hits: Vec<usize> = (0..=hay.len() - from.len())
        .filter(|&i| &hay[i..i + from.len()] == from)
        .collect();
    assert_eq!(hits.len(), 1, "splice target must occur exactly once");
    [&hay[..hits[0]], to, &hay[hits[0] + from.len()..]].concat()
}

// ---------------------------------------------------------- K0.1 · b07

/// U = min(I, W−O−R) − G − S with configured and native minima, checked
/// signed arithmetic, each limit counted once (WP05-B b07, b02 window row).
#[test]
fn t05_01_effective_limit_b07_usable_formula_none_c_normal_wp05() {
    let native = |window: u64, input: u64| Limits {
        window: Limit::Known(window),
        input: Limit::Known(input),
        output: Limit::Known(8_192),
    };
    let configured = |window: Limit, input: u64| {
        let mut b = budget(input);
        b.configured.window = window;
        b
    };
    let open = Limit::Unbounded;
    let rows = [
        (
            "config_input_equal",
            native(16_384, 18_000),
            configured(open, 14_000),
            12_976,
        ),
        (
            "reverse",
            native(16_384, 13_999),
            configured(open, 14_000),
            12_975,
        ),
        (
            "tie",
            native(16_384, 14_000),
            configured(open, 14_000),
            12_976,
        ),
        (
            "raise_looser",
            native(16_384, 30_000),
            configured(open, 14_000),
            12_976,
        ),
        (
            "config_tighter",
            native(16_384, 18_000),
            configured(open, 13_999),
            12_975,
        ),
        (
            "window_binds",
            native(16_384, 18_000),
            configured(Limit::Known(15_000), 14_000),
            11_928,
        ),
    ];
    for (variant, limits, b, want) in rows {
        assert_eq!(usable(&limits, &b), Ok(want), "{variant}");
    }
}

/// Not representable or not positive never admits: no saturation, no wrap.
#[test]
fn t05_01_effective_limit_b07_encode_unrepresentable_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..1], &CURRENT[..1]);
    let base = resolved(&fx, 0, &[0], TRUSTED, controlled(Endpoint::Loopback(9)));
    let native = base.plan.limits.native.clone();

    let mut huge = base.clone();
    huge.plan.budget.safety = u64::MAX;
    assert!(
        usable(&native, &huge.plan.budget).is_err(),
        "u64::MAX safety must not saturate or wrap"
    );
    assert!(encode(&huge).is_err(), "unrepresentable budget encoded");

    for (variant, growth, safety) in [("zero", 7_000, 7_000), ("negative", 8_000, 7_000)] {
        let mut r = base.clone();
        r.plan.budget.growth = growth;
        r.plan.budget.safety = safety;
        assert!(
            !matches!(usable(&native, &r.plan.budget), Ok(u) if u > 0),
            "{variant}: U must not be positive"
        );
        assert!(encode(&r).is_err(), "{variant}: U <= 0 admitted");
    }
}

/// K0.1 boundaries on the production encoder and independent inspect.
#[test]
fn t05_01_effective_limit_b07_encode_variants_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..2], &CURRENT[..1]);
    let base = resolved(&fx, 0, &[0, 1], TRUSTED, controlled(Endpoint::Loopback(9)));
    let f0 = freeze(&base, "default");
    assert_eq!(f0.inspection.budget.usable, 12_976, "default U");
    let again = freeze(&base, "default, second encode");
    assert!(
        again.wire == f0.wire && again.inspection == f0.inspection,
        "encode is deterministic"
    );
    assert_eq!(inspect(&base, &f0.wire), Ok(f0.inspection.clone()));
    check_inspection(&base, &f0.wire, &f0.inspection);
    check_protocol(&base, &f0.wire, &fx);

    let e0 = f0.inspection.budget.estimate;
    let eq = e0 + G + S;
    assert!(
        eq < 16_384 - O,
        "input must be the binding term for this check"
    );
    let ok = [
        ("config_input_equal", eq, eq + 4_000, e0),
        ("below", eq + 1, eq + 4_000, e0 + 1),
        ("raise_looser", eq, eq + 400_000, e0),
        ("tie", eq, eq, e0),
    ];
    for (variant, config_input, native_input, u) in ok {
        let r = with_input(&base, config_input, native_input);
        let f = freeze(&r, variant);
        assert!(f.wire == f0.wire, "{variant}: limits changed the wire");
        assert_eq!(f.inspection.budget.estimate, e0, "{variant}: estimate");
        assert_eq!(f.inspection.budget.usable, u as i64, "{variant}: U");
        assert_eq!(inspect(&r, &f.wire), Ok(f.inspection), "{variant}");
    }
    let rejected = [("above", eq - 1, eq + 4_000), ("reverse", eq, eq - 1)];
    for (variant, config_input, native_input) in rejected {
        let r = with_input(&base, config_input, native_input);
        assert!(encode(&r).is_err(), "{variant}: E = U + 1 encoded");
        assert!(
            inspect(&r, &f0.wire).is_err(),
            "{variant}: inspect admitted E = U + 1"
        );
    }

    // shrink: drop one optional history pair from the over-budget plan and
    // recompute everything. Same limits, smaller body, admitted.
    let over = with_input(&base, eq - 1, eq + 4_000);
    let mut shrunk = resolved(&fx, 0, &[0], TRUSTED, over.plan.limits.clone());
    shrunk.plan.budget = over.plan.budget.clone();
    let f = freeze(&shrunk, "shrink");
    assert!(
        f.inspection.budget.estimate < e0,
        "shrink: smaller estimate"
    );
    assert_eq!(f.inspection.budget.usable, e0 as i64 - 1, "shrink: same U");
    assert_eq!(inspect(&shrunk, &f.wire), Ok(f.inspection.clone()));
    check_inspection(&shrunk, &f.wire, &f.inspection);
}

// ---------------------------------------------------------- K0.2 · b26

/// Control: the trusted block is re-read from the bytes as one system message
/// after the closed history and before the current input.
#[test]
fn t02_14_trusted_position_b26_inspect_trusted_after_history_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..1], &CURRENT[..1]);
    let r = resolved(&fx, 0, &[0], TRUSTED, controlled(Endpoint::Loopback(9)));
    let f = freeze(&r, "trusted_after_history");
    check_protocol(&r, &f.wire, &fx);
    check_inspection(&r, &f.wire, &f.inspection);
    assert_eq!(inspect(&r, &f.wire), Ok(f.inspection));
}

/// The seven counterexamples restrict one declared capability each. None may
/// degrade to the head, a hidden field, user text or a fake tool result.
#[test]
fn t02_14_trusted_position_b26_inspect_restricted_capability_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..1], &CURRENT[..1]);
    let control = resolved(&fx, 0, &[0], TRUSTED, controlled(Endpoint::Loopback(9)));
    assert!(encode(&control).is_ok(), "control must encode");
    let layouts = [
        ("head_only", Layout::HeadOnly),
        ("metadata_only", Layout::Metadata),
        ("user_text", Layout::UserText),
        ("weak_priority", Layout::WeakPriority),
        ("fake_result", Layout::FakeResult),
        ("undeclared", Layout::Unknown),
    ];
    for (variant, layout) in layouts {
        let mut r = control.clone();
        r.plan.limits.layout = layout;
        assert!(
            matches!(encode(&r), Err(Error::Unsupported)),
            "{variant}: must be Unsupported before any permit"
        );
    }
    let mut truncates = control.clone();
    truncates.plan.limits.no_truncation = false;
    assert!(
        matches!(encode(&truncates), Err(Error::Unsupported)),
        "endpoint_truncates: must be Unsupported"
    );
}

/// Independent byte splices of the real frozen wire. Each keeps valid JSON and
/// the encoder's own formatting, so only the moved or relabelled block differs.
#[test]
fn t02_14_trusted_position_b26_inspect_wire_mutation_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..1], &CURRENT[..1]);
    let r = resolved(&fx, 0, &[0], TRUSTED, controlled(Endpoint::Loopback(9)));
    let f = freeze(&r, "control");
    let w = &f.wire;
    let elems = message_elems(w);
    let part = |i: usize| w[elems[i].0..elems[i].1].to_vec();
    assert_eq!(elems.len(), 5, "rules, question, answer, trusted, current");
    assert!(has(&part(0), RULES.as_bytes()), "rules first");
    assert!(has(&part(3), TRUSTED.as_bytes()), "trusted fourth");
    assert!(has(&part(4), CURRENT[0].as_bytes()), "current last");
    let all: Vec<Vec<u8>> = (0..5).map(part).collect();
    assert!(rebuild(w, &elems, &all) == *w, "splice helper is lossless");

    let order = |idx: &[usize]| {
        let parts: Vec<Vec<u8>> = idx.iter().map(|&i| part(i)).collect();
        rebuild(w, &elems, &parts)
    };
    let relabel = |to: &[u8]| {
        let mut parts = all.clone();
        parts[3] = replace_once(&parts[3], b"\"system\"", to);
        rebuild(w, &elems, &parts)
    };
    let metadata = {
        let without = order(&[0, 1, 2, 4]);
        let root = skip_ws(&without, 0);
        let field = format!("\"metadata\":{{\"trusted\":\"{TRUSTED}\"}},");
        [&without[..=root], field.as_bytes(), &without[root + 1..]].concat()
    };
    let mutants = [
        ("head_only", order(&[3, 0, 1, 2, 4])),
        ("weak_priority", order(&[0, 3, 1, 2, 4])),
        ("after_input", order(&[0, 1, 2, 4, 3])),
        ("no_block", order(&[0, 1, 2, 4])),
        ("two_blocks", order(&[0, 1, 2, 3, 3, 4])),
        ("user_text", relabel(b"\"user\"")),
        (
            "fake_result",
            relabel(b"\"tool\",\"tool_call_id\":\"call-mk-1\""),
        ),
        ("metadata_only", metadata),
    ];
    for (variant, m) in mutants {
        assert!(
            serde_json::from_slice::<Value>(&m).is_ok(),
            "{variant}: splice must stay valid JSON"
        );
        assert!(m != *w, "{variant}: splice changed nothing");
        assert!(
            inspect(&r, &m).is_err(),
            "{variant}: inspect accepted a misplaced trusted block"
        );
    }
}

// ---------------------------------------------------------- K0.4 · b34

/// Two controlled long-history bodies share bytes up to the stable history
/// end located by WireSpan. A changed history source moves the first
/// difference before B and fails.
#[test]
fn xg_03_prefix_cost_b34_inspect_two_wires_none_c_normal_wp05() {
    let fx = domain(&PAIRS, &CURRENT);
    let limits = controlled(Endpoint::Loopback(9));
    let left = resolved(&fx, 0, &[0, 1, 2, 3], TRUSTED, limits.clone());
    let right = resolved(&fx, 1, &[0, 1, 2, 3], TRUSTED_B, limits.clone());
    let other = resolved(&fx, 0, &[4, 1, 2, 3], TRUSTED, limits);
    let (fl, fr, fo) = (
        freeze(&left, "left"),
        freeze(&right, "right"),
        freeze(&other, "other"),
    );
    check_inspection(&left, &fl.wire, &fl.inspection);
    check_inspection(&right, &fr.wire, &fr.inspection);
    let b = fl.inspection.stable_end;
    assert_eq!(fr.inspection.stable_end, b, "same history, same boundary");

    let l = common(&fl.wire, &fr.wire);
    assert!(
        l >= b,
        "first difference {l} lies inside the stable history {b}"
    );
    assert_eq!(prefix(&fl.wire, &fr.wire, b), Ok(l), "left/right");
    assert_eq!(prefix(&fr.wire, &fl.wire, b), Ok(l), "right/left");

    assert!(
        common(&fl.wire, &fo.wire) < b,
        "precondition: history differs"
    );
    assert!(
        prefix(&fl.wire, &fo.wire, b).is_err(),
        "changed history source accepted as a shared prefix"
    );
}

/// Byte boundaries on the real frozen wire: L = B and B+1 pass, B−1 fails,
/// identical and exhausted shorter bodies, invalid B, normalized copies.
#[test]
fn xg_03_prefix_cost_b34_inspect_boundary_bytes_none_c_normal_wp05() {
    let fx = domain(&PAIRS[..4], &CURRENT[..1]);
    let r = resolved(
        &fx,
        0,
        &[0, 1, 2, 3],
        TRUSTED,
        controlled(Endpoint::Loopback(9)),
    );
    let f = freeze(&r, "control");
    let w = f.wire.clone();
    let b = f.inspection.stable_end;
    assert!(b >= 2 && b + 2 < w.len(), "boundary inside the body");
    let differ_at = |k: usize| {
        let mut x = w.clone();
        x[k] = if x[k] == b'a' { b'b' } else { b'a' };
        x
    };
    assert_eq!(prefix(&w, &differ_at(b), b), Ok(b), "at_boundary");
    assert_eq!(
        prefix(&w, &differ_at(b + 1), b),
        Ok(b + 1),
        "one_byte_later"
    );
    assert!(prefix(&w, &differ_at(b - 1), b).is_err(), "one_byte_early");
    assert_eq!(prefix(&w, &w, b), Ok(w.len()), "identical");
    assert_eq!(prefix(&w, &w[..b], b), Ok(b), "shorter_end at B");
    assert!(prefix(&w, &w[..b - 1], b).is_err(), "shorter_end before B");
    assert!(prefix(&w, &w, w.len() + 1).is_err(), "B beyond the body");

    let v: Value = serde_json::from_slice(&w).expect("wire is JSON");
    let pretty = serde_json::to_vec_pretty(&v).expect("pretty copy");
    assert!(
        common(&w, &pretty) < b,
        "precondition: normalized copy differs"
    );
    assert!(prefix(&w, &pretty, b).is_err(), "normalized");
    // A sorted compact copy may or may not equal the original bytes. Either
    // way the answer must be the exact byte rule, never semantic equality.
    let sorted = serde_json::to_vec(&v).expect("sorted copy");
    let c = common(&w, &sorted);
    match prefix(&w, &sorted, b) {
        Ok(got) => assert!(c >= b && got == c, "sorted_copy: {got} vs {c}"),
        Err(_) => assert!(c < b, "sorted_copy: rejected a byte prefix {c} >= {b}"),
    }
}

// -------------------------------------------- OpenCode capability catalog

fn catalog() -> Value {
    let entry = |id: &str| {
        json!({
            "id": id,
            "object": "model",
            "type": "chat",
            "name": "DeepSeek V4.1 Flash 1214",
            "cost": { "input": 0.1, "output": 0.2 },
            "limit": { "context": 1_000_000, "output": 384_000 },
            "modalities": { "input": ["text"], "output": ["text"] },
            "capabilities": { "system_updates": true, "reasoning": { "toggle": true } },
            "api": {
                "chat-completions": {
                    "base_url": BASE_URL,
                    "capabilities": { "system_updates": true }
                }
            }
        })
    };
    json!({ "object": "list", "data": [entry("other-model"), entry(MODEL)] })
}

fn doc(f: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut v = catalog();
    f(&mut v);
    serde_json::to_vec(&v).expect("catalog bytes")
}

fn target(v: &mut Value) -> &mut Value {
    &mut v["data"][1]
}

/// One labelled single-point mutation of the complete catalog.
type Mutation = (&'static str, fn(&mut Value));

fn remove(v: &mut Value, key: &str) {
    v.as_object_mut().expect("object").remove(key);
}

/// Accepts only the complete, unique target entry and maps it to evidence
/// scoped to the fixed OpenCode endpoint.
#[test]
fn opencode_models_capabilities_accept_none_c_normal_wp05() {
    let valid_until = crate::call::now_ms().expect("clock") + 600_000;
    let bytes = doc(|_| {});
    let m = capabilities(&bytes, valid_until).expect("complete catalog");
    assert_eq!(m.endpoint, Endpoint::OpenCode, "target is fixed");
    assert_eq!(m.model, MODEL);
    assert_eq!(m.valid_until_ms, valid_until);
    assert_eq!(m.layout, Layout::AfterHistory, "system_updates=true");
    assert!(m.adapter_rev > 0, "adapter revision bound");
    assert!(
        !m.evidence.is_empty() && m.evidence != "controlled-v1",
        "live evidence is not the controlled label"
    );
    assert_eq!(m.native.window, Limit::Known(1_000_000), "limit.context");
    assert_eq!(m.native.output, Limit::Known(384_000), "limit.output");
    assert!(
        matches!(m.native.input, Limit::Unbounded | Limit::Known(1_000_000)),
        "absent limit.input shares the window, got {:?}",
        m.native.input
    );

    let with_input = doc(|v| target(v)["limit"]["input"] = json!(900_000));
    let m = capabilities(&with_input, valid_until).expect("limit.input present");
    assert_eq!(m.native.input, Limit::Known(900_000), "limit.input");

    // The chat-completions override takes priority over the model default.
    let api_true = doc(|v| target(v)["capabilities"]["system_updates"] = json!(false));
    let m = capabilities(&api_true, valid_until).expect("api override true");
    assert_eq!(m.layout, Layout::AfterHistory, "api override true wins");
    let model_only = doc(|v| remove(&mut target(v)["api"]["chat-completions"], "capabilities"));
    let m = capabilities(&model_only, valid_until).expect("model default only");
    assert_eq!(m.layout, Layout::AfterHistory, "model default applies");

    // The evidence binds the exact snapshot bytes.
    let pretty = serde_json::to_vec_pretty(&catalog()).expect("pretty catalog");
    let a = capabilities(&bytes, valid_until).expect("compact");
    let b = capabilities(&pretty, valid_until).expect("pretty");
    assert_ne!(a.evidence, b.evidence, "evidence must bind the snapshot");
}

/// Every single-point mutation of the complete catalog is refused. Missing or
/// false capabilities are Unsupported. The catalog never rewrites the target.
#[test]
fn opencode_models_capabilities_reject_none_c_normal_wp05() {
    let valid_until = crate::call::now_ms().expect("clock") + 600_000;
    let unsupported: [Mutation; 7] = [
        ("input_no_text", |v| {
            target(v)["modalities"]["input"] = json!(["image"])
        }),
        ("output_no_text", |v| {
            target(v)["modalities"]["output"] = json!(["image"])
        }),
        ("system_updates_false", |v| {
            target(v)["capabilities"]["system_updates"] = json!(false);
            target(v)["api"]["chat-completions"]["capabilities"]["system_updates"] = json!(false);
        }),
        ("system_updates_absent", |v| {
            remove(&mut target(v)["capabilities"], "system_updates");
            remove(&mut target(v)["api"]["chat-completions"], "capabilities");
        }),
        ("api_override_false", |v| {
            target(v)["api"]["chat-completions"]["capabilities"]["system_updates"] = json!(false);
        }),
        ("reasoning_toggle_false", |v| {
            target(v)["capabilities"]["reasoning"]["toggle"] = json!(false);
        }),
        ("reasoning_absent", |v| {
            remove(&mut target(v)["capabilities"], "reasoning")
        }),
    ];
    for (variant, f) in unsupported {
        assert!(
            matches!(capabilities(&doc(f), valid_until), Err(Error::Unsupported)),
            "{variant}: must be Unsupported"
        );
    }
    let invalid: [Mutation; 17] = [
        ("target_absent", |v| {
            target(v)["id"] = json!("deepseek-v4.1-flash-free")
        }),
        ("target_duplicate", |v| {
            let copy = v["data"][1].clone();
            v["data"].as_array_mut().expect("data").push(copy);
        }),
        ("type_not_chat", |v| target(v)["type"] = json!("embedding")),
        ("base_url_other", |v| {
            target(v)["api"]["chat-completions"]["base_url"] = json!("https://opencode.ai/zen/v1");
        }),
        ("base_url_trailing_slash", |v| {
            target(v)["api"]["chat-completions"]["base_url"] = json!(format!("{BASE_URL}/"));
        }),
        ("base_url_http", |v| {
            target(v)["api"]["chat-completions"]["base_url"] =
                json!("http://opencode.ai/inference/openai/v1");
        }),
        ("chat_api_absent", |v| {
            remove(&mut target(v)["api"], "chat-completions")
        }),
        ("limit_absent", |v| remove(target(v), "limit")),
        ("context_absent", |v| {
            remove(&mut target(v)["limit"], "context")
        }),
        ("context_zero", |v| target(v)["limit"]["context"] = json!(0)),
        ("context_negative", |v| {
            target(v)["limit"]["context"] = json!(-1)
        }),
        ("context_fraction", |v| {
            target(v)["limit"]["context"] = json!(1_000_000.5)
        }),
        ("context_string", |v| {
            target(v)["limit"]["context"] = json!("1000000")
        }),
        ("output_absent", |v| {
            remove(&mut target(v)["limit"], "output")
        }),
        ("output_zero", |v| target(v)["limit"]["output"] = json!(0)),
        ("input_zero", |v| target(v)["limit"]["input"] = json!(0)),
        ("data_empty", |v| v["data"] = json!([])),
    ];
    for (variant, f) in invalid {
        assert!(
            capabilities(&doc(f), valid_until).is_err(),
            "{variant}: incomplete catalog accepted"
        );
    }
    let malformed: [(&str, &[u8]); 4] = [
        ("empty", b""),
        ("not_json", b"not json"),
        ("root_array", b"[]"),
        ("data_not_array", br#"{"object":"list","data":{}}"#),
    ];
    for (variant, bytes) in malformed {
        assert!(capabilities(bytes, valid_until).is_err(), "{variant}");
    }
    let bytes = doc(|_| {});
    assert!(
        capabilities(&bytes, 0).is_err(),
        "valid_until must be positive"
    );
    assert!(
        capabilities(&bytes, i64::MAX as u64 + 1).is_err(),
        "valid_until must fit the signed storage range"
    );
}

// ----------------------------------------- end-to-end control on loopback

struct Hit {
    head: String,
    body: Vec<u8>,
}

/// Counts every accepted connection, records each parsed request and answers
/// with one complete scripted SSE stream. Loopback only.
struct Receiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    hits: Arc<Mutex<Vec<Hit>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Receiver {
    fn start(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (a, h, s) = (arrivals.clone(), hits.clone(), stop.clone());
        let thread = thread::spawn(move || {
            for conn in listener.incoming() {
                if s.load(SeqCst) {
                    break;
                }
                let Ok(stream) = conn else { continue };
                a.fetch_add(1, SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                if let Some(hit) = read_request(&stream) {
                    h.lock().expect("hits").push(hit);
                    let mut w = &stream;
                    let _ = w.write_all(&response);
                    let _ = w.flush();
                }
            }
        });
        Self {
            port,
            arrivals,
            hits,
            stop,
            thread: Some(thread),
        }
    }

    fn arrivals(&self) -> usize {
        self.arrivals.load(SeqCst)
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn read_request(stream: &TcpStream) -> Option<Hit> {
    let mut r = BufReader::new(stream);
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        if r.read_until(b'\n', &mut line).ok()? == 0 {
            return None;
        }
        let end = line == b"\r\n" || line == b"\n";
        head.extend_from_slice(&line);
        if end {
            break;
        }
        if head.len() > 65_536 {
            return None;
        }
    }
    let head = String::from_utf8(head).ok()?;
    let header = |name: &str| {
        head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
    };
    let mut body = Vec::new();
    if let Some(n) = header("content-length") {
        let n: usize = n.parse().ok()?;
        if n > 1 << 20 {
            return None;
        }
        body.resize(n, 0);
        r.read_exact(&mut body).ok()?;
    } else if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let mut line = String::new();
            r.read_line(&mut line).ok()?;
            let size = usize::from_str_radix(line.trim().split(';').next()?, 16).ok()?;
            let mut chunk = vec![0; size + 2];
            r.read_exact(&mut chunk).ok()?;
            if size == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..size]);
            if body.len() > 1 << 20 {
                return None;
            }
        }
    }
    Some(Hit { head, body })
}

/// One complete Chat Completions stream: role, content, finish_reason=stop,
/// a separate empty-choices usage frame, then [DONE].
fn sse_response() -> Vec<u8> {
    let frame = |choices: Value, usage: Option<Value>| {
        let mut v = json!({
            "id": "chatcmpl-mk-1",
            "object": "chat.completion.chunk",
            "created": 1_766_000_000,
            "model": MODEL,
            "choices": choices,
        });
        if let Some(u) = usage {
            v["usage"] = u;
        }
        format!("data: {v}\n\n")
    };
    let mut body = String::new();
    body += &frame(
        json!([{ "index": 0, "delta": { "role": "assistant", "content": "" }, "finish_reason": null }]),
        None,
    );
    body += &frame(
        json!([{ "index": 0, "delta": { "content": OUTPUT }, "finish_reason": null }]),
        None,
    );
    body += &frame(
        json!([{ "index": 0, "delta": {}, "finish_reason": "stop" }]),
        None,
    );
    body += &frame(
        json!([]),
        Some(json!({ "prompt_tokens": 40, "completion_tokens": 3, "total_tokens": 43 })),
    );
    body += "data: [DONE]\n\n";
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    [head.into_bytes(), body.into_bytes()].concat()
}

/// K0.1/K0.2 end-to-end control. Over-budget (E = U+1) and head-only plans
/// are refused at prepare and at begin_send: zero arrivals, zero outbound, no
/// slot. The same input at E = U then goes prepare → begin_send → send →
/// finish with exactly one arrival carrying the independently encoded bytes.
#[test]
fn k0_wire_refused_zero_arrival_then_boundary_once_c_normal_wp05() {
    let fx = domain(&PAIRS[..1], &CURRENT[..1]);
    let recv = Receiver::start(sse_response());
    let base = resolved(
        &fx,
        0,
        &[0],
        TRUSTED,
        controlled(Endpoint::Loopback(recv.port)),
    );
    let e0 = freeze(&base, "probe").inspection.budget.estimate;
    let eq = e0 + G + S;
    let over = with_input(&base, eq - 1, eq + 4_000);
    let mut head = with_input(&base, eq, eq + 4_000);
    head.plan.limits.layout = Layout::HeadOnly;
    let ok = with_input(&base, eq, eq + 4_000);
    let expected = freeze(&ok, "boundary");

    let outbound = Rc::new(Cell::new(0usize));
    let seen = outbound.clone();
    crate::probe::observe(move |stage| {
        if stage == "call_outbound" {
            seen.set(seen.get() + 1);
        }
    });
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p = fx.creds.p.as_str();
    let slot = ok.plan.slot();
    for (variant, r) in [("over_budget", &over), ("head_only", &head)] {
        assert!(
            q.prepare_call(p, &format!("prep-{variant}"), r.plan.clone())
                .is_err(),
            "{variant}: prepared"
        );
        assert!(
            q.begin_send(
                p,
                &format!("begin-{variant}"),
                r.plan.clone(),
                CREDENTIAL.into()
            )
            .is_err(),
            "{variant}: permit issued"
        );
    }
    assert_eq!(recv.arrivals(), 0, "refused bodies must not arrive");
    assert_eq!(outbound.get(), 0, "no outbound before a permit");
    assert_eq!(q.call_snapshot(p, &slot), Ok(None), "refusal left no slot");

    let prepared = q
        .prepare_call(p, "prep-ok", ok.plan.clone())
        .expect("prepare at E = U");
    assert_eq!(prepared.state, CallState::Prepared);
    assert_eq!(prepared.attempts, 0);
    assert_eq!(prepared.wire_digest, digest(&expected.wire), "frozen bytes");
    let permit = q
        .begin_send(p, "begin-ok", ok.plan.clone(), CREDENTIAL.into())
        .expect("begin_send at E = U");
    let transmission = permit.send();
    assert_eq!(recv.arrivals(), 1, "exactly one arrival");
    assert_eq!(outbound.get(), 1, "exactly one outbound");
    {
        let hits = recv.hits.lock().expect("hits");
        assert_eq!(hits.len(), 1, "one parsed request");
        let hit = &hits[0];
        let request_line = hit.head.lines().next().unwrap_or_default();
        assert_eq!(request_line, format!("POST {PATH} HTTP/1.1"), "target");
        let auth = hit.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("authorization")
                .then(|| v.trim().to_owned())
        });
        assert_eq!(
            auth.as_deref(),
            Some("Bearer controlled-key"),
            "auth header"
        );
        assert!(hit.body == expected.wire, "sent bytes are the frozen bytes");
        assert!(!has(&hit.body, CREDENTIAL.as_bytes()), "credential in body");
    }
    let saved = q
        .finish_call(p, "finish-ok", transmission)
        .expect("finish_call");
    assert_eq!(saved.state, CallState::Saved);
    assert_eq!((saved.attempts, saved.debits, saved.remaining), (1, 1, 1));
    assert_eq!(saved.wire_digest, digest(&expected.wire));
    assert_eq!(recv.arrivals(), 1, "saving sends nothing");
}
