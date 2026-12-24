//! WP06 #16 S2 five-tool text wire admission, ST1–ST5.
//!
//! Independent test author: gemini-app-cli (substitute after Claude Code quota
//! exhaustion). Frozen expectations come from:
//! - docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §3 E18, §5.17 ST1–ST5
//! - docs/fix/2026-12-24-issue16-wp06/plan.zh-CN.md "全部实试的准入与停发" 1–4
//! - m-api.md (WP06 M/S/R/W/N/O interface contract)
//!
//! S1 precedence relied upon without duplication (already proved in
//! `tests/unit/wp06/admission.rs`):
//! - Single-tool (`log_read`) a51 on-wire layout and offline rev-2 codec
//!   (`st1_new_shape_a51_*`).
//! - Base 1214 template reference oracle (`template_1214_ref`, `group_1214_ref`,
//!   `check_estimate`) and malformed `step_estimate` wire inputs
//!   (`st2_budget_a51_*`).
//! - Base `Settings::new` defaults (`st3_parameters_a51_*`).
//! - Base P1 catalog schema validation for `deepseek-v4.1-flash`
//!   (`st4_capability_a51_*`).
//! - Base legacy v1 single-tool regressions (`st5_legacy_a51_*`).
//!
//! This file verifies the new S2 five-tool `accept_text` / `claim_text` wire
//! shape: long history, dynamic trusted JSON, non-source tool results, closed
//! multi-group tool chains, unknown/uncontrolled truncation capability, exact
//! budget boundaries under both input and window limits, identity/current
//! limits, and legacy v1 protection against the five-tool shape.
//!
//! Nothing leaves 127.0.0.1. No real credential, no live model, no ignored tests.

use super::admission::{
    CatalogServer, Clock, G, MODEL, O, S, api_caps, catalog_bytes, check_estimate, check_params,
    check_positions, check_step_wire, closed, elems, freeze, group_1214_ref, no_content, remove,
    saved, splice, step_budget, step_limits, target,
};
use super::fixture::{HOST_FIELDS, KEY, Peer, answer, calls, close, limits, open};
use crate::call::provider::{
    CatalogError, encode, fetch_capabilities, fetch_step_capabilities, inspect, prefix,
    step_capabilities, step_estimate, verify_step_model,
};
use crate::call::{Calls, Endpoint, Layout, Limit, ModelLimits, RequestPlan, Resolved, now_ms};
use crate::log::{Author, Entry, InputRef, Span};
use crate::runtime::{NativeGroup, NativeResult, Runtime, Settings, StepContext, StepRef, Yield};
use crate::{Error, SourceId, Store};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Opaque host-issued reference used in offline S2 tool chains (never a raw SourceId).
const REF_A: &str = "ref-s2-opaque-a81c4e9f0b23";
const REF_B: &str = "ref-s2-opaque-d47f2019c6a5";

/// Long-history pairs covering ASCII, JSON escapes, and multi-byte UTF-8.
/// Pair 0 is recorded twice under distinct sources to verify repeated expansion.
const LONG_PAIRS: [(&str, &str); 8] = [
    (
        "MK-S2-Q0 Friday migration review: hold migration until confirmed.",
        "MK-S2-A0 Noted. Migration stays on hold until explicit confirmation.",
    ),
    (
        "MK-S2-Q1 Escape check \"quoted\" C:\\path\\sub\ttab?",
        "MK-S2-A1 Line 1\nLine 2 \"ok\" back\\slash.",
    ),
    (
        "MK-S2-Q2 中文背景🙂 原始代号是 ALPHA-91 吗？",
        "MK-S2-A2 已记录中文背景🙂，代号 ALPHA-91。",
    ),
    (
        "MK-S2-Q3 What about the fallback schedule?",
        "MK-S2-A3 Fallback stays at 03:00 UTC.",
    ),
    (
        "MK-S2-Q4 Correction: replace the code with BETA-42.",
        "MK-S2-A4 Updated the reference note to BETA-42.",
    ),
    (
        "MK-S2-Q5 Keep the no-migration rule active?",
        "MK-S2-A5 Yes, the no-migration protection remains active.",
    ),
    (
        "MK-S2-Q6 Summarize open items before the review.",
        "MK-S2-A6 One open migration review and one pending check.",
    ),
    (
        "MK-S2-Q7 Confirm UTF-8 emoji 🧪 and CJK 汉字 retention.",
        "MK-S2-A7 Confirmed 🧪 汉字 retention.",
    ),
];
const REPEAT_IDX: usize = 8;

const CURRENT_TEXT: &str = "MK-S2-CUR 最终代号是什么？请列原始依据并核对\"禁令\"🙂。";
const PAGE_ORIG: &str = "MK-S2-PAGE 原文代号 BETA-42 \"quote\" back\\slash\n表情🙂 end";

const EXPECTED_TOOLS: [&str; 5] = [
    "conscious_query",
    "conscious_update",
    "log_list",
    "log_read",
    "master_notify",
];

// ------------------------------------------------------------------ helpers

fn workspace() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("wp06-text-adm-")
        .tempdir()
        .expect("private workspace")
}

/// Creates a fresh v3 domain without seeding any prior original (S2 text ingress).
fn fresh_domain() -> (tempfile::TempDir, PathBuf, String) {
    let ws = workspace();
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    drop(store);
    (ws, dir, creds.p)
}

fn s2_settings(port: u16) -> Settings {
    let mut s = Settings::new(limits(port));
    s.instructions = crate::main::instructions();
    s
}

/// Stages and activates `settings` on `q` before claiming text inputs.
fn activate_settings(q: &crate::queue::Queue, token: &str, key: &str, settings: Settings) {
    let staged = q
        .settings_stage(token, &format!("{key}-stage"), settings)
        .expect("settings_stage");
    q.settings_activate(token, &format!("{key}-activate"), &staged.source_id)
        .expect("settings_activate");
}

/// Production five-tool definitions from `action::tools()`, sorted by name.
fn five_tools() -> Vec<Value> {
    let mut defs = crate::action::tools();
    defs.sort_by(|a, b| {
        a["function"]["name"]
            .as_str()
            .cmp(&b["function"]["name"].as_str())
    });
    defs
}

/// Verifies the S2 five-tool schema contract on any decoded `tools` array:
/// sorted names, exact required/optional properties, closed object schemas,
/// and zero host-bound fields.
fn check_five_tools(tools: &Value) {
    let defs = tools.as_array().expect("tools array");
    assert_eq!(defs.len(), 5, "S2 exposes exactly five tools");
    let names: Vec<&str> = defs
        .iter()
        .map(|d| {
            assert_eq!(d["type"], json!("function"), "tool definition type");
            d["function"]["name"].as_str().expect("tool name")
        })
        .collect();
    assert_eq!(
        names,
        EXPECTED_TOOLS.as_slice(),
        "five tools sorted alphabetically"
    );

    for d in defs {
        let f = &d["function"];
        let name = f["name"].as_str().expect("name");
        let p = &f["parameters"];
        assert_eq!(p["type"], json!("object"), "{name}: parameters object");
        closed(p, &format!("{name}.parameters"));
        let props = p["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{name}: missing properties"));
        for host in HOST_FIELDS {
            assert!(
                !props.contains_key(host),
                "{name}: host-bound field {host:?} exposed"
            );
        }
        let mut req: Vec<&str> = p
            .get("required")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|v| v.as_str().expect("required str"))
                    .collect()
            })
            .unwrap_or_default();
        req.sort_unstable();

        let is_num = |v: &Value| matches!(v["type"].as_str(), Some("integer" | "number"));
        let is_str = |v: &Value| v["type"] == json!("string");

        match name {
            "log_list" => {
                assert!(req.is_empty(), "log_list has no required params: {req:?}");
                assert!(props.contains_key("limit"), "log_list.limit present");
                assert!(props.contains_key("cursor"), "log_list.cursor present");
                for (k, sub) in props {
                    match k.as_str() {
                        "limit" | "after_seq" => assert!(is_num(sub), "log_list.{k} numeric"),
                        "cursor" | "from_utc" | "until_utc" => {
                            assert!(is_str(sub), "log_list.{k} string")
                        }
                        other => panic!("unexpected log_list param {other:?}"),
                    }
                }
            }
            "log_read" => {
                assert_eq!(req, vec!["ref"], "log_read required params");
                for (k, sub) in props {
                    match k.as_str() {
                        "ref" => assert!(is_str(sub), "log_read.ref string"),
                        "offset" => assert!(is_num(sub), "log_read.offset numeric"),
                        "max_bytes" => assert!(is_num(sub), "log_read.max_bytes numeric"),
                        other => panic!("unexpected log_read param {other:?}"),
                    }
                }
            }
            "conscious_query" => {
                assert!(
                    req.is_empty(),
                    "conscious_query has no required params: {req:?}"
                );
                for (k, sub) in props {
                    match k.as_str() {
                        "id" | "state" | "cursor" => {
                            assert!(is_str(sub), "conscious_query.{k} string")
                        }
                        "limit" => assert!(is_num(sub), "conscious_query.limit numeric"),
                        other => panic!("unexpected conscious_query param {other:?}"),
                    }
                }
            }
            "conscious_update" => {
                assert_eq!(
                    req,
                    vec!["basis", "delta", "op"],
                    "conscious_update required params"
                );
                for (k, sub) in props {
                    match k.as_str() {
                        "op" | "kind" | "target" | "basis" | "delta" => {
                            assert!(is_str(sub), "conscious_update.{k} string")
                        }
                        "expected_rev" => {
                            assert!(is_num(sub), "conscious_update.expected_rev numeric")
                        }
                        "criteria" => {
                            assert_eq!(sub["type"], json!("array"), "criteria array");
                            assert_eq!(
                                sub["items"]["type"],
                                json!("string"),
                                "criteria items string"
                            );
                        }
                        other => panic!("unexpected conscious_update param {other:?}"),
                    }
                }
            }
            "master_notify" => {
                assert_eq!(req, vec!["basis", "message"], "master_notify required");
                for (k, sub) in props {
                    match k.as_str() {
                        "message" | "basis" => assert!(is_str(sub), "master_notify.{k} string"),
                        other => panic!("unexpected master_notify param {other:?}"),
                    }
                }
            }
            other => panic!("unexpected tool {other:?}"),
        }
    }
}

/// Real Store backing offline S2 plans: 8 long-history pairs + 1 repeated pair
/// under distinct sources, 1 page original, and 1 current input.
struct S2Offline {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    token: String,
    grant_rev: u64,
    input: InputRef,
    pairs: Vec<[(Span, String); 2]>,
    page: (Span, String),
}

fn s2_offline() -> S2Offline {
    let ws = workspace();
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let mut texts = LONG_PAIRS.to_vec();
    texts.push(LONG_PAIRS[0]);
    let mut pairs = Vec::new();
    for (i, (q, a)) in texts.iter().enumerate() {
        let rq = store
            .record_input(&creds.p, &format!("s2-hq-{i}"), q)
            .expect("record history question");
        let ans = Entry {
            text: (*a).to_owned(),
            author: Author::Model,
            ..Entry::default()
        };
        let ra = store
            .append_events(&creds.p, &format!("s2-ha-{i}"), &[ans])
            .expect("append model answer");
        pairs.push([
            (super::admission::span(&rq.source_id, q), (*q).to_owned()),
            (super::admission::span(&ra.source_id, a), (*a).to_owned()),
        ]);
    }
    let rp = store
        .record_input(&creds.p, "s2-page-0", PAGE_ORIG)
        .expect("record page original");
    let page = (
        super::admission::span(&rp.source_id, PAGE_ORIG),
        PAGE_ORIG.to_owned(),
    );
    store
        .record_input(&creds.p, "s2-cur", CURRENT_TEXT)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("authenticate owner")
        .input("s2-cur")
        .expect("input lookup")
        .expect("input recorded");
    let grant_rev = store.status().expect("status").grant_revision;
    drop(store);
    S2Offline {
        _ws: ws,
        dir,
        token: creds.p,
        grant_rev,
        input,
        pairs,
        page,
    }
}

/// Dynamic trusted system JSON matching the S2 context contract.
fn dynamic_trusted(rev: u64, clock: &str, context_status: &str, items: usize) -> String {
    let work_items: Vec<Value> = (0..items)
        .map(|i| {
            json!({
                "id": format!("w-{i}"),
                "rev": rev,
                "kind": "protection",
                "state": "open",
                "basis": REF_A,
                "protected": i == 0,
                "summary": format!("Protection item {i} 中文🙂")
            })
        })
        .collect();
    json!({
        "mode": "default",
        "clock_utc": clock,
        "context_status": context_status,
        "guidance": ["Verify latest code before answering"],
        "authorized_source": { "ref": REF_A },
        "settings_revision": rev,
        "work": { "items": work_items },
        "notices": { "unread": 1, "items": [{ "id": "n-1", "state": "unread" }] }
    })
    .to_string()
}

fn tool_call(id: &str, name: &str, args: Value) -> Value {
    json!({
        "id": id,
        "type": "function",
        "function": { "name": name, "arguments": args.to_string() }
    })
}

/// Non-source `log_list` group (`source: None`).
fn group_log_list(id: &str) -> NativeGroup {
    let content = json!({
        "items": [
            { "seq": 2, "ref": REF_B, "bytes": PAGE_ORIG.len() },
            { "seq": 1, "ref": REF_A, "bytes": 64 }
        ],
        "cursor": null,
        "done": true
    })
    .to_string();
    NativeGroup {
        calls: vec![tool_call(id, "log_list", json!({ "limit": 20 }))],
        results: vec![NativeResult {
            call_id: id.into(),
            content,
            source: None,
        }],
    }
}

/// Multi-call group combining source-backed `log_read` (`source: Some(span)`)
/// and non-source `conscious_query` (`source: None`).
fn group_read_and_query(o: &S2Offline, read_id: &str, query_id: &str) -> NativeGroup {
    let (span, text) = &o.page;
    let query_res = json!({
        "items": [{
            "id": "w-0",
            "rev": 1,
            "kind": "protection",
            "state": "open",
            "basis": REF_A,
            "protected": true
        }],
        "done": true
    })
    .to_string();
    NativeGroup {
        calls: vec![
            tool_call(
                read_id,
                "log_read",
                json!({ "ref": REF_B, "offset": 0, "max_bytes": 4096 }),
            ),
            tool_call(
                query_id,
                "conscious_query",
                json!({ "state": "open", "limit": 10 }),
            ),
        ],
        results: vec![
            NativeResult {
                call_id: read_id.into(),
                content: text.clone(),
                source: Some(span.clone()),
            },
            NativeResult {
                call_id: query_id.into(),
                content: query_res,
                source: None,
            },
        ],
    }
}

/// Multi-call group exercising `conscious_update` (array `criteria`, numeric
/// `expected_rev`, escaped/multibyte `delta`) and `master_notify` (both
/// non-source results, `source: None`).
fn group_update_and_notify(upd_id: &str, ntf_id: &str) -> NativeGroup {
    NativeGroup {
        calls: vec![
            tool_call(
                upd_id,
                "conscious_update",
                json!({
                    "op": "update",
                    "kind": "fact",
                    "target": "w-0",
                    "expected_rev": 1,
                    "basis": REF_B,
                    "delta": "Code \"BETA-42\" 中文🙂 back\\slash",
                    "criteria": ["no_migrate", "confirm_first"]
                }),
            ),
            tool_call(
                ntf_id,
                "master_notify",
                json!({
                    "message": "Friday migration review reminder 🙂",
                    "basis": REF_A
                }),
            ),
        ],
        results: vec![
            NativeResult {
                call_id: upd_id.into(),
                content: json!({ "status": "committed", "id": "w-0", "rev": 2 }).to_string(),
                source: None,
            },
            NativeResult {
                call_id: ntf_id.into(),
                content: json!({ "status": "published", "id": "n-2" }).to_string(),
                source: None,
            },
        ],
    }
}

fn s2_limits(port: u16) -> ModelLimits {
    let mut m = step_limits(port);
    m.native.window = Limit::Known(65_536);
    m.native.input = Limit::Known(65_536);
    m
}

fn s2_plan(
    o: &S2Offline,
    pairs: &[usize],
    trusted: String,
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
    let mut budget = step_budget();
    budget.configured.input = Limit::Known(32_768);
    Resolved {
        plan: RequestPlan {
            step: Some(StepContext {
                ordinal: groups.len() as u64,
                groups,
            }),
            input: o.input.clone(),
            history,
            instructions: crate::main::instructions(),
            trusted,
            tools: tools.to_vec(),
            limits: lim,
            budget,
            settings_rev: 1,
            context_rev: 1,
            grant_rev: o.grant_rev,
            credit: 1,
            timeout_ms: 60_000,
            retry_limit: 0,
            backoff_ms: 10,
        },
        history: texts,
        current: CURRENT_TEXT.into(),
    }
}

fn legacy_s2_plan(o: &S2Offline, lim: ModelLimits) -> Resolved {
    let mut r = s2_plan(
        o,
        &[0],
        dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 0),
        Vec::new(),
        &[],
        lim,
    );
    r.plan.step = None;
    r.plan.budget.output = 128;
    r.plan.budget.configured.output = Limit::Known(128);
    r
}

/// Attempts `settings_stage` -> `settings_activate` -> `accept_text` ->
/// `claim_text` -> `Runtime::advance` with tweaked settings and no scripted
/// reply. Returns the earliest refusal (`Ok(Error)` or `Err(wait_reason)`),
/// asserting zero arrivals at `Peer` and zero allowance debited.
fn refuse_text(label: &str, tweak: impl FnOnce(&mut Settings)) -> Result<Error, String> {
    let (_ws, dir, token) = fresh_domain();
    let peer = Peer::new();
    let q = open(&dir);
    let mut s = s2_settings(peer.port());
    tweak(&mut s);

    let mut owner: Option<SourceId> = None;
    let out = match q.settings_stage(&token, &format!("{label}-stage"), s) {
        Err(e) => Ok(e),
        Ok(staged) => match q.settings_activate(&token, &format!("{label}-act"), &staged.source_id)
        {
            Err(e) => Ok(e),
            Ok(_) => match q.accept_text(&token, &format!("{label}-acc"), CURRENT_TEXT) {
                Err(e) => Ok(e),
                Ok(rec) => {
                    owner = Some(rec.source_id.clone());
                    match q.claim_text(&token, &format!("{label}-claim"), &rec.source_id) {
                        Err(e) => Ok(e),
                        Ok(step) => {
                            let res = {
                                let rt = Runtime::new(&q, &token);
                                rt.advance(&step, KEY.into())
                            };
                            match res {
                                Err(e) => Ok(e),
                                Ok(Yield::Wait(w)) => Err(w),
                                Ok(Yield::Next(_)) => panic!("{label}: advance produced Next"),
                                Ok(Yield::Output(_)) => panic!("{label}: advance produced Output"),
                            }
                        }
                    }
                }
            },
        },
    };
    assert!(
        peer.bodies().is_empty(),
        "{label}: refused request arrived on wire"
    );
    if let Some(id) = owner
        && let Ok(view) = q.turn(&token, &id)
    {
        assert_eq!(view.used, 0, "{label}: allowance debited without send");
    }
    close(q);
    out
}

// -------------------------------------------------------------- ST1 actual

/// ST1/ST2/ST3 actual loopback on-wire observation for the S2 five-tool text
/// shape. Turn 1 populates real closed history; Turn 2 runs a two-group closed
/// tool chain (`log_list` non-source -> `log_read` source-backed +
/// `conscious_query` non-source -> final text answer) through `accept_text`,
/// `settings_stage`/`settings_activate`, `claim_text`, and `Runtime::advance`.
/// Independently verifies the five tool schemas, dynamic trusted JSON, closed
/// history prefix stability, UTF-8 byte shape, and `step_estimate` monotonicity.
#[test]
fn st1_s2_five_tool_advance_actual_wire_chain_c_normal_wp06() {
    let (_ws, dir, token) = fresh_domain();
    let peer = Peer::new();
    let q = open(&dir);
    activate_settings(&q, &token, "s2-wire-cfg", s2_settings(peer.port()));

    // Turn 1: establishes one real closed history pair in session.history.
    let t1_in = "MK-S2-T1-IN 请记住：周五复议迁移，\"引号\"与反斜杠\\保留🙂。";
    let t1_out = "MK-S2-T1-OUT 已记录复议与禁令。";
    let r1 = q
        .accept_text(&token, "s2-wire-t1-acc", t1_in)
        .expect("accept_text turn 1");
    let step_t1: StepRef = q
        .claim_text(&token, "s2-wire-t1-claim", &r1.source_id)
        .expect("claim_text turn 1");
    assert_eq!(step_t1.role, "Main", "turn 1 claimed role");
    peer.reply(answer(t1_out));
    let res_t1 = {
        let rt = Runtime::new(&q, &token);
        rt.advance(&step_t1, KEY.into())
    };
    match res_t1 {
        Ok(Yield::Output(_)) => {}
        other => panic!("turn 1 expected Yield::Output, got {other:?}"),
    }
    let sess = q.session(&token).expect("session after turn 1");
    assert_eq!(sess.history.len(), 1, "one closed history pair committed");

    // Turn 2: multi-step closed tool chain (non-source + source-backed).
    let r2 = q
        .accept_text(&token, "s2-wire-t2-acc", CURRENT_TEXT)
        .expect("accept_text turn 2");
    let step0 = q
        .claim_text(&token, "s2-wire-t2-claim", &r2.source_id)
        .expect("claim_text turn 2");
    let rt = Runtime::new(&q, &token);

    // Step 0 -> non-source `log_list`.
    peer.reply(calls(&[("call-s2-list", "log_list", r#"{"limit":10}"#)]));
    let step1 = match rt.advance(&step0, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => panic!("turn 2 step 0 expected Yield::Next, got {other:?}"),
    };
    assert_eq!(step1.owner, step0.owner, "same owner on step 1");
    assert!(step1.ordinal > step0.ordinal, "ordinal advanced on step 1");

    // Read the host-authorized opaque ref directly from the on-wire trusted JSON.
    let bodies_after_s0 = peer.bodies();
    assert_eq!(bodies_after_s0.len(), 2, "turn 1 + turn 2 step 0 arrivals");
    let m0 = bodies_after_s0[1]["messages"]
        .as_array()
        .expect("step 0 messages");
    let trusted0: Value = serde_json::from_str(
        m0[m0.len() - 2]["content"]
            .as_str()
            .expect("trusted system content"),
    )
    .expect("trusted system message is JSON");
    assert!(trusted0.get("mode").is_some(), "trusted JSON carries mode");
    assert!(
        trusted0.get("settings_revision").is_some(),
        "trusted JSON carries settings_revision"
    );
    assert!(trusted0.get("work").is_some(), "trusted JSON carries work");
    assert!(
        trusted0.get("notices").is_some(),
        "trusted JSON carries notices"
    );
    assert!(
        trusted0.get("context_status").is_some(),
        "trusted JSON carries context_status"
    );
    let auth_ref = trusted0["authorized_source"]["ref"]
        .as_str()
        .expect("trusted JSON carries authorized_source.ref")
        .to_owned();
    assert!(!auth_ref.is_empty(), "authorized_source.ref is non-empty");
    assert_ne!(
        auth_ref, r2.source_id.0,
        "authorized_source.ref must be an opaque host ref, not raw SourceId"
    );

    // Step 1 -> multi-call group: source-backed `log_read` + non-source `conscious_query`.
    let read_args = json!({ "ref": auth_ref, "offset": 0, "max_bytes": 4096 }).to_string();
    peer.reply(calls(&[
        ("call-s2-read", "log_read", &read_args),
        ("call-s2-wq", "conscious_query", r#"{"limit":5}"#),
    ]));
    let step2 = match rt.advance(&step1, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => panic!("turn 2 step 1 expected Yield::Next, got {other:?}"),
    };
    assert!(step2.ordinal > step1.ordinal, "ordinal advanced on step 2");

    // Step 2 -> final answer.
    peer.reply(answer("MK-S2-T2-ANS 已核对日志与事项🙂。"));
    match rt.advance(&step2, KEY.into()) {
        Ok(Yield::Output(_)) => {}
        other => panic!("turn 2 step 2 expected Yield::Output, got {other:?}"),
    }
    drop(rt);

    let bodies = peer.bodies();
    assert_eq!(bodies.len(), 4, "1 arrival for turn 1 + 3 for turn 2");
    assert!(peer.authorized(), "every arrival carried controlled bearer");
    let expected_defs = Value::Array(five_tools());
    for (k, b) in bodies.iter().enumerate() {
        check_params(b, &format!("on-wire body {k}"));
        check_five_tools(&b["tools"]);
        assert_eq!(
            b["tools"], expected_defs,
            "body {k}: on-wire tools match action::tools()"
        );
    }

    // Inspect Turn 2's three consecutive requests (bodies[1..=3]).
    let b0 = bodies[1]["messages"].as_array().expect("t2 step 0");
    let b1 = bodies[2]["messages"].as_array().expect("t2 step 1");
    let b2 = bodies[3]["messages"].as_array().expect("t2 step 2");
    let n = b0.len();
    assert_eq!(
        n, 5,
        "rules + 1 history pair (2) + trusted + current = 5 messages"
    );
    assert_eq!(b0[0]["role"], json!("system"));
    assert_eq!(b0[0]["content"], json!(crate::main::instructions()));
    assert_eq!(b0[1]["role"], json!("user"));
    assert_eq!(b0[1]["content"], json!(t1_in));
    assert_eq!(b0[2]["role"], json!("assistant"));
    assert_eq!(b0[2]["content"], json!(t1_out));
    assert_eq!(b0[3]["role"], json!("system"));
    assert_eq!(b0[4]["role"], json!("user"));
    assert_eq!(b0[4]["content"], json!(CURRENT_TEXT));

    // Step 1 appends closed group 1 (`log_list` + non-source JSON result).
    assert_eq!(b1.len(), n + 2, "step 1 adds 1 assistant + 1 tool message");
    assert_eq!(b1[..3], b0[..3], "step 1 preserves stable history prefix");
    assert_eq!(b1[3]["role"], json!("system"), "step 1 trusted position");
    assert_eq!(b1[4], b0[4], "step 1 preserves current input");
    assert_eq!(b1[5]["role"], json!("assistant"));
    assert!(
        no_content(&b1[5]),
        "step 1 assistant(tool_calls) has no text"
    );
    assert_eq!(b1[5]["tool_calls"][0]["id"], json!("call-s2-list"));
    assert_eq!(
        b1[5]["tool_calls"][0]["function"]["name"],
        json!("log_list")
    );
    assert_eq!(b1[6]["role"], json!("tool"));
    assert_eq!(b1[6]["tool_call_id"], json!("call-s2-list"));
    let list_res: Value =
        serde_json::from_str(b1[6]["content"].as_str().expect("log_list content"))
            .expect("log_list result is JSON");
    assert!(
        list_res["items"].as_array().is_some_and(|a| !a.is_empty()),
        "log_list returned non-empty items"
    );

    // Step 2 preserves group 1 and appends closed group 2 (2 calls + 2 results).
    assert_eq!(
        b2.len(),
        n + 5,
        "step 2 keeps group 1 (2) and adds group 2 (1 assistant + 2 tool)"
    );
    assert_eq!(b2[..3], b0[..3], "step 2 preserves stable history prefix");
    assert_eq!(b2[5..7], b1[5..7], "step 2 preserves closed group 1");
    assert_eq!(b2[7]["role"], json!("assistant"));
    assert!(
        no_content(&b2[7]),
        "step 2 assistant(tool_calls) has no text"
    );
    assert_eq!(
        b2[7]["tool_calls"].as_array().expect("group 2 calls").len(),
        2
    );
    assert_eq!(b2[8]["role"], json!("tool"));
    assert_eq!(b2[8]["tool_call_id"], json!("call-s2-read"));
    let read_content = b2[8]["content"].as_str().expect("log_read content");
    let escaped = serde_json::to_string(CURRENT_TEXT).expect("escaped current");
    assert!(
        read_content.contains(CURRENT_TEXT)
            || read_content.contains(&escaped[1..escaped.len() - 1]),
        "log_read result carries the authorized UTF-8 original"
    );
    assert_eq!(b2[9]["role"], json!("tool"));
    assert_eq!(b2[9]["tool_call_id"], json!("call-s2-wq"));
    assert_eq!(
        b2.iter().filter(|m| m["role"] == "system").count(),
        2,
        "exactly two system messages (rules + trailing trusted)"
    );

    // Independent UTF-8 byte shape & `step_estimate` monotonicity on-wire.
    let mut ests = Vec::new();
    for (k, b) in bodies[1..=3].iter().enumerate() {
        let raw = serde_json::to_vec(b).expect("serialize wire body");
        let utf8 = std::str::from_utf8(&raw).expect("valid UTF-8 wire");
        assert!(
            raw.len() > utf8.chars().count(),
            "step {k}: wire must contain multi-byte UTF-8"
        );
        let est = step_estimate(&raw).expect("step_estimate on wire body");
        assert_eq!(est.bytes, raw.len() as u64, "step {k}: B == wire.len()");
        assert_eq!(
            est.estimate,
            est.bytes.max(est.template + est.special),
            "step {k}: E == max(B, T + K)"
        );
        ests.push(est.estimate);
    }
    assert!(
        ests[0] < ests[1] && ests[1] < ests[2],
        "estimates must grow with appended tool groups: {ests:?}"
    );
    close(q);
}

// -------------------------------------------------------------- ST1 offline

/// ST1 offline on the S2 five-tool shape: long history (8 pairs), dynamic
/// trusted JSON, closed multi-group tool chains mixing source-backed and
/// non-source results, prefix stability across dynamic updates, cross-revision
/// refusal, malformed groups, and lossless wire splice rejection.
#[test]
fn st1_s2_five_tool_encode_long_history_dynamic_and_chains_c_normal_wp06() {
    let tools = five_tools();
    check_five_tools(&Value::Array(tools.clone()));
    let o = s2_offline();
    let lim = s2_limits(9);
    let all_pairs: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

    let trusted_a = dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1);
    let trusted_b = dynamic_trusted(2, "2026-12-24T00:05:00.000Z", "safe", 3);

    let chain = vec![
        group_log_list("call-list-1"),
        group_read_and_query(&o, "call-read-1", "call-query-1"),
        group_update_and_notify("call-upd-1", "call-ntf-1"),
    ];
    let p_base = s2_plan(&o, &all_pairs, trusted_a, Vec::new(), &tools, lim.clone());
    let p_chain = s2_plan(&o, &all_pairs, trusted_b, chain, &tools, lim.clone());

    let f_base = freeze(&p_base, "s2 long-history base");
    let f_chain = freeze(&p_chain, "s2 long-history 3-group chain");
    assert!(
        freeze(&p_chain, "deterministic") == f_chain,
        "5-tool encode must be deterministic"
    );
    assert_eq!(
        inspect(&p_chain, &f_chain.wire),
        Ok(f_chain.inspection.clone()),
        "inspect round-trip"
    );
    check_step_wire(&p_chain, &f_chain.wire);
    check_positions(&p_chain, &f_chain);

    // Verify source-backed vs non-source WireSpans explicitly.
    let tool_spans: Vec<_> = f_chain
        .inspection
        .spans
        .iter()
        .filter(|s| s.role == "tool")
        .collect();
    assert_eq!(tool_spans.len(), 5, "five tool results across three groups");
    assert_eq!(tool_spans[0].source, None, "log_list is non-source");
    assert_eq!(
        tool_spans[1].source,
        Some(o.page.0.clone()),
        "log_read retains host source span"
    );
    assert_eq!(tool_spans[2].source, None, "conscious_query is non-source");
    assert_eq!(tool_spans[3].source, None, "conscious_update is non-source");
    assert_eq!(tool_spans[4].source, None, "master_notify is non-source");

    // Prefix stability: changing dynamic trusted JSON and appending 3 groups
    // must keep every byte up to `stable_end` identical.
    let stable = f_base.inspection.stable_end;
    assert_eq!(
        f_chain.inspection.stable_end, stable,
        "stable_end unchanged across dynamic trusted + tool groups"
    );
    assert!(
        prefix(&f_base.wire, &f_chain.wire, stable).is_ok_and(|n| n >= stable),
        "dynamic trusted or tool groups mutated stable prefix"
    );

    // Cross-revision and old proof rejection on the five-tool shape.
    type LimitTweak = (&'static str, fn(&mut ModelLimits));
    let proofs: [LimitTweak; 3] = [
        ("adapter_rev_1", |m| m.adapter_rev = 1),
        ("adapter_rev_3", |m| m.adapter_rev = 3),
        ("controlled_v1", |m| m.evidence = "controlled-v1".into()),
    ];
    for (variant, tweak) in proofs {
        let mut r = p_chain.clone();
        tweak(&mut r.plan.limits);
        assert_eq!(encode(&r).err(), Some(Error::Unsupported), "{variant}");
        assert!(inspect(&r, &f_chain.wire).is_err(), "{variant}: inspect");
    }

    // Malformed five-tool groups and duplicate tool definitions.
    let mut dup_tool = p_base.clone();
    dup_tool.plan.tools.push(tools[0].clone());
    assert_eq!(
        encode(&dup_tool).err(),
        Some(Error::Invalid),
        "duplicate tool definition"
    );

    let mut bad_non_source_span = p_chain.clone();
    let non_src_len = bad_non_source_span.plan.step.as_ref().expect("step").groups[0].results[0]
        .content
        .len();
    bad_non_source_span.plan.step.as_mut().expect("step").groups[0].results[0].source =
        Some(Span {
            source: SourceId(String::new()),
            rev: 1,
            start: 0,
            end: non_src_len,
        });
    assert_eq!(
        encode(&bad_non_source_span).err(),
        Some(Error::Invalid),
        "empty source id on non-source result"
    );

    let mut dup_call_id = p_chain.clone();
    let g1 = &mut dup_call_id.plan.step.as_mut().expect("step").groups[1];
    g1.calls[1]["id"] = g1.calls[0]["id"].clone();
    g1.results[1].call_id = g1.results[0].call_id.clone();
    assert_eq!(
        encode(&dup_call_id).err(),
        Some(Error::Invalid),
        "duplicate call_id in multi-call group"
    );

    let mut under_ordinal = p_chain.clone();
    under_ordinal.plan.step.as_mut().expect("step").ordinal = 2;
    assert_eq!(
        encode(&under_ordinal).err(),
        Some(Error::Invalid),
        "3 groups exceed ordinal 2"
    );

    // Lossless wire splices on a 2-group chain:
    // 0: rules, 1..=2: pair 0, 3: trusted, 4: current,
    // 5: g0 assistant(log_list), 6: g0 tool,
    // 7: g1 assistant(log_read + conscious_query), 8: g1 tool(read), 9: g1 tool(query).
    let p_two = s2_plan(
        &o,
        &[0],
        dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1),
        vec![
            group_log_list("call-l"),
            group_read_and_query(&o, "call-r", "call-q"),
        ],
        &tools,
        lim,
    );
    let f_two = freeze(&p_two, "splice base");
    let e = elems(&f_two.wire);
    assert_eq!(e.len(), 10, "1 pair + 2 groups (1+2 calls) = 10 messages");
    assert_eq!(
        splice(&f_two.wire, &e, &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
        f_two.wire,
        "splice is lossless"
    );
    let mutants: [(&str, &[usize]); 6] = [
        ("trusted_after_chains", &[0, 1, 2, 4, 5, 6, 7, 8, 9, 3]),
        ("swap_groups", &[0, 1, 2, 3, 4, 7, 8, 9, 5, 6]),
        ("swap_multi_call_results", &[0, 1, 2, 3, 4, 5, 6, 7, 9, 8]),
        ("drop_non_source_result", &[0, 1, 2, 3, 4, 5, 6, 7, 8]),
        ("group_before_input", &[0, 1, 2, 3, 5, 6, 4, 7, 8, 9]),
        ("duplicate_trusted", &[0, 1, 2, 3, 3, 4, 5, 6, 7, 8, 9]),
    ];
    for (variant, order) in mutants {
        let m = splice(&f_two.wire, &e, order);
        assert!(
            serde_json::from_slice::<Value>(&m).is_ok(),
            "{variant}: JSON"
        );
        assert!(inspect(&p_two, &m).is_err(), "{variant}: inspect accepted");
    }
}

// ---------------------------------------------------------------------- ST2

/// ST2 independent upper-bound oracle (`admission::check_estimate`) across S2
/// five-tool shapes (empty history, long history, dynamic trusted growth, full
/// 5-tool chain with array/numeric/multibyte/escaped args, repeated expansion)
/// plus exact `U = E + 1 / E / E - 1` boundaries under both `configured.input`
/// and `configured.window` binding terms.
#[test]
fn st2_s2_five_tool_step_estimate_oracle_and_boundaries_c_normal_wp06() {
    let tools = five_tools();
    let o = s2_offline();
    let lim = s2_limits(9);
    let small_trusted = dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1);
    let large_trusted = dynamic_trusted(3, "2026-12-24T00:10:00.000Z", "safe", 6);

    let full_chain = vec![
        group_log_list("call-list"),
        group_read_and_query(&o, "call-read", "call-query"),
        group_update_and_notify("call-upd", "call-ntf"),
    ];
    let shapes = [
        (
            "five_tool_empty_history",
            s2_plan(
                &o,
                &[],
                small_trusted.clone(),
                Vec::new(),
                &tools,
                lim.clone(),
            ),
        ),
        (
            "five_tool_long_history",
            s2_plan(
                &o,
                &[0, 1, 2, 3, 4, 5, 6, 7],
                small_trusted.clone(),
                Vec::new(),
                &tools,
                lim.clone(),
            ),
        ),
        (
            "five_tool_dynamic_trusted_growth",
            s2_plan(
                &o,
                &[],
                large_trusted.clone(),
                Vec::new(),
                &tools,
                lim.clone(),
            ),
        ),
        (
            "five_tool_full_chain",
            s2_plan(
                &o,
                &[0, 1, 2, 3, 4, 5, 6, 7],
                large_trusted,
                full_chain,
                &tools,
                lim.clone(),
            ),
        ),
    ];

    let mut ests = Vec::new();
    for (what, r) in &shapes {
        let f = freeze(r, what);
        let tuple = check_estimate(r, &f, what);
        let utf8 = std::str::from_utf8(&f.wire).expect("UTF-8 wire");
        assert!(
            f.wire.len() > utf8.chars().count(),
            "{what}: B counts UTF-8 bytes, not chars"
        );
        ests.push(tuple);
    }
    assert!(
        ests[1].3 > ests[0].3,
        "long history must increase E: {} vs {}",
        ests[0].3,
        ests[1].3
    );
    assert!(
        ests[2].3 > ests[0].3 && ests[2].1 > ests[0].1,
        "larger dynamic trusted block must increase T and E"
    );
    assert!(
        ests[3].3 > ests[1].3,
        "adding closed 5-tool chain must increase E"
    );

    // Repeated expansion: duplicate history pair and duplicate multi-call group.
    let p_one = s2_plan(
        &o,
        &[0],
        small_trusted.clone(),
        Vec::new(),
        &tools,
        lim.clone(),
    );
    let p_dup = s2_plan(
        &o,
        &[0, REPEAT_IDX],
        small_trusted.clone(),
        Vec::new(),
        &tools,
        lim.clone(),
    );
    let (_, t1, k1, _) = check_estimate(&p_one, &freeze(&p_one, "one pair"), "one pair");
    let (_, t2, k2, _) = check_estimate(&p_dup, &freeze(&p_dup, "dup pair"), "dup pair");
    let pair_bytes = (LONG_PAIRS[0].0.len() + LONG_PAIRS[0].1.len()) as u64;
    assert!(t2 >= t1 + pair_bytes, "repeated pair T: {t1} -> {t2}");
    assert!(k2 >= k1 + 4, "repeated pair K: {k1} -> {k2}");

    let g_extra = group_update_and_notify("call-u2", "call-n2");
    let (gt, gk) = group_1214_ref(&g_extra);
    let p_g1 = s2_plan(
        &o,
        &[0],
        small_trusted.clone(),
        vec![group_update_and_notify("call-u1", "call-n1")],
        &tools,
        lim.clone(),
    );
    let p_g2 = s2_plan(
        &o,
        &[0],
        small_trusted,
        vec![group_update_and_notify("call-u1", "call-n1"), g_extra],
        &tools,
        lim,
    );
    let (_, tg1, kg1, _) = check_estimate(&p_g1, &freeze(&p_g1, "1 group"), "1 group");
    let (_, tg2, kg2, _) = check_estimate(&p_g2, &freeze(&p_g2, "2 groups"), "2 groups");
    assert!(
        tg2 >= tg1 + gt,
        "repeated multi-call group T: {tg1} -> {tg2}"
    );
    assert!(
        kg2 >= kg1 + gk,
        "repeated multi-call group K: {kg1} -> {kg2}"
    );

    // Exact budget boundaries U = E + 1, E, E - 1 on the full 5-tool chain:
    // (a) configured.input binds.
    let base = &shapes[3].1;
    let f0 = freeze(base, "boundary probe");
    let e = f0.inspection.budget.estimate;
    let input_eq = e + G + S;
    assert!(input_eq + 1 < 65_536 - O, "precondition: input cap binds");
    for (label, cap, want_u) in [
        ("input_above", input_eq + 1, e + 1),
        ("input_eq", input_eq, e),
    ] {
        let mut r = base.clone();
        r.plan.budget.configured.input = Limit::Known(cap);
        let f = freeze(&r, label);
        assert_eq!(f.inspection.budget.usable, want_u as i64, "{label}: U");
        assert_eq!(inspect(&r, &f.wire), Ok(f.inspection), "{label}: inspect");
    }
    let mut input_below = base.clone();
    input_below.plan.budget.configured.input = Limit::Known(input_eq - 1);
    assert_eq!(
        encode(&input_below).err(),
        Some(Error::Capacity(e as usize)),
        "input U = E - 1 at encode"
    );
    assert_eq!(
        inspect(&input_below, &f0.wire).err(),
        Some(Error::Capacity(e as usize)),
        "input U = E - 1 at inspect"
    );

    // (b) configured.window binds (W - O - R - G - S = E, with input Unbounded).
    let win_eq = e + O + G + S;
    assert!(win_eq + 1 < 65_536, "precondition: configured window binds");
    let with_window = |w: u64| {
        let mut r = base.clone();
        r.plan.limits.native.input = Limit::Unbounded;
        r.plan.budget.configured.input = Limit::Unbounded;
        r.plan.budget.configured.window = Limit::Known(w);
        r
    };
    for (label, w, want_u) in [("win_above", win_eq + 1, e + 1), ("win_eq", win_eq, e)] {
        let r = with_window(w);
        let f = freeze(&r, label);
        assert_eq!(f.inspection.budget.usable, want_u as i64, "{label}: U");
        assert_eq!(inspect(&r, &f.wire), Ok(f.inspection), "{label}: inspect");
    }
    let win_below = with_window(win_eq - 1);
    assert_eq!(
        encode(&win_below).err(),
        Some(Error::Capacity(e as usize)),
        "window U = E - 1 at encode"
    );
    assert_eq!(
        inspect(&win_below, &f0.wire).err(),
        Some(Error::Capacity(e as usize)),
        "window U = E - 1 at inspect"
    );
}

/// ST2 system path: when active settings leave U smaller than the five-tool
/// text request estimate, `claim_text` + `Runtime::advance` refuses as Capacity
/// with zero arrivals and zero allowance debited.
#[test]
fn st2_s2_five_tool_advance_over_window_zero_arrival_c_normal_wp06() {
    let r = refuse_text("s2-adm-cap", |s| {
        s.budget.configured.input = Limit::Known(s.budget.growth + s.budget.safety + 1);
    });
    assert!(
        matches!(&r, Ok(Error::Capacity(_))) || matches!(&r, Err(w) if w == "Capacity"),
        "over-window 5-tool step not refused as Capacity: {r:?}"
    );
}

// ---------------------------------------------------------------------- ST3

/// ST3 frozen parameters and current limits on the five-tool shape. Offline
/// out-of-range parameters, unclosed tool schemas, and empty tool lists are
/// refused at encode and inspect; system-path out-of-range settings are refused
/// before any arrival with zero allowance debited.
#[test]
fn st3_s2_five_tool_frozen_params_and_current_limits_c_normal_wp06() {
    let tools = five_tools();
    let o = s2_offline();
    let base = s2_plan(
        &o,
        &[0],
        dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1),
        vec![group_log_list("call-1")],
        &tools,
        step_limits(9),
    );
    let control = freeze(&base, "st3 control");

    type Tweak = (&'static str, fn(&mut Resolved));
    let tweaks: [Tweak; 14] = [
        ("output_0", |r| r.plan.budget.output = 0),
        ("output_128", |r| r.plan.budget.output = 128),
        ("output_2047", |r| r.plan.budget.output = 2_047),
        ("output_2049", |r| r.plan.budget.output = 2_049),
        ("native_output_below_2048", |r| {
            r.plan.limits.native.output = Limit::Known(2_047)
        }),
        ("configured_output_below_2048", |r| {
            r.plan.budget.configured.output = Limit::Known(2_047)
        }),
        ("reasoning_1", |r| r.plan.budget.reasoning = 1),
        ("safety_zero", |r| r.plan.budget.safety = 0),
        ("credit_zero", |r| r.plan.credit = 0),
        ("credit_2", |r| r.plan.credit = 2),
        ("retry_limit_1", |r| r.plan.retry_limit = 1),
        ("empty_tools", |r| r.plan.tools.clear()),
        ("tool_schema_additional_true", |r| {
            r.plan.tools[0]["function"]["parameters"]["additionalProperties"] = json!(true);
        }),
        ("tool_schema_additional_missing", |r| {
            r.plan.tools[1]["function"]["parameters"]
                .as_object_mut()
                .expect("params")
                .remove("additionalProperties");
        }),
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
        ("s2-out-2049", |s| s.budget.output = 2_049),
        ("s2-out-128", |s| s.budget.output = 128),
        ("s2-reason-1", |s| s.budget.reasoning = 1),
        ("s2-safety-0", |s| s.budget.safety = 0),
    ];
    for (variant, tweak) in system {
        let res = refuse_text(variant, tweak);
        assert!(
            matches!(res, Ok(Error::Unsupported | Error::Invalid)),
            "{variant}: expected Unsupported or Invalid before send, got {res:?}"
        );
    }
}

// ---------------------------------------------------------------------- ST4

/// ST4 capability, identity, unknown/uncontrolled truncation capability,
/// `limit.request_bytes`, expiry, and unprovable shapes on the S2 five-tool
/// wire. Exercises offline `step_capabilities`, one-shot loopback P1
/// `fetch_step_capabilities`, `encode`/`inspect`, and `verify_step_model`.
#[test]
fn st4_s2_five_tool_capability_identity_and_truncation_c_normal_wp06() {
    let until = now_ms().expect("clock") + 500_000;

    // Positive controls: explicit truncation=false, pinned version, tools.choice includes "auto".
    let explicit_safe = catalog_bytes(|v| {
        target(v)["canonical_id"] = json!("deepseek/deepseek-v4.1-flash-1214");
        target(v)["version"] = json!("1214");
        target(v)["capabilities"]["truncation"] = json!(false);
        target(v)["capabilities"]["auto_truncate"] = json!(false);
        api_caps(v)["truncation"] = json!(false);
        api_caps(v)["auto_truncate"] = json!(false);
        api_caps(v)["tools"]["choice"] = json!(["auto", "none"]);
    });
    let parsed = step_capabilities(&explicit_safe, until).expect("explicit safe catalog");
    assert!(parsed.no_truncation && parsed.tools && parsed.adapter_rev == 2);

    // Unknown/uncontrolled truncation capability & identity negative controls.
    type Mutation = (&'static str, fn(&mut Value));
    let unsupported: [Mutation; 15] = [
        ("truncation_true", |v| {
            target(v)["capabilities"]["truncation"] = json!(true)
        }),
        ("truncation_unknown_str", |v| {
            target(v)["capabilities"]["truncation"] = json!("unknown")
        }),
        ("truncation_null", |v| {
            target(v)["capabilities"]["truncation"] = Value::Null
        }),
        ("auto_truncate_true", |v| {
            target(v)["capabilities"]["auto_truncate"] = json!(true)
        }),
        ("auto_truncate_unknown_str", |v| {
            target(v)["capabilities"]["auto_truncate"] = json!("unknown")
        }),
        ("api_truncation_true", |v| {
            api_caps(v)["truncation"] = json!(true)
        }),
        ("api_auto_truncate_auto", |v| {
            api_caps(v)["auto_truncate"] = json!("auto")
        }),
        ("compat_truncation_true", |v| {
            target(v)["api"]["chat-completions"]["compatibility"] = json!({ "truncation": true })
        }),
        ("compat_auto_truncate_unknown", |v| {
            target(v)["api"]["chat-completions"]["compatibility"] =
                json!({ "auto_truncate": "unknown" })
        }),
        ("canonical_id_mismatch", |v| {
            target(v)["canonical_id"] = json!("deepseek/deepseek-v4.1-flash")
        }),
        ("model_version_mismatch", |v| {
            target(v)["version"] = json!("1215")
        }),
        ("api_version_mismatch", |v| {
            target(v)["api"]["chat-completions"]["version"] = json!("v4")
        }),
        ("tools_choice_no_auto", |v| {
            api_caps(v)["tools"]["choice"] = json!(["none", "required"])
        }),
        ("tools_choice_not_array", |v| {
            api_caps(v)["tools"]["choice"] = json!("auto")
        }),
        ("stream_usage_false", |v| {
            api_caps(v)["stream_usage"] = json!(false)
        }),
    ];
    for (variant, f) in unsupported {
        assert_eq!(
            step_capabilities(&catalog_bytes(f), until).err(),
            Some(Error::Unsupported),
            "offline {variant}"
        );
    }

    // Authenticated P1 loopback rejects unknown truncation in one GET (no retry).
    for (variant, f) in [
        (
            "fetch_truncation_unknown",
            (|v: &mut Value| {
                target(v)["capabilities"]["truncation"] = json!("unknown");
            }) as fn(&mut Value),
        ),
        (
            "fetch_auto_truncate_true",
            (|v: &mut Value| {
                api_caps(v)["auto_truncate"] = json!(true);
            }) as fn(&mut Value),
        ),
    ] {
        let srv = CatalogServer::start(catalog_bytes(f));
        assert_eq!(
            fetch_step_capabilities(Endpoint::Loopback(srv.port), KEY).err(),
            Some(CatalogError::Unsupported),
            "{variant}"
        );
        assert_eq!(srv.arrivals(), 1, "{variant}: one GET, no retry");
    }

    // Authenticated rev-2 snapshot with five-tool multi-group wire:
    // test expiry, tampering, and `limit.request_bytes` exact byte boundary.
    let tools = five_tools();
    let o = s2_offline();
    let base_groups = vec![
        group_log_list("call-l"),
        group_read_and_query(&o, "call-r", "call-q"),
    ];
    let srv_ok = CatalogServer::start(catalog_bytes(|_| {}));
    let snap = fetch_step_capabilities(Endpoint::Loopback(srv_ok.port), KEY)
        .expect("authenticated rev-2 fetch");
    assert_eq!(srv_ok.arrivals(), 1, "one GET");
    let plan = s2_plan(
        &o,
        &[0, 1, 2],
        dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 2),
        base_groups.clone(),
        &tools,
        snap.limits.clone(),
    );
    let frozen = freeze(&plan, "authenticated 5-tool wire");
    let wire_len = frozen.wire.len() as u64;
    check_step_wire(&plan, &frozen.wire);

    {
        let _clock = Clock::at(snap.limits.valid_until_ms - 1);
        assert!(encode(&plan).is_ok(), "1 ms before expiry");
    }
    for at in [snap.limits.valid_until_ms, snap.limits.valid_until_ms + 1] {
        let _clock = Clock::at(at);
        assert_eq!(
            encode(&plan).err(),
            Some(Error::Unsupported),
            "expired at {at}"
        );
    }

    // Exact `limit.request_bytes` boundary on authenticated rev-2 snapshot.
    let with_req_bytes = |cap: Value| {
        let mut v: Value = serde_json::from_slice(&catalog_bytes(|_| {})).expect("catalog json");
        target(&mut v)["limit"]["request_bytes"] = cap;
        let body = serde_json::to_vec(&v).expect("bytes");
        let srv = CatalogServer::start(body);
        let s = fetch_step_capabilities(Endpoint::Loopback(srv.port), KEY)
            .expect("fetch with request_bytes");
        let mut r = plan.clone();
        r.plan.limits = s.limits;
        encode(&r)
    };
    assert!(
        with_req_bytes(json!(wire_len)).is_ok(),
        "request_bytes == wire.len() admitted"
    );
    assert_eq!(
        with_req_bytes(json!(wire_len - 1)).err(),
        Some(Error::Capacity(wire_len as usize)),
        "request_bytes == wire.len() - 1 refused as Capacity"
    );
    assert_eq!(
        with_req_bytes(json!(0)).err(),
        Some(Error::Unsupported),
        "request_bytes == 0 refused as Unsupported"
    );

    // Unprovable 5-tool shapes on controlled limits: unknown/false truncation,
    // non-AfterHistory layouts, implicit unbounded, overflow, image marker.
    let ctrl_lim = step_limits(9);
    let ctrl = s2_plan(
        &o,
        &[0],
        dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1),
        base_groups,
        &tools,
        ctrl_lim.clone(),
    );
    let ctrl_frozen = freeze(&ctrl, "st4 controlled 5-tool");
    type PlanTweak = (&'static str, fn(&mut Resolved));
    let unprovable: [PlanTweak; 11] = [
        ("no_truncation_false", |r| {
            r.plan.limits.no_truncation = false
        }),
        ("tools_false", |r| r.plan.limits.tools = false),
        ("layout_head_only", |r| {
            r.plan.limits.layout = Layout::HeadOnly
        }),
        ("layout_unknown", |r| r.plan.limits.layout = Layout::Unknown),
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
        ("safety_overflow", |r| r.plan.budget.safety = u64::MAX),
        ("window_overflow", |r| {
            r.plan.limits.native.window = Limit::Known(i64::MAX as u64 + 1)
        }),
        ("image_marker_in_trusted", |r| {
            r.plan.trusted.push_str("<｜deepseek_image｜>");
        }),
        ("image_marker_in_tool_result", |r| {
            r.plan.step.as_mut().expect("step").groups[0].results[0]
                .content
                .push_str("<｜deepseek_image｜>");
        }),
    ];
    for (variant, tweak) in unprovable {
        let mut r = ctrl.clone();
        tweak(&mut r);
        assert_eq!(
            encode(&r).err(),
            Some(Error::Unsupported),
            "{variant}: encode"
        );
        assert!(
            inspect(&r, &ctrl_frozen.wire).is_err(),
            "{variant}: inspect"
        );
    }

    // Response identity verification (`verify_step_model`) on live & loopback.
    let live_lim = ModelLimits {
        endpoint: Endpoint::OpenCode,
        ..snap.limits
    };
    assert_eq!(
        verify_step_model(&live_lim, &saved(None)).err(),
        Some(Error::Unsupported),
        "live missing model"
    );
    assert_eq!(
        verify_step_model(&live_lim, &saved(Some("deepseek-v4.1-flash-free"))).err(),
        Some(Error::Unsupported),
        "live wrong model"
    );
    assert!(verify_step_model(&live_lim, &saved(Some(MODEL))).is_ok());
    assert!(verify_step_model(&live_lim, &saved(Some("deepseek-v4.1-flash-1214"))).is_ok());
    let mut wrong_rev = ctrl_lim;
    wrong_rev.adapter_rev = 1;
    assert_eq!(
        verify_step_model(&wrong_rev, &saved(Some(MODEL))).err(),
        Some(Error::Unsupported),
        "verify_step_model rejects adapter_rev=1"
    );
    // Ensure catalog removal helper works for missing tools on S2 path too.
    let no_tools = catalog_bytes(|v| {
        remove(&mut target(v)["capabilities"], "tools");
        remove(api_caps(v), "tools");
    });
    assert_eq!(
        step_capabilities(&no_tools, until).err(),
        Some(Error::Unsupported),
        "missing tools capability"
    );
}

// ---------------------------------------------------------------------- ST5

/// ST5 legacy v1 protection against the S2 five-tool shape. Authenticated rev-1
/// snapshots still admit only the WP05 legacy 1-pair tool-free `output=128`
/// shape and refuse the five tools, long history, `output=2048`, and step tool
/// chains. Public `Calls` refuses any five-tool step plan with zero arrivals.
#[test]
fn st5_s2_legacy_v1_protected_against_five_tool_shape_c_normal_wp06() {
    let srv = CatalogServer::start(catalog_bytes(|_| {}));
    let v1 = fetch_capabilities(Endpoint::Loopback(srv.port), KEY).expect("rev-1 fetch");
    let v2 = fetch_step_capabilities(Endpoint::Loopback(srv.port), KEY).expect("rev-2 fetch");
    assert_eq!(v1.limits.adapter_rev, 1);
    assert_eq!(v2.limits.adapter_rev, 2);

    let tools = five_tools();
    let o = s2_offline();
    let legacy = legacy_s2_plan(&o, v1.limits.clone());
    freeze(&legacy, "legacy v1 control");

    type Tweak = (&'static str, fn(&mut Resolved, &S2Offline, &[Value]));
    let refused: [Tweak; 5] = [
        ("five_tools_on_v1", |r, _, t| r.plan.tools = t.to_vec()),
        ("long_history_on_v1", |r, o, _| {
            for &i in &[1usize, 2, 3] {
                for (s, text) in &o.pairs[i] {
                    r.plan.history.push(s.clone());
                    r.history.push(text.clone());
                }
            }
        }),
        ("output_2048_on_v1", |r, _, _| {
            r.plan.budget.output = O;
            r.plan.budget.configured.output = Limit::Unbounded;
        }),
        ("non_source_step_on_v1", |r, _, t| {
            r.plan.tools = t.to_vec();
            r.plan.step = Some(StepContext {
                ordinal: 1,
                groups: vec![group_log_list("call-v1-step")],
            });
        }),
        ("rev2_proof_on_legacy", |r, _, _| {
            r.plan.limits.adapter_rev = 2;
        }),
    ];
    for (variant, tweak) in refused {
        let mut r = legacy.clone();
        tweak(&mut r, &o, &tools);
        assert_eq!(encode(&r).err(), Some(Error::Unsupported), "{variant}");
    }
    let cross = legacy_s2_plan(&o, v2.limits);
    assert_eq!(
        encode(&cross).err(),
        Some(Error::Unsupported),
        "authenticated rev-2 snapshot refused for legacy step-free plan"
    );
    assert_eq!(srv.arrivals(), 2, "admission made no extra catalog fetches");

    // Public `Calls` refuses any five-tool step plan (both ordinal 0 and ordinal 1):
    // zero arrivals, legal slot snapshot is None, and durable tx/event/receipt heads
    // remain unchanged on reopen (never treating `Err(Invalid)` as non-existence).
    let before = {
        let store = Store::open(&o.dir).expect("open store before public Calls refusal");
        store.status().expect("status before")
    };
    let peer = Peer::new();
    let trusted = dynamic_trusted(1, "2026-12-24T00:00:00.000Z", "none", 1);
    let plan0 = s2_plan(
        &o,
        &[0, 1],
        trusted.clone(),
        Vec::new(),
        &tools,
        step_limits(peer.port()),
    )
    .plan;
    let plan1 = s2_plan(
        &o,
        &[0, 1],
        trusted,
        vec![group_log_list("call-pub")],
        &tools,
        step_limits(peer.port()),
    )
    .plan;
    let q = open(&o.dir);
    for (label, plan) in [("ord0", &plan0), ("ord1", &plan1)] {
        assert_eq!(
            q.prepare_call(&o.token, &format!("s2-leg-prep-{label}"), plan.clone())
                .err(),
            Some(Error::Denied),
            "public prepare_call accepted five-tool step ({label})"
        );
        assert_eq!(
            q.begin_send(
                &o.token,
                &format!("s2-leg-begin-{label}"),
                plan.clone(),
                KEY.into()
            )
            .err(),
            Some(Error::Denied),
            "public begin_send issued permit for five-tool step ({label})"
        );
    }
    assert_eq!(
        q.call_snapshot(&o.token, &plan0.slot()),
        Ok(None),
        "no slot created on legal ordinal-0 slot"
    );
    assert!(peer.bodies().is_empty(), "refused legacy request arrived");
    close(q);

    let store = Store::open(&o.dir).expect("reopen store after public Calls refusal");
    let after = store.status().expect("status after");
    assert_eq!(after.tx_head, before.tx_head, "no tx committed on refusal");
    assert_eq!(
        after.event_head, before.event_head,
        "no event committed on refusal"
    );
    assert_eq!(after.events, before.events, "event count unchanged");
    assert_eq!(after.receipts, before.receipts, "receipt count unchanged");
    let h = store.authenticate(&o.token).expect("authenticate owner");
    for key in [
        "s2-leg-prep-ord0",
        "s2-leg-begin-ord0",
        "s2-leg-prep-ord1",
        "s2-leg-begin-ord1",
    ] {
        assert_eq!(
            h.receipt(key),
            Ok(None),
            "no durable receipt recorded for refused key {key}"
        );
    }
}
