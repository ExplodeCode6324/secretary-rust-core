//! K0.6 a13 recovery and K0.7 C2 (cases.zh-CN.md §4.1, §5 path 2), sharing
//! the four process cut points as the cases allow.
//!
//! Each SIGKILL case runs the production chain prepare → begin_send → send →
//! finish_call in a child process (this same test, `--exact`). A cfg(test)
//! boundary callback on the child's writer thread emits the cut witness
//! (site, command key, outbound count observed on the child's send thread,
//! attempt id when already known) and parks until the parent SIGKILLs it.
//! The receiver lives in the parent, so its count at the kill is independent
//! of the child. The parent then cold-opens: Store::open + reconcile_call on
//! the original key, then Queue::open, and checks the slot and recovery.
//! These chains never replan, so the first-generation `plan.slot()` is the
//! slot throughout.
//!
//! `sent` is the transport-uncertain variant: the receiver gets the whole
//! request and closes without a response, in process.
use super::fixture::{
    Fixture, KB, KF, KP, Outbound, Park, check, close, dispatch, domain, eq, expect, fixture_path,
    full, hard, healthy, no_new_permit, ok, open, reconcile, saved, snapshot, stage,
};
use super::receiver::{Receiver, Reply};
use super::{CRED, T0};
use crate::call::{CallState, Calls, Outcome, set_test_time};
use crate::tests::support::{Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill};
use serde_json::json;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex, PoisonError};

const BEGIN_BEFORE: &str = "call_begin_before_commit";
const BEGIN_AFTER: &str = "call_begin_after_commit";
const SAVE_BEFORE: &str = "call_save_before_commit";
const SAVE_AFTER: &str = "call_save_after_commit";

macro_rules! killed {
    ($name:ident, $cut:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return child(ctx);
            }
            let att = Attempt::new(
                N,
                Meta {
                    path: "wp05_path2",
                    variant: N,
                    family_row: "a13 K0.6; C2 K0.7",
                    profile: "normal",
                },
            );
            let _clock = super::fixture::Clock::fixed();
            super::fixture::soft_begin();
            att.guard(|| {
                cut_case(&att, $cut);
                super::fixture::soft_finish(&att)
            });
        }
    };
}

killed!(
    t02_02_send_save_cut_a13_recover_before_intent_none_c_normal_wp05,
    BEGIN_BEFORE
);
killed!(
    t02_02_send_save_cut_a13_recover_intent_only_none_c_normal_wp05,
    BEGIN_AFTER
);
killed!(
    t02_02_send_save_cut_a13_recover_received_unsaved_none_c_normal_wp05,
    SAVE_BEFORE
);
killed!(
    t02_02_send_save_cut_a13_recover_saved_none_c_normal_wp05,
    SAVE_AFTER
);

/// Child side: the real chain, parked at `ctx.cut` for its own command key.
fn child(ctx: ChildCtx) {
    let raw = std::fs::read(fixture_path(&ctx.dir)).expect("child fixture");
    let fx: Fixture = serde_json::from_slice(&raw).expect("child fixture json");
    set_test_time(Some(T0));
    let outbound = Outbound::install();
    let count = outbound.shared();
    let attempt: Arc<Mutex<Option<String>>> = Arc::default();
    let key = if ctx.cut.starts_with("call_begin") {
        KB
    } else {
        KF
    };
    let ctx = Arc::new(ctx);
    let (at, seen) = (Arc::clone(&ctx), Arc::clone(&attempt));
    let park: Park = Arc::new(move |site: &'static str, k: &str| {
        if site == at.cut && k == key {
            let attempt = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
            at.hit_and_park(json!({
                "site": site,
                "key": k,
                "outbound": count.load(SeqCst),
                "attempt": attempt,
            }))
        }
    });
    let (q, _) = open(&ctx.dir, Some(park)).expect("child Queue::open");
    let p = fx.creds.p.as_str();
    let r = q
        .prepare_call(p, KP, fx.plan.clone())
        .and_then(|_| q.begin_send(p, KB, fx.plan.clone(), CRED.into()))
        .and_then(|permit| {
            *attempt.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(permit.attempt_id().to_owned());
            q.finish_call(p, KF, permit.send())
        });
    // Reaching this line means the cut was missed. The parent sees EOF and fails.
    eprintln!("cut not reached; ok={}", r.is_ok());
}

fn cut_case(att: &Attempt, cut: &str) {
    let r = Receiver::start(Reply::Complete);
    let (dir, fx) = domain(att, "d", r.port(), r.port());
    let begin = cut.starts_with("call_begin");
    let committed = cut.ends_with("_after_commit");
    let key = if begin { KB } else { KF };
    let sent = usize::from(!begin);

    stage("kill");
    let rep = run_child_and_kill(
        att,
        &libtest_name(module_path!(), att.test_name()),
        cut,
        &dir,
    );
    let d = &rep.witness["detail"];
    check(
        att,
        "cut_witness",
        eq(
            "site, key, child outbound",
            (
                d["site"].as_str(),
                d["key"].as_str(),
                d["outbound"].as_u64(),
            ),
            (Some(cut), Some(key), Some(sent as u64)),
        ),
    );
    // C2: arrivals up to the fault are 0, 0, 1, 1.
    check(
        att,
        "c2_arrivals_at_kill",
        eq("receiver arrivals at SIGKILL", r.count(), sent),
    );
    let attempt = d["attempt"].as_str().map(str::to_owned);
    check(
        att,
        "cut_witness_attempt",
        eq("attempt known at the cut", attempt.is_some(), !begin),
    );

    stage("unrelated_progress");
    healthy(att);

    stage("reconcile");
    let found = reconcile(att, &dir, &fx, key, false);
    check(
        att,
        "reconcile_found",
        eq("original key committed", found.is_some(), committed),
    );

    stage("cold_open");
    let (q, _) = ok(att, "cold_open", open(&dir, None));
    let snap = snapshot(att, &q, &fx);
    let want = match (begin, committed) {
        (true, false) => (CallState::Prepared, 0, 0),
        (true, true) | (false, false) => (CallState::Uncertain, 1, 1),
        (false, true) => (CallState::Saved, 1, 1),
    };
    expect(att, "cold_snapshot", snap.as_ref(), Some(want));
    if let Some(a) = &attempt {
        check(
            att,
            "cold_original_attempt",
            eq(
                "current attempt",
                snap.as_ref().and_then(|s| s.current_attempt.as_ref()),
                Some(a),
            ),
        );
    }

    stage("recovery");
    match (begin, committed, &snap, &attempt) {
        (true, false, _, _) => {
            // Proven no intent: guards pass again and the body arrives once.
            let (a, t) = dispatch(att, &q, &fx, KB, &fx.plan);
            let done = ok(att, "finish_call", q.finish_call(&fx.creds.p, KF, t));
            saved(att, &q, &fx, &done, &a);
            check(att, "recovered_arrivals", eq("arrivals", r.count(), 1));
        }
        (false, true, Some(s), Some(a)) => {
            // Only reuse.
            saved(att, &q, &fx, s, a);
            no_new_permit(att, &q, &fx, &r, 1);
        }
        (false, true, _, _) => hard(
            att,
            "saved_reuse",
            "Saved slot or witnessed attempt missing",
        ),
        _ => no_new_permit(att, &q, &fx, &r, sent),
    }
    check(att, "close", eq("close", close(q), Ok(())));
}

case!(
    t02_02_send_save_cut_a13_recover_sent_none_c_normal_wp05,
    "a13 K0.6; E4",
    |att| {
        let (r, ru) = (
            Receiver::start(Reply::Drop),
            Receiver::start(Reply::Complete),
        );
        let (dir, fx) = domain(&att, "d", r.port(), ru.port());
        let p = fx.creds.p.as_str();
        let (q, _) = ok(&att, "open", open(&dir, None));

        stage("send");
        ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        let (attempt, tx) = dispatch(&att, &q, &fx, KB, &fx.plan);
        check(
            &att,
            "sent_transport_uncertain",
            eq(
                "outcome is Uncertain",
                matches!(tx.outcome(), Outcome::Uncertain),
                true,
            ),
        );
        check(&att, "sent_arrivals", eq("arrivals", r.count(), 1));

        stage("save_uncertain");
        let snap = ok(&att, "finish_call", q.finish_call(p, KF, tx));
        expect(
            &att,
            "sent_uncertain",
            Some(&snap),
            Some((CallState::Uncertain, 1, 1)),
        );
        check(
            &att,
            "sent_original_attempt",
            eq(
                "attempt, saved",
                (snap.current_attempt.as_deref(), snap.saved.is_none()),
                (Some(attempt.as_str()), true),
            ),
        );

        stage("unrelated_progress");
        // Uncertain isolates only this attempt: independent U in d completes.
        let (ua, us) = full(&att, &q, &fx, &fx.plan_u, "u");
        saved(&att, &q, &fx, &us, &ua);
        check(&att, "u_arrivals", eq("U arrivals", ru.count(), 1));
        no_new_permit(&att, &q, &fx, &r, 1);
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("cold_reopen");
        let (q, _) = ok(&att, "reopen", open(&dir, None));
        let again = snapshot(&att, &q, &fx);
        check(
            &att,
            "reopen_unchanged",
            eq("snapshot after reopen", again.as_ref(), Some(&snap)),
        );
        no_new_permit(&att, &q, &fx, &r, 1);
        check(&att, "reclose", eq("close", close(q), Ok(())));
    }
);
