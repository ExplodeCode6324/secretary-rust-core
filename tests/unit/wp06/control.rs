//! WP06 S1 a51 controlled and replay groups (docs/fix/2026-12-24-issue16-wp06/
//! cases.zh-CN.md §5.1 L1, L2, L3, L4e, L5; §3 E1–E4, E8).
//!
//! Lane `c` and `r` only. Every case runs the real Queue, Store, Main
//! accept/claim and `Runtime::advance` through the production loopback
//! transport against the independent `Peer`. Evidence comes from three
//! sources that do not share code: the peer's received request bodies, the
//! `runtime_read_io` probe emitted on the advancing thread immediately before
//! each `Queue::read`, and the authorized `Queue::turn` view. Replies are
//! queued only right before the advance that may consume them, so a request
//! that should never be sent shows up as an extra arrival.
//!
//! Where the frozen contract fixes only an invariant (for example that a
//! consumed step cannot send again), the assertion checks that invariant:
//! either a refusal or the step's recorded result, and never a new send or
//! read. Mode defaults to `Default`; L1 also runs `Strict`.
//!
//! L4 (SIGKILL), H1–H6, L6, L7, storage and ST belong to other modules.
use super::fixture::*;
use crate::queue::Queue;
use crate::runtime::{Mode, Runtime, StepRef, Yield};
use crate::{Error, Receipt, SourceId};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

const ANSWER: &str = "The code was read from the original.";
const GUIDE: &str = "Guidance G-7: answer in exactly one line.";
const DRAFT: &str = "Draft text beside a tool call.";

// ----------------------------------------------------------------- helpers

macro_rules! cases {
    ($($name:ident => $body:expr;)*) => {$(
        #[test]
        fn $name() {
            bounded(stringify!($name), || $body);
        }
    )*};
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn next(r: Result<Yield, Error>, what: &str) -> StepRef {
    match r {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: want Yield::Next, got {other:?}"),
    }
}

fn output(r: Result<Yield, Error>, what: &str) -> String {
    match r {
        Ok(Yield::Output(response)) => response,
        other => panic!("{what}: want Yield::Output, got {other:?}"),
    }
}

fn wait(r: Result<Yield, Error>, what: &str) -> String {
    match r {
        Ok(Yield::Wait(reason)) => reason,
        other => panic!("{what}: want Yield::Wait, got {other:?}"),
    }
}

/// The earliest guard stopped the step: an error or a typed wait.
fn refused(r: &Result<Yield, Error>) -> bool {
    matches!(r, Err(_) | Ok(Yield::Wait(_)))
}

/// A consumed step advanced again: refused, or its own recorded result.
fn settled(r: &Result<Yield, Error>, recorded: &Yield) -> bool {
    match r {
        Err(_) | Ok(Yield::Wait(_)) => true,
        Ok(y) => y == recorded,
    }
}

struct Turn {
    id: SourceId,
    step: StepRef,
    candidate: String,
}

/// Accepts and claims a fresh turn under `key` and reads its host-issued
/// candidate reference.
fn start(q: &Queue, d: &Domain, key: &str, s: crate::runtime::Settings) -> Turn {
    let receipt = accept(q, d.token(), &d.source, key);
    let step = q
        .main_claim(d.token(), &format!("{key}-claim"), &receipt.source_id, s)
        .expect("main_claim");
    let view = turn(q, d.token(), &receipt.source_id);
    assert_eq!(view.step, step, "{key}: claimed step is the current step");
    Turn {
        id: receipt.source_id,
        step,
        candidate: view.candidate,
    }
}

/// Completes a turn from `step` via one real controlled `log_read` followed
/// by a published answer (Main requires a successful read before output).
#[allow(clippy::too_many_arguments)]
fn finish_with_read(
    q: &Queue,
    d: &Domain,
    t: &Turn,
    step: StepRef,
    call_id: &str,
    response: &str,
    what: &str,
    stages: &Stages,
) -> String {
    let (reads, sent) = (stages.reads(), d.peer.count());
    d.peer.reply(tool(call_id, &ref_args(&t.candidate)));
    let next_step = next(advance(q, d.token(), &step), what);
    assert_eq!(stages.reads(), reads + 1, "{what}: one read");
    d.peer.reply(answer(response));
    let out = output(advance(q, d.token(), &next_step), what);
    let bodies = d.peer.bodies();
    assert_eq!(bodies.len(), sent + 2, "{what}: two requests");
    let (_, result) = paired(&bodies[sent + 1], call_id);
    assert!(mentions(&result, &d.text), "{what}: page carried");
    assert_eq!(
        turn(q, d.token(), &t.id).output.as_deref(),
        Some(response),
        "{what}: published output"
    );
    out
}

/// An independent turn reads the original and reaches a published answer.
fn progress(q: &Queue, d: &Domain, key: &str, stages: &Stages) {
    let t = start(q, d, key, settings(&d.peer));
    finish_with_read(
        q,
        d,
        &t,
        t.step.clone(),
        "call_ok",
        "Independent turn answered.",
        key,
        stages,
    );
}

/// A fresh turn reads the original once and answers. Used as recovery.
fn read_once(q: &Queue, d: &Domain, key: &str, stages: &Stages) {
    let t = start(q, d, key, settings(&d.peer));
    finish_with_read(q, d, &t, t.step.clone(), "call_ok", ANSWER, key, stages);
}

/// No request body and no turn evidence discloses the original text.
fn undisclosed(q: &Queue, d: &Domain, id: &SourceId, from: usize) {
    for (i, body) in d.peer.bodies().iter().enumerate().skip(from) {
        assert!(
            !mentions(body, &d.text),
            "request {i} discloses the original"
        );
    }
    if let Ok(v) = q.turn(d.token(), id) {
        for r in &v.reads {
            assert!(
                r.result
                    .as_ref()
                    .is_none_or(|x| !x.content.contains(&d.text)),
                "read evidence discloses the original"
            );
        }
        for g in &v.groups {
            assert!(
                g.results.iter().all(|x| !x.content.contains(&d.text)),
                "group result discloses the original"
            );
        }
    }
}

/// Drives `step` until it stops (output, wait or error), at most `max` times.
fn drive(q: &Queue, token: &str, mut step: StepRef, max: usize) -> Result<Yield, Error> {
    for _ in 0..max {
        match advance(q, token, &step) {
            Ok(Yield::Next(s)) => step = s,
            stop => return stop,
        }
    }
    Ok(Yield::Next(step))
}

/// Request body `i`, which must exist.
fn body(d: &Domain, i: usize) -> Value {
    let bodies = d.peer.bodies();
    assert!(
        i < bodies.len(),
        "request {i} missing ({} sent)",
        bodies.len()
    );
    bodies[i].clone()
}

/// Whether any message in the request carries or answers call `id`.
fn carries(body: &Value, id: &str) -> bool {
    messages(body).iter().any(|m| {
        m["tool_call_id"] == id
            || m["tool_calls"]
                .as_array()
                .is_some_and(|c| c.iter().any(|e| e["id"] == id))
    })
}

// ------------------------------------------------------------- L1 control

/// L1: Saved → ToolKey → one read → ordered pairing → the next frozen request
/// carries the page and its source span → role acceptance; restart keeps
/// the evidence and sends nothing.
fn l1(mode: Mode) {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let mut s = settings(&d.peer);
    s.mode = mode;

    // Accept writes one durable followup and no result; claim binds this turn.
    let receipt = accept(&q, token, &d.source, "l1");
    assert_eq!(receipt.followups.len(), 1, "accept followups");
    assert_eq!(receipt.result, None, "accept result");
    let id = receipt.source_id.clone();
    let step0 = q
        .main_claim(token, "l1-claim", &id, s.clone())
        .expect("main_claim");
    assert_eq!(
        (step0.role.as_str(), &step0.owner, step0.ordinal),
        ("Main", &id, 0),
        "claimed step"
    );
    // Original key returns the original step; a second claim is refused.
    assert_eq!(
        q.main_claim(token, "l1-claim", &id, s.clone())
            .ok()
            .as_ref(),
        Some(&step0),
        "claim replay"
    );
    assert!(
        q.main_claim(token, "l1-claim-again", &id, s.clone())
            .is_err(),
        "second claim of the same turn"
    );

    let v0 = turn(&q, token, &id);
    assert_eq!(v0.step, step0);
    assert!(
        v0.reads.is_empty() && v0.groups.is_empty(),
        "no evidence yet"
    );
    assert_eq!((v0.output.as_deref(), v0.used), (None, 0));
    let candidate = v0.candidate.clone();
    assert!(
        uuid::Uuid::parse_str(&candidate).is_ok(),
        "candidate is an opaque UUID"
    );
    assert!(!candidate.contains(&d.source.0), "candidate embeds the id");

    // Step 0: one log_read call through the actual transport.
    let args = ref_args(&candidate);
    d.peer.reply(tool("call_1", &args));
    let stages = Stages::install();
    let step1 = next(advance(&q, token, &step0), "step 0");
    assert_eq!(
        (&step1.owner, step1.ordinal, step1.role.as_str()),
        (&id, 1, "Main"),
        "derived step"
    );
    assert_eq!(stages.reads(), 1, "read I/O in step 0");
    assert_eq!(stages.count("call_outbound"), 1, "one outbound in step 0");
    // Saved before ToolKey, ToolKey and attempt before I/O, settle after I/O.
    let out = stages.position("call_outbound", 0).expect("outbound");
    let reg = stages
        .position("before_register", out)
        .expect("register after Saved");
    let pre = stages
        .position("before_read", reg)
        .expect("ToolKey before read");
    let io = stages
        .position("runtime_read_io", pre)
        .expect("read after ToolKey");
    let post = stages.position("after_read", io).expect("after read");
    stages
        .position("after_settle", post)
        .unwrap_or_else(|| panic!("settle after read: {:?}", stages.list()));

    let bodies = d.peer.bodies();
    assert_eq!(bodies.len(), 1, "requests after step 0");
    assert!(d.peer.authorized(), "controlled bearer");
    let b0 = &bodies[0];
    log_read_only(b0);
    assert_eq!(
        (&b0["model"], &b0["max_tokens"], &b0["thinking"]["type"]),
        (&json!(MODEL), &json!(2048), &json!("disabled")),
        "frozen request parameters"
    );
    assert!(mentions(b0, INPUT), "current input");
    assert!(mentions(b0, &candidate), "candidate offered to the model");
    assert!(!mentions(b0, &d.text), "original before any read");
    assert!(!mentions(b0, &d.source.0), "raw source id exposed");
    assert!(!mentions(b0, KEY), "credential in body");
    assert_eq!(tool_messages(b0), 0, "no tool result yet");

    let v1 = turn(&q, token, &id);
    assert_eq!(v1.step, step1);
    assert_eq!(v1.used, 1, "allowance used after one send");
    assert!(v1.revision > v0.revision, "group commit moves the revision");
    assert_eq!(v1.reads.len(), 1, "read evidence");
    let r = &v1.reads[0];
    assert_eq!(
        (r.ordinal, r.call_id.as_str(), r.attempts, r.paired),
        (0, "call_1", 1, true),
        "read evidence identity"
    );
    assert!(!r.response_id.is_empty(), "response id");
    assert!(
        !r.command_id.is_empty() && r.command_id != "call_1" && !r.command_id.contains(&candidate),
        "host-chosen command key"
    );
    let res = r.result.as_ref().expect("settled read result");
    assert_eq!(res.call_id, "call_1");
    assert!(res.content.contains(&d.text), "page content");
    let span = res.source.as_ref().expect("result source span");
    assert_eq!(
        (&span.source, span.start, span.end),
        (&d.source, 0, d.text.len()),
        "source span"
    );
    // The span resolves back to the original bytes.
    let page = q
        .read(token, &span.source, span.start, span.end - span.start, WAIT)
        .expect("read span");
    assert_eq!(page.bytes, d.text.as_bytes(), "span bytes");
    assert_eq!(v1.groups.len(), 1, "closed groups");
    let g = &v1.groups[0];
    assert_eq!((g.calls.len(), g.results.len()), (1, 1), "group size");
    assert_eq!(
        (
            &g.calls[0]["id"],
            &g.calls[0]["type"],
            &g.calls[0]["function"]["name"],
            &g.calls[0]["function"]["arguments"]
        ),
        (
            &json!("call_1"),
            &json!("function"),
            &json!("log_read"),
            &json!(args)
        ),
        "group call"
    );
    assert_eq!(&g.results[0], res, "group result is the read result");

    // Step 1: the next request carries the paired page; the answer finishes.
    d.peer.reply(answer(ANSWER));
    let response = output(advance(&q, token, &step1), "step 1");
    assert!(!response.is_empty(), "response id");
    assert_eq!(stages.reads(), 1, "no read in the final step");
    let b1 = body(&d, 1);
    assert_eq!(d.peer.count(), 2, "requests");
    log_read_only(&b1);
    assert_eq!(b1["tools"], b0["tools"], "tool definitions frozen");
    let (entry, result) = paired(&b1, "call_1");
    assert_eq!(
        (&entry["function"]["name"], &entry["function"]["arguments"]),
        (&json!("log_read"), &json!(args)),
        "replayed call"
    );
    assert!(mentions(&result, &d.text), "next request carries the page");
    let msgs = messages(&b1);
    let n = msgs.len();
    assert_eq!(
        (msgs[n - 2]["role"].as_str(), msgs[n - 1]["role"].as_str()),
        (Some("assistant"), Some("tool")),
        "group closes the request"
    );
    let input_at = msgs
        .iter()
        .rposition(|m| m["role"] == "user" && mentions(m, INPUT))
        .expect("current input");
    assert_eq!(input_at, n - 3, "group follows the current input");

    let v2 = turn(&q, token, &id);
    assert_eq!(v2.output.as_deref(), Some(ANSWER), "published output");
    assert_eq!(v2.used, 2);
    assert_eq!(v2.reads, v1.reads, "read evidence unchanged");
    let done = Yield::Output(response);
    let again = advance(&q, token, &step1);
    assert!(settled(&again, &done), "finished step again: {again:?}");
    assert_eq!(d.peer.count(), 2, "no resend of a finished step");

    // Cold restart: evidence and output survive; nothing is sent or read.
    close(q);
    let q = open(&d.dir);
    let v3 = turn(&q, token, &id);
    assert_eq!(
        (&v3.reads, &v3.groups, &v3.output, v3.used),
        (&v2.reads, &v2.groups, &v2.output, v2.used),
        "turn after restart"
    );
    let again = advance(&q, token, &step1);
    assert!(settled(&again, &done), "after restart: {again:?}");
    let again = advance(&q, token, &v3.step);
    assert!(
        settled(&again, &done),
        "current step after restart: {again:?}"
    );
    assert_eq!((d.peer.count(), stages.reads()), (2, 1), "after restart");
    close(q);
}

/// L1/H6 within a51: only the host-issued candidate of this turn locates the
/// original. Each rejected reference is a correctable result with zero read
/// and no disclosure, and a real but unlisted id is indistinguishable from
/// an unknown one.
fn l1_refs() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let stages = Stages::install();
    // Another turn's candidate, issued and finished first via a real read.
    let other = start(&q, &d, "other", settings(&d.peer));
    finish_with_read(
        &q,
        &d,
        &other,
        other.step.clone(),
        "call_other",
        ANSWER,
        "other turn",
        &stages,
    );

    let forged = uuid::Uuid::new_v4().to_string();
    let variants: [(&str, String); 4] = [
        ("bare_source_id", d.source.0.clone()),
        ("forged_uuid", forged),
        ("other_turn", other.candidate.clone()),
        ("free_text", "the original that contains the code".into()),
    ];
    let mut contents = Vec::new();
    for (name, value) in variants {
        let t = start(&q, &d, &format!("ref-{name}"), settings(&d.peer));
        assert_ne!(t.candidate, other.candidate, "{name}: per-turn candidate");
        let (reads, sent) = (stages.reads(), d.peer.count());
        d.peer.reply(tool("call_r", &ref_args(&value)));
        let s1 = next(advance(&q, token, &t.step), name);
        assert_eq!(
            stages.reads(),
            reads,
            "{name}: rejected reference reads nothing"
        );
        let v = turn(&q, token, &t.id);
        assert!(
            v.reads
                .iter()
                .all(|r| r.attempts == 0 && r.result.as_ref().is_none_or(|x| x.source.is_none())),
            "{name}: no source-backed read"
        );
        assert_eq!(v.groups.len(), 1, "{name}: correctable group closed");
        let content = v.groups[0].results[0].content.replace(&value, "<ref>");
        contents.push((name, content));
        undisclosed(&q, &d, &t.id, sent);
        // Recover through the turn's genuine candidate, then publish.
        finish_with_read(&q, &d, &t, s1, "call_ok", ANSWER, name, &stages);
        let b1 = body(&d, sent + 1);
        let (_, result) = paired(&b1, "call_r");
        assert!(!mentions(&b1, &d.text), "{name}: next request discloses");
        assert!(!mentions(&result, &d.text), "{name}: result discloses");
    }
    assert_eq!(
        contents[0].1, contents[1].1,
        "unlisted real id and unknown id must be indistinguishable"
    );
    // Control: the genuine candidate still reads.
    read_once(&q, &d, "ref-genuine", &stages);
    close(q);
}

// -------------------------------------------------------- L2 single changes

fn l2_stale_step() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "stale", settings(&d.peer));
    d.peer.reply(tool("call_1", &ref_args(&t.candidate)));
    let stages = Stages::install();
    let first = advance(&q, token, &t.step).expect("step 0");
    let Yield::Next(s1) = first.clone() else {
        panic!("step 0: want Next, got {first:?}")
    };
    let before = turn(&q, token, &t.id);

    let again = advance(&q, token, &t.step);
    assert!(settled(&again, &first), "consumed step again: {again:?}");
    let forgeries: [(&str, fn(&mut StepRef, &SourceId)); 4] = [
        ("generation", |s, _| s.generation += 1),
        ("ordinal", |s, _| s.ordinal += 1),
        ("revision", |s, _| s.revision += 1),
        ("owner", |s, other| s.owner = other.clone()),
    ];
    for (what, forge) in forgeries {
        let mut forged = s1.clone();
        forge(&mut forged, &d.source);
        let r = advance(&q, token, &forged);
        assert!(refused(&r), "forged {what}: {r:?}");
    }
    assert_eq!((d.peer.count(), stages.reads()), (1, 1), "no send or read");
    let after = turn(&q, token, &t.id);
    assert_eq!(
        (&after.step, &after.reads, &after.groups, after.used),
        (&before.step, &before.reads, &before.groups, before.used),
        "turn unchanged by refusals"
    );
    d.peer.reply(answer(ANSWER));
    output(advance(&q, token, &s1), "current step");
    assert_eq!(d.peer.count(), 2);
    close(q);
}

fn l2_wrong_role() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "role", settings(&d.peer));
    let stages = Stages::install();
    let mut forged = t.step.clone();
    forged.role = "Worker".into();
    let r = advance(&q, token, &forged);
    assert!(refused(&r), "wrong role: {r:?}");
    // Another authenticated principal can neither advance nor observe it.
    let r = Runtime::new(&q, &d.creds.q).advance(&t.step, KEY.into());
    assert!(r.is_err(), "unprivileged principal advanced: {r:?}");
    assert!(
        q.turn(&d.creds.q, &t.id).is_err(),
        "unprivileged principal reads the turn"
    );
    assert_eq!((d.peer.count(), stages.reads()), (0, 0), "no send or read");
    finish_with_read(
        &q,
        &d,
        &t,
        t.step.clone(),
        "call_ok",
        ANSWER,
        "genuine step",
        &stages,
    );
    assert_eq!(d.peer.count(), 2);
    close(q);
}

fn l2_exhausted() {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let mut s = settings(&d.peer);
    s.allowance = 1;
    let t = start(&q, &d, "quota", s);
    d.peer.reply(tool("call_1", &ref_args(&t.candidate)));
    let s1 = next(advance(&q, token, &t.step), "step 0");
    assert_eq!(turn(&q, token, &t.id).used, 1);
    assert_eq!(wait(advance(&q, token, &s1), "exhausted"), "Quota");
    assert_eq!(d.peer.count(), 1, "no send past the allowance");
    let v = turn(&q, token, &t.id);
    assert!(v.parked.is_some(), "parked with a reason");
    assert_eq!((v.used, v.reads.len(), v.groups.len()), (1, 1, 1), "kept");
    // Restart does not reset the allowance.
    close(q);
    q = open(&d.dir);
    let cur = turn(&q, token, &t.id).step;
    assert_eq!(wait(advance(&q, token, &cur), "after restart"), "Quota");
    assert_eq!((d.peer.count(), turn(&q, token, &t.id).used), (1, 1));
    close(q);
}

/// Changed settings are simulated by guidance (one revision step).
fn l2_changed() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "changed", settings(&d.peer));
    let receipt: Receipt = q
        .guide_turn(token, "changed-guide", &t.step, GUIDE)
        .expect("guide_turn");
    assert_eq!(
        q.guide_turn(token, "changed-guide", &t.step, GUIDE).ok(),
        Some(receipt),
        "guidance key replay"
    );
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "stale step sent: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (0, 0));
    let cur = turn(&q, token, &t.id).step;
    assert_eq!(
        (cur.ordinal, &cur.owner),
        (t.step.ordinal, &t.step.owner),
        "same position"
    );
    assert!(cur.revision > t.step.revision, "new revision");
    finish_with_read(&q, &d, &t, cur, "call_ok", ANSWER, "current step", &stages);
    assert_eq!(d.peer.count(), 2);
    assert!(
        mentions(&body(&d, 0), GUIDE),
        "first request carries guidance"
    );
    assert!(
        mentions(&body(&d, 1), GUIDE),
        "second request carries guidance"
    );
    close(q);
}

fn l2_cancelled() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let stages = Stages::install();
    // Before any send.
    let t = start(&q, &d, "cancel", settings(&d.peer));
    let c = q
        .cancel_turn(token, "cancel-a", &t.step)
        .expect("cancel_turn");
    assert_eq!(
        q.cancel_turn(token, "cancel-a", &t.step).ok(),
        Some(c),
        "cancel key replay"
    );
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "cancelled step: {r:?}");
    let cur = turn(&q, token, &t.id).step;
    let r = advance(&q, token, &cur);
    assert!(refused(&r), "current step of a cancelled turn: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (0, 0));

    // After a committed group: cancellation keeps committed facts.
    let t2 = start(&q, &d, "cancel-late", settings(&d.peer));
    d.peer.reply(tool("call_1", &ref_args(&t2.candidate)));
    let s1 = next(advance(&q, token, &t2.step), "step 0");
    q.cancel_turn(token, "cancel-b", &s1).expect("cancel_turn");
    let r = advance(&q, token, &s1);
    assert!(refused(&r), "cancelled step 1: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (1, 1));
    let v = turn(&q, token, &t2.id);
    assert_eq!(
        (v.reads.len(), v.groups.len(), v.output.as_deref()),
        (1, 1, None),
        "committed evidence kept"
    );
    assert!(v.reads[0].paired, "committed pairing kept");
    progress(&q, &d, "cancel-unrelated", &stages);
    close(q);
}

/// A structurally valid call to an undefined tool is a correctable result.
fn l2_unlisted() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "unlisted", settings(&d.peer));
    d.peer
        .reply(calls(&[("call_x", "log_write", &ref_args(&t.candidate))]));
    let stages = Stages::install();
    let s1 = next(advance(&q, token, &t.step), "unlisted call");
    assert_eq!(stages.reads(), 0, "undefined tool executed");
    let v = turn(&q, token, &t.id);
    assert_eq!(v.groups.len(), 1, "correctable group");
    assert_eq!(v.groups[0].results[0].call_id, "call_x");
    undisclosed(&q, &d, &t.id, 0);
    finish_with_read(
        &q,
        &d,
        &t,
        s1,
        "call_ok",
        ANSWER,
        "after correction",
        &stages,
    );
    let b1 = body(&d, 1);
    log_read_only(&b1);
    let (entry, result) = paired(&b1, "call_x");
    assert_eq!(entry["function"]["name"], "log_write");
    assert!(!mentions(&b1, &d.text));
    assert!(!mentions(&result, &d.text));
    close(q);
}

/// Revocation after claim: dereference and page reads recheck the current
/// grant, so nothing is disclosed; restoring the grant recovers.
fn l2_revoked() {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "revoked", settings(&d.peer));
    close(q);
    set_read(&d.dir, &d.creds, &d.source, false);
    q = open(&d.dir);
    let stages = Stages::install();
    d.peer.reply(tool("call_1", &ref_args(&t.candidate)));
    d.peer.reply(answer(ANSWER));
    let stop = drive(&q, token, t.step.clone(), 3);
    assert!(
        !matches!(stop, Ok(Yield::Next(_))),
        "revoked turn still advancing: {stop:?}"
    );
    undisclosed(&q, &d, &t.id, 0);
    if let Ok(v) = q.turn(token, &t.id) {
        assert!(
            v.output.as_deref().is_none_or(|o| !o.contains(&d.text)),
            "output discloses"
        );
    }
    d.peer.clear();
    close(q);
    set_read(&d.dir, &d.creds, &d.source, true);
    q = open(&d.dir);
    read_once(&q, &d, "revoked-restored", &stages);
    close(q);
}

/// Malformed but structurally valid arguments: typed correctable result,
/// zero reads, then the turn still finishes.
fn l2_bad_args() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let stages = Stages::install();
    type Args = fn(&str, &SourceId) -> Value;
    let variants: [(&str, Args); 5] = [
        ("negative_offset", |c, _| json!({ "ref": c, "offset": -1 })),
        ("extra_field", |c, s| json!({ "ref": c, "source_id": s.0 })),
        ("wrong_type", |_, _| json!({ "ref": 5 })),
        ("missing_ref", |_, _| json!({})),
        ("empty_ref", |_, _| json!({ "ref": "" })),
    ];
    for (name, make) in variants {
        let t = start(&q, &d, &format!("bad-{name}"), settings(&d.peer));
        let (reads, sent) = (stages.reads(), d.peer.count());
        d.peer
            .reply(tool("call_b", &make(&t.candidate, &d.source).to_string()));
        let s1 = next(advance(&q, token, &t.step), name);
        assert_eq!(stages.reads(), reads, "{name}: read on bad arguments");
        undisclosed(&q, &d, &t.id, sent);
        finish_with_read(&q, &d, &t, s1, "call_ok", ANSWER, name, &stages);
        let b1 = body(&d, sent + 1);
        let (_, result) = paired(&b1, "call_b");
        assert!(!mentions(&b1, &d.text), "{name}: next request discloses");
        assert!(!mentions(&result, &d.text), "{name}: disclosure");
    }
    close(q);
}

/// One valid call next to an unparseable one: the whole group is refused
/// before dispatch, also after restart.
fn l2_partial_group() {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "partial", settings(&d.peer));
    d.peer.reply(calls(&[
        ("call_1", "log_read", &ref_args(&t.candidate)),
        ("call_2", "log_read", r#"{"ref":"#),
    ]));
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "partial group: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (1, 0), "no dispatch");
    let v = turn(&q, token, &t.id);
    assert!(
        v.reads.is_empty() && v.groups.is_empty(),
        "no partial group"
    );
    assert_eq!(v.output, None);
    close(q);
    q = open(&d.dir);
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "after restart: {r:?}");
    assert_eq!(
        (d.peer.count(), stages.reads()),
        (1, 0),
        "no resend or read"
    );
    progress(&q, &d, "partial-unrelated", &stages);
    close(q);
}

// ------------------------------------------------------------------ L3

/// Guidance after a committed group leaves the group intact; the stale step
/// cannot send and the current step carries both.
fn l3_guidance_after_commit() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "late-guide", settings(&d.peer));
    let stages = Stages::install();
    d.peer.reply(tool("call_1", &ref_args(&t.candidate)));
    let s1 = next(advance(&q, token, &t.step), "step 0");
    q.guide_turn(token, "late-guide-g", &s1, GUIDE)
        .expect("guide_turn");
    let r = advance(&q, token, &s1);
    assert!(refused(&r), "stale step 1: {r:?}");
    assert_eq!(d.peer.count(), 1);
    let cur = turn(&q, token, &t.id).step;
    assert_eq!(cur.ordinal, s1.ordinal, "same position");
    assert!(cur.revision > s1.revision, "new revision");
    d.peer.reply(answer(ANSWER));
    output(advance(&q, token, &cur), "current step");
    assert!(!mentions(&body(&d, 0), GUIDE), "frozen request changed");
    let b1 = body(&d, 1);
    assert!(mentions(&b1, GUIDE), "guidance carried");
    let (_, result) = paired(&b1, "call_1");
    assert!(mentions(&result, &d.text), "committed group intact");
    assert_eq!(stages.reads(), 1, "no reread");
    close(q);
}

/// Guidance arriving after Saved but before the group commits (test-only
/// sync point at `before_register`) does not alter the frozen request; the
/// next request carries it; the call is read and paired at most once.
fn l3_guidance_in_flight() {
    let d = Domain::new();
    let q = Arc::new(open(&d.dir));
    let token = d.token().to_owned();
    let t = start(&q, &d, "flight", settings(&d.peer));
    d.peer.reply(tool("call_1", &ref_args(&t.candidate)));
    let guided: Rc<RefCell<Option<Result<Receipt, Error>>>> = Rc::default();
    let fired = Rc::new(Cell::new(false));
    let (qa, tok, step, sink) = (
        Arc::clone(&q),
        token.clone(),
        t.step.clone(),
        Rc::clone(&guided),
    );
    let stages = Stages::install_with(move |stage| {
        if stage == "before_register" && !fired.replace(true) {
            *sink.borrow_mut() = Some(qa.guide_turn(&tok, "flight-g", &step, GUIDE));
        }
    });
    let first = advance(&q, &token, &t.step);
    assert!(
        guided.borrow().as_ref().is_some_and(Result::is_ok),
        "guidance at the sync point: {:?} (first: {first:?})",
        guided.borrow()
    );
    assert_eq!(d.peer.count(), 1, "one request in the first advance");
    assert!(!mentions(&body(&d, 0), GUIDE), "frozen request changed");
    let cur = turn(&q, &token, &t.id).step;
    d.peer.reply(answer(ANSWER));
    let stop = drive(&q, &token, cur, 2);
    output(stop, "after guidance");
    let bodies = d.peer.bodies();
    let last = bodies.last().expect("final request");
    assert!(mentions(last, GUIDE), "guidance carried");
    assert!(stages.reads() <= 1, "reread: {}", stages.reads());
    for b in &bodies {
        let n = messages(b)
            .iter()
            .filter(|m| m["tool_call_id"] == "call_1")
            .count();
        assert!(n <= 1, "call_1 answered {n} times");
    }
    let r = &turn(&q, &token, &t.id).reads;
    assert!(r.iter().all(|e| e.attempts <= 1), "read attempts");
    // Release the observer's handle before closing.
    drop(Stages::install());
    close(Arc::try_unwrap(q).expect("sole queue handle"));
}

/// Identical errors under fresh call ids are not progress: the turn parks
/// with NoProgress before the allowance runs out.
fn l3_no_progress() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let s = settings(&d.peer);
    let allowance = usize::try_from(s.allowance).expect("allowance");
    let t = start(&q, &d, "noprog", s);
    let bad = json!({ "ref": t.candidate, "extra": 1 }).to_string();
    let stages = Stages::install();
    let (mut step, mut reason) = (t.step.clone(), None);
    for i in 0..allowance {
        d.peer.reply(tool(&format!("call_{i}"), &bad));
        match advance(&q, token, &step) {
            Ok(Yield::Next(s)) => step = s,
            Ok(Yield::Wait(r)) => {
                reason = Some(r);
                break;
            }
            other => panic!("repeat {i}: {other:?}"),
        }
    }
    assert_eq!(reason.as_deref(), Some("NoProgress"), "parking reason");
    assert!(
        d.peer.count() < allowance,
        "parked before the allowance ran out"
    );
    assert_eq!(stages.reads(), 0);
    let v = turn(&q, token, &t.id);
    assert!(
        v.parked.is_some() && v.output.is_none(),
        "parked, unpublished"
    );
    d.peer.clear();
    progress(&q, &d, "noprog-unrelated", &stages);
    close(q);
}

/// A group with one valid and one schema-mismatched call: only the failed
/// item is redone on correction; the first read is never repeated.
fn l3_corrected_args() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "corrected", settings(&d.peer));
    let good = ref_args(&t.candidate);
    let bad = json!({ "ref": t.candidate, "extra": 1 }).to_string();
    let stages = Stages::install();
    d.peer.reply(calls(&[
        ("call_1", "log_read", &good),
        ("call_2", "log_read", &bad),
    ]));
    let s1 = next(advance(&q, token, &t.step), "mixed group");
    assert_eq!(stages.reads(), 1, "only the valid call read");
    let v1 = turn(&q, token, &t.id);
    assert_eq!(v1.groups.len(), 1);
    assert_eq!(v1.groups[0].results.len(), 2, "one result per call");
    d.peer.reply(tool("call_3", &good));
    let s2 = next(advance(&q, token, &s1), "correction");
    assert_eq!(stages.reads(), 2, "only the failed item redone");
    let b1 = body(&d, 1);
    let (_, r1) = paired(&b1, "call_1");
    let (_, r2) = paired(&b1, "call_2");
    assert!(mentions(&r1, &d.text) && !mentions(&r2, &d.text));
    d.peer.reply(answer(ANSWER));
    output(advance(&q, token, &s2), "final");
    let b2 = body(&d, 2);
    let (_, r3) = paired(&b2, "call_3");
    assert!(mentions(&r3, &d.text));
    paired(&b2, "call_1");
    let v = turn(&q, token, &t.id);
    let first = v
        .reads
        .iter()
        .find(|r| r.call_id == "call_1")
        .expect("call_1 evidence");
    assert_eq!(first.attempts, 1, "first read not repeated");
    close(q);
}

/// A length-stopped response with a tool call fragment drives nothing.
fn l3_truncated_length() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "length", settings(&d.peer));
    let deltas = [
        json!({ "content": "partial" }),
        fragment(0, Some("call_1"), Some("log_read"), &ref_args(&t.candidate)),
    ];
    d.peer.reply(stream(&deltas, Some("length")));
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "length stop: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (1, 0));
    let v = turn(&q, token, &t.id);
    assert_eq!(v.output, None, "truncated text published");
    assert!(v.groups.is_empty(), "truncated group closed");
    close(q);
}

/// A stream cut before finish and `[DONE]` is uncertain: no tool, no output,
/// and the same step never resends, also after restart.
fn l3_truncated_stream() {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "cut", settings(&d.peer));
    let deltas = [fragment(
        0,
        Some("call_1"),
        Some("log_read"),
        &ref_args(&t.candidate),
    )];
    d.peer.reply(stream(&deltas, None));
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "cut stream: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (1, 0));
    assert_eq!(turn(&q, token, &t.id).output, None);
    close(q);
    q = open(&d.dir);
    let cur = turn(&q, token, &t.id).step;
    for s in [&t.step, &cur] {
        let r = advance(&q, token, s);
        assert!(refused(&r), "uncertain step after restart: {r:?}");
    }
    assert_eq!((d.peer.count(), stages.reads()), (1, 0), "no resend");
    close(q);
}

/// A refusal carrying a tool call drives nothing and publishes nothing.
fn l3_refusal() {
    let d = Domain::new();
    let q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "refusal", settings(&d.peer));
    let deltas = [
        json!({ "refusal": "I cannot help with that." }),
        fragment(0, Some("call_1"), Some("log_read"), &ref_args(&t.candidate)),
    ];
    d.peer.reply(stream(&deltas, Some("content_filter")));
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    assert!(refused(&r), "refusal: {r:?}");
    assert_eq!((d.peer.count(), stages.reads()), (1, 0));
    let v = turn(&q, token, &t.id);
    assert!(v.output.is_none() && v.groups.is_empty());
    close(q);
}

// ------------------------------------------------------------------ L4e

#[derive(Clone, Copy, Debug)]
enum Retired {
    Reread,
    BareId,
    Revoked,
}

/// L4e: `retained_groups = 1`. After the second closed group the first is
/// retired from the request; a third call rereads through the candidate
/// with a fresh grant check and a real read.
fn l4e(v: Retired) {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let mut s = settings(&d.peer);
    s.retained_groups = 1;
    let t = start(&q, &d, "retired", s);
    let args = ref_args(&t.candidate);
    let stages = Stages::install();
    d.peer.reply(tool("call_1", &args));
    let s1 = next(advance(&q, token, &t.step), "group 1");
    d.peer.reply(tool("call_2", &args));
    let s2 = next(advance(&q, token, &s1), "group 2");
    assert_eq!(stages.reads(), 2);
    let (_, r1) = paired(&body(&d, 1), "call_1");
    assert!(mentions(&r1, &d.text), "group 1 carried before retirement");

    match v {
        Retired::Reread => {
            d.peer.reply(tool("call_3", &args));
            let s3 = next(advance(&q, token, &s2), "group 3");
            let b2 = body(&d, 2);
            assert!(!carries(&b2, "call_1"), "retired group 1 still sent");
            let (_, r2) = paired(&b2, "call_2");
            assert!(mentions(&r2, &d.text));
            assert_eq!(stages.reads(), 3, "reread is a real read");
            d.peer.reply(answer(ANSWER));
            output(advance(&q, token, &s3), "final");
            let b3 = body(&d, 3);
            assert!(
                !carries(&b3, "call_1") && !carries(&b3, "call_2"),
                "retired"
            );
            let (_, r3) = paired(&b3, "call_3");
            assert!(mentions(&r3, &d.text), "reread page carried");
            assert_eq!(tool_messages(&b3), 1);
            let view = turn(&q, token, &t.id);
            assert_eq!(view.reads.len(), 3);
            for e in &view.reads {
                let src = e.result.as_ref().and_then(|x| x.source.as_ref());
                assert_eq!(
                    (e.attempts, e.paired, src.map(|x| &x.source)),
                    (1, true, Some(&d.source)),
                    "evidence of {}",
                    e.call_id
                );
            }
        }
        Retired::BareId => {
            d.peer.reply(tool("call_3", &ref_args(&d.source.0)));
            let s3 = next(advance(&q, token, &s2), "bare id");
            assert_eq!(stages.reads(), 2, "bare id read");
            d.peer.reply(answer(ANSWER));
            output(advance(&q, token, &s3), "final");
            let b3 = body(&d, 3);
            let (_, r3) = paired(&b3, "call_3");
            assert!(!mentions(&r3, &d.text), "bare id located the original");
        }
        Retired::Revoked => {
            close(q);
            set_read(&d.dir, &d.creds, &d.source, false);
            q = open(&d.dir);
            let from = d.peer.count();
            d.peer.reply(tool("call_3", &args));
            d.peer.reply(answer(ANSWER));
            let stop = drive(&q, token, s2, 3);
            assert!(!matches!(stop, Ok(Yield::Next(_))), "{stop:?}");
            // The grant check may sit inside `Queue::read`, so I/O is not
            // bounded here. Revocation stops handing back, including
            // retained groups.
            undisclosed(&q, &d, &t.id, from);
            d.peer.clear();
            close(q);
            set_read(&d.dir, &d.creds, &d.source, true);
            q = open(&d.dir);
            read_once(&q, &d, "retired-restored", &stages);
        }
    }
    close(q);
}

// ------------------------------------------------------------------- L5

#[derive(Clone, Copy, Debug, PartialEq)]
enum Replay {
    DuplicateId,
    MissingId,
    ArgsSplit,
    UnclosedJson,
    NonObjectArgs,
    TextAndCall,
    FakeSse,
}

/// L5 replay: scripted partially compliant responses. Valid shapes are
/// reassembled and read once; invalid ones drive nothing, publish nothing
/// and never resend. The stored original never changes.
fn l5(v: Replay) {
    let d = Domain::new();
    let mut q = open(&d.dir);
    let token = d.token();
    let t = start(&q, &d, "replay", settings(&d.peer));
    let args = ref_args(&t.candidate);
    let reply = match v {
        Replay::DuplicateId => {
            calls(&[("call_1", "log_read", &args), ("call_1", "log_read", &args)])
        }
        Replay::MissingId => stream(
            &[fragment(0, None, Some("log_read"), &args)],
            Some("tool_calls"),
        ),
        Replay::ArgsSplit => {
            let (a, b) = args.split_at(args.len() / 2);
            stream(
                &[
                    fragment(0, Some("call_1"), Some("log_read"), a),
                    fragment(0, None, None, b),
                ],
                Some("tool_calls"),
            )
        }
        Replay::UnclosedJson => tool("call_1", &args[..args.len() - 1]),
        Replay::NonObjectArgs => tool("call_1", &json!([t.candidate]).to_string()),
        Replay::TextAndCall => stream(
            &[
                json!({ "content": DRAFT }),
                fragment(0, Some("call_1"), Some("log_read"), &args),
            ],
            Some("tool_calls"),
        ),
        Replay::FakeSse => "{\"choices\":[]}\n".into(),
    };
    d.peer.reply(reply);
    let stages = Stages::install();
    let r = advance(&q, token, &t.step);
    if matches!(v, Replay::ArgsSplit | Replay::TextAndCall) {
        let s1 = next(r, "valid replay");
        assert_eq!(stages.reads(), 1, "one read");
        assert_eq!(turn(&q, token, &t.id).output, None, "draft published");
        d.peer.reply(answer(ANSWER));
        output(advance(&q, token, &s1), "final");
        let (entry, result) = paired(&body(&d, 1), "call_1");
        assert_eq!(entry["function"]["arguments"], json!(args), "reassembled");
        assert!(mentions(&result, &d.text));
        assert_eq!(
            turn(&q, token, &t.id).output.as_deref(),
            Some(ANSWER),
            "only the final answer is published"
        );
    } else {
        assert!(refused(&r), "invalid replay: {r:?}");
        assert_eq!((d.peer.count(), stages.reads()), (1, 0), "no dispatch");
        let view = turn(&q, token, &t.id);
        assert!(view.groups.is_empty() && view.output.is_none());
        close(q);
        q = open(&d.dir);
        let r = advance(&q, token, &t.step);
        assert!(refused(&r), "after restart: {r:?}");
        assert_eq!((d.peer.count(), stages.reads()), (1, 0), "no resend");
        progress(&q, &d, "replay-unrelated", &stages);
    }
    let page = q
        .read(token, &d.source, 0, 4096, WAIT)
        .expect("read original");
    assert_eq!(page.bytes, d.text.as_bytes(), "original unchanged");
    close(q);
}

// ------------------------------------------------------------------ cases

cases! {
    l1_native_loop_a51_advance_read_pair_c_default_wp06 => l1(Mode::Default);
    l1_native_loop_a51_advance_read_pair_c_strict_wp06 => l1(Mode::Strict);
    l1_host_ref_a51_advance_rejected_refs_c_default_wp06 => l1_refs();

    l2_guard_a51_advance_stale_step_c_default_wp06 => l2_stale_step();
    l2_guard_a51_advance_wrong_role_c_default_wp06 => l2_wrong_role();
    l2_guard_a51_advance_exhausted_c_default_wp06 => l2_exhausted();
    l2_guard_a51_advance_changed_c_default_wp06 => l2_changed();
    l2_guard_a51_advance_cancelled_c_default_wp06 => l2_cancelled();
    l2_guard_a51_advance_unlisted_c_default_wp06 => l2_unlisted();
    l2_guard_a51_advance_revoked_c_default_wp06 => l2_revoked();
    l2_guard_a51_advance_bad_args_c_default_wp06 => l2_bad_args();
    l2_guard_a51_advance_partial_group_c_default_wp06 => l2_partial_group();

    l3_stop_a51_advance_guidance_after_commit_c_default_wp06 => l3_guidance_after_commit();
    l3_stop_a51_advance_guidance_in_flight_c_default_wp06 => l3_guidance_in_flight();
    l3_stop_a51_advance_no_progress_c_default_wp06 => l3_no_progress();
    l3_stop_a51_advance_corrected_args_c_default_wp06 => l3_corrected_args();
    l3_stop_a51_advance_truncated_length_c_default_wp06 => l3_truncated_length();
    l3_stop_a51_advance_truncated_stream_c_default_wp06 => l3_truncated_stream();
    l3_stop_a51_advance_refusal_c_default_wp06 => l3_refusal();

    l4e_retired_a51_advance_reread_c_default_wp06 => l4e(Retired::Reread);
    l4e_retired_a51_advance_bare_id_c_default_wp06 => l4e(Retired::BareId);
    l4e_retired_a51_advance_revoked_c_default_wp06 => l4e(Retired::Revoked);

    l5_replay_a51_advance_duplicate_id_r_default_wp06 => l5(Replay::DuplicateId);
    l5_replay_a51_advance_missing_id_r_default_wp06 => l5(Replay::MissingId);
    l5_replay_a51_advance_args_split_r_default_wp06 => l5(Replay::ArgsSplit);
    l5_replay_a51_advance_unclosed_json_r_default_wp06 => l5(Replay::UnclosedJson);
    l5_replay_a51_advance_non_object_args_r_default_wp06 => l5(Replay::NonObjectArgs);
    l5_replay_a51_advance_text_and_call_r_default_wp06 => l5(Replay::TextAndCall);
    l5_replay_a51_advance_fake_sse_r_default_wp06 => l5(Replay::FakeSse);
}
