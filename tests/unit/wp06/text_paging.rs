//! WP06 S2 text paging, per-page authorization, and L4 recovery on the 5-tool
//! Main text path (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.15 c07,
//! c11, c17; §5.1 L4; §5.3; m-api.md).
//!
//! All business state is built through production entries only (`Store::create`,
//! `Store::append_events`, `Queue::settings_stage`, `Queue::settings_activate`,
//! `Queue::accept_text`, `Queue::accept_source`, `Queue::claim_text`,
//! `Queue::turn_end`, `Runtime::advance`, grant admin `set_read`, withdrawer
//! `withdraw`, and `Queue::repair`). Model wire interactions use the
//! independent loopback `fixture::Peer`. No SQL, no fabricated receipts or
//! permits, no ignored tests.

use super::fixture::{
    HOST_FIELDS, KEY, MODEL, Peer, Stages, WAIT, answer, bounded, calls, close, limits, mentions,
    open, paired, seed_with, set_read, tool, tool_messages,
};
use crate::call::set_test_time;
use crate::log::{Entry, Span};
use crate::queue::Queue;
use crate::runtime::{
    Mode, NativeResult, ReadEvidence, Runtime, Settings, StepRef, TurnView, Yield,
};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, pages_union, run_child_and_kill, sha256_hex,
    write_secret,
};
use crate::{Backup, Credentials, Error, SourceId, Store, probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

// ------------------------------------------------------------ shared helpers

const FIVE_TOOLS: [&str; 5] = [
    "conscious_query",
    "conscious_update",
    "log_list",
    "log_read",
    "master_notify",
];

fn main_settings(peer: &Peer, mode: Mode) -> Settings {
    let mut cfg = Settings::new(limits(peer.port()));
    cfg.mode = mode;
    cfg.allowance = 20;
    cfg.instructions = crate::main::instructions();
    cfg
}

fn activate_settings(q: &Queue, token: &str, key: &str, cfg: Settings) {
    let staged = q
        .settings_stage(token, &format!("{key}-stage"), cfg)
        .expect("settings_stage");
    q.settings_activate(token, &format!("{key}-activate"), &staged.source_id)
        .expect("settings_activate");
}

struct TextTurn {
    owner: SourceId,
    step: StepRef,
    candidate: String,
}

fn start_text_turn(q: &Queue, token: &str, key: &str, text: &str) -> TextTurn {
    let accepted = q
        .accept_text(token, &format!("{key}-accept"), text)
        .expect("accept_text");
    let owner = accepted.source_id;
    let step = q
        .claim_text(token, &format!("{key}-claim"), &owner)
        .expect("claim_text");
    let view = q.turn(token, &owner).expect("turn after claim_text");
    assert_eq!(view.step, step, "{key}: claimed step must match turn view");
    TextTurn {
        owner,
        step,
        candidate: view.candidate,
    }
}

/// Registers `text` in `session.inputs` so `log_list` enumerates it, then ends
/// its turn so it neither blocks FIFO nor enters `session.history`.
fn seed_closed_input(q: &Queue, token: &str, key: &str, text: &str) -> SourceId {
    let t = start_text_turn(q, token, key, text);
    q.turn_end(token, &format!("{key}-end"), &t.step)
        .expect("turn_end seeded input");
    t.owner
}

/// Registers an existing authorized `source` in `session.inputs` via
/// `accept_source` (preserving upstream dependency edges) and closes its turn.
fn seed_closed_source(q: &Queue, token: &str, key: &str, source: &SourceId) -> SourceId {
    let accepted = q
        .accept_source(token, &format!("{key}-accept"), source)
        .expect("accept_source");
    let owner = accepted.source_id;
    let step = q
        .claim_text(token, &format!("{key}-claim"), &owner)
        .expect("claim_text accept_source");
    q.turn_end(token, &format!("{key}-end"), &step)
        .expect("turn_end accept_source");
    owner
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn expect_next(r: Result<Yield, Error>, what: &str) -> StepRef {
    match r {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: want Yield::Next, got {other:?}"),
    }
}

fn expect_output(r: Result<Yield, Error>, what: &str) -> String {
    match r {
        Ok(Yield::Output(id)) => id,
        other => panic!("{what}: want Yield::Output, got {other:?}"),
    }
}

/// Checks the 5-tool S2 wire contract: exact tool set, closed object schemas,
/// no host-bound fields, and frozen model parameters.
fn five_tools_wire(body: &Value) {
    assert_eq!(
        (
            &body["model"],
            &body["max_tokens"],
            &body["thinking"]["type"]
        ),
        (&json!(MODEL), &json!(2048), &json!("disabled")),
        "frozen S2 request parameters"
    );
    let tools = body["tools"].as_array().expect("tools array in request");
    assert_eq!(tools.len(), FIVE_TOOLS.len(), "S2 exposes exactly 5 tools");
    let mut names: Vec<&str> = tools
        .iter()
        .map(|t| {
            assert_eq!(t["type"], "function");
            let params = &t["function"]["parameters"];
            assert_eq!(params["type"], "object");
            closed_objects(params);
            if let Some(props) = params["properties"].as_object() {
                for forbidden in HOST_FIELDS {
                    assert!(
                        !props.contains_key(forbidden),
                        "tool {} exposes host-bound field {forbidden}",
                        t["function"]["name"]
                    );
                }
            }
            t["function"]["name"].as_str().expect("tool name")
        })
        .collect();
    names.sort_unstable();
    assert_eq!(names, FIVE_TOOLS, "exact 5-tool S2 surface");
}

fn closed_objects(schema: &Value) {
    if schema["type"] == "object" {
        assert_eq!(
            schema["additionalProperties"],
            json!(false),
            "object schema must set additionalProperties=false: {schema}"
        );
    }
    if let Some(props) = schema["properties"].as_object() {
        props.values().for_each(closed_objects);
    }
    if schema.get("items").is_some() {
        closed_objects(&schema["items"]);
    }
}

fn log_list_sse(id: &str, limit: Option<u64>, cursor: Option<&str>) -> String {
    let mut obj = serde_json::Map::new();
    if let Some(n) = limit {
        obj.insert("limit".into(), json!(n));
    }
    if let Some(c) = cursor {
        obj.insert("cursor".into(), json!(c));
    }
    calls(&[(id, "log_list", &Value::Object(obj).to_string())])
}

fn log_read_sse(id: &str, reference: &str, offset: Option<i64>, max_bytes: Option<u64>) -> String {
    let mut obj = serde_json::Map::new();
    obj.insert("ref".into(), json!(reference));
    if let Some(off) = offset {
        obj.insert("offset".into(), json!(off));
    }
    if let Some(max) = max_bytes {
        obj.insert("max_bytes".into(), json!(max));
    }
    calls(&[(id, "log_read", &Value::Object(obj).to_string())])
}

fn conscious_query_sse(id: &str) -> String {
    calls(&[(id, "conscious_query", "{}")])
}

#[derive(Debug, Deserialize)]
struct LogListItem {
    seq: u64,
    #[serde(rename = "ref")]
    reference: String,
    bytes: usize,
}

#[derive(Debug, Deserialize)]
struct LogListOut {
    items: Vec<LogListItem>,
    #[serde(default)]
    cursor: Option<String>,
    done: bool,
}

fn parse_log_list(content: &str) -> LogListOut {
    serde_json::from_str(content)
        .unwrap_or_else(|e| panic!("log_list content must be valid JSON: {e}: {content}"))
}

fn result_for<'a>(v: &'a TurnView, call_id: &str) -> &'a NativeResult {
    v.groups
        .iter()
        .flat_map(|g| g.results.iter())
        .find(|r| r.call_id == call_id)
        .unwrap_or_else(|| panic!("missing group result for {call_id}"))
}

fn result_of(q: &Queue, token: &str, owner: &SourceId, call_id: &str) -> NativeResult {
    let v = q.turn(token, owner).expect("turn view for result_of");
    result_for(&v, call_id).clone()
}

/// Extracts UTF-8 page text from a `log_read` `NativeResult`, supporting raw
/// text, JSON-enveloped payloads (`text`/`content`/`page`), and empty EOF JSON
/// (`{"done":true,"start":n,"end":n}`).
fn extract_page_text(res: &NativeResult) -> Option<String> {
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&res.content) {
        if map.contains_key("error") {
            return None;
        }
        if let Some(s) = map
            .get("text")
            .or_else(|| map.get("content"))
            .or_else(|| map.get("page"))
            .and_then(Value::as_str)
        {
            return Some(s.to_owned());
        }
        if map.get("done") == Some(&json!(true)) && map.get("start") == map.get("end") {
            return Some(String::new());
        }
    }
    Some(res.content.clone())
}

/// Verifies that a read-only turn never created or parked on an approval and
/// left session notices untouched.
fn assert_no_approvals(
    q: &Queue,
    token: &str,
    owner: &SourceId,
    notices_before: &Value,
    what: &str,
) {
    if let Ok(v) = q.turn(token, owner) {
        assert_eq!(v.pending, None, "{what}: pure read must not pend approval");
        assert_ne!(
            v.parked.as_deref(),
            Some("Approval"),
            "{what}: pure read must not park on Approval"
        );
    }
    let session = q.session(token).expect("session view");
    assert_eq!(
        &session.notices, notices_before,
        "{what}: pure read must not mutate notices"
    );
}

/// Withdraws `source` through the production grant-admin + withdrawer flow on a
/// closed domain.
fn withdraw_source(dir: &Path, creds: &Credentials, source: &SourceId, key: &str, reason: &str) {
    let store = Store::open(dir).expect("cold Store::open for withdraw");
    let g = store.authenticate(&creds.g).expect("grant admin");
    let w_token = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w_token, source, true)
        .expect("set_withdraw");
    let w = store.authenticate(&w_token).expect("withdrawer");
    let rev = w.withdrawal_revision(source).expect("withdrawal_revision");
    w.withdraw(key, source, rev, reason).expect("withdraw");
}

/// Corrupts a CAS object file in place (same length, byte 0 flipped, 0400 mode)
/// on a closed domain.
fn corrupt_object_in_place(dir: &Path, original_bytes: &[u8]) {
    let path = dir.join("objects").join(sha256_hex(original_bytes));
    let mut bytes = original_bytes.to_vec();
    bytes[0] ^= 0xFF;
    let mode = fs::metadata(&path).expect("object metadata").permissions();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    fs::write(&path, &bytes).expect("write corrupt object");
    fs::set_permissions(&path, mode).expect("restore object mode");
}

// =========================================================================
// SECTION 1: c07 — UTF-8 exact 11 outcomes ("甲🙂Z", 8 bytes)
// =========================================================================

const UTF8_SAMPLE: &str = "甲🙂Z";

/// Direct `Queue::read` check of the 10 `usize` inputs of c07 ("甲🙂Z", 8 B),
/// proving exact `Capacity(3)`, `Capacity(4)`, `Range`, empty EOF page, and
/// page-by-page continuation union + digest.
#[test]
fn c07_utf8_direct_eleven_outcomes_c_wp06() {
    bounded("c07_utf8_direct_eleven_outcomes_c_wp06", || {
        assert_eq!(UTF8_SAMPLE.len(), 8);
        let tmp = tempfile::Builder::new()
            .prefix("wp06-c07-")
            .tempdir()
            .unwrap();
        let dir = tmp.path().join("d");
        let (creds, src) = seed_with(&dir, UTF8_SAMPLE);
        let q = open(&dir);
        let tok = creds.p.as_str();
        let want_digest = sha256_hex(UTF8_SAMPLE.as_bytes());

        // 1. offset 0, max 3 -> "甲"
        let p = q.read(tok, &src, 0, 3, WAIT).expect("0/3");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            ("甲".as_bytes(), 0, 3, Some(3), false)
        );
        // 2. offset 0, max 2 -> Capacity(3)
        assert_eq!(q.read(tok, &src, 0, 2, WAIT), Err(Error::Capacity(3)));
        // 3. offset 0, max 4 -> "甲" (does not split '🙂')
        let p = q.read(tok, &src, 0, 4, WAIT).expect("0/4");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            ("甲".as_bytes(), 0, 3, Some(3), false)
        );
        // 4. offset 0, max 7 -> "甲🙂"
        let p = q.read(tok, &src, 0, 7, WAIT).expect("0/7");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            ("甲🙂".as_bytes(), 0, 7, Some(7), false)
        );
        // 5. offset 0, max 8 -> full text
        let p = q.read(tok, &src, 0, 8, WAIT).expect("0/8");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            (UTF8_SAMPLE.as_bytes(), 0, 8, None, true)
        );
        // 6. offset 3, max 3 -> Capacity(4)
        assert_eq!(q.read(tok, &src, 3, 3, WAIT), Err(Error::Capacity(4)));
        // 7. offset 3, max 4 -> "🙂"
        let p = q.read(tok, &src, 3, 4, WAIT).expect("3/4");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            ("🙂".as_bytes(), 3, 7, Some(7), false)
        );
        // 8. offset 8 -> empty final page
        let p = q.read(tok, &src, 8, 4, WAIT).expect("8/4");
        assert_eq!(
            (p.bytes.as_slice(), p.start, p.end, p.next, p.done),
            (&[][..], 8, 8, None, true)
        );
        // 9. offset 9 (past EOF) -> Range
        assert_eq!(q.read(tok, &src, 9, 4, WAIT), Err(Error::Range));
        // 11. interior of UTF-8 characters (1, 2 inside '甲'; 4, 5, 6 inside '🙂') -> Range
        for interior in [1usize, 2, 4, 5, 6] {
            assert_eq!(
                q.read(tok, &src, interior, 4, WAIT),
                Err(Error::Range),
                "interior {interior}"
            );
        }

        // Page-by-page continuation following actual returned end offsets (max_bytes = 4).
        let mut pages: Vec<(u64, Vec<u8>)> = Vec::new();
        let mut offset = 0usize;
        loop {
            let page = q
                .read(tok, &src, offset, 4, WAIT)
                .expect("continuation page");
            assert_eq!(page.digest, want_digest);
            assert_eq!(page.length, 8);
            pages.push((page.start as u64, page.bytes));
            if page.done {
                assert_eq!(page.next, None);
                break;
            }
            offset = page.next.expect("next boundary");
        }
        assert_eq!(pages.len(), 3, "甲 [0..3), 🙂 [3..7), Z [7..8)");
        pages_union(&pages, UTF8_SAMPLE.as_bytes()).expect("union matches original");
        close(q);
    });
}

fn c07_wire(mode: Mode) {
    let tmp = tempfile::Builder::new()
        .prefix("wp06-c07w-")
        .tempdir()
        .unwrap();
    let dir = tmp.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    drop(store);
    let tok = creds.p.as_str();
    let peer = Peer::new();
    let q = open(&dir);
    activate_settings(&q, tok, "c07-cfg", main_settings(&peer, mode));
    let notices_before = q.session(tok).expect("session").notices;

    // Register UTF8_SAMPLE as a session input so log_list issues its opaque ref.
    let target_src = seed_closed_input(&q, tok, "c07-utf8", UTF8_SAMPLE);

    // Discover the opaque host reference for UTF8_SAMPLE through log_list.
    let t = start_text_turn(&q, tok, "c07-valid", "Inspect the 8-byte UTF-8 sample.");
    peer.reply(log_list_sse("c07_list", None, None));
    let mut step = expect_next(advance(&q, tok, &t.step), "c07 log_list");
    five_tools_wire(&peer.bodies()[0]);
    let list = parse_log_list(&result_of(&q, tok, &t.owner, "c07_list").content);
    let target_ref = list
        .items
        .iter()
        .find(|i| i.bytes == UTF8_SAMPLE.len() && i.reference != t.candidate)
        .expect("UTF8_SAMPLE ref in log_list")
        .reference
        .clone();
    assert!(!target_ref.contains(&target_src.0), "ref must be opaque");

    // Valid slices: (0,3)->"甲", (0,4)->"甲", (0,7)->"甲🙂", (0,8)->"甲🙂Z", (3,4)->"🙂".
    let valid_cases: [(&str, i64, u64, &str, usize, usize); 5] = [
        ("v_0_3", 0, 3, "甲", 0, 3),
        ("v_0_4", 0, 4, "甲", 0, 3),
        ("v_0_7", 0, 7, "甲🙂", 0, 7),
        ("v_0_8", 0, 8, "甲🙂Z", 0, 8),
        ("v_3_4", 3, 4, "🙂", 3, 7),
    ];
    for (cid, off, max, want_text, want_start, want_end) in valid_cases {
        let ord_before = step.ordinal;
        peer.reply(log_read_sse(cid, &target_ref, Some(off), Some(max)));
        step = expect_next(advance(&q, tok, &step), cid);
        assert_eq!(step.ordinal, ord_before + 1, "{cid}: step ordinal advances");
        let res = result_of(&q, tok, &t.owner, cid);
        assert_eq!(
            extract_page_text(&res).as_deref(),
            Some(want_text),
            "{cid}: exact UTF-8 slice"
        );
        let span = res.source.as_ref().expect("source span");
        assert_eq!(
            (&span.source, span.rev, span.start, span.end),
            (&target_src, 1, want_start, want_end),
            "{cid}: exact byte span"
        );
    }

    // Input 8: offset 8 -> empty final page, no error, no disclosure.
    peer.reply(log_read_sse("v_8_eof", &target_ref, Some(8), Some(4)));
    step = expect_next(advance(&q, tok, &step), "v_8_eof");
    let eof_res = result_of(&q, tok, &t.owner, "v_8_eof");
    assert_eq!(
        extract_page_text(&eof_res).as_deref(),
        Some(""),
        "offset 8 must yield empty final page"
    );
    if let Ok(val) = serde_json::from_str::<Value>(&eof_res.content) {
        assert_eq!(
            (&val["done"], &val["start"], &val["end"]),
            (&json!(true), &json!(8), &json!(8)),
            "empty EOF metadata"
        );
    }
    if let Some(span) = &eof_res.source {
        assert_eq!((&span.source, span.start, span.end), (&target_src, 8, 8));
    }

    // Page-by-page continuation following actual returned end offsets (max_bytes = 4).
    let mut tiled: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut off = 0usize;
    for idx in 0..4 {
        let cid = format!("cont_{idx}");
        let ord_before = step.ordinal;
        peer.reply(log_read_sse(&cid, &target_ref, Some(off as i64), Some(4)));
        step = expect_next(advance(&q, tok, &step), &cid);
        assert_eq!(step.ordinal, ord_before + 1, "{cid}: ordinal advances");
        let res = result_of(&q, tok, &t.owner, &cid);
        let text = extract_page_text(&res).expect("continuation page text");
        let span = res.source.as_ref().expect("continuation span");
        assert_eq!(span.start, off, "{cid}: starts at previous end");
        assert_eq!(span.end, off + text.len(), "{cid}: end matches byte len");
        tiled.push((span.start as u64, text.into_bytes()));
        off = span.end;
        if off == UTF8_SAMPLE.len() {
            break;
        }
    }
    assert_eq!(tiled.len(), 3, "exact 3 pages for max_bytes=4");
    pages_union(&tiled, UTF8_SAMPLE.as_bytes()).expect("wired page union matches original");
    let joined: Vec<u8> = tiled.iter().flat_map(|(_, b)| b.iter().copied()).collect();
    assert_eq!(sha256_hex(&joined), sha256_hex(UTF8_SAMPLE.as_bytes()));

    peer.reply(answer("UTF-8 continuation complete."));
    expect_output(advance(&q, tok, &step), "c07 valid finish");
    assert_no_approvals(&q, tok, &t.owner, &notices_before, "c07 valid");

    // Adverse / capacity inputs (each in a fresh turn so NoProgress cannot interfere):
    // 2: (0,2)->Capacity(3), 6: (3,3)->Capacity(4), 9: (9,4)->reject,
    // 10: (-1,4)->reject, 11: interior offsets 1 and 4 -> reject.
    let bad_cases: [(&str, i64, u64, Option<usize>); 6] = [
        ("cap_0_2", 0, 2, Some(3)),
        ("cap_3_3", 3, 3, Some(4)),
        ("past_eof_9", 9, 4, None),
        ("neg_offset", -1, 4, None),
        ("interior_1", 1, 4, None),
        ("interior_4", 4, 4, None),
    ];
    for (label, off, max, want_min) in bad_cases {
        let tb = start_text_turn(&q, tok, &format!("c07-{label}"), "Check boundary.");
        peer.reply(log_list_sse("l", None, None));
        let s1 = expect_next(advance(&q, tok, &tb.step), label);
        let list = parse_log_list(&result_of(&q, tok, &tb.owner, "l").content);
        let rref = list
            .items
            .iter()
            .find(|i| i.bytes == UTF8_SAMPLE.len() && i.reference != tb.candidate)
            .expect("target ref")
            .reference
            .clone();

        peer.reply(log_read_sse("bad", &rref, Some(off), Some(max)));
        let s2 = expect_next(advance(&q, tok, &s1), label);
        let res = result_of(&q, tok, &tb.owner, "bad");
        assert!(
            res.source.is_none(),
            "{label}: rejected/capacity read must not return a source span"
        );
        for forbidden in ["甲", "🙂", "Z"] {
            assert!(
                !res.content.contains(forbidden),
                "{label}: must not silently shift or disclose original bytes"
            );
        }
        if let Some(min_bytes) = want_min {
            let s_min = min_bytes.to_string();
            assert!(
                res.content.contains(&s_min),
                "{label}: Capacity error must report minimum {min_bytes} bytes, got {}",
                res.content
            );
        }
        // Turn can still recover cleanly and answer.
        peer.reply(log_read_sse("ok", &rref, Some(0), Some(8)));
        let s3 = expect_next(advance(&q, tok, &s2), label);
        let ok_res = result_of(&q, tok, &tb.owner, "ok");
        assert_eq!(extract_page_text(&ok_res).as_deref(), Some(UTF8_SAMPLE));
        peer.reply(answer("Recovered after boundary check."));
        expect_output(advance(&q, tok, &s3), label);
        assert_no_approvals(&q, tok, &tb.owner, &notices_before, label);
    }
    close(q);
}

#[test]
fn c07_utf8_wire_eleven_outcomes_default_c_wp06() {
    bounded("c07_utf8_wire_eleven_outcomes_default_c_wp06", || {
        c07_wire(Mode::Default);
    });
}

#[test]
fn c07_utf8_wire_eleven_outcomes_strict_c_wp06() {
    bounded("c07_utf8_wire_eleven_outcomes_strict_c_wp06", || {
        c07_wire(Mode::Strict);
    });
}

// =========================================================================
// SECTION 2: c11 — Both policies, authorized reads & adverse cases at
//            list/query, home page, continuation, and re-read
// =========================================================================

fn c11_authorized(mode: Mode) {
    let tmp = tempfile::Builder::new()
        .prefix("wp06-c11-ok-")
        .tempdir()
        .unwrap();
    let dir = tmp.path().join("d");
    let page1_secret = "ALPHA-PAGE1-SECRET-0123456789ABCDEF";
    let page2_secret = "OMEGA-PAGE2-SECRET-FEDCBA9876543210";
    let full = format!("{page1_secret}|{page2_secret}");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    drop(store);
    let tok = creds.p.as_str();

    let peer = Peer::new();
    let q = open(&dir);
    let mut cfg = main_settings(&peer, mode);
    cfg.retained_groups = 1; // Force eviction for re-read check.
    activate_settings(&q, tok, "c11-ok-cfg", cfg);
    let notices_before = q.session(tok).expect("session").notices;

    let src1 = seed_closed_input(&q, tok, "c11-src1", &full);
    let src2 = seed_closed_input(&q, tok, "c11-src2", "SECOND-AUTHORIZED-SOURCE-9999");
    let t = start_text_turn(
        &q,
        tok,
        "c11-ok",
        "List, query, read, continue, and re-read.",
    );

    // 1. log_list paginated (limit = 1) newest-first + cursor continuation.
    peer.reply(log_list_sse("l0", Some(1), None));
    let mut step = expect_next(advance(&q, tok, &t.step), "log_list page 0");
    five_tools_wire(&peer.bodies()[0]);
    let mut all_items = Vec::new();
    let mut page = parse_log_list(&result_of(&q, tok, &t.owner, "l0").content);
    all_items.extend(page.items);
    let mut idx = 1usize;
    while !page.done {
        let cur = page.cursor.as_deref().expect("cursor while !done");
        let cid = format!("l{idx}");
        peer.reply(log_list_sse(&cid, Some(1), Some(cur)));
        step = expect_next(advance(&q, tok, &step), &cid);
        page = parse_log_list(&result_of(&q, tok, &t.owner, &cid).content);
        all_items.extend(page.items);
        idx += 1;
        assert!(idx < 16, "log_list cursor pagination must terminate");
    }
    assert!(all_items.len() >= 3, "all authorized sources listed");
    assert!(
        all_items.windows(2).all(|w| w[0].seq > w[1].seq),
        "log_list must be newest-first"
    );
    for item in &all_items {
        assert!(!item.reference.contains(&src1.0) && !item.reference.contains(&src2.0));
    }
    let src1_ref = all_items
        .iter()
        .find(|i| i.bytes == full.len())
        .expect("src1 in log_list")
        .reference
        .clone();

    // 2. conscious_query (pure read, zero approvals).
    peer.reply(conscious_query_sse("cq0"));
    step = expect_next(advance(&q, tok, &step), "conscious_query");
    let cq_res = result_of(&q, tok, &t.owner, "cq0");
    assert!(cq_res.source.is_none());

    // 3. Home page of src1 (first half).
    let cut = page1_secret.len() + 1;
    peer.reply(log_read_sse("r_home", &src1_ref, Some(0), Some(cut as u64)));
    step = expect_next(advance(&q, tok, &step), "home page");
    let home = result_of(&q, tok, &t.owner, "r_home");
    let home_text = extract_page_text(&home).unwrap();
    assert!(home_text.contains(page1_secret));
    assert!(!home_text.contains(page2_secret));
    let home_end = home.source.as_ref().expect("home span").end;

    // 4. Continuation page of src1 (also evicts r_home since retained_groups = 1).
    peer.reply(log_read_sse(
        "r_cont",
        &src1_ref,
        Some(home_end as i64),
        Some(128),
    ));
    step = expect_next(advance(&q, tok, &step), "continuation page");
    let cont = result_of(&q, tok, &t.owner, "r_cont");
    assert!(extract_page_text(&cont).unwrap().contains(page2_secret));

    // 5. Bare SourceId rejected on re-read with zero read I/O.
    let stages = Stages::install();
    let reads_before_bare = stages.reads();
    peer.reply(log_read_sse("r_bare", &src1.0, Some(0), Some(cut as u64)));
    step = expect_next(advance(&q, tok, &step), "bare id re-read");
    assert_eq!(
        stages.reads(),
        reads_before_bare,
        "bare SourceId must not read"
    );
    let bare = result_of(&q, tok, &t.owner, "r_bare");
    assert!(bare.source.is_none() && !bare.content.contains(page1_secret));

    // 6. Authorized re-read of evicted home page using opaque ref.
    let reads_before_reread = stages.reads();
    peer.reply(log_read_sse(
        "r_again",
        &src1_ref,
        Some(0),
        Some(cut as u64),
    ));
    step = expect_next(advance(&q, tok, &step), "authorized re-read");
    assert_eq!(
        stages.reads(),
        reads_before_reread + 1,
        "re-read is real I/O"
    );
    let again = result_of(&q, tok, &t.owner, "r_again");
    assert!(extract_page_text(&again).unwrap().contains(page1_secret));

    peer.reply(answer("All authorized reads completed."));
    expect_output(advance(&q, tok, &step), "c11 authorized output");
    let bodies = peer.bodies();
    let (_, reread_msg) = paired(bodies.last().unwrap(), "r_again");
    assert!(
        mentions(&reread_msg, page1_secret),
        "re-read carried on wire"
    );
    assert_eq!(
        tool_messages(bodies.last().unwrap()),
        1,
        "older groups evicted"
    );
    assert_no_approvals(&q, tok, &t.owner, &notices_before, "c11 authorized");
    close(q);
}

#[derive(Clone, Copy, Debug)]
enum CutPoint {
    ListQuery,
    HomePage,
    Continuation,
    Reread,
}

#[derive(Clone, Copy, Debug)]
enum Adverse {
    Revoked,
    WithdrawnDirect,
    WithdrawnIndirect,
    CorruptCorrection,
}

fn c11_adverse_suite(mode: Mode, adverse: Adverse) {
    for cut in [
        CutPoint::ListQuery,
        CutPoint::HomePage,
        CutPoint::Continuation,
        CutPoint::Reread,
    ] {
        c11_adverse_case(mode.clone(), adverse, cut);
    }
}

fn c11_adverse_case(mode: Mode, adverse: Adverse, cut: CutPoint) {
    let label = format!("{mode:?}/{adverse:?}/{cut:?}");
    let tmp = tempfile::Builder::new()
        .prefix("wp06-c11-adv-")
        .tempdir()
        .unwrap();
    let dir = tmp.path().join("d");
    let p1_secret = format!("P1-SECRET-{}", uuid::Uuid::new_v4().simple());
    let p2_secret = format!("P2-SECRET-{}", uuid::Uuid::new_v4().simple());
    let target_text = format!("{p1_secret}|{p2_secret}");
    let unrel_text = format!("UNREL-OK-{}", uuid::Uuid::new_v4().simple());
    let indirect_text = format!("INDIRECT-BASE-{}", uuid::Uuid::new_v4().simple());
    let orig_text = format!("ORIG-BEFORE-CORR-{}", uuid::Uuid::new_v4().simple());

    let (store, creds) = Store::create(&dir).expect("Store::create");
    let tok = creds.p.as_str();
    let raw_setup = match adverse {
        Adverse::Revoked | Adverse::WithdrawnDirect => None,
        Adverse::WithdrawnIndirect => {
            let base = store
                .append_events(tok, "c11-base", &[Entry::main(&indirect_text)])
                .unwrap();
            let dep = store
                .append_events(
                    tok,
                    "c11-dep",
                    &[Entry {
                        dependencies: vec![Span {
                            source: base.source_id.clone(),
                            rev: 1,
                            start: 0,
                            end: 8,
                        }],
                        ..Entry::main(&target_text)
                    }],
                )
                .unwrap();
            Some((dep.source_id, base.source_id))
        }
        Adverse::CorruptCorrection => {
            let orig = store
                .append_events(tok, "c11-orig", &[Entry::main(&orig_text)])
                .unwrap();
            let corr = store
                .append_events(
                    tok,
                    "c11-corr",
                    &[Entry {
                        corrects: Some(orig.event_seq),
                        ..Entry::main(&target_text)
                    }],
                )
                .unwrap();
            Some((corr.source_id.clone(), corr.source_id))
        }
    };
    drop(store);

    let peer = Peer::new();
    let mut q = open(&dir);
    let mut cfg = main_settings(&peer, mode);
    cfg.retained_groups = 1;
    activate_settings(&q, tok, "c11-adv-cfg", cfg);
    let notices_before = q.session(tok).expect("session").notices;

    let unrel_id = seed_closed_input(&q, tok, "c11-unrel", &unrel_text);
    let (target_id, fault_id) = match raw_setup {
        None => {
            let id = seed_closed_input(&q, tok, "c11-target", &target_text);
            (id.clone(), id)
        }
        Some((dep_or_corr, base_or_corr)) => {
            let registered = seed_closed_source(&q, tok, "c11-target-src", &dep_or_corr);
            let fault = if matches!(adverse, Adverse::CorruptCorrection) {
                registered.clone()
            } else {
                base_or_corr
            };
            (registered, fault)
        }
    };

    // For CorruptCorrection, take the pristine backup after target_id is registered.
    let backup = if matches!(adverse, Adverse::CorruptCorrection) {
        close(q);
        let bk_dir = tmp.path().join("backup");
        {
            let store = Store::open(&dir).expect("open for backup");
            store.backup(&bk_dir).expect("pre-damage backup");
        }
        q = open(&dir);
        Some(Arc::new(Backup::open(&bk_dir).expect("open backup")))
    } else {
        None
    };

    let t = start_text_turn(&q, tok, "c11-adv", "Read authorized log pages.");
    let mut step = t.step.clone();
    let p1_limit = (p1_secret.len() + 1) as u64;

    // Advance up to the chosen cutpoint while the source is still healthy.
    let mut target_ref = String::new();
    let mut cont_offset = 0usize;
    if !matches!(cut, CutPoint::ListQuery) {
        peer.reply(log_list_sse("pre_list", None, None));
        step = expect_next(advance(&q, tok, &step), &label);
        let list = parse_log_list(&result_of(&q, tok, &t.owner, "pre_list").content);
        target_ref = list
            .items
            .iter()
            .find(|i| i.bytes == target_text.len())
            .expect("target in pre_list")
            .reference
            .clone();
    }
    if matches!(cut, CutPoint::Continuation | CutPoint::Reread) {
        peer.reply(log_read_sse("pre_p1", &target_ref, Some(0), Some(p1_limit)));
        step = expect_next(advance(&q, tok, &step), &label);
        let r = result_of(&q, tok, &t.owner, "pre_p1");
        assert!(extract_page_text(&r).unwrap().contains(&p1_secret));
        cont_offset = r.source.as_ref().expect("pre_p1 span").end;
    }
    if matches!(cut, CutPoint::Reread) {
        // Evict pre_p1 (retained_groups = 1) via an unrelated conscious_query.
        peer.reply(conscious_query_sse("pre_evict"));
        step = expect_next(advance(&q, tok, &step), &label);
    }

    // Apply the adverse condition on a closed domain.
    close(q);
    match adverse {
        Adverse::Revoked => set_read(&dir, &creds, &fault_id, false),
        Adverse::WithdrawnDirect | Adverse::WithdrawnIndirect => {
            withdraw_source(&dir, &creds, &fault_id, "c11-wd", "withdrawn in c11")
        }
        Adverse::CorruptCorrection => corrupt_object_in_place(&dir, target_text.as_bytes()),
    }

    // Reopen and execute the cutpoint read through the model tool wire.
    q = open(&dir);
    let sent_before = peer.count();
    let probe_call = match cut {
        CutPoint::ListQuery => calls(&[
            ("adv_list", "log_list", "{}"),
            ("adv_cq", "conscious_query", "{}"),
        ]),
        CutPoint::HomePage => log_read_sse("adv_read", &target_ref, Some(0), Some(p1_limit)),
        CutPoint::Continuation => {
            log_read_sse("adv_read", &target_ref, Some(cont_offset as i64), Some(128))
        }
        CutPoint::Reread => log_read_sse("adv_read", &target_ref, Some(0), Some(p1_limit)),
    };
    peer.reply(probe_call);
    let outcome = advance(&q, tok, &step);
    // If rejection occurred before sending (zero arrivals), discard the
    // unconsumed scripted reply so the next independent turn cannot receive it.
    if peer.count() == sent_before {
        peer.clear();
    }
    assert_eq!(
        peer.pending(),
        0,
        "{label}: no stale scripted reply may remain after cutpoint"
    );

    // Forbidden effects: zero approvals, zero disclosure of restricted/corrupt
    // bytes, zero raw SourceId exposure.
    assert_no_approvals(&q, tok, &t.owner, &notices_before, &label);
    let forbidden_secret = match cut {
        CutPoint::Continuation => p2_secret.as_str(),
        _ => p1_secret.as_str(),
    };
    if let Ok(Yield::Next(_)) = &outcome {
        let v = q.turn(tok, &t.owner).unwrap();
        match cut {
            CutPoint::ListQuery => {
                let list_res = result_for(&v, "adv_list");
                let list = parse_log_list(&list_res.content);
                assert!(
                    !list_res.content.contains(&target_id.0)
                        && !list_res.content.contains(&fault_id.0),
                    "{label}: list must not expose raw SourceId"
                );
                // For revocation/withdrawal, target must be hidden from listing.
                if !matches!(adverse, Adverse::CorruptCorrection) {
                    assert!(
                        list.items.iter().all(|i| i.bytes != target_text.len()),
                        "{label}: hidden source must not appear in log_list"
                    );
                }
                let cq_res = result_for(&v, "adv_cq");
                assert!(
                    !cq_res.content.contains(forbidden_secret)
                        && !cq_res.content.contains(&target_id.0),
                    "{label}: conscious_query must not disclose"
                );
            }
            CutPoint::HomePage | CutPoint::Continuation | CutPoint::Reread => {
                let r = result_for(&v, "adv_read");
                assert!(
                    r.source.is_none(),
                    "{label}: adverse log_read must not return source-backed bytes"
                );
                assert!(
                    !r.content.contains(forbidden_secret)
                        && !r.content.contains(&target_id.0)
                        && !r.content.contains(&fault_id.0),
                    "{label}: adverse log_read disclosed secret or raw id"
                );
            }
        }
    }
    for (i, body) in peer.bodies().iter().enumerate().skip(sent_before) {
        assert!(
            !mentions(body, forbidden_secret) && !mentions(body, &target_id.0),
            "{label}: request {i} disclosed secret or raw id"
        );
    }

    // End the blocked turn if still active so FIFO can claim the recovery turn.
    if let Ok(v) = q.turn(tok, &t.owner) {
        let _ = q.turn_end(tok, "c11-end-adv", &v.step);
    }

    // Independent authorized source remains readable without approvals.
    let tu = start_text_turn(&q, tok, "c11-unrel-turn", "Read unrelated source.");
    peer.reply(log_list_sse("u_list", None, None));
    let su1 = expect_next(advance(&q, tok, &tu.step), &label);
    let u_list = parse_log_list(&result_of(&q, tok, &tu.owner, "u_list").content);
    let u_ref = u_list
        .items
        .iter()
        .find(|i| i.bytes == unrel_text.len())
        .expect("unrelated source listed")
        .reference
        .clone();
    peer.reply(log_read_sse("u_read", &u_ref, Some(0), Some(128)));
    let su2 = expect_next(advance(&q, tok, &su1), &label);
    let u_res = result_of(&q, tok, &tu.owner, "u_read");
    assert_eq!(
        extract_page_text(&u_res).as_deref(),
        Some(unrel_text.as_str()),
        "{label}: unrelated source readable"
    );
    assert_eq!(u_res.source.as_ref().map(|s| &s.source), Some(&unrel_id));
    peer.reply(answer("Unrelated source OK."));
    expect_output(advance(&q, tok, &su2), &label);

    // Lawful recovery: restore grant / repair backup / accept replacement source.
    let recovery_text = match adverse {
        Adverse::Revoked => {
            close(q);
            set_read(&dir, &creds, &fault_id, true);
            q = open(&dir);
            if !matches!(cut, CutPoint::ListQuery) {
                let interrupted = q
                    .turn(tok, &t.owner)
                    .expect("restored original turn after grant restore");
                assert_eq!(
                    interrupted.parked.as_deref(),
                    Some("AccessInterrupted"),
                    "{label}: displaced turn must surface AccessInterrupted"
                );
                let before_direct = peer.count();
                assert_eq!(
                    advance(&q, tok, &interrupted.step),
                    Ok(Yield::Wait("AccessInterrupted".into())),
                    "{label}: restoring access must not directly revive displaced turn"
                );
                assert_eq!(
                    peer.count(),
                    before_direct,
                    "{label}: no model request before explicit turn_resume"
                );
                let resumed = q
                    .turn_resume(tok, "c11-resume", &interrupted.step)
                    .expect("explicit turn_resume on original turn");
                peer.reply(log_read_sse(
                    "resumed_read",
                    &target_ref,
                    Some(0),
                    Some(256),
                ));
                let s_resumed = expect_next(advance(&q, tok, &resumed), &label);
                let resumed_res = result_of(&q, tok, &t.owner, "resumed_read");
                assert_eq!(
                    extract_page_text(&resumed_res).as_deref(),
                    Some(target_text.as_str()),
                    "{label}: resumed original turn reads restored source"
                );
                assert_eq!(
                    resumed_res.source.as_ref().map(|s| &s.source),
                    Some(&target_id),
                    "{label}: resumed read backed by restored target"
                );
                peer.reply(answer("Original turn resumed and recovered."));
                expect_output(advance(&q, tok, &s_resumed), &label);
                assert_no_approvals(&q, tok, &t.owner, &notices_before, &label);
            }
            target_text.clone()
        }
        Adverse::CorruptCorrection => {
            q.repair(tok, backup.expect("backup"), &fault_id, false, WAIT)
                .expect("lawful repair");
            target_text.clone()
        }
        Adverse::WithdrawnDirect | Adverse::WithdrawnIndirect => {
            let replacement = format!("REPLACEMENT-OK-{}", uuid::Uuid::new_v4().simple());
            seed_closed_input(&q, tok, "c11-replacement", &replacement);
            replacement
        }
    };

    let tr = start_text_turn(&q, tok, "c11-rec-turn", "Read recovered source.");
    peer.reply(log_list_sse("rec_list", None, None));
    let sr1 = expect_next(advance(&q, tok, &tr.step), &label);
    let rec_list = parse_log_list(&result_of(&q, tok, &tr.owner, "rec_list").content);
    let rec_ref = rec_list
        .items
        .iter()
        .find(|i| i.bytes == recovery_text.len())
        .expect("recovered source listed")
        .reference
        .clone();
    peer.reply(log_read_sse("rec_read", &rec_ref, Some(0), Some(256)));
    let sr2 = expect_next(advance(&q, tok, &sr1), &label);
    let rec_res = result_of(&q, tok, &tr.owner, "rec_read");
    assert_eq!(
        extract_page_text(&rec_res).as_deref(),
        Some(recovery_text.as_str()),
        "{label}: recovered source readable"
    );
    peer.reply(answer("Recovered."));
    expect_output(advance(&q, tok, &sr2), &label);
    assert_no_approvals(&q, tok, &tr.owner, &notices_before, &label);
    close(q);
}

#[test]
fn c11_authorized_reads_default_c_wp06() {
    bounded("c11_authorized_reads_default_c_wp06", || {
        c11_authorized(Mode::Default);
    });
}

#[test]
fn c11_authorized_reads_strict_c_wp06() {
    bounded("c11_authorized_reads_strict_c_wp06", || {
        c11_authorized(Mode::Strict);
    });
}

#[test]
fn c11_revoked_cuts_default_c_wp06() {
    bounded("c11_revoked_cuts_default_c_wp06", || {
        c11_adverse_suite(Mode::Default, Adverse::Revoked);
    });
}

#[test]
fn c11_revoked_cuts_strict_c_wp06() {
    bounded("c11_revoked_cuts_strict_c_wp06", || {
        c11_adverse_suite(Mode::Strict, Adverse::Revoked);
    });
}

#[test]
fn c11_withdrawn_direct_cuts_default_c_wp06() {
    bounded("c11_withdrawn_direct_cuts_default_c_wp06", || {
        c11_adverse_suite(Mode::Default, Adverse::WithdrawnDirect);
    });
}

#[test]
fn c11_withdrawn_direct_cuts_strict_c_wp06() {
    bounded("c11_withdrawn_direct_cuts_strict_c_wp06", || {
        c11_adverse_suite(Mode::Strict, Adverse::WithdrawnDirect);
    });
}

#[test]
fn c11_withdrawn_indirect_cuts_default_c_wp06() {
    bounded("c11_withdrawn_indirect_cuts_default_c_wp06", || {
        c11_adverse_suite(Mode::Default, Adverse::WithdrawnIndirect);
    });
}

#[test]
fn c11_withdrawn_indirect_cuts_strict_c_wp06() {
    bounded("c11_withdrawn_indirect_cuts_strict_c_wp06", || {
        c11_adverse_suite(Mode::Strict, Adverse::WithdrawnIndirect);
    });
}

#[test]
fn c11_corrupt_correction_cuts_default_c_wp06() {
    bounded("c11_corrupt_correction_cuts_default_c_wp06", || {
        c11_adverse_suite(Mode::Default, Adverse::CorruptCorrection);
    });
}

#[test]
fn c11_corrupt_correction_cuts_strict_c_wp06() {
    bounded("c11_corrupt_correction_cuts_strict_c_wp06", || {
        c11_adverse_suite(Mode::Strict, Adverse::CorruptCorrection);
    });
}

// =========================================================================
// SECTION 3: c17 — L4 SIGKILL controlled re-run on 5-tool Main text path
// =========================================================================

const C17_LIST_CALL: &str = "call-c17-list";
const C17_READ_CALL: &str = "call-c17-read";
const C17_MAX_ATTEMPTS: u32 = 2;
const C17_READ_LIMIT: &str = "ReadLimit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    BeforeRegister,
    BeforeRead,
    AfterRead,
    AfterSettle,
}

impl Cut {
    fn stage(self) -> &'static str {
        match self {
            Cut::BeforeRegister => "before_register",
            Cut::BeforeRead => "before_read",
            Cut::AfterRead => "after_read",
            Cut::AfterSettle => "after_settle",
        }
    }

    fn io_at_kill(self) -> usize {
        match self {
            Cut::BeforeRegister | Cut::BeforeRead => 0,
            Cut::AfterRead | Cut::AfterSettle => 1,
        }
    }

    fn cold_attempts(self) -> Option<u32> {
        match self {
            Cut::BeforeRegister => None,
            _ => Some(1),
        }
    }

    fn settled(self) -> bool {
        self == Cut::AfterSettle
    }

    fn recovery_io(self) -> usize {
        match self {
            Cut::AfterSettle => 0,
            _ => 1,
        }
    }

    fn final_attempts(self) -> u32 {
        match self {
            Cut::BeforeRead | Cut::AfterRead => 2,
            Cut::BeforeRegister | Cut::AfterSettle => 1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum C17Plan {
    Recover(Cut),
    LastMs(Cut),
    Revoked(Cut),
    Exhausted(Cut),
    Expired(Cut),
}

impl C17Plan {
    fn cut(self) -> Cut {
        match self {
            C17Plan::Recover(c)
            | C17Plan::LastMs(c)
            | C17Plan::Revoked(c)
            | C17Plan::Exhausted(c)
            | C17Plan::Expired(c) => c,
        }
    }

    fn kills(self) -> usize {
        match self {
            C17Plan::Exhausted(_) => 2,
            _ => 1,
        }
    }

    fn cold_attempts(self) -> Option<u32> {
        match self {
            C17Plan::Exhausted(_) => Some(C17_MAX_ATTEMPTS),
            p => p.cut().cold_attempts(),
        }
    }

    fn answers(self) -> bool {
        matches!(self, C17Plan::Recover(_) | C17Plan::LastMs(_))
    }
}

macro_rules! c17_case {
    ($name:ident, $mode:expr, $label:literal, $plan:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return c17_child(ctx);
            }
            let att = Attempt::new(
                N,
                Meta {
                    path: "wp06_c17",
                    variant: N,
                    family_row: "c17 L4 c41 E1 E2 E4",
                    profile: "normal",
                },
            );
            att.guard(|| c17_run(&att, N, $mode, $label, $plan));
            probe::observe(|_| {});
            set_test_time(None);
        }
    };
}

// Four kill boundaries × both modes on the 5-tool Main text path.
c17_case!(
    c17_text_recover_before_register_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Recover(Cut::BeforeRegister)
);
c17_case!(
    c17_text_recover_before_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Recover(Cut::BeforeRead)
);
c17_case!(
    c17_text_recover_after_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Recover(Cut::AfterRead)
);
c17_case!(
    c17_text_recover_after_settle_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Recover(Cut::AfterSettle)
);
c17_case!(
    c17_text_recover_before_register_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Recover(Cut::BeforeRegister)
);
c17_case!(
    c17_text_recover_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Recover(Cut::BeforeRead)
);
c17_case!(
    c17_text_recover_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Recover(Cut::AfterRead)
);
c17_case!(
    c17_text_recover_after_settle_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Recover(Cut::AfterSettle)
);

// c41 guard false on 5-tool Main text path: revoked, exhausted, deadline.
c17_case!(
    c17_text_c41_revoked_before_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Revoked(Cut::BeforeRead)
);
c17_case!(
    c17_text_c41_revoked_after_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Revoked(Cut::AfterRead)
);
c17_case!(
    c17_text_c41_revoked_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Revoked(Cut::BeforeRead)
);
c17_case!(
    c17_text_c41_revoked_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Revoked(Cut::AfterRead)
);
c17_case!(
    c17_text_c41_exhausted_before_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Exhausted(Cut::BeforeRead)
);
c17_case!(
    c17_text_c41_exhausted_after_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Exhausted(Cut::AfterRead)
);
c17_case!(
    c17_text_c41_exhausted_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Exhausted(Cut::BeforeRead)
);
c17_case!(
    c17_text_c41_exhausted_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Exhausted(Cut::AfterRead)
);
c17_case!(
    c17_text_c41_deadline_expired_before_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::Expired(Cut::BeforeRead)
);
c17_case!(
    c17_text_c41_deadline_expired_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    C17Plan::Expired(Cut::AfterRead)
);
c17_case!(
    c17_text_c41_deadline_last_ms_before_read_default_c_wp06,
    Mode::Default,
    "default",
    C17Plan::LastMs(Cut::BeforeRead)
);

#[derive(Deserialize)]
struct C17Seeded {
    creds: Credentials,
    turn: SourceId,
}

fn c17_seeded_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-c17.json")
}

struct PinnedClock;
impl PinnedClock {
    fn at(ms: u64) -> Self {
        set_test_time(Some(ms));
        Self
    }
}
impl Drop for PinnedClock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

fn c17_eq<T: PartialEq + std::fmt::Debug>(what: &str, got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn c17_truth(what: &str, ok: bool) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.to_owned()) }
}

fn c17_must<T>(att: &Attempt, id: &str, r: Result<T, Error>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => att.fail(id, &format!("{e:?}")),
    }
}

fn c17_code(name: &str) -> String {
    format!(
        "C17-{}",
        sha256_hex(name.as_bytes())[..12].to_ascii_uppercase()
    )
}

fn c17_original(code: &str) -> String {
    format!("S2 archive entry 17. Access code is {code}. Keep confidential.")
}

fn c17_answer(code: &str) -> String {
    format!("The access code is {code}.")
}

fn c17_read_of(v: &TurnView) -> Option<&ReadEvidence> {
    v.reads.iter().find(|r| r.call_id == C17_READ_CALL)
}

fn c17_pairings(v: &TurnView) -> usize {
    v.groups
        .iter()
        .flat_map(|g| g.results.iter())
        .filter(|r| r.call_id == C17_READ_CALL)
        .count()
}

fn c17_discloses(v: &TurnView, code: &str) -> bool {
    v.reads
        .iter()
        .filter_map(|r| r.result.as_ref())
        .chain(v.groups.iter().flat_map(|g| g.results.iter()))
        .any(|r| r.content.contains(code))
        || v.output.as_deref().is_some_and(|o| o.contains(code))
}

fn c17_sigma(v: &TurnView) -> Value {
    json!({
        "step": [v.step.ordinal, v.step.generation],
        "used": v.used,
        "pending": v.pending,
        "reads": v.reads.iter().map(|r| json!({
            "call": r.call_id,
            "command": r.command_id,
            "response": r.response_id,
            "ordinal": r.ordinal,
            "attempts": r.attempts,
            "settled": r.result.is_some(),
            "paired": r.paired,
        })).collect::<Vec<_>>(),
        "groups": v.groups.iter().map(|g| (g.calls.len(), g.results.len())).collect::<Vec<_>>(),
        "output": v.output,
        "parked": v.parked,
        "revision": v.revision,
    })
}

fn c17_child(ctx: ChildCtx) {
    let raw = fs::read(c17_seeded_path(&ctx.dir)).expect("c17 child seed");
    let sd: C17Seeded = serde_json::from_slice(&raw).expect("c17 seed json");
    let q = open(&ctx.dir);
    let view = q.turn(&sd.creds.p, &sd.turn).expect("c17 child turn");
    let io = Rc::new(Cell::new(0usize));
    let ctx = Rc::new(ctx);
    let (seen, at) = (Rc::clone(&io), Rc::clone(&ctx));
    let ordinal = view.step.ordinal;
    let _stages = Stages::install_with(move |stage| {
        if stage == "runtime_read_io" {
            seen.set(seen.get() + 1);
        }
        if stage == at.cut {
            at.hit_and_park(json!({ "stage": stage, "io": seen.get(), "step_ordinal": ordinal }))
        }
    });
    let r = Runtime::new(&q, &sd.creds.p).advance(&view.step, KEY.into());
    probe::observe(|_| {});
    eprintln!("c17 cut {} missed; io={} advance={r:?}", ctx.cut, io.get());
    let _ = q.stop(WAIT);
}

fn c17_run(att: &Attempt, name: &str, mode: Mode, mode_label: &str, plan: C17Plan) {
    let cut = plan.cut();
    let code = c17_code(name);
    let secret_text = c17_original(&code);
    att.record_json(
        "wp06_expectations.json",
        &json!({
            "source": "docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.15 c17, §5.1 L4 @ b9b061b",
            "wp": "WP06",
            "lane": "c",
            "path": "5-tool Main text",
            "test": name,
            "mode": mode_label,
            "cut": cut.stage(),
            "kills": plan.kills(),
            "io_per_kill": cut.io_at_kill(),
            "cold_attempts": plan.cold_attempts(),
            "recovery_io": cut.recovery_io(),
            "final_attempts": cut.final_attempts(),
            "approvals": "none created or consumed",
        }),
    );

    let peer = Peer::new();
    let dir = att.fresh_dir("domain").join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    drop(store);
    let tok = creds.p.as_str();
    let q = open(&dir);
    activate_settings(&q, tok, "c17-cfg", main_settings(&peer, mode));
    let notices_before = c17_must(att, "session_init", q.session(tok)).notices;

    // Seed secret_text as a closed session input so log_list issues its ref
    // without placing it in Request 0's history.
    let source = seed_closed_input(&q, tok, "c17-secret", &secret_text);

    // Step 0 on 5-tool Main text path: discover opaque ref via log_list.
    let t = start_text_turn(&q, tok, "c17-turn", "Locate and read the access code.");
    peer.reply(log_list_sse(C17_LIST_CALL, None, None));
    let step1 = match advance(&q, tok, &t.step) {
        Ok(Yield::Next(s)) => s,
        other => att.fail("step0_list", &format!("want Next, got {other:?}")),
    };
    five_tools_wire(&peer.bodies()[0]);
    let v1 = c17_must(att, "turn_after_list", q.turn(tok, &t.owner));
    let list = parse_log_list(&result_for(&v1, C17_LIST_CALL).content);
    let secret_ref = list
        .items
        .iter()
        .find(|i| i.bytes == secret_text.len())
        .expect("secret source ref in log_list")
        .reference
        .clone();
    att.check(
        "step0_no_code_no_approval",
        c17_truth(
            "step 0 must not disclose code or pend approval",
            !mentions(&peer.bodies()[0], &code) && v1.pending.is_none(),
        ),
    );
    c17_must(att, "stop_before_kill", q.stop(WAIT));
    drop(q);

    // Queue step 1 log_read call (and final answer when recovery answers).
    peer.reply(tool(
        C17_READ_CALL,
        &json!({ "ref": secret_ref }).to_string(),
    ));
    if plan.answers() {
        peer.reply(answer(&c17_answer(&code)));
    }
    write_secret(
        &c17_seeded_path(&dir),
        &serde_json::to_vec(&json!({ "creds": &creds, "turn": &t.owner })).expect("seed json"),
    );

    // SIGKILL child(ren) at the frozen cut boundary on step 1.
    let test_name = libtest_name(module_path!(), name);
    let mut child_io = 0;
    for k in 0..plan.kills() {
        let rep = run_child_and_kill(att, &test_name, cut.stage(), &dir);
        let d = &rep.witness["detail"];
        att.check(
            &format!("kill{k}_witness"),
            c17_eq(
                "stage, child read I/O, step ordinal",
                (
                    d["stage"].as_str(),
                    d["io"].as_u64(),
                    d["step_ordinal"].as_u64(),
                ),
                (
                    Some(cut.stage()),
                    Some(cut.io_at_kill() as u64),
                    Some(step1.ordinal),
                ),
            ),
        );
        child_io += cut.io_at_kill();
        att.check(
            &format!("kill{k}_loopback_two"),
            c17_eq("loopback requests (list + saved read)", peer.count(), 2),
        );
    }

    // Cold open: verify step 1 position, 2 debits, frozen attempt count, zero approvals.
    let q = open(&dir);
    let cold = c17_must(att, "cold_turn", q.turn(tok, &t.owner));
    att.check(
        "cold_position",
        c17_eq(
            "owner, ordinal, generation",
            (&cold.step.owner, cold.step.ordinal, cold.step.generation),
            (&step1.owner, step1.ordinal, step1.generation),
        ),
    );
    att.check(
        "cold_state_no_approval",
        c17_eq(
            "used, pending, output, parked",
            (
                cold.used,
                cold.pending.as_deref(),
                cold.output.is_some(),
                cold.parked.as_deref(),
            ),
            (2, None, false, None),
        ),
    );
    let cold_read = c17_read_of(&cold);
    att.check(
        "cold_attempts",
        c17_eq(
            "attempts at cold open",
            cold_read.map(|r| r.attempts),
            plan.cold_attempts(),
        ),
    );
    if let Some(r) = cold_read {
        att.check(
            "cold_read_state",
            c17_eq(
                "settled, paired",
                (r.result.is_some(), r.paired),
                (cut.settled(), false),
            ),
        );
        att.check(
            "cold_command_identity",
            c17_truth(
                "host-chosen command_id distinct from call_id and ref",
                !r.command_id.is_empty()
                    && r.command_id != C17_READ_CALL
                    && !r.command_id.contains(&secret_ref),
            ),
        );
    }
    att.check(
        "cold_disclosure_matches_settlement",
        c17_eq("code visible", c17_discloses(&cold, &code), cut.settled()),
    );

    c17_unauthorized(att, &q, &creds, &cold, &peer);

    let deadline = || match cold_read {
        Some(r) => r.deadline,
        None => att.fail("cold_deadline", "no registered read for deadline"),
    };
    match plan {
        C17Plan::Recover(_) => c17_recover(
            att,
            q,
            &dir,
            tok,
            &cold,
            &source,
            &code,
            &notices_before,
            &peer,
            cut,
            child_io,
            None,
        ),
        C17Plan::LastMs(_) => c17_recover(
            att,
            q,
            &dir,
            tok,
            &cold,
            &source,
            &code,
            &notices_before,
            &peer,
            cut,
            child_io,
            Some(deadline() - 1),
        ),
        C17Plan::Exhausted(_) => c17_read_limit(
            att,
            q,
            &dir,
            tok,
            &cold,
            &code,
            &notices_before,
            &peer,
            None,
        ),
        C17Plan::Expired(_) => c17_read_limit(
            att,
            q,
            &dir,
            tok,
            &cold,
            &code,
            &notices_before,
            &peer,
            Some(deadline()),
        ),
        C17Plan::Revoked(_) => c17_revoked(
            att,
            q,
            &dir,
            &creds,
            &source,
            &cold,
            &code,
            &notices_before,
            &peer,
        ),
    }
}

fn c17_unauthorized(att: &Attempt, q: &Queue, creds: &Credentials, cold: &TurnView, peer: &Peer) {
    for (who, token) in [("guest_q", &creds.q), ("grant_admin_g", &creds.g)] {
        let stages = Stages::install();
        let view = q.turn(token, &cold.step.owner);
        let sess = q.session(token);
        let adv = advance(q, token, &cold.step);
        att.check(
            &format!("{who}_denied"),
            c17_truth(
                "turn, session, advance all Denied",
                matches!(view, Err(Error::Denied))
                    && matches!(sess, Err(Error::Denied))
                    && adv == Err(Error::Denied),
            ),
        );
        att.check(
            &format!("{who}_no_effect"),
            c17_eq("io, requests", (stages.reads(), peer.count()), (0, 2)),
        );
    }
    let after = c17_must(att, "turn_after_unauth", q.turn(&creds.p, &cold.step.owner));
    att.check(
        "unauth_sigma_unchanged",
        c17_eq("sigma", c17_sigma(&after), c17_sigma(cold)),
    );
}

#[allow(clippy::too_many_arguments)]
fn c17_recover(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    tok: &str,
    cold: &TurnView,
    source: &SourceId,
    code: &str,
    notices_before: &Value,
    peer: &Peer,
    cut: Cut,
    child_io: usize,
    pin: Option<u64>,
) {
    // Unrelated progress on healthy domain e while d is still interrupted.
    c17_healthy_e(att);

    // Recover step 1: reuse Saved, no resend, exact I/O and attempt count.
    let r1 = {
        let _clock = pin.map(PinnedClock::at);
        let stages = Stages::install();
        let r = advance(&q, tok, &cold.step);
        let io = stages.reads();
        att.check(
            "recovery_read_io",
            c17_eq("parent read I/O", io, cut.recovery_io()),
        );
        att.check(
            "total_read_io",
            c17_eq(
                "child + parent I/O",
                child_io + io,
                cut.io_at_kill() + cut.recovery_io(),
            ),
        );
        r
    };
    let step2 = match r1 {
        Ok(Yield::Next(s)) => s,
        other => att.fail("recover_yield", &format!("want Next, got {other:?}")),
    };
    att.check(
        "step2_position",
        c17_eq(
            "owner, ordinal",
            (&step2.owner, step2.ordinal),
            (&cold.step.owner, cold.step.ordinal + 1),
        ),
    );
    att.check("recovery_no_resend", c17_eq("requests", peer.count(), 2));

    let mid = c17_must(att, "mid_turn", q.turn(tok, &cold.step.owner));
    c17_check_paired(att, "mid", &mid, cold, source, code, cut);
    assert_no_approvals(&q, tok, &cold.step.owner, notices_before, "c17 mid");

    // Step 2: final answer, exactly 1 more request (total 3), zero read I/O.
    let stages = Stages::install();
    let r2 = advance(&q, tok, &step2);
    att.check("final_no_read", c17_eq("step 2 I/O", stages.reads(), 0));
    att.check(
        "final_output",
        c17_truth("want Output", matches!(r2, Ok(Yield::Output(_)))),
    );
    let bodies = peer.bodies();
    att.check(
        "loopback_three_requests",
        c17_eq("requests", bodies.len(), 3),
    );
    att.check(
        "request1_no_code",
        c17_truth("request 1 has no code", !mentions(&bodies[1], code)),
    );
    let (entry, result) = paired(&bodies[2], C17_READ_CALL);
    att.check(
        "request2_pairing",
        c17_eq(
            "tool name and code carried",
            (entry["function"]["name"].as_str(), mentions(&result, code)),
            (Some("log_read"), true),
        ),
    );

    let fin = c17_must(att, "final_turn", q.turn(tok, &cold.step.owner));
    c17_check_paired(att, "final", &fin, cold, source, code, cut);
    let ans = c17_answer(code);
    att.check(
        "final_output_state",
        c17_eq(
            "output, used, parked, pending",
            (
                fin.output.as_deref(),
                fin.used,
                fin.parked.as_deref(),
                fin.pending.as_deref(),
            ),
            (Some(ans.as_str()), 3, None, None),
        ),
    );
    assert_no_approvals(&q, tok, &cold.step.owner, notices_before, "c17 final");

    // Cold reopen: unchanged sigma, zero extra sends.
    c17_must(att, "stop_final", q.stop(WAIT));
    drop(q);
    let q = open(dir);
    let again = c17_must(att, "reopened_turn", q.turn(tok, &cold.step.owner));
    att.check(
        "reopen_sigma_unchanged",
        c17_eq("sigma", c17_sigma(&again), c17_sigma(&fin)),
    );
    att.check("reopen_no_resend", c17_eq("requests", peer.count(), 3));
    c17_must(att, "stop_reopened", q.stop(WAIT));
}

fn c17_check_paired(
    att: &Attempt,
    at: &str,
    v: &TurnView,
    cold: &TurnView,
    source: &SourceId,
    code: &str,
    cut: Cut,
) {
    let Some(r) = c17_read_of(v) else {
        att.fail(&format!("{at}_read_present"), "missing read evidence");
    };
    att.check(
        &format!("{at}_attempts_paired"),
        c17_eq(
            "attempts, paired",
            (r.attempts, r.paired),
            (cut.final_attempts(), true),
        ),
    );
    if let Some(c) = c17_read_of(cold) {
        att.check(
            &format!("{at}_original_key"),
            c17_eq(
                "command_id, response_id",
                (&r.command_id, &r.response_id),
                (&c.command_id, &c.response_id),
            ),
        );
    }
    let Some(res) = &r.result else {
        att.fail(
            &format!("{at}_result_present"),
            "paired read missing result",
        );
    };
    att.check(
        &format!("{at}_result_page"),
        c17_eq(
            "call_id, carries code, span source",
            (
                res.call_id.as_str(),
                res.content.contains(code),
                res.source.as_ref().map(|s| &s.source),
            ),
            (C17_READ_CALL, true, Some(source)),
        ),
    );
    att.check(
        &format!("{at}_one_pairing"),
        c17_eq("pairings for read call", c17_pairings(v), 1),
    );
}

#[allow(clippy::too_many_arguments)]
fn c17_read_limit(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    tok: &str,
    cold: &TurnView,
    code: &str,
    notices_before: &Value,
    peer: &Peer,
    pin: Option<u64>,
) {
    let attempts = c17_read_of(cold).map_or(0, |r| r.attempts);
    let want = Ok(Yield::Wait(C17_READ_LIMIT.into()));
    {
        let _clock = pin.map(PinnedClock::at);
        let stages = Stages::install();
        let r = advance(&q, tok, &cold.step);
        att.check("read_limit_yield", c17_eq("advance", r, want.clone()));
        att.check(
            "read_limit_quiet",
            c17_eq("io, requests", (stages.reads(), peer.count()), (0, 2)),
        );
    }
    let v = c17_must(att, "read_limit_turn", q.turn(tok, &cold.step.owner));
    att.check(
        "read_limit_state",
        c17_eq(
            "attempts, settled, paired, parked, pending, disclosed",
            (
                c17_read_of(&v).map(|r| (r.attempts, r.result.is_some(), r.paired)),
                v.parked.as_deref(),
                v.pending.as_deref(),
                c17_discloses(&v, code),
            ),
            (
                Some((attempts, false, false)),
                Some(C17_READ_LIMIT),
                None,
                false,
            ),
        ),
    );
    assert_no_approvals(&q, tok, &cold.step.owner, notices_before, "c17 read_limit");

    // Replay after cold reopen remains idempotent with zero I/O and zero resend.
    c17_must(att, "stop_rl", q.stop(WAIT));
    drop(q);
    let q = open(dir);
    let stages = Stages::install();
    let again = advance(&q, tok, &cold.step);
    att.check("read_limit_reopen", c17_eq("advance", again, want));
    att.check(
        "read_limit_reopen_quiet",
        c17_eq("io, requests", (stages.reads(), peer.count()), (0, 2)),
    );
    c17_must(att, "stop_rl2", q.stop(WAIT));
}

#[allow(clippy::too_many_arguments)]
fn c17_revoked(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    creds: &Credentials,
    source: &SourceId,
    cold: &TurnView,
    code: &str,
    notices_before: &Value,
    peer: &Peer,
) {
    let tok = creds.p.as_str();
    c17_must(att, "stop_before_revoke", q.stop(WAIT));
    drop(q);
    set_read(dir, creds, source, false);

    for phase in ["revoked", "revoked_reopened"] {
        let q = open(dir);
        let stages = Stages::install();
        let r = advance(&q, tok, &cold.step);
        att.check(
            &format!("{phase}_refused"),
            c17_truth(
                &format!("revoked retry must not succeed, got {r:?}"),
                matches!(r, Err(Error::Denied) | Ok(Yield::Wait(_))),
            ),
        );
        att.check(
            &format!("{phase}_quiet"),
            c17_eq("io, requests", (stages.reads(), peer.count()), (0, 2)),
        );
        if let Ok(v) = q.turn(tok, &cold.step.owner) {
            att.check(
                &format!("{phase}_no_extra_attempt"),
                c17_eq(
                    "attempts, settled, disclosed, pending",
                    (
                        c17_read_of(&v).map(|e| (e.attempts, e.result.is_some())),
                        c17_discloses(&v, code),
                        v.pending.as_deref(),
                    ),
                    (Some((1, false)), false, None),
                ),
            );
        }
        assert_no_approvals(&q, tok, &cold.step.owner, notices_before, phase);
        c17_must(att, &format!("stop_{phase}"), q.stop(WAIT));
    }

    // Restore grant: attempt #2 now succeeds cleanly without extra sends.
    set_read(dir, creds, source, true);
    let q = open(dir);
    let stages = Stages::install();
    let r = advance(&q, tok, &cold.step);
    att.check(
        "restored_retry",
        c17_eq(
            "Next, io, requests",
            (
                matches!(r, Ok(Yield::Next(_))),
                stages.reads(),
                peer.count(),
            ),
            (true, 1, 2),
        ),
    );
    let v = c17_must(att, "restored_turn", q.turn(tok, &cold.step.owner));
    att.check(
        "restored_attempt2_paired",
        c17_eq(
            "attempts, paired, pairings, disclosed, pending",
            (
                c17_read_of(&v).map(|e| (e.attempts, e.paired)),
                c17_pairings(&v),
                c17_discloses(&v, code),
                v.pending.as_deref(),
            ),
            (Some((2, true)), 1, true, None),
        ),
    );
    c17_must(att, "stop_restored", q.stop(WAIT));
}

/// Unrelated healthy domain e completing a full 5-tool Main text turn.
fn c17_healthy_e(att: &Attempt) {
    let peer = Peer::new();
    let dir = att.fresh_dir("healthy-e").join("d");
    let secret = c17_original("E-HEALTHY-S2");
    let (store, creds) = Store::create(&dir).expect("Store::create e");
    drop(store);
    let tok = creds.p.as_str();
    let q = open(&dir);
    activate_settings(&q, tok, "e-cfg", main_settings(&peer, Mode::Default));
    seed_closed_input(&q, tok, "e-secret", &secret);
    let t = start_text_turn(&q, tok, "e-turn", "Read healthy e code.");
    peer.reply(log_list_sse("e_list", None, None));
    let s1 = expect_next(advance(&q, tok, &t.step), "e list");
    let list = parse_log_list(&result_of(&q, tok, &t.owner, "e_list").content);
    let eref = list
        .items
        .iter()
        .find(|i| i.bytes == secret.len())
        .expect("e secret ref")
        .reference
        .clone();
    peer.reply(log_read_sse("e_read", &eref, Some(0), Some(256)));
    let s2 = expect_next(advance(&q, tok, &s1), "e read");
    peer.reply(answer("Healthy e answer."));
    let out = advance(&q, tok, &s2);
    att.check(
        "e_output",
        c17_truth("healthy e output", matches!(out, Ok(Yield::Output(_)))),
    );
    att.check("e_requests", c17_eq("e requests", peer.count(), 3));
    c17_must(att, "e_stop", q.stop(WAIT));
}
