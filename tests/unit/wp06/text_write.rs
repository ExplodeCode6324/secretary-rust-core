//! WP06 S4 controlled write-side tests (W1-W4, c42-c44).
//!
//! Covers local `conscious_update` (work) and `master_notify` (notice) write
//! gates, single-consumption approval binding, concurrent approval/commit and
//! pre-commit revocation races with releasable barriers (no sleeps), the
//! P && (D || A) matrix, and commit_local lock-loss / write-failure isolation
//! with cold-reopen reconciliation and recovery.

use super::fixture::{bounded, close, set_read};
use super::text_fixture::{
    KEY, TextDomain, WAIT, accept_and_claim, answer, calls, read_original_text, stage_and_activate,
    work_items,
};
use crate::call::{now_ms, set_test_time};
use crate::queue::{Config, Phase, Queue};
use crate::runtime::{Mode, Runtime, Settings, StepRef, Yield};
use crate::types::digest;
use crate::{Error, SourceId, Store, probe};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Barrier, Condvar, Mutex};

// ------------------------------------------------------------ sync helpers

/// Releasable one-shot gate used to deterministically order concurrent races
/// without relying on sleeps.
struct Gate {
    open: Mutex<bool>,
    cv: Condvar,
}

impl Gate {
    fn new() -> Self {
        Self {
            open: Mutex::new(false),
            cv: Condvar::new(),
        }
    }

    fn wait(&self) {
        let mut guard = self.open.lock().unwrap_or_else(|e| e.into_inner());
        while !*guard {
            guard = self.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }

    fn open(&self) {
        let mut guard = self.open.lock().unwrap_or_else(|e| e.into_inner());
        *guard = true;
        self.cv.notify_all();
    }
}

/// Resets the caller thread's controlled test clock on drop.
struct ClockGuard;

impl ClockGuard {
    fn set(ms: u64) -> Self {
        set_test_time(Some(ms));
        Self
    }
}

impl Drop for ClockGuard {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

/// Resets thread-local probe observers on drop so tests never leak hooks.
struct ProbeReset;

impl Drop for ProbeReset {
    fn drop(&mut self) {
        probe::observe(|_| {});
        probe::on_boundary(|_, _| {});
    }
}

// ----------------------------------------------------------- domain helpers

fn mode_settings(d: &TextDomain, mode: Mode) -> Settings {
    let mut cfg = d.default_settings();
    cfg.mode = mode;
    cfg.allowance = 16;
    cfg
}

fn source_ref(candidate: &str, source: &SourceId) -> String {
    digest(json!([candidate, source]).to_string().as_bytes())
}

fn notices_list(notices: &Value) -> &[Value] {
    notices
        .get("notices")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn first_work_id_and_rev(work: &Value) -> (String, u64) {
    let items = work_items(work);
    assert!(!items.is_empty(), "expected at least one work item");
    let id = items[0]["id"].as_str().expect("work item id").to_owned();
    let rev = items[0]["rev"].as_u64().expect("work item rev");
    (id, rev)
}

fn accept_and_claim_id(
    q: &Queue,
    token: &str,
    key_prefix: &str,
    text: &str,
) -> (SourceId, StepRef) {
    let (receipt, step) = accept_and_claim(q, token, key_prefix, text).expect("accept_and_claim");
    (receipt.source_id, step)
}

fn register_work_item(q: &Queue, d: &TextDomain, key: &str, summary: &str) -> (SourceId, String) {
    let (owner, step) = accept_and_claim_id(q, d.token(), key, &format!("work:register {summary}"));
    d.peer.reply(answer("Registered tracking item."));
    let rt = Runtime::new(q, d.token());
    let ended = rt
        .advance(&step, KEY.into())
        .expect("complete work:register turn");
    assert!(matches!(ended, Yield::Output(_)));
    let session = q.session(d.token()).expect("session after register");
    let (id, rev) = first_work_id_and_rev(&session.work);
    assert_eq!(rev, 1);
    (owner, id)
}

fn accept_and_claim_notice(
    q: &Queue,
    token: &str,
    key_prefix: &str,
    text: &str,
    origin: &str,
    purpose: &str,
    opportunity: &str,
) -> (SourceId, StepRef) {
    let receipt = q
        .accept_notice(
            token,
            &format!("{key_prefix}-accept"),
            text,
            origin,
            purpose,
            opportunity,
        )
        .expect("accept_notice");
    let step = q
        .claim_text(token, &format!("{key_prefix}-claim"), &receipt.source_id)
        .expect("claim_text for notice");
    (receipt.source_id, step)
}

fn last_tool_error(q: &Queue, token: &str, owner: &SourceId) -> Option<String> {
    let view = q.turn(token, owner).expect("turn view");
    let raw = view
        .reads
        .last()
        .and_then(|r| r.result.as_ref())
        .map(|r| r.content.as_str())?;
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_owned))
}

fn finish_turn_with_answer(q: &Queue, d: &TextDomain, step: &StepRef, text: &str) {
    d.peer.reply(answer(text));
    let rt = Runtime::new(q, d.token());
    let out = rt.advance(step, KEY.into()).expect("finish turn");
    assert!(
        matches!(out, Yield::Output(_)),
        "expected Output, got {out:?}"
    );
}

/// Opens a queue whose writer thread mirrors `clock_ms` on every dispatch so
/// caller and writer share the exact same controlled timestamp.
fn open_with_clock(d: &TextDomain, clock_ms: Arc<Mutex<Option<u64>>>) -> Queue {
    let cfg = Config {
        hook: Some(Arc::new(move |stage| match stage {
            "before_dispatch" | "writer_started" => {
                let now = *clock_ms.lock().unwrap_or_else(|e| e.into_inner());
                set_test_time(now);
            }
            "writer_stopped" => set_test_time(None),
            _ => {}
        })),
        ..Config::default()
    };
    Queue::open(&d.dir, cfg).expect("Queue::open with controlled clock")
}

fn bump_grant_rev_cold(d: &TextDomain, source: &SourceId) {
    set_read(&d.dir, &d.creds, source, false);
    set_read(&d.dir, &d.creds, source, true);
}

fn issue_withdrawer_cold(d: &TextDomain, source: &SourceId) -> String {
    let store = Store::open(&d.dir).expect("cold Store::open for withdrawer");
    let g = store.authenticate(&d.creds.g).expect("auth g");
    let w = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w, source, true).expect("set_withdraw");
    w
}

fn resume_after_decide(q: &Queue, token: &str, key: &str, owner: &SourceId) -> StepRef {
    let decided = q.turn(token, owner).expect("decided turn");
    q.turn_resume(token, key, &decided.step)
        .expect("resume after decide")
}

fn assert_receipt_absent_cold(d: &TextDomain, key: &str) {
    let store = Store::open(&d.dir).expect("cold Store::open for receipt absence");
    let h = store.authenticate(d.token()).expect("auth master");
    assert_eq!(
        h.receipt(key).expect("receipt lookup"),
        None,
        "effect key must be absent before recovery retry"
    );
}

fn assert_receipt_verified_cold(d: &TextDomain, key: &str) {
    let store = Store::open(&d.dir).expect("cold Store::open for receipt verify");
    let h = store.authenticate(d.token()).expect("auth master");
    let saved = h
        .receipt(key)
        .expect("receipt lookup")
        .expect("committed effect receipt");
    h.verify_receipt(key, &saved)
        .expect("verify committed effect receipt");
}

/// Exercises same-domain observation-log impairment and recovery ONLY (no
/// business `Store` opened) while `Queue` `d` is in `Phase::Failed`.
fn recover_logs_only_while_failed(d: &TextDomain) {
    use crate::trace::{Control as TraceControl, Limits, Point, Trace, VOLUME_LIMIT};
    let id = crate::marker::identity(&d.dir).expect("read domain identity for trace");
    let trace = Trace::open(&d.dir, &id);
    let low = 1u64 << 20;
    let limits = Limits {
        low,
        high: low + 2 * VOLUME_LIMIT,
        budget: 1u64 << 40,
    };
    assert!(trace.limits(limits), "set trace limits");
    trace.control(Some(Arc::new(|point, bytes| TraceControl {
        sample: Some((1u64 << 50, 1)),
        fail_sample: false,
        fail_io: point == Point::Append && bytes > 0,
    })));
    let _ = trace.pad(1024);
    assert!(!trace.flush(), "trace flush must report impaired write");
    assert!(
        trace.status().impaired && trace.status().first.is_some(),
        "trace must be impaired before recovery"
    );
    let probes_before = trace.status().probes;
    trace.control(None);
    assert!(trace.recover(), "trace recovery probe must succeed");
    let h = trace.status();
    assert!(
        !h.impaired && h.probes == probes_before + 1,
        "trace must clear impairment with one probe"
    );
    assert!(
        trace.mark() && trace.flush(),
        "trace healthy after recovery"
    );
    drop(trace);
}

/// Verifies that an independent healthy domain `e` continues to make full
/// progress (accept, claim, strict approval, local write, output) while a
/// faulty domain `d` is stopped/failed.
fn verify_independent_healthy_domain() {
    let e = TextDomain::new();
    let qe = e.open_queue();
    stage_and_activate(&qe, e.token(), "e-cfg", mode_settings(&e, Mode::Strict))
        .expect("e stage_and_activate");
    let (owner, step) = accept_and_claim_notice(
        &qe,
        e.token(),
        "e-n",
        "Publish local reminder for domain e",
        "e-origin",
        "local-reminder",
        "e-opp-1",
    );
    let cand = qe.turn(e.token(), &owner).expect("e turn").candidate;
    let basis = source_ref(&cand, &owner);
    let args = json!({"message": "Domain e healthy reminder", "basis": basis}).to_string();
    e.peer.reply(calls(&[("e-call-1", "master_notify", &args)]));
    let rt = Runtime::new(&qe, e.token());
    assert_eq!(
        rt.advance(&step, KEY.into()).expect("e park for approval"),
        Yield::Wait("Approval".into())
    );
    let parked = qe.turn(e.token(), &owner).expect("e parked");
    let binding = parked.pending.expect("e pending binding");
    qe.approval_decide(e.token(), "e-approve", &parked.step, &binding, true)
        .expect("e approve");
    let resumed = resume_after_decide(&qe, e.token(), "e-resume", &owner);
    let next = match rt.advance(&resumed, KEY.into()).expect("e commit") {
        Yield::Next(n) => n,
        other => panic!("expected Next on domain e, got {other:?}"),
    };
    drop(rt);
    finish_turn_with_answer(&qe, &e, &next, "Domain e published.");
    let s = qe.session(e.token()).expect("e session");
    assert_eq!(s.consumed, 1);
    assert_eq!(notices_list(&s.notices).len(), 1);
    close(qe);
}

// ================================================================ W1: Work

#[test]
fn w1_c42_work_authorized_and_guard_negatives_c_normal_wp06() {
    bounded("w1_c42_work_authorized_and_guard_negatives", || {
        // Control + actor, source, payload, target, revision, pending, denied
        // (ordinary + first commitment), consumed, correction, invalid (grant_rev).
        let d = TextDomain::new();
        let q = d.open_queue();
        stage_and_activate(&q, d.token(), "w1-cfg", mode_settings(&d, Mode::Strict))
            .expect("stage strict settings");
        let (reg_src, item_id) = register_work_item(&q, &d, "w1-reg", "Alpha");

        // --- source / payload / target / revision / unrelated-input negatives ---
        let (t1_owner, t1_step) =
            accept_and_claim_id(&q, d.token(), "w1-neg", "Just checking status");
        let t1_cand = q.turn(d.token(), &t1_owner).expect("t1 turn").candidate;
        let t1_ref = source_ref(&t1_cand, &t1_owner);
        let rt = Runtime::new(&q, d.token());

        // source: forged basis reference
        let bad_src_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": "forged-ref-not-issued",
            "delta": "should fail source"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-src", "conscious_update", &bad_src_args)]));
        let s = match rt.advance(&t1_step, KEY.into()).expect("source negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next after source negative, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t1_owner).as_deref(),
            Some("UnauthorizedReference")
        );

        // payload: missing expected_rev / malformed shape
        let bad_payload_args = json!({
            "op": "progress",
            "target": item_id,
            "basis": t1_ref,
            "delta": "missing expected_rev"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-pay", "conscious_update", &bad_payload_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("payload negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next after payload negative, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t1_owner).as_deref(),
            Some("InvalidArguments")
        );

        // target: nonexistent target item
        let bad_target_args = json!({
            "op": "progress",
            "target": "work-nonexistent-id",
            "expected_rev": 1,
            "basis": t1_ref,
            "delta": "missing target"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-tgt", "conscious_update", &bad_target_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("target negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next after target negative, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t1_owner).as_deref(),
            Some("MissingEvidence")
        );

        // revision: stale expected_rev (99 != 1)
        let bad_rev_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 99,
            "basis": t1_ref,
            "delta": "stale revision"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-rev", "conscious_update", &bad_rev_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("revision negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next after revision negative, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t1_owner).as_deref(),
            Some("Conflict")
        );

        // unrelated input refusal: plain status text cannot authorize progress
        let unrelated_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": t1_ref,
            "delta": "approved budget"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-unrel", "conscious_update", &unrelated_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("unrelated negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next after unrelated negative, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t1_owner).as_deref(),
            Some("MissingAuthorization")
        );
        finish_turn_with_answer(&q, &d, &s, "Negatives checked.");
        let sess = q.session(d.token()).expect("session after 5 negatives");
        assert_eq!(sess.consumed, 0);
        assert_eq!(first_work_id_and_rev(&sess.work).1, 1);

        // --- pending + actor + stale-step + denied + control (authorized progress) ---
        let (ta_owner, ta_step) =
            accept_and_claim_id(&q, d.token(), "w1-ta", "Update Alpha: approved budget");
        let ta_cand = q.turn(d.token(), &ta_owner).expect("ta turn").candidate;
        let ta_ref = source_ref(&ta_cand, &ta_owner);
        let valid_prog_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": ta_ref,
            "delta": "approved budget"
        })
        .to_string();
        d.peer.reply(calls(&[(
            "c-prog-deny",
            "conscious_update",
            &valid_prog_args,
        )]));
        assert_eq!(
            rt.advance(&ta_step, KEY.into()).expect("park for approval"),
            Yield::Wait("Approval".into())
        );
        let parked = q.turn(d.token(), &ta_owner).expect("parked turn");
        let binding = parked.pending.clone().expect("pending binding");

        // pending: resume before decision must fail
        assert_eq!(
            q.turn_resume(d.token(), "w1-pending-resume", &parked.step),
            Err(Error::Conflict)
        );
        // actor: guest (q) and grant admin (g) cannot approve
        assert_eq!(
            q.approval_decide(&d.creds.q, "w1-actor-q", &parked.step, &binding, true),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_decide(&d.creds.g, "w1-actor-g", &parked.step, &binding, true),
            Err(Error::Denied)
        );
        // forged binding rejected
        assert_eq!(
            q.approval_decide(
                d.token(),
                "w1-bad-bind",
                &parked.step,
                "forged-binding",
                true
            ),
            Err(Error::Conflict)
        );

        // denied (ordinary write): deny -> stale step fails -> fresh step resumes -> Denied
        q.approval_decide(d.token(), "w1-deny-prog", &parked.step, &binding, false)
            .expect("deny progress");
        assert_eq!(
            q.turn_resume(d.token(), "w1-stale-resume-denied", &parked.step),
            Err(Error::Conflict)
        );
        let resumed = resume_after_decide(&q, d.token(), "w1-resume-denied", &ta_owner);
        let s = match rt.advance(&resumed, KEY.into()).expect("settle denied") {
            Yield::Next(n) => n,
            other => panic!("expected Next after denied progress, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &ta_owner).as_deref(),
            Some("Denied")
        );
        let sess = q.session(d.token()).expect("session after deny");
        assert_eq!(sess.consumed, 0);
        assert_eq!(first_work_id_and_rev(&sess.work).1, 1);

        // --- control (authorized + approved + consumed) ---
        d.peer.reply(calls(&[(
            "c-prog-ok",
            "conscious_update",
            &valid_prog_args,
        )]));
        assert_eq!(
            rt.advance(&s, KEY.into()).expect("park for valid progress"),
            Yield::Wait("Approval".into())
        );
        let parked = q.turn(d.token(), &ta_owner).expect("parked for ok");
        let ok_binding = parked.pending.clone().expect("ok binding");
        q.approval_decide(d.token(), "w1-ok-approve", &parked.step, &ok_binding, true)
            .expect("approve progress");
        let resumed = resume_after_decide(&q, d.token(), "w1-ok-resume", &ta_owner);
        let s = match rt.advance(&resumed, KEY.into()).expect("commit progress") {
            Yield::Next(n) => n,
            other => panic!("expected Next after approved commit, got {other:?}"),
        };
        let sess = q.session(d.token()).expect("session after commit");
        assert_eq!(sess.consumed, 1);
        assert_eq!(first_work_id_and_rev(&sess.work).1, 2);

        // consumed: old binding cannot be replayed
        assert_eq!(
            q.approval_decide(d.token(), "w1-replay-bind", &s, &ok_binding, true),
            Err(Error::Conflict)
        );
        finish_turn_with_answer(&q, &d, &s, "Turn ta complete.");

        // Second authorized progress needs a fresh input and fresh Approval binding.
        let (tb_owner, tb_step) =
            accept_and_claim_id(&q, d.token(), "w1-tb", "Update Alpha: second milestone");
        let tb_cand = q.turn(d.token(), &tb_owner).expect("tb turn").candidate;
        let second_prog = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 2,
            "basis": source_ref(&tb_cand, &tb_owner),
            "delta": "second milestone"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-prog-2", "conscious_update", &second_prog)]));
        assert_eq!(
            rt.advance(&tb_step, KEY.into())
                .expect("second write must park"),
            Yield::Wait("Approval".into())
        );
        let parked2 = q.turn(d.token(), &tb_owner).expect("second park");
        let bind2 = parked2.pending.clone().expect("second binding");
        assert_ne!(bind2, ok_binding);
        q.approval_decide(d.token(), "w1-deny-2", &parked2.step, &bind2, false)
            .expect("deny second");
        let resumed2 = resume_after_decide(&q, d.token(), "w1-resume-2", &tb_owner);
        let s = match rt
            .advance(&resumed2, KEY.into())
            .expect("settle second deny")
        {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        finish_turn_with_answer(&q, &d, &s, "Turn tb complete.");
        assert_eq!(q.session(d.token()).expect("s").consumed, 1);

        // --- denied (first commitment): Control::Decline closes turn immediately ---
        let (t2_owner, t2_step) =
            accept_and_claim_id(&q, d.token(), "w1-commit", "Create commitment beta");
        let t2_cand = q.turn(d.token(), &t2_owner).expect("t2 turn").candidate;
        let t2_ref = source_ref(&t2_cand, &t2_owner);
        let commit_args = json!({
            "op": "create",
            "kind": "commitment",
            "basis": t2_ref,
            "delta": "Deliver beta report by Friday",
            "criteria": ["Signed report saved"]
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-cmt", "conscious_update", &commit_args)]));
        assert_eq!(
            rt.advance(&t2_step, KEY.into()).expect("commitment park"),
            Yield::Wait("Approval".into())
        );
        let calls_after_park = d.peer.count();
        let parked_c = q.turn(d.token(), &t2_owner).expect("parked commitment");
        let bind_c = parked_c.pending.clone().expect("commitment binding");
        q.approval_decide(d.token(), "w1-decline-cmt", &parked_c.step, &bind_c, false)
            .expect("decline commitment");
        let declined = q.turn(d.token(), &t2_owner).expect("declined turn");
        assert!(
            declined.output.is_some(),
            "Decline must close turn immediately"
        );
        assert!(declined.controls.iter().any(|c| c == "NotAccepted"));
        assert_eq!(
            d.peer.count(),
            calls_after_park,
            "Decline must not issue a new model call"
        );
        let sess = q.session(d.token()).expect("session after decline");
        assert_eq!(sess.consumed, 1);
        assert_eq!(work_items(&sess.work).len(), 1);

        // --- correction (unreviewed later input blocks write, read still works, input_review unblocks) ---
        let (t3_owner, t3_step) =
            accept_and_claim_id(&q, d.token(), "w1-corr", "Update Alpha: third milestone");
        let later = q
            .accept_text(d.token(), "w1-later-accept", "Wait, hold that update!")
            .expect("accept later correction");
        let t3_cand = q.turn(d.token(), &t3_owner).expect("t3 turn").candidate;
        let t3_ref = source_ref(&t3_cand, &t3_owner);
        let corr_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 2,
            "basis": t3_ref,
            "delta": "third milestone"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-corr-1", "conscious_update", &corr_args)]));
        let s = match rt.advance(&t3_step, KEY.into()).expect("PendingReview") {
            Yield::Next(n) => n,
            other => panic!("expected Next with PendingReview, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &t3_owner).as_deref(),
            Some("PendingReview")
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 1);
        // Independent read of the later input still succeeds.
        assert_eq!(
            read_original_text(&q, d.token(), &later.source_id).expect("read later"),
            "Wait, hold that update!"
        );
        // After Master reviews the later input, write gate proceeds to Approval.
        q.input_review(d.token(), "w1-review-later", &later.source_id)
            .expect("input_review");
        d.peer
            .reply(calls(&[("c-corr-2", "conscious_update", &corr_args)]));
        assert_eq!(
            rt.advance(&s, KEY.into()).expect("parks after review"),
            Yield::Wait("Approval".into())
        );
        let parked3 = q.turn(d.token(), &t3_owner).expect("parked3");
        let bind3 = parked3.pending.clone().expect("bind3");
        q.approval_decide(d.token(), "w1-corr-ok", &parked3.step, &bind3, true)
            .expect("approve after review");
        let resumed3 = resume_after_decide(&q, d.token(), "w1-corr-resume", &t3_owner);
        let s = match rt
            .advance(&resumed3, KEY.into())
            .expect("commit after review")
        {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        finish_turn_with_answer(&q, &d, &s, "Turn 3 complete.");
        assert_eq!(
            first_work_id_and_rev(&q.session(d.token()).expect("s").work).1,
            3
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 2);

        // Close `later` (FIFO unclaimed slot) before claiming a fresh authorized input for t4.
        let later_step = q
            .claim_text(d.token(), "w1-later-claim", &later.source_id)
            .expect("claim later");
        finish_turn_with_answer(&q, &d, &later_step, "Later note acknowledged.");

        // --- invalid (grant_rev bump invalidates pending approval) ---
        let (t4_owner, t4_step) =
            accept_and_claim_id(&q, d.token(), "w1-inv", "Update Alpha: fourth milestone");
        let t4_cand = q.turn(d.token(), &t4_owner).expect("t4 turn").candidate;
        let t4_ref = source_ref(&t4_cand, &t4_owner);
        let inv_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 3,
            "basis": t4_ref,
            "delta": "fourth milestone"
        })
        .to_string();
        d.peer
            .reply(calls(&[("c-inv-g", "conscious_update", &inv_args)]));
        assert_eq!(
            rt.advance(&t4_step, KEY.into())
                .expect("park before grant bump"),
            Yield::Wait("Approval".into())
        );
        let parked4 = q.turn(d.token(), &t4_owner).expect("parked4");
        let bind4 = parked4.pending.clone().expect("bind4");
        drop(rt);
        close(q);

        bump_grant_rev_cold(&d, &reg_src);
        let q = d.open_queue();
        assert_eq!(
            q.approval_decide(d.token(), "w1-inv-approve", &parked4.step, &bind4, true),
            Err(Error::Denied)
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 2);
        assert_eq!(
            first_work_id_and_rev(&q.session(d.token()).expect("s").work).1,
            3
        );
        close(q);

        // --- permission (first commitment in Mode::Default -> MissingAuthorization) ---
        let dp = TextDomain::new();
        let qp = dp.open_queue();
        stage_and_activate(&qp, dp.token(), "w1-def", mode_settings(&dp, Mode::Default))
            .expect("stage default");
        let (p_owner, p_step) = accept_and_claim_id(
            &qp,
            dp.token(),
            "w1-perm",
            "Try commitment without approval",
        );
        let p_cand = qp.turn(dp.token(), &p_owner).expect("p turn").candidate;
        let p_ref = source_ref(&p_cand, &p_owner);
        let perm_args = json!({
            "op": "create",
            "kind": "commitment",
            "basis": p_ref,
            "delta": "Unapproved commitment",
            "criteria": ["Done"]
        })
        .to_string();
        dp.peer
            .reply(calls(&[("c-perm", "conscious_update", &perm_args)]));
        let rtp = Runtime::new(&qp, dp.token());
        let p_next = match rtp.advance(&p_step, KEY.into()).expect("perm negative") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&qp, dp.token(), &p_owner).as_deref(),
            Some("MissingAuthorization")
        );
        drop(rtp);
        finish_turn_with_answer(&qp, &dp, &p_next, "Not accepted.");
        assert!(work_items(&qp.session(dp.token()).expect("sp").work).is_empty());
        close(qp);

        // --- invalid (clock deadline expiry after approval -> NoProgress, 0 write) ---
        let dt = TextDomain::new();
        let base_ms = now_ms().expect("now_ms");
        let _clock = ClockGuard::set(base_ms);
        let shared_clock = Arc::new(Mutex::new(Some(base_ms)));
        let qt = open_with_clock(&dt, Arc::clone(&shared_clock));
        stage_and_activate(&qt, dt.token(), "w1-clk", mode_settings(&dt, Mode::Strict))
            .expect("stage strict clock");
        let (_, clk_item) = register_work_item(&qt, &dt, "w1-clk-reg", "ClockItem");
        let (clk_owner, clk_step) = accept_and_claim_id(
            &qt,
            dt.token(),
            "w1-clk-t",
            "Update ClockItem: deadline step",
        );
        let clk_cand = qt.turn(dt.token(), &clk_owner).expect("clk turn").candidate;
        let clk_ref = source_ref(&clk_cand, &clk_owner);
        let clk_args = json!({
            "op": "progress",
            "target": clk_item,
            "expected_rev": 1,
            "basis": clk_ref,
            "delta": "deadline step"
        })
        .to_string();
        dt.peer
            .reply(calls(&[("c-clk", "conscious_update", &clk_args)]));
        let rtt = Runtime::new(&qt, dt.token());
        assert_eq!(
            rtt.advance(&clk_step, KEY.into()).expect("clk park"),
            Yield::Wait("Approval".into())
        );
        let parked_clk = qt.turn(dt.token(), &clk_owner).expect("parked clk");
        let bind_clk = parked_clk.pending.clone().expect("bind clk");
        qt.approval_decide(dt.token(), "w1-clk-ok", &parked_clk.step, &bind_clk, true)
            .expect("approve clk");
        let resumed_clk = resume_after_decide(&qt, dt.token(), "w1-clk-res", &clk_owner);
        // Advance controlled clock past settings.timeout_ms (60_000 ms).
        let calls_before_expire = dt.peer.count();
        let expired_ms = base_ms + 120_000;
        set_test_time(Some(expired_ms));
        *shared_clock.lock().unwrap_or_else(|e| e.into_inner()) = Some(expired_ms);
        let expired_res = rtt.advance(&resumed_clk, KEY.into());
        assert_eq!(expired_res, Ok(Yield::Wait("ApprovalExpired".into())));
        assert_eq!(dt.peer.count(), calls_before_expire);
        let st = qt.session(dt.token()).expect("clk session");
        assert_eq!(st.consumed, 0);
        assert_eq!(first_work_id_and_rev(&st.work).1, 1);
        let fresh_clk = qt.turn(dt.token(), &clk_owner).expect("fresh clk turn");
        assert_eq!(fresh_clk.parked.as_deref(), Some("ApprovalExpired"));
        let fresh_bind = fresh_clk.pending.clone().expect("fresh clk binding");
        assert_eq!(fresh_bind, bind_clk);
        assert_eq!(
            qt.turn_resume(dt.token(), "w1-clk-res-bypass", &fresh_clk.step),
            Err(Error::Conflict)
        );
        qt.approval_recheck(dt.token(), "w1-clk-recheck", &fresh_clk.step, &fresh_bind)
            .expect("recheck expired approval");
        let expired_turn = qt.turn(dt.token(), &clk_owner).expect("expired turn");
        assert!(expired_turn.pending.is_none());
        assert_eq!(
            expired_turn
                .controls
                .iter()
                .filter(|c| c.as_str() == "ApprovalExpired")
                .count(),
            1,
            "expected exactly one ApprovalExpired in controls: {:?}",
            expired_turn.controls
        );
        assert_eq!(
            qt.session(dt.token()).expect("clk after recheck").consumed,
            0
        );
        assert_eq!(
            first_work_id_and_rev(&qt.session(dt.token()).expect("clk work").work).1,
            1
        );
        drop(rtt);
        close(qt);
        // Reset controlled test clock before creating the independent settings domain.
        drop(_clock);

        // --- invalid (settings_rev change invalidates pending approval) ---
        let ds = TextDomain::new();
        let qs = ds.open_queue();
        stage_and_activate(
            &qs,
            ds.token(),
            "w1s-cfg1",
            mode_settings(&ds, Mode::Strict),
        )
        .expect("stage strict settings 1");
        let (_, s_item) = register_work_item(&qs, &ds, "w1s-reg", "SettingsItem");
        let (s_owner, s_step) = accept_and_claim_id(
            &qs,
            ds.token(),
            "w1s-t",
            "Update SettingsItem: settings bump step",
        );
        let s_cand = qs.turn(ds.token(), &s_owner).expect("s turn").candidate;
        let s_args = json!({
            "op": "progress",
            "target": s_item,
            "expected_rev": 1,
            "basis": source_ref(&s_cand, &s_owner),
            "delta": "settings bump step"
        })
        .to_string();
        ds.peer
            .reply(calls(&[("c-set", "conscious_update", &s_args)]));
        let rts = Runtime::new(&qs, ds.token());
        assert_eq!(
            rts.advance(&s_step, KEY.into()).expect("settings park"),
            Yield::Wait("Approval".into())
        );
        let ps = qs.turn(ds.token(), &s_owner).expect("parked settings turn");
        let bs = ps.pending.clone().expect("settings binding");
        drop(rts);

        let mut cfg2 = mode_settings(&ds, Mode::Strict);
        cfg2.instructions = format!("{} (revised)", cfg2.instructions);
        stage_and_activate(&qs, ds.token(), "w1s-cfg2", cfg2).expect("activate revised settings");
        qs.approval_recheck(ds.token(), "w1s-recheck", &ps.step, &bs)
            .expect("recheck settings-stale approval");
        let st_set = qs
            .turn(ds.token(), &s_owner)
            .expect("rechecked settings turn");
        assert!(st_set.pending.is_none());
        assert_eq!(st_set.parked.as_deref(), Some("ApprovalSettingsChanged"));
        assert!(
            st_set
                .controls
                .iter()
                .any(|c| c == "ApprovalSettingsChanged"),
            "expected ApprovalSettingsChanged in controls: {:?}",
            st_set.controls
        );
        let sess_s = qs.session(ds.token()).expect("settings session");
        assert_eq!(sess_s.consumed, 0);
        assert_eq!(first_work_id_and_rev(&sess_s.work).1, 1);
        close(qs);
    });
}

// ============================================================== W1: Notice

#[test]
fn w1_c42_notice_authorized_and_guard_negatives_c_normal_wp06() {
    bounded("w1_c42_notice_authorized_and_guard_negatives", || {
        let d = TextDomain::new();
        let q = d.open_queue();
        stage_and_activate(&q, d.token(), "w1n-cfg", mode_settings(&d, Mode::Strict))
            .expect("stage strict");

        // --- source, payload, permission negatives on plain accept_text ---
        let (plain_owner, plain_step) =
            accept_and_claim_id(&q, d.token(), "w1n-plain", "Just a normal note");
        let plain_cand = q
            .turn(d.token(), &plain_owner)
            .expect("plain turn")
            .candidate;
        let plain_ref = source_ref(&plain_cand, &plain_owner);
        let rt = Runtime::new(&q, d.token());

        // source negative: forged ref
        let forged_args =
            json!({"message": "Forged notice", "basis": "not-a-valid-ref"}).to_string();
        d.peer
            .reply(calls(&[("n-src", "master_notify", &forged_args)]));
        let s = match rt.advance(&plain_step, KEY.into()).expect("forged ref") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &plain_owner).as_deref(),
            Some("UnauthorizedReference")
        );

        // payload negative: blank message
        let blank_args = json!({"message": "   ", "basis": plain_ref}).to_string();
        d.peer
            .reply(calls(&[("n-pay", "master_notify", &blank_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("blank payload") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &plain_owner).as_deref(),
            Some("InvalidArguments")
        );

        // permission negative: no NoticeGrant on plain input
        let no_perm_args = json!({"message": "Unpermitted", "basis": plain_ref}).to_string();
        d.peer
            .reply(calls(&[("n-perm", "master_notify", &no_perm_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("no permission") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &plain_owner).as_deref(),
            Some("MissingAuthorization")
        );
        finish_turn_with_answer(&q, &d, &s, "Plain turn done.");
        assert!(notices_list(&q.session(d.token()).expect("s").notices).is_empty());

        // target negative: present/acknowledge nonexistent notice id
        assert_eq!(
            q.present_notice(d.token(), "w1n-pres-miss", "notice-missing", "client-a"),
            Err(Error::MissingObject)
        );
        assert_eq!(
            q.acknowledge(d.token(), "w1n-ack-miss", "notice-missing"),
            Err(Error::MissingObject)
        );

        // --- pending, actor, denied, control, altered-message conflict (revision) ---
        let (n1_owner, n1_step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w1n-1",
            "Publish local reminder for meeting",
            "origin-1",
            "local-reminder",
            "opp-1",
        );
        let n1_cand = q.turn(d.token(), &n1_owner).expect("n1 turn").candidate;
        let n1_ref = source_ref(&n1_cand, &n1_owner);
        let n1_args = json!({"message": "Meeting at 15:00", "basis": n1_ref}).to_string();

        // Park for approval -> pending + actor + denied
        d.peer
            .reply(calls(&[("n-deny", "master_notify", &n1_args)]));
        assert_eq!(
            rt.advance(&n1_step, KEY.into()).expect("notice park"),
            Yield::Wait("Approval".into())
        );
        let parked = q.turn(d.token(), &n1_owner).expect("parked n1");
        let bind = parked.pending.clone().expect("n1 binding");
        assert_eq!(
            q.turn_resume(d.token(), "w1n-pending-res", &parked.step),
            Err(Error::Conflict)
        );
        assert_eq!(
            q.approval_decide(&d.creds.q, "w1n-actor-q", &parked.step, &bind, true),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_decide(&d.creds.g, "w1n-actor-g", &parked.step, &bind, true),
            Err(Error::Denied)
        );
        q.approval_decide(d.token(), "w1n-deny", &parked.step, &bind, false)
            .expect("deny notice");
        let resumed = resume_after_decide(&q, d.token(), "w1n-res-deny", &n1_owner);
        let s = match rt
            .advance(&resumed, KEY.into())
            .expect("settle denied notice")
        {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &n1_owner).as_deref(),
            Some("Denied")
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 0);
        assert!(notices_list(&q.session(d.token()).expect("s").notices).is_empty());

        // Control: approve + commit
        d.peer.reply(calls(&[("n-ok", "master_notify", &n1_args)]));
        assert_eq!(
            rt.advance(&s, KEY.into()).expect("park for ok notice"),
            Yield::Wait("Approval".into())
        );
        let parked_ok = q.turn(d.token(), &n1_owner).expect("parked ok");
        let bind_ok = parked_ok.pending.clone().expect("bind ok");
        q.approval_decide(d.token(), "w1n-ok", &parked_ok.step, &bind_ok, true)
            .expect("approve notice");
        let resumed_ok = resume_after_decide(&q, d.token(), "w1n-res-ok", &n1_owner);
        let s = match rt.advance(&resumed_ok, KEY.into()).expect("commit notice") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        let sess = q.session(d.token()).expect("session after notice");
        assert_eq!(sess.consumed, 1);
        assert_eq!(notices_list(&sess.notices).len(), 1);
        assert_eq!(
            notices_list(&sess.notices)[0]["message"],
            "Meeting at 15:00"
        );

        // Same triple with altered message -> Conflict (dedup/revision conflict), 0 new consumption
        let conflict_args =
            json!({"message": "Meeting moved to 16:00", "basis": n1_ref}).to_string();
        d.peer
            .reply(calls(&[("n-conflict", "master_notify", &conflict_args)]));
        let s = match rt.advance(&s, KEY.into()).expect("altered triple conflict") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &n1_owner).as_deref(),
            Some("Conflict")
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 1);
        assert_eq!(
            notices_list(&q.session(d.token()).expect("s").notices).len(),
            1
        );
        finish_turn_with_answer(&q, &d, &s, "Notice published.");

        // --- consumed + correction (PendingReview + input_review recovery) ---
        let (n2_owner, n2_step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w1n-2",
            "Publish second local reminder",
            "origin-2",
            "local-reminder",
            "opp-2",
        );
        let later = q
            .accept_text(d.token(), "w1n-later", "Actually check time first")
            .expect("accept later correction");
        let n2_cand = q.turn(d.token(), &n2_owner).expect("n2 turn").candidate;
        let n2_ref = source_ref(&n2_cand, &n2_owner);
        let n2_args = json!({"message": "Second reminder", "basis": n2_ref}).to_string();
        d.peer
            .reply(calls(&[("n-corr-1", "master_notify", &n2_args)]));
        let s = match rt
            .advance(&n2_step, KEY.into())
            .expect("PendingReview notice")
        {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        assert_eq!(
            last_tool_error(&q, d.token(), &n2_owner).as_deref(),
            Some("PendingReview")
        );
        assert_eq!(
            read_original_text(&q, d.token(), &later.source_id).expect("read later"),
            "Actually check time first"
        );
        q.input_review(d.token(), "w1n-review", &later.source_id)
            .expect("review later");
        // Consumed prior approval cannot authorize n2; it must park for a fresh Approval.
        d.peer
            .reply(calls(&[("n-corr-2", "master_notify", &n2_args)]));
        assert_eq!(
            rt.advance(&s, KEY.into())
                .expect("n2 parks for fresh approval"),
            Yield::Wait("Approval".into())
        );
        let parked_n2 = q.turn(d.token(), &n2_owner).expect("parked n2");
        let bind_n2 = parked_n2.pending.clone().expect("bind n2");
        assert_ne!(bind_n2, bind_ok);
        drop(rt);
        close(q);

        // --- invalid (grant_rev bump invalidates pending notice approval) ---
        bump_grant_rev_cold(&d, &plain_owner);
        let q = d.open_queue();
        assert_eq!(
            q.approval_decide(d.token(), "w1n-inv-g", &parked_n2.step, &bind_n2, true),
            Err(Error::Denied)
        );
        assert_eq!(q.session(d.token()).expect("s").consumed, 1);
        assert_eq!(
            notices_list(&q.session(d.token()).expect("s").notices).len(),
            1
        );
        close(q);
    });
}

#[test]
fn w1_c42_approval_revoke_and_recheck_c_normal_wp06() {
    bounded("w1_c42_approval_revoke_and_recheck", || {
        let d = TextDomain::new();
        let q = d.open_queue();
        stage_and_activate(&q, d.token(), "w1r-cfg", mode_settings(&d, Mode::Strict))
            .expect("stage strict settings");
        let (reg_src, item_id) = register_work_item(&q, &d, "w1r-reg", "Gamma");

        // 1. Ordinary write: fresh recheck -> NoProgress, actor/binding guards,
        //    explicit approval_revoke blocks decide/resume with 0 write & 0 consumed.
        let (t1_owner, t1_step) =
            accept_and_claim_id(&q, d.token(), "w1r-t1", "Update Gamma: revoke step");
        let t1_cand = q.turn(d.token(), &t1_owner).expect("t1 turn").candidate;
        let t1_ref = source_ref(&t1_cand, &t1_owner);
        let prog_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": t1_ref,
            "delta": "revoke step"
        })
        .to_string();
        d.peer
            .reply(calls(&[("w1r-c1", "conscious_update", &prog_args)]));
        let rt = Runtime::new(&q, d.token());
        assert_eq!(
            rt.advance(&t1_step, KEY.into()).expect("park t1"),
            Yield::Wait("Approval".into())
        );
        let p1 = q.turn(d.token(), &t1_owner).expect("parked t1");
        let b1 = p1.pending.clone().expect("b1");

        assert_eq!(
            q.approval_recheck(d.token(), "w1r-recheck-fresh", &p1.step, &b1),
            Err(Error::NoProgress)
        );
        assert_eq!(
            q.approval_revoke(&d.creds.q, "w1r-rev-q", &p1.step, &b1),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_revoke(&d.creds.g, "w1r-rev-g", &p1.step, &b1),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_revoke(d.token(), "w1r-rev-bad", &p1.step, "forged-binding"),
            Err(Error::Conflict)
        );

        let r1 = q
            .approval_revoke(d.token(), "w1r-rev-ok", &p1.step, &b1)
            .expect("approval_revoke");
        let r1_dup = q
            .approval_revoke(d.token(), "w1r-rev-ok", &p1.step, &b1)
            .expect("idempotent approval_revoke");
        assert_eq!(r1, r1_dup);

        let revoked = q.turn(d.token(), &t1_owner).expect("revoked t1");
        assert!(revoked.pending.is_none());
        assert_eq!(revoked.parked.as_deref(), Some("ApprovalRevoked"));
        assert!(revoked.controls.iter().any(|c| c == "ApprovalRevoked"));
        assert_eq!(
            q.approval_decide(d.token(), "w1r-dec-after-rev", &revoked.step, &b1, true),
            Err(Error::Conflict)
        );
        assert_eq!(
            q.turn_resume(d.token(), "w1r-res-after-rev", &revoked.step),
            Err(Error::Conflict)
        );
        assert_eq!(q.session(d.token()).expect("s1").consumed, 0);
        assert_eq!(
            first_work_id_and_rev(&q.session(d.token()).expect("s1").work).1,
            1
        );
        q.turn_end(d.token(), "w1r-end-t1", &revoked.step)
            .expect("end revoked t1");

        // 2. Ordinary write: cold grant_rev bump -> approval_recheck marks
        //    ApprovalGrantChanged without authorizing replacement.
        let (t2_owner, t2_step) =
            accept_and_claim_id(&q, d.token(), "w1r-t2", "Update Gamma: grant bump step");
        let t2_cand = q.turn(d.token(), &t2_owner).expect("t2 turn").candidate;
        let t2_args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": source_ref(&t2_cand, &t2_owner),
            "delta": "grant bump step"
        })
        .to_string();
        d.peer
            .reply(calls(&[("w1r-c2", "conscious_update", &t2_args)]));
        assert_eq!(
            rt.advance(&t2_step, KEY.into()).expect("park t2"),
            Yield::Wait("Approval".into())
        );
        let p2 = q.turn(d.token(), &t2_owner).expect("parked t2");
        let b2 = p2.pending.clone().expect("b2");
        drop(rt);
        close(q);

        bump_grant_rev_cold(&d, &reg_src);
        let q = d.open_queue();
        q.approval_recheck(d.token(), "w1r-recheck-grant", &p2.step, &b2)
            .expect("recheck stale grant");
        let st2 = q.turn(d.token(), &t2_owner).expect("rechecked t2");
        assert!(st2.pending.is_none());
        assert_eq!(st2.parked.as_deref(), Some("ApprovalGrantChanged"));
        assert!(st2.controls.iter().any(|c| c == "ApprovalGrantChanged"));
        assert_eq!(
            q.approval_decide(d.token(), "w1r-dec-stale", &st2.step, &b2, true),
            Err(Error::Conflict)
        );
        assert_eq!(
            q.turn_resume(d.token(), "w1r-res-stale", &st2.step),
            Err(Error::Conflict)
        );
        assert_eq!(q.session(d.token()).expect("s2").consumed, 0);
        q.turn_end(d.token(), "w1r-end-t2", &st2.step)
            .expect("end rechecked t2");

        // 3. First commitment: approval_revoke closes turn immediately with
        //    ApprovalRevoked + NotAccepted and zero extra model calls.
        let rt = Runtime::new(&q, d.token());
        let (c1_owner, c1_step) =
            accept_and_claim_id(&q, d.token(), "w1r-cmt1", "Commitment to revoke");
        let c1_cand = q.turn(d.token(), &c1_owner).expect("c1 turn").candidate;
        let c1_args = json!({
            "op": "create",
            "kind": "commitment",
            "basis": source_ref(&c1_cand, &c1_owner),
            "delta": "Revoked commitment one",
            "criteria": ["Done"]
        })
        .to_string();
        d.peer
            .reply(calls(&[("w1r-cc1", "conscious_update", &c1_args)]));
        assert_eq!(
            rt.advance(&c1_step, KEY.into()).expect("park c1"),
            Yield::Wait("Approval".into())
        );
        let calls_c1 = d.peer.count();
        let pc1 = q.turn(d.token(), &c1_owner).expect("parked c1");
        let bc1 = pc1.pending.clone().expect("bc1");
        q.approval_revoke(d.token(), "w1r-rev-c1", &pc1.step, &bc1)
            .expect("revoke commitment");
        let dc1 = q.turn(d.token(), &c1_owner).expect("revoked c1");
        assert!(dc1.output.is_some());
        assert!(dc1.controls.iter().any(|c| c == "ApprovalRevoked"));
        assert!(dc1.controls.iter().any(|c| c == "NotAccepted"));
        assert_eq!(d.peer.count(), calls_c1);
        assert_eq!(q.session(d.token()).expect("sc1").consumed, 0);
        assert_eq!(
            work_items(&q.session(d.token()).expect("sc1").work).len(),
            1
        );

        // 4. First commitment: guide_turn makes pending approval stale ->
        //    approval_recheck closes turn immediately with ApprovalGuidanceChanged.
        let (c2_owner, c2_step) = accept_and_claim_id(
            &q,
            d.token(),
            "w1r-cmt2",
            "Commitment invalidated by guidance",
        );
        let c2_cand = q.turn(d.token(), &c2_owner).expect("c2 turn").candidate;
        let c2_args = json!({
            "op": "create",
            "kind": "commitment",
            "basis": source_ref(&c2_cand, &c2_owner),
            "delta": "Guidance-invalidated commitment",
            "criteria": ["Done"]
        })
        .to_string();
        d.peer
            .reply(calls(&[("w1r-cc2", "conscious_update", &c2_args)]));
        assert_eq!(
            rt.advance(&c2_step, KEY.into()).expect("park c2"),
            Yield::Wait("Approval".into())
        );
        let calls_c2 = d.peer.count();
        let pc2 = q.turn(d.token(), &c2_owner).expect("parked c2");
        let bc2 = pc2.pending.clone().expect("bc2");
        q.guide_turn(
            d.token(),
            "w1r-guide-c2",
            &pc2.step,
            "Change scope before committing.",
        )
        .expect("guide_turn");
        let after_guide = q.turn(d.token(), &c2_owner).expect("after guide c2");
        q.approval_recheck(d.token(), "w1r-recheck-c2", &after_guide.step, &bc2)
            .expect("recheck guidance-stale commitment");
        let dc2 = q.turn(d.token(), &c2_owner).expect("rechecked c2");
        assert!(dc2.output.is_some());
        assert!(dc2.controls.iter().any(|c| c == "ApprovalGuidanceChanged"));
        assert!(dc2.controls.iter().any(|c| c == "NotAccepted"));
        assert_eq!(d.peer.count(), calls_c2);
        assert_eq!(q.session(d.token()).expect("sc2").consumed, 0);
        assert_eq!(
            work_items(&q.session(d.token()).expect("sc2").work).len(),
            1
        );

        drop(rt);
        close(q);
    });
}

// ================================================ W2: Concurrent approval

fn run_concurrent_approval_case(kind: &str, allow_first: bool) {
    let d = TextDomain::new();
    let q = Arc::new(d.open_queue());
    stage_and_activate(&q, d.token(), "w2a-cfg", mode_settings(&d, Mode::Strict))
        .expect("stage strict");

    let (owner, step, tool_name, args) = if kind == "work" {
        let (_, item_id) = register_work_item(&q, &d, "w2a-reg", "RaceItem");
        let (owner, step) = accept_and_claim_id(
            &q,
            d.token(),
            "w2a-t",
            "Update RaceItem: concurrent approval",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": source_ref(&cand, &owner),
            "delta": "concurrent approval"
        })
        .to_string();
        (owner, step, "conscious_update", args)
    } else {
        let (owner, step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w2a-n",
            "Publish race reminder",
            "w2a-origin",
            "local-reminder",
            "w2a-opp",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "message": "Concurrent approval notice",
            "basis": source_ref(&cand, &owner)
        })
        .to_string();
        (owner, step, "master_notify", args)
    };

    d.peer.reply(calls(&[("w2a-call", tool_name, &args)]));
    let rt = Runtime::new(&q, d.token());
    assert_eq!(
        rt.advance(&step, KEY.into()).expect("park for race"),
        Yield::Wait("Approval".into())
    );
    let parked = q.turn(d.token(), &owner).expect("parked turn");
    let binding = parked.pending.clone().expect("pending binding");

    // Use releasable start/completion gates so the designated winner finishes
    // committing its decision before the loser retries the old step (no sleeps).
    let start_gate = Arc::new(Gate::new());
    let winner_done = Arc::new(Gate::new());
    let (res_allow, res_deny) = std::thread::scope(|scope| {
        let q1 = Arc::clone(&q);
        let tok1 = d.token().to_owned();
        let step1 = parked.step.clone();
        let bind1 = binding.clone();
        let s1 = Arc::clone(&start_gate);
        let w1 = Arc::clone(&winner_done);
        let h_allow = scope.spawn(move || {
            s1.wait();
            if !allow_first {
                w1.wait();
            }
            let r = q1.approval_decide(&tok1, "w2a-allow", &step1, &bind1, true);
            if allow_first {
                w1.open();
            }
            r
        });

        let q2 = Arc::clone(&q);
        let tok2 = d.token().to_owned();
        let step2 = parked.step.clone();
        let bind2 = binding.clone();
        let s2 = Arc::clone(&start_gate);
        let w2 = Arc::clone(&winner_done);
        let h_deny = scope.spawn(move || {
            s2.wait();
            if allow_first {
                w2.wait();
            }
            let r = q2.approval_decide(&tok2, "w2a-deny", &step2, &bind2, false);
            if !allow_first {
                w2.open();
            }
            r
        });

        start_gate.open();
        (
            h_allow.join().expect("allow thread"),
            h_deny.join().expect("deny thread"),
        )
    });

    if allow_first {
        assert!(res_allow.is_ok(), "winner allow must succeed");
        assert_eq!(
            res_deny,
            Err(Error::Conflict),
            "loser deny on old step must conflict"
        );
    } else {
        assert!(res_deny.is_ok(), "winner deny must succeed");
        assert_eq!(
            res_allow,
            Err(Error::Conflict),
            "loser allow on old step must conflict"
        );
    }

    let resumed = resume_after_decide(&q, d.token(), "w2a-resume", &owner);
    let next = match rt
        .advance(&resumed, KEY.into())
        .expect("advance after race")
    {
        Yield::Next(n) => n,
        other => panic!("expected Next, got {other:?}"),
    };
    drop(rt);
    finish_turn_with_answer(&q, &d, &next, "Race settled.");

    let sess = q.session(d.token()).expect("final session");
    if allow_first {
        assert_eq!(sess.consumed, 1);
        if kind == "work" {
            assert_eq!(first_work_id_and_rev(&sess.work).1, 2);
        } else {
            assert_eq!(notices_list(&sess.notices).len(), 1);
        }
    } else {
        assert_eq!(sess.consumed, 0);
        if kind == "work" {
            assert_eq!(first_work_id_and_rev(&sess.work).1, 1);
        } else {
            assert!(notices_list(&sess.notices).is_empty());
        }
    }

    let q = Arc::try_unwrap(q).expect("unique queue");
    close(q);
}

#[test]
fn w2_c42_concurrent_approval_decide_alternating_c_normal_wp06() {
    bounded("w2_c42_concurrent_approval_decide_alternating", || {
        for kind in ["work", "notice"] {
            run_concurrent_approval_case(kind, true);
            run_concurrent_approval_case(kind, false);
        }
    });
}

// ============================================== W2: Concurrent local commit

fn run_concurrent_local_commit_case(kind: &str, t1_first: bool) {
    let d = TextDomain::new();
    let commit_count = Arc::new(AtomicUsize::new(0));
    let cc = Arc::clone(&commit_count);
    let cfg = Config {
        hook: Some(Arc::new(move |stage| {
            if stage == "writer_started" {
                let cc2 = Arc::clone(&cc);
                probe::observe(move |s| {
                    if s == "commit_local" {
                        cc2.fetch_add(1, SeqCst);
                    }
                });
            } else if stage == "writer_stopped" {
                probe::observe(|_| {});
            }
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(&d.dir, cfg).expect("Queue::open"));
    stage_and_activate(&q, d.token(), "w2c-cfg", mode_settings(&d, Mode::Strict))
        .expect("stage strict");

    let (owner, step, tool_name, args) = if kind == "work" {
        let (_, item_id) = register_work_item(&q, &d, "w2c-reg", "CommitItem");
        let (owner, step) = accept_and_claim_id(
            &q,
            d.token(),
            "w2c-t",
            "Update CommitItem: concurrent commit",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": source_ref(&cand, &owner),
            "delta": "concurrent commit"
        })
        .to_string();
        (owner, step, "conscious_update", args)
    } else {
        let (owner, step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w2c-n",
            "Publish commit race reminder",
            "w2c-origin",
            "local-reminder",
            "w2c-opp",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "message": "Concurrent local commit notice",
            "basis": source_ref(&cand, &owner)
        })
        .to_string();
        (owner, step, "master_notify", args)
    };

    d.peer.reply(calls(&[("w2c-call", tool_name, &args)]));
    let rt = Runtime::new(&q, d.token());
    assert_eq!(
        rt.advance(&step, KEY.into()).expect("park"),
        Yield::Wait("Approval".into())
    );
    drop(rt);
    let parked = q.turn(d.token(), &owner).expect("parked");
    let binding = parked.pending.clone().expect("binding");
    q.approval_decide(d.token(), "w2c-ok", &parked.step, &binding, true)
        .expect("approve");
    let resumed = resume_after_decide(&q, d.token(), "w2c-res", &owner);

    let arrived = Arc::new(Barrier::new(3));
    let gate_1 = Arc::new(Gate::new());
    let gate_2 = Arc::new(Gate::new());
    let done_1 = Arc::new(Gate::new());
    let done_2 = Arc::new(Gate::new());

    let (r1, r2) = std::thread::scope(|scope| {
        let spawn_runner = |gate: Arc<Gate>, done: Arc<Gate>| {
            let qx = Arc::clone(&q);
            let tok = d.token().to_owned();
            let step_x = resumed.clone();
            let bar = Arc::clone(&arrived);
            scope.spawn(move || {
                let _reset = ProbeReset;
                let entered = AtomicBool::new(false);
                let g = Arc::clone(&gate);
                let dn = Arc::clone(&done);
                probe::observe(move |s| {
                    if s == "before_local_commit" && !entered.swap(true, SeqCst) {
                        bar.wait();
                        g.wait();
                    } else if s == "after_local_commit" {
                        dn.open();
                    }
                });
                let res = Runtime::new(&qx, &tok).advance(&step_x, KEY.into());
                done.open();
                res
            })
        };

        let h1 = spawn_runner(Arc::clone(&gate_1), Arc::clone(&done_1));
        let h2 = spawn_runner(Arc::clone(&gate_2), Arc::clone(&done_2));

        // Both threads have passed inspect_turn and are parked at before_local_commit.
        arrived.wait();
        if t1_first {
            gate_1.open();
            done_1.wait();
            gate_2.open();
        } else {
            gate_2.open();
            done_2.wait();
            gate_1.open();
        }
        (h1.join().expect("t1"), h2.join().expect("t2"))
    });

    assert!(
        matches!(r1, Ok(Yield::Next(_))) || matches!(r2, Ok(Yield::Next(_))),
        "at least one racer must advance: r1={r1:?}, r2={r2:?}"
    );
    assert_eq!(
        commit_count.load(SeqCst),
        1,
        "commit_local must execute exactly once under concurrent racers"
    );

    let sess = q.session(d.token()).expect("session after commit race");
    assert_eq!(sess.consumed, 1);
    if kind == "work" {
        assert_eq!(first_work_id_and_rev(&sess.work).1, 2);
    } else {
        assert_eq!(notices_list(&sess.notices).len(), 1);
    }

    let q = Arc::try_unwrap(q).expect("unique queue");
    close(q);
}

#[test]
fn w2_c42_concurrent_local_commit_alternating_c_normal_wp06() {
    bounded("w2_c42_concurrent_local_commit_alternating", || {
        for kind in ["work", "notice"] {
            run_concurrent_local_commit_case(kind, true);
            run_concurrent_local_commit_case(kind, false);
        }
    });
}

// =========================================== W2: Revoked before commit barrier

fn run_revoked_before_commit_case(kind: &str) {
    let d = TextDomain::new();
    let q = d.open_queue();
    stage_and_activate(&q, d.token(), "w2r-cfg", mode_settings(&d, Mode::Strict))
        .expect("stage strict");

    // Seed an independent non-withdrawn source to verify reads survive revocation.
    let (other_id, other_step) =
        accept_and_claim_id(&q, d.token(), "w2r-other", "Independent readable source");
    finish_turn_with_answer(&q, &d, &other_step, "Other noted.");

    let (owner, step, basis_to_withdraw, tool_name, args) = if kind == "work" {
        let (reg_src, item_id) = register_work_item(&q, &d, "w2r-reg", "RevokeItem");
        let (owner, step) = accept_and_claim_id(
            &q,
            d.token(),
            "w2r-t",
            "Update RevokeItem: pre-commit revoke",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "op": "progress",
            "target": item_id,
            "expected_rev": 1,
            "basis": source_ref(&cand, &owner),
            "delta": "pre-commit revoke"
        })
        .to_string();
        (owner, step, reg_src, "conscious_update", args)
    } else {
        let (owner, step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w2r-n",
            "Publish reminder before revoke",
            "w2r-origin",
            "local-reminder",
            "w2r-opp",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "message": "Revoked before commit notice",
            "basis": source_ref(&cand, &owner)
        })
        .to_string();
        (owner.clone(), step, owner, "master_notify", args)
    };

    // Provision the withdrawer BEFORE Runtime::advance / approval parking so
    // set_withdraw's grant_revision bump happens prior to binding creation.
    close(q);
    let w_token = issue_withdrawer_cold(&d, &basis_to_withdraw);

    let q = Arc::new(d.open_queue());
    d.peer.reply(calls(&[("w2r-call", tool_name, &args)]));
    let rt = Runtime::new(&q, d.token());
    assert_eq!(
        rt.advance(&step, KEY.into()).expect("park"),
        Yield::Wait("Approval".into())
    );
    drop(rt);
    let parked = q.turn(d.token(), &owner).expect("parked");
    let effect_key = parked.reads[0].command_id.clone();
    let binding = parked.pending.clone().expect("binding");
    q.approval_decide(d.token(), "w2r-ok", &parked.step, &binding, true)
        .expect("approve");
    let resumed = resume_after_decide(&q, d.token(), "w2r-res", &owner);
    let calls_before_revoke = d.peer.count();

    let (arrived_tx, arrived_rx) = std::sync::mpsc::channel::<()>();
    let (done_tx, done_rx) = std::sync::mpsc::channel::<crate::types::Result<Yield>>();
    let release = Arc::new(Gate::new());
    let hit_barrier = Arc::new(AtomicBool::new(false));

    let res = std::thread::scope(|scope| {
        let qw = Arc::clone(&q);
        let tok = d.token().to_owned();
        let step_x = resumed.clone();
        let rel = Arc::clone(&release);
        let hit = Arc::clone(&hit_barrier);
        let atx = arrived_tx.clone();
        let worker = scope.spawn(move || {
            let _reset = ProbeReset;
            let local_hit = AtomicBool::new(false);
            probe::observe(move |s| {
                if s == "before_local_commit" && !local_hit.swap(true, SeqCst) {
                    hit.store(true, SeqCst);
                    let _ = atx.send(());
                    rel.wait();
                }
            });
            let out = Runtime::new(&qw, &tok).advance(&step_x, KEY.into());
            let _ = done_tx.send(out.clone());
            out
        });

        // Wait bounded time for worker to actually reach before_local_commit.
        let arrived = arrived_rx.recv_timeout(WAIT);
        if arrived.is_err() {
            release.open();
            let _ = worker.join();
            panic!("worker did not reach before_local_commit within timeout ({kind})");
        }
        assert!(
            hit_barrier.load(SeqCst),
            "before_local_commit must fire before withdraw ({kind})"
        );

        let withdraw_res = q
            .withdraw(
                &w_token,
                "w2r-withdraw",
                &basis_to_withdraw,
                1,
                "revoked before commit",
            )
            .and_then(|ticket| ticket.wait(WAIT));

        // Always release worker BEFORE asserting withdraw_res so it never hangs.
        release.open();
        let worker_out = done_rx
            .recv_timeout(WAIT)
            .expect("worker did not finish after release");
        let _ = worker.join().expect("worker join");

        withdraw_res.expect("withdraw committed after before_local_commit");
        worker_out
    });

    assert!(
        matches!(res, Err(Error::Denied | Error::Withdrawn)),
        "expected Denied/Withdrawn after pre-commit revocation ({kind}), got {res:?}"
    );
    assert_eq!(
        d.peer.count(),
        calls_before_revoke,
        "pre-commit revocation must not trigger a new model send ({kind})"
    );
    // Reading a turn backed by a withdrawn source/dependency may legitimately
    // return Denied/Withdrawn; preserve nondisclosure instead of demanding access.
    match q.turn(d.token(), &owner) {
        Err(Error::Denied | Error::Withdrawn) => {}
        Ok(turn_after) => assert!(
            turn_after.reads.iter().all(|r| r.result.is_none()),
            "revoked local effect must not leave a committed tool result ({kind})"
        ),
        other => panic!("unexpected turn result after revoke ({kind}): {other:?}"),
    }
    let sess = q.session(d.token()).expect("session after revoke");
    assert_eq!(sess.consumed, 0);
    if kind == "work" {
        assert!(
            work_items(&sess.work).is_empty(),
            "withdrawn basis hides work item"
        );
    } else {
        assert!(notices_list(&sess.notices).is_empty());
    }
    // Independent read on non-withdrawn source still works.
    assert_eq!(
        read_original_text(&q, d.token(), &other_id).expect("independent read"),
        "Independent readable source"
    );
    let q = Arc::try_unwrap(q).expect("unique queue");
    close(q);

    // Cold receipt check confirms the parked effect command_id was never committed.
    assert_receipt_absent_cold(&d, &effect_key);

    // Cold reopen confirms 0 write, 0 consumption, and withdrawn source stays unreadable.
    let q2 = d.open_queue();
    let sess2 = q2.session(d.token()).expect("reopened session");
    assert_eq!(sess2.consumed, 0);
    assert!(notices_list(&sess2.notices).is_empty());
    assert!(matches!(
        read_original_text(&q2, d.token(), &basis_to_withdraw),
        Err(Error::Withdrawn | Error::Denied)
    ));
    assert_eq!(
        read_original_text(&q2, d.token(), &other_id).expect("reopen independent read"),
        "Independent readable source"
    );
    close(q2);
}

#[test]
fn w2_c42_revoked_before_commit_barrier_c_normal_wp06() {
    bounded("w2_c42_revoked_before_commit_barrier", || {
        run_revoked_before_commit_case("work");
        run_revoked_before_commit_case("notice");
    });
}

// ============================================= W3: P && (D || A) matrix

#[test]
fn w3_c43_c44_p_and_d_or_a_matrix_c_normal_wp06() {
    bounded("w3_c43_c44_p_and_d_or_a_matrix", || {
        // --- v110 (P=1, D=1, A=0): Default mode commits directly, consumed == 0 ---
        {
            let d = TextDomain::new();
            let q = d.open_queue();
            stage_and_activate(&q, d.token(), "v110-cfg", mode_settings(&d, Mode::Default))
                .expect("stage default");
            let (_, item_id) = register_work_item(&q, &d, "v110-reg", "DefItem");
            let (w_owner, w_step) =
                accept_and_claim_id(&q, d.token(), "v110-w", "Update DefItem: direct v110 work");
            let w_cand = q.turn(d.token(), &w_owner).expect("w turn").candidate;
            let w_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": source_ref(&w_cand, &w_owner),
                "delta": "direct v110 work"
            })
            .to_string();
            d.peer
                .reply(calls(&[("v110-cw", "conscious_update", &w_args)]));
            let rt = Runtime::new(&q, d.token());
            let next = match rt.advance(&w_step, KEY.into()).expect("v110 work") {
                Yield::Next(n) => n,
                other => panic!("expected direct Next in v110 work, got {other:?}"),
            };
            finish_turn_with_answer(&q, &d, &next, "v110 work done.");

            let (n_owner, n_step) = accept_and_claim_notice(
                &q,
                d.token(),
                "v110-n",
                "Direct local reminder",
                "v110-origin",
                "local-reminder",
                "v110-opp",
            );
            let n_cand = q.turn(d.token(), &n_owner).expect("n turn").candidate;
            let n_args = json!({
                "message": "direct v110 notice",
                "basis": source_ref(&n_cand, &n_owner)
            })
            .to_string();
            d.peer
                .reply(calls(&[("v110-cn", "master_notify", &n_args)]));
            let next = match rt.advance(&n_step, KEY.into()).expect("v110 notice") {
                Yield::Next(n) => n,
                other => panic!("expected direct Next in v110 notice, got {other:?}"),
            };
            drop(rt);
            finish_turn_with_answer(&q, &d, &next, "v110 notice done.");

            let sess = q.session(d.token()).expect("v110 session");
            assert_eq!(sess.consumed, 0);
            assert_eq!(first_work_id_and_rev(&sess.work).1, 2);
            assert_eq!(notices_list(&sess.notices).len(), 1);
            close(q);
        }

        // --- v100 (P=1, D=0, A=0) & v101 (P=1, D=0, A=1, c44): Strict mode ---
        {
            let d = TextDomain::new();
            let q = d.open_queue();
            stage_and_activate(&q, d.token(), "v10x-cfg", mode_settings(&d, Mode::Strict))
                .expect("stage strict");
            let (_, item_id) = register_work_item(&q, &d, "v10x-reg", "StrictItem");

            // Work: v100 parks (0 write, 0 consumed) -> v101 approves (rev 2, consumed 1)
            let (w_owner, w_step) = accept_and_claim_id(
                &q,
                d.token(),
                "v10x-w",
                "Update StrictItem: strict v101 work",
            );
            let w_cand = q.turn(d.token(), &w_owner).expect("w turn").candidate;
            let w_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": source_ref(&w_cand, &w_owner),
                "delta": "strict v101 work"
            })
            .to_string();
            d.peer
                .reply(calls(&[("v10x-cw", "conscious_update", &w_args)]));
            let rt = Runtime::new(&q, d.token());
            assert_eq!(
                rt.advance(&w_step, KEY.into()).expect("v100 work park"),
                Yield::Wait("Approval".into())
            );
            let parked_w = q.turn(d.token(), &w_owner).expect("parked w");
            assert_eq!(
                q.turn_resume(d.token(), "v100-w-res", &parked_w.step),
                Err(Error::Conflict)
            );
            assert_eq!(
                first_work_id_and_rev(&q.session(d.token()).expect("s").work).1,
                1
            );
            assert_eq!(q.session(d.token()).expect("s").consumed, 0);

            let bind_w = parked_w.pending.clone().expect("bind w");
            q.approval_decide(d.token(), "v101-w-ok", &parked_w.step, &bind_w, true)
                .expect("v101 approve w");
            let resumed_w = resume_after_decide(&q, d.token(), "v101-w-res", &w_owner);
            let next_w = match rt
                .advance(&resumed_w, KEY.into())
                .expect("v101 work commit")
            {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            finish_turn_with_answer(&q, &d, &next_w, "v101 work done.");
            assert_eq!(
                first_work_id_and_rev(&q.session(d.token()).expect("s").work).1,
                2
            );
            assert_eq!(q.session(d.token()).expect("s").consumed, 1);

            // Notice: v100 parks -> v101 approves (published, consumed 2)
            let (n_owner, n_step) = accept_and_claim_notice(
                &q,
                d.token(),
                "v10x-n",
                "Strict local reminder",
                "v10x-origin",
                "local-reminder",
                "v10x-opp",
            );
            let n_cand = q.turn(d.token(), &n_owner).expect("n turn").candidate;
            let n_args = json!({
                "message": "strict v101 notice",
                "basis": source_ref(&n_cand, &n_owner)
            })
            .to_string();
            d.peer
                .reply(calls(&[("v10x-cn", "master_notify", &n_args)]));
            assert_eq!(
                rt.advance(&n_step, KEY.into()).expect("v100 notice park"),
                Yield::Wait("Approval".into())
            );
            let parked_n = q.turn(d.token(), &n_owner).expect("parked n");
            assert_eq!(
                q.turn_resume(d.token(), "v100-n-res", &parked_n.step),
                Err(Error::Conflict)
            );
            assert!(notices_list(&q.session(d.token()).expect("s").notices).is_empty());

            let bind_n = parked_n.pending.clone().expect("bind n");
            q.approval_decide(d.token(), "v101-n-ok", &parked_n.step, &bind_n, true)
                .expect("v101 approve n");
            let resumed_n = resume_after_decide(&q, d.token(), "v101-n-res", &n_owner);
            let next_n = match rt
                .advance(&resumed_n, KEY.into())
                .expect("v101 notice commit")
            {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            drop(rt);
            finish_turn_with_answer(&q, &d, &next_n, "v101 notice done.");
            assert_eq!(
                notices_list(&q.session(d.token()).expect("s").notices).len(),
                1
            );
            assert_eq!(q.session(d.token()).expect("s").consumed, 2);
            close(q);
        }

        // --- v010 (P=0, D=1, A=0): Missing permission blocked even in Default mode ---
        {
            let d = TextDomain::new();
            let q = d.open_queue();
            stage_and_activate(&q, d.token(), "v010-cfg", mode_settings(&d, Mode::Default))
                .expect("stage default");
            let (reg_src, item_id) = register_work_item(&q, &d, "v010-reg", "NoReadItem");

            // Notice without NoticeGrant in Default mode -> MissingAuthorization
            let (n_owner, n_step) =
                accept_and_claim_id(&q, d.token(), "v010-n", "Plain note without notice grant");
            let n_cand = q.turn(d.token(), &n_owner).expect("n turn").candidate;
            let n_args = json!({
                "message": "should not publish",
                "basis": source_ref(&n_cand, &n_owner)
            })
            .to_string();
            d.peer
                .reply(calls(&[("v010-cn", "master_notify", &n_args)]));
            let rt = Runtime::new(&q, d.token());
            let next = match rt.advance(&n_step, KEY.into()).expect("v010 notice") {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            assert_eq!(
                last_tool_error(&q, d.token(), &n_owner).as_deref(),
                Some("MissingAuthorization")
            );
            drop(rt);
            finish_turn_with_answer(&q, &d, &next, "v010 notice rejected.");
            close(q);

            // Revoke read grant on reg_src -> work progress fails with MissingEvidence
            set_read(&d.dir, &d.creds, &reg_src, false);
            let q = d.open_queue();
            let (w_owner, w_step) =
                accept_and_claim_id(&q, d.token(), "v010-w", "Update NoReadItem: revoked basis");
            let w_cand = q.turn(d.token(), &w_owner).expect("w turn").candidate;
            let w_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": source_ref(&w_cand, &w_owner),
                "delta": "revoked basis"
            })
            .to_string();
            d.peer
                .reply(calls(&[("v010-cw", "conscious_update", &w_args)]));
            let rt = Runtime::new(&q, d.token());
            let next = match rt.advance(&w_step, KEY.into()).expect("v010 work") {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            assert_eq!(
                last_tool_error(&q, d.token(), &w_owner).as_deref(),
                Some("MissingEvidence")
            );
            drop(rt);
            finish_turn_with_answer(&q, &d, &next, "v010 work rejected.");
            assert_eq!(q.session(d.token()).expect("s").consumed, 0);
            close(q);
        }

        // --- revoke_after_approval + restore and fresh recovery ---
        {
            let d = TextDomain::new();
            let q = d.open_queue();
            stage_and_activate(&q, d.token(), "rev-cfg", mode_settings(&d, Mode::Strict))
                .expect("stage strict");
            let (n_owner, n_step) = accept_and_claim_notice(
                &q,
                d.token(),
                "rev-n1",
                "Reminder revoked after approval",
                "rev-origin",
                "local-reminder",
                "rev-opp-1",
            );
            let n_cand = q.turn(d.token(), &n_owner).expect("turn").candidate;
            let n_args = json!({
                "message": "Should be blocked after revoke",
                "basis": source_ref(&n_cand, &n_owner)
            })
            .to_string();
            d.peer.reply(calls(&[("rev-c1", "master_notify", &n_args)]));
            let rt = Runtime::new(&q, d.token());
            assert_eq!(
                rt.advance(&n_step, KEY.into()).expect("park"),
                Yield::Wait("Approval".into())
            );
            drop(rt);
            let parked = q.turn(d.token(), &n_owner).expect("parked");
            let bind = parked.pending.clone().expect("bind");
            q.approval_decide(d.token(), "rev-ok", &parked.step, &bind, true)
                .expect("approve before revoke");
            let resumed = resume_after_decide(&q, d.token(), "rev-res", &n_owner);
            close(q);

            // Revoke read grant after approval & resume -> advance must fail, 0 write, 0 consumed.
            set_read(&d.dir, &d.creds, &n_owner, false);
            let q = d.open_queue();
            let rt = Runtime::new(&q, d.token());
            assert!(matches!(
                rt.advance(&resumed, KEY.into()),
                Err(Error::Denied | Error::Conflict)
            ));
            drop(rt);
            let s = q.session(d.token()).expect("revoked session");
            assert_eq!(s.consumed, 0);
            assert!(notices_list(&s.notices).is_empty());
            close(q);

            // Restore grant -> old revoked approval stays unusable (grant_rev changed),
            // and a fresh turn + approval succeeds cleanly.
            set_read(&d.dir, &d.creds, &n_owner, true);
            let q = d.open_queue();
            let rt = Runtime::new(&q, d.token());
            assert_eq!(
                rt.advance(&resumed, KEY.into()),
                Err(Error::Denied),
                "stale grant_rev approval must stay invalid after restore"
            );
            q.turn_end(d.token(), "rev-end-old", &resumed)
                .expect("end stale turn");

            let (n2_owner, n2_step) = accept_and_claim_notice(
                &q,
                d.token(),
                "rev-n2",
                "Fresh reminder after recovery",
                "rev-origin",
                "local-reminder",
                "rev-opp-2",
            );
            let n2_cand = q.turn(d.token(), &n2_owner).expect("n2 turn").candidate;
            let n2_args = json!({
                "message": "Recovered reminder",
                "basis": source_ref(&n2_cand, &n2_owner)
            })
            .to_string();
            d.peer
                .reply(calls(&[("rev-c2", "master_notify", &n2_args)]));
            assert_eq!(
                rt.advance(&n2_step, KEY.into()).expect("park n2"),
                Yield::Wait("Approval".into())
            );
            let p2 = q.turn(d.token(), &n2_owner).expect("p2");
            let b2 = p2.pending.clone().expect("b2");
            q.approval_decide(d.token(), "rev-ok2", &p2.step, &b2, true)
                .expect("approve n2");
            let r2 = resume_after_decide(&q, d.token(), "rev-res2", &n2_owner);
            let next2 = match rt.advance(&r2, KEY.into()).expect("commit n2") {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            drop(rt);
            finish_turn_with_answer(&q, &d, &next2, "Recovered.");
            let s = q.session(d.token()).expect("recovered session");
            assert_eq!(s.consumed, 1);
            assert_eq!(notices_list(&s.notices).len(), 1);
            close(q);
        }
    });
}

// =========================================== W4: commit_local lock loss

#[test]
fn w4_commit_local_lock_loss_isolation_and_recovery_c_normal_wp06() {
    bounded("w4_commit_local_lock_loss_isolation_and_recovery", || {
        let d = TextDomain::new();
        let target_key: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let stolen = Arc::new(AtomicBool::new(false));

        let tk = Arc::clone(&target_key);
        let st = Arc::clone(&stolen);
        let lock_path = d.dir.join("writer.lock");
        let backup_lock = d.dir.join("writer.lock.stolen");
        let lp = lock_path.clone();
        let bp = backup_lock.clone();

        let cfg = Config {
            hook: Some(Arc::new(move |stage| {
                if stage == "writer_started" {
                    let tk2 = Arc::clone(&tk);
                    let st2 = Arc::clone(&st);
                    let lp2 = lp.clone();
                    let bp2 = bp.clone();
                    probe::on_boundary(move |boundary, key| {
                        if boundary == "before_commit" {
                            let match_key =
                                tk2.lock().unwrap_or_else(|e| e.into_inner()).as_deref()
                                    == Some(key);
                            if match_key && !st2.swap(true, SeqCst) {
                                std::fs::rename(&lp2, &bp2)
                                    .expect("rename writer.lock at before_commit");
                            }
                        }
                    });
                } else if stage == "writer_stopped" {
                    probe::on_boundary(|_, _| {});
                }
            })),
            ..Config::default()
        };

        let q = Queue::open(&d.dir, cfg).expect("Queue::open with lock-loss hook");
        stage_and_activate(&q, d.token(), "w4l-cfg", mode_settings(&d, Mode::Strict))
            .expect("stage strict");
        let (owner, step) = accept_and_claim_notice(
            &q,
            d.token(),
            "w4l-n1",
            "Publish local reminder before lock loss",
            "w4l-origin",
            "local-reminder",
            "w4l-opp-1",
        );
        let cand = q.turn(d.token(), &owner).expect("turn").candidate;
        let args = json!({
            "message": "Lock-loss test reminder",
            "basis": source_ref(&cand, &owner)
        })
        .to_string();
        d.peer.reply(calls(&[("w4l-call", "master_notify", &args)]));
        let rt = Runtime::new(&q, d.token());
        assert_eq!(
            rt.advance(&step, KEY.into()).expect("park for approval"),
            Yield::Wait("Approval".into())
        );
        let parked = q.turn(d.token(), &owner).expect("parked");
        let effect_key = parked.reads[0].command_id.clone();
        let binding = parked.pending.clone().expect("binding");
        q.approval_decide(d.token(), "w4l-ok", &parked.step, &binding, true)
            .expect("approve");
        let resumed = resume_after_decide(&q, d.token(), "w4l-res", &owner);

        // Arm authoritative lock loss on the exact Op::Effect commit key.
        *target_key.lock().unwrap_or_else(|e| e.into_inner()) = Some(effect_key.clone());
        let calls_before = d.peer.count();
        let err = rt
            .advance(&resumed, KEY.into())
            .expect_err("commit_local must fail on lock loss");
        drop(rt);
        assert!(
            matches!(err, Error::Stopped | Error::Domain),
            "expected Stopped/Domain on lock loss, got {err:?}"
        );
        assert!(stolen.load(SeqCst), "lock-loss boundary must have fired");
        assert_eq!(
            d.peer.count(),
            calls_before,
            "no extra model send on lock loss"
        );

        // Domain d stops accepting further writes.
        assert_eq!(
            q.accept_text(d.token(), "w4l-after-fail", "must be rejected"),
            Err(Error::Stopped)
        );
        while q.control().phase == Phase::Stopping {
            std::thread::yield_now();
        }
        assert_eq!(q.control().phase, Phase::Failed);
        assert!(q.control().first.is_some());

        // Independent healthy domain e makes full progress while d is failed.
        verify_independent_healthy_domain();

        // Failed domain d stays stopped for both writes and model sends after e completes.
        assert_eq!(
            q.accept_text(d.token(), "w4l-after-e", "still stopped"),
            Err(Error::Stopped)
        );
        assert_eq!(q.control().phase, Phase::Failed);
        assert_eq!(
            d.peer.count(),
            calls_before,
            "failed domain d must not issue model sends while e runs"
        );

        // Mandatory negative: recovering same-domain observation logging alone
        // (no business Store opened) must NOT authorize business writes or advance.
        recover_logs_only_while_failed(&d);
        assert_eq!(
            q.accept_text(d.token(), "w4l-after-log-recover", "still stopped"),
            Err(Error::Stopped)
        );
        let rt_stopped = Runtime::new(&q, d.token());
        let stopped_adv = rt_stopped.advance(&resumed, KEY.into());
        drop(rt_stopped);
        assert!(
            matches!(stopped_adv, Err(Error::Stopped | Error::Domain)),
            "log recovery alone must not authorize Runtime::advance, got {stopped_adv:?}"
        );
        assert_eq!(q.control().phase, Phase::Failed);
        assert_eq!(
            d.peer.count(),
            calls_before,
            "log recovery alone must not issue model sends"
        );

        // Stop failed queue, restore lock file, verify receipt absent on cold Store,
        // then reopen d for reconciliation and recovery.
        assert!(q.stop(WAIT).is_err());
        drop(q);
        std::fs::rename(&backup_lock, &lock_path).expect("restore writer.lock");
        assert_receipt_absent_cold(&d, &effect_key);

        let q2 = d.open_queue();
        assert!(q2.control().prior_gap, "reopen must report prior_gap");
        let sess2 = q2.session(d.token()).expect("reopened session");
        assert_eq!(sess2.consumed, 0);
        assert!(notices_list(&sess2.notices).is_empty());

        // Recovery: retry the approved step cleanly, then complete a fresh turn.
        let rt2 = Runtime::new(&q2, d.token());
        let next = match rt2.advance(&resumed, KEY.into()).expect("recover commit") {
            Yield::Next(n) => n,
            other => panic!("expected Next on recovery, got {other:?}"),
        };
        finish_turn_with_answer(&q2, &d, &next, "Recovered after lock loss.");
        let sess_after = q2.session(d.token()).expect("recovered session");
        assert_eq!(sess_after.consumed, 1);
        assert_eq!(notices_list(&sess_after.notices).len(), 1);

        // Fresh turn after recovery still requires its own approval (no auto-grant).
        let (owner2, step2) = accept_and_claim_notice(
            &q2,
            d.token(),
            "w4l-n2",
            "Fresh reminder after lock-loss recovery",
            "w4l-origin",
            "local-reminder",
            "w4l-opp-2",
        );
        let cand2 = q2.turn(d.token(), &owner2).expect("turn2").candidate;
        let args2 = json!({
            "message": "Second reminder post-recovery",
            "basis": source_ref(&cand2, &owner2)
        })
        .to_string();
        d.peer
            .reply(calls(&[("w4l-call2", "master_notify", &args2)]));
        assert_eq!(
            rt2.advance(&step2, KEY.into()).expect("fresh turn parks"),
            Yield::Wait("Approval".into())
        );
        let p2 = q2.turn(d.token(), &owner2).expect("p2");
        let b2 = p2.pending.clone().expect("b2");
        q2.approval_decide(d.token(), "w4l-ok2", &p2.step, &b2, true)
            .expect("approve 2");
        let r2 = resume_after_decide(&q2, d.token(), "w4l-res2", &owner2);
        let next2 = match rt2.advance(&r2, KEY.into()).expect("commit 2") {
            Yield::Next(n) => n,
            other => panic!("expected Next, got {other:?}"),
        };
        drop(rt2);
        finish_turn_with_answer(&q2, &d, &next2, "Second turn done.");
        let sess_final = q2.session(d.token()).expect("final session");
        assert_eq!(sess_final.consumed, 2);
        assert_eq!(notices_list(&sess_final.notices).len(), 2);
        close(q2);
        assert_receipt_verified_cold(&d, &effect_key);
    });
}

// ========================================== W4: commit_local write failure

#[test]
fn w4_commit_local_write_failure_isolation_and_recovery_c_normal_wp06() {
    bounded(
        "w4_commit_local_write_failure_isolation_and_recovery",
        || {
            let _reset = ProbeReset;
            let d = TextDomain::new();
            let arm_fail = Arc::new(AtomicBool::new(false));
            let armed = Arc::clone(&arm_fail);

            let cfg = Config {
                hook: Some(Arc::new(move |stage| {
                    if stage == "before_dispatch" && armed.swap(false, SeqCst) {
                        probe::fail_next("commit_local");
                    }
                })),
                ..Config::default()
            };

            let q = Queue::open(&d.dir, cfg).expect("Queue::open with write-failure hook");
            stage_and_activate(&q, d.token(), "w4f-cfg", mode_settings(&d, Mode::Strict))
                .expect("stage strict");
            let (_, item_id) = register_work_item(&q, &d, "w4f-reg", "FaultItem");
            let (owner, step) =
                accept_and_claim_id(&q, d.token(), "w4f-t1", "Update FaultItem: fails at commit");
            let cand = q.turn(d.token(), &owner).expect("turn").candidate;
            let args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": source_ref(&cand, &owner),
                "delta": "fails at commit"
            })
            .to_string();
            d.peer
                .reply(calls(&[("w4f-call", "conscious_update", &args)]));
            let rt = Runtime::new(&q, d.token());
            assert_eq!(
                rt.advance(&step, KEY.into()).expect("park for approval"),
                Yield::Wait("Approval".into())
            );
            let parked = q.turn(d.token(), &owner).expect("parked");
            let effect_key = parked.reads[0].command_id.clone();
            let binding = parked.pending.clone().expect("binding");
            q.approval_decide(d.token(), "w4f-ok", &parked.step, &binding, true)
                .expect("approve");
            let resumed = resume_after_decide(&q, d.token(), "w4f-res", &owner);

            // Arm commit_local storage fault immediately before Op::Effect is enqueued.
            let arm_on_commit = Arc::clone(&arm_fail);
            probe::observe(move |stage| {
                if stage == "before_local_commit" {
                    arm_on_commit.store(true, SeqCst);
                }
            });

            let calls_before = d.peer.count();
            let err = rt
                .advance(&resumed, KEY.into())
                .expect_err("commit_local must fail with Storage");
            drop(rt);
            assert_eq!(err, Error::Storage);
            assert_eq!(
                d.peer.count(),
                calls_before,
                "no extra model send on write failure"
            );
            probe::observe(|_| {});

            // Domain d stops accepting further writes.
            assert_eq!(
                q.accept_text(d.token(), "w4f-after-fail", "must be rejected"),
                Err(Error::Stopped)
            );
            while q.control().phase == Phase::Stopping {
                std::thread::yield_now();
            }
            assert_eq!(q.control().phase, Phase::Failed);
            assert_eq!(q.control().first, Some(Error::Storage));

            // Independent healthy domain e progresses cleanly while d is failed.
            verify_independent_healthy_domain();

            // Failed domain d stays stopped for both writes and model sends after e completes.
            assert_eq!(
                q.accept_text(d.token(), "w4f-after-e", "still stopped"),
                Err(Error::Stopped)
            );
            assert_eq!(q.control().phase, Phase::Failed);
            assert_eq!(
                d.peer.count(),
                calls_before,
                "failed domain d must not issue model sends while e runs"
            );

            // Mandatory negative: recovering same-domain observation logging alone
            // (no business Store opened) must NOT authorize business writes or advance.
            recover_logs_only_while_failed(&d);
            assert_eq!(
                q.accept_text(d.token(), "w4f-after-log-recover", "still stopped"),
                Err(Error::Stopped)
            );
            let rt_stopped = Runtime::new(&q, d.token());
            let stopped_adv = rt_stopped.advance(&resumed, KEY.into());
            drop(rt_stopped);
            assert!(
                matches!(stopped_adv, Err(Error::Stopped | Error::Domain)),
                "log recovery alone must not authorize Runtime::advance, got {stopped_adv:?}"
            );
            assert_eq!(q.control().phase, Phase::Failed);
            assert_eq!(
                d.peer.count(),
                calls_before,
                "log recovery alone must not issue model sends"
            );

            // Stop failed queue, verify receipt absent on cold Store, then reopen d.
            assert_eq!(q.stop(WAIT), Err(Error::Storage));
            drop(q);
            assert_receipt_absent_cold(&d, &effect_key);

            let q2 = d.open_queue();
            assert!(q2.control().prior_gap, "reopen must report prior_gap");
            let sess2 = q2.session(d.token()).expect("reopened session");
            assert_eq!(sess2.consumed, 0);
            assert_eq!(first_work_id_and_rev(&sess2.work).1, 1);

            // Recovery: retry approved step, then run a fresh turn requiring new approval.
            let rt2 = Runtime::new(&q2, d.token());
            let next = match rt2.advance(&resumed, KEY.into()).expect("recover commit") {
                Yield::Next(n) => n,
                other => panic!("expected Next on recovery, got {other:?}"),
            };
            finish_turn_with_answer(&q2, &d, &next, "Recovered after write failure.");
            let sess_after = q2.session(d.token()).expect("recovered session");
            assert_eq!(sess_after.consumed, 1);
            assert_eq!(first_work_id_and_rev(&sess_after.work).1, 2);

            let (owner2, step2) = accept_and_claim_id(
                &q2,
                d.token(),
                "w4f-t2",
                "Update FaultItem: post-recovery progress",
            );
            let cand2 = q2.turn(d.token(), &owner2).expect("turn2").candidate;
            let args2 = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 2,
                "basis": source_ref(&cand2, &owner2),
                "delta": "post-recovery progress"
            })
            .to_string();
            d.peer
                .reply(calls(&[("w4f-call2", "conscious_update", &args2)]));
            assert_eq!(
                rt2.advance(&step2, KEY.into()).expect("fresh turn parks"),
                Yield::Wait("Approval".into())
            );
            let p2 = q2.turn(d.token(), &owner2).expect("p2");
            let b2 = p2.pending.clone().expect("b2");
            q2.approval_decide(d.token(), "w4f-ok2", &p2.step, &b2, true)
                .expect("approve 2");
            let r2 = resume_after_decide(&q2, d.token(), "w4f-res2", &owner2);
            let next2 = match rt2.advance(&r2, KEY.into()).expect("commit 2") {
                Yield::Next(n) => n,
                other => panic!("expected Next, got {other:?}"),
            };
            drop(rt2);
            finish_turn_with_answer(&q2, &d, &next2, "Second work turn done.");
            let sess_final = q2.session(d.token()).expect("final session");
            assert_eq!(sess_final.consumed, 2);
            assert_eq!(first_work_id_and_rev(&sess_final.work).1, 3);
            close(q2);
            assert_receipt_verified_cold(&d, &effect_key);
        },
    );
}
