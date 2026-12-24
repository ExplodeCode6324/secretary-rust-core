//! WP06 S5/S6 role tests: d09 (strict read-then-write across cold restart &
//! malformed groups), d10 (allowance 19/20/21, auto-renew & no-progress guard,
//! uncertain stays pending), and d12 / §5.9 (real role guidance/cancel/reply,
//! turn fairness c46, suspended wakeups, partial dependencies, exact bindings,
//! unrelated input, and deterministic concurrency barrier).
//!
//! Offline controlled loopback only. No direct DB setup, no sleeps, no ignored
//! tests, and no fabricated receipts/permits.

use super::fixture::{
    KEY, Peer, Stages, answer, bounded, calls, close, fragment, limits, open, seed_with, stream,
};
use super::text_fixture::{stage_and_activate, text_settings};
use crate::call::{CallState, Calls, now_ms, set_test_time};
use crate::main::{SessionView, TextInput};
use crate::queue::Queue;
use crate::runtime::{AutoRenew, Mode, Runtime, Settings, StepRef, Yield};
use crate::{Error, SourceId, probe};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;

// ---------------------------------------------------------------- helpers

struct ClockGuard;

impl Drop for ClockGuard {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

fn set_writer_time(q: &Queue, ms: Option<u64>) {
    q.call_job(crate::queue::CallJob::Control, "test-clock", 0, move |_| {
        set_test_time(ms);
        Ok(())
    })
    .expect("set_writer_time");
}

fn fresh_domain(tag: &str) -> (tempfile::TempDir, PathBuf, crate::Credentials, Peer) {
    let tmp = tempfile::Builder::new()
        .prefix(&format!("wp06-roles-{tag}-"))
        .tempdir()
        .expect("tempdir");
    let dir = tmp.path().join("d");
    let (creds, _) = seed_with(&dir, "wp06-roles-bootstrap");
    (tmp, dir, creds, Peer::new())
}

fn role_settings(peer: &Peer, mode: Mode, allowance: u64) -> Settings {
    let mut cfg = text_settings(limits(peer.port()));
    cfg.mode = mode;
    cfg.allowance = allowance;
    cfg
}

fn activate(q: &Queue, token: &str, tag: &str, cfg: Settings) -> u64 {
    stage_and_activate(q, token, tag, cfg).expect("stage_and_activate");
    q.session(token).expect("session").settings_rev
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn expect_next(res: Result<Yield, Error>, what: &str) -> StepRef {
    match res {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: expected Yield::Next, got {other:?}"),
    }
}

fn find_input<'a>(sess: &'a SessionView, owner: &SourceId) -> &'a TextInput {
    sess.inputs
        .iter()
        .find(|i| &i.owner == owner)
        .unwrap_or_else(|| panic!("missing TextInput for {owner:?}"))
}

fn fetch_ref(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: &StepRef,
    call_id: &str,
) -> (StepRef, String) {
    peer.reply(calls(&[(call_id, "log_list", "{}")]));
    let next = expect_next(advance(q, token, step), "log_list");
    let view = q.turn(token, &step.owner).expect("turn after log_list");
    let raw = view
        .groups
        .last()
        .and_then(|g| g.results.iter().find(|r| r.call_id == call_id))
        .expect("log_list result")
        .content
        .as_str();
    let parsed: Value = serde_json::from_str(raw).expect("log_list JSON");
    let sess = q.session(token).expect("session");
    let owner_seq = find_input(&sess, &step.owner).seq;
    let reference = parsed["items"]
        .as_array()
        .expect("items array")
        .iter()
        .find(|item| item["seq"].as_u64() == Some(owner_seq))
        .and_then(|item| item["ref"].as_str())
        .unwrap_or_else(|| panic!("missing ref for seq {owner_seq}: {parsed}"))
        .to_owned();
    (next, reference)
}

fn wire_contains(body: &Value, needle: &str) -> bool {
    body["messages"].as_array().is_some_and(|msgs| {
        msgs.iter()
            .any(|m| m["content"].as_str().is_some_and(|s| s.contains(needle)))
    })
}

fn finish_turn(q: &Queue, token: &str, peer: &Peer, step: &StepRef, reply: &str) -> String {
    let before = peer.count();
    peer.reply(answer(reply));
    match advance(q, token, step) {
        Ok(Yield::Output(id)) => {
            assert_eq!(peer.count(), before + 1, "finish sends once");
            id
        }
        other => panic!("expected Yield::Output, got {other:?}"),
    }
}

fn progress_b(q: &Queue, token: &str, peer: &Peer, tag: &str) -> SourceId {
    let r = q
        .accept_text(
            token,
            &format!("{tag}-accept"),
            &format!("Unrelated B {tag}"),
        )
        .expect("accept B");
    let s = q
        .claim_text(token, &format!("{tag}-claim"), &r.source_id)
        .expect("claim B");
    finish_turn(q, token, peer, &s, &format!("Reply B {tag}"));
    let view = q.turn(token, &r.source_id).expect("turn B");
    assert_eq!(
        view.output.as_deref(),
        Some(format!("Reply B {tag}").as_str())
    );
    r.source_id
}

fn notice_count(sess: &SessionView) -> usize {
    sess.notices["notices"].as_array().map_or(0, Vec::len)
}

/// Raw listener that reads one HTTP request and immediately drops the socket
/// without writing a response, deterministically producing CallState::Uncertain.
fn spawn_drop_peer() -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind drop peer");
    let port = listener.local_addr().expect("drop peer addr").port();
    let handle = thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let mut r = BufReader::new(stream.try_clone().expect("clone"));
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut buf = vec![0u8; len];
            let _ = r.read_exact(&mut buf);
            let _ = stream;
        }
    });
    (port, handle)
}

// ================================================== d09: strict read -> write

#[test]
fn d09_strict_read_then_write_approve_across_restart_c_normal_wp06() {
    bounded(
        "d09_strict_read_then_write_approve_across_restart_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d09-approve");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d09-cfg", role_settings(&peer, Mode::Strict, 8));

            let r = q
                .accept_notice(
                    p,
                    "d09-accept",
                    "请只在本地提醒一次复议",
                    "origin-d09-app",
                    "local-reminder",
                    "opp-d09-app",
                )
                .expect("accept_notice");
            let s0 = q.claim_text(p, "d09-claim", &r.source_id).expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, p, &peer, &s0, "call_d09_list");

            let read_args = json!({ "ref": basis_ref }).to_string();
            let notify_args =
                json!({ "message": "D09 local reminder approved", "basis": basis_ref }).to_string();
            let stages = Stages::install();
            peer.reply(calls(&[
                ("call_d09_read", "log_read", &read_args),
                ("call_d09_notify", "master_notify", &notify_args),
            ]));
            assert_eq!(
                advance(&q, p, &s1),
                Ok(Yield::Wait("Approval".into())),
                "strict write after pure read parks for approval"
            );
            assert_eq!(stages.reads(), 1, "log_read executed once before parking");

            let t_before = q.turn(p, &r.source_id).expect("turn before restart");
            let binding = t_before.pending.clone().expect("approval binding");
            let read_row = t_before
                .reads
                .iter()
                .find(|x| x.call_id == "call_d09_read")
                .expect("committed read row");
            assert!(read_row.result.is_some(), "read result already committed");
            assert_eq!(read_row.attempts, 1);
            let notify_row = t_before
                .reads
                .iter()
                .find(|x| x.call_id == "call_d09_notify")
                .expect("pending notify row");
            assert!(
                notify_row.result.is_none(),
                "write not executed before approval"
            );
            assert_eq!(notice_count(&q.session(p).expect("session")), 0);
            assert_eq!(q.session(p).expect("session").consumed, 0);

            // Cold restart before approval decision.
            close(q);
            let q = open(&dir);
            let sends_after_restart = peer.count();
            let t_re = q.turn(p, &r.source_id).expect("turn after restart");
            assert_eq!(t_re.pending.as_deref(), Some(binding.as_str()));
            assert_eq!(notice_count(&q.session(p).expect("session")), 0);

            // Approve exact binding, resume, advance without resending or re-reading.
            q.approval_decide(p, "d09-approve-key", &t_re.step, &binding, true)
                .expect("approve");
            let resumed = q
                .turn_resume(
                    p,
                    "d09-resume",
                    &q.turn(p, &r.source_id).expect("turn").step,
                )
                .expect("turn_resume");
            let s2 = expect_next(advance(&q, p, &resumed), "settle approved notify");
            assert_eq!(peer.count(), sends_after_restart, "no resend after restart");
            assert_eq!(
                stages.reads(),
                1,
                "already-committed log_read must not re-execute after restart"
            );

            let sess_done = q.session(p).expect("session after approve");
            assert_eq!(sess_done.consumed, 1, "approval consumed exactly once");
            assert_eq!(
                notice_count(&sess_done),
                1,
                "exactly one local notice published"
            );

            // Next wire carries both paired results in original order.
            finish_turn(&q, p, &peer, &s2, "Reminder published.");
            let last_body = peer.bodies().last().cloned().expect("final wire body");
            let (_, r_read) = super::fixture::paired(&last_body, "call_d09_read");
            let (_, r_notify) = super::fixture::paired(&last_body, "call_d09_notify");
            assert!(
                r_read["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("复议"))
            );
            assert!(
                r_notify["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("notice_id"))
            );
            close(q);
        },
    );
}

#[test]
fn d09_strict_read_then_write_reject_and_changed_binding_c_normal_wp06() {
    bounded(
        "d09_strict_read_then_write_reject_and_changed_binding_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d09-reject");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d09-rej-cfg", role_settings(&peer, Mode::Strict, 8));

            let r = q
                .accept_notice(
                    p,
                    "d09-rej-accept",
                    "请只在本地提醒一次",
                    "origin-d09-rej",
                    "local-reminder",
                    "opp-d09-rej",
                )
                .expect("accept_notice");
            let s0 = q
                .claim_text(p, "d09-rej-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, p, &peer, &s0, "call_rej_list");

            let read_args = json!({ "ref": basis_ref }).to_string();
            let notify_args =
                json!({ "message": "D09 rejected reminder", "basis": basis_ref }).to_string();
            let stages = Stages::install();
            peer.reply(calls(&[
                ("call_rej_read", "log_read", &read_args),
                ("call_rej_notify", "master_notify", &notify_args),
            ]));
            assert_eq!(advance(&q, p, &s1), Ok(Yield::Wait("Approval".into())));
            assert_eq!(stages.reads(), 1);

            // Cold restart.
            close(q);
            let q = open(&dir);
            let sends_before = peer.count();
            let t = q.turn(p, &r.source_id).expect("turn after restart");
            let binding = t.pending.clone().expect("binding");

            // Changed binding & stale step rejected with zero side effects.
            assert_eq!(
                q.approval_decide(p, "d09-bad-bind", &t.step, "wrong-binding", true),
                Err(Error::Conflict)
            );
            assert_ne!(
                s0, t.step,
                "prior step s0 must be stale relative to current approval step"
            );
            assert_eq!(
                q.approval_decide(p, "d09-stale-step", &s0, &binding, true),
                Err(Error::Conflict)
            );
            assert_eq!(q.session(p).expect("session").consumed, 0);
            assert_eq!(notice_count(&q.session(p).expect("session")), 0);

            // Reject exact binding.
            q.approval_decide(p, "d09-deny", &t.step, &binding, false)
                .expect("deny");
            let resumed = q
                .turn_resume(
                    p,
                    "d09-rej-resume",
                    &q.turn(p, &r.source_id).expect("turn").step,
                )
                .expect("resume");
            let s2 = expect_next(advance(&q, p, &resumed), "settle denied notify");
            assert_eq!(peer.count(), sends_before, "no resend");
            assert_eq!(stages.reads(), 1, "committed read not re-executed");

            let sess = q.session(p).expect("session after deny");
            assert_eq!(sess.consumed, 0, "rejection consumes zero approvals");
            assert_eq!(notice_count(&sess), 0, "rejected notice not published");

            let t_after = q.turn(p, &r.source_id).expect("turn after deny");
            let notify_res = t_after
                .groups
                .last()
                .and_then(|g| g.results.iter().find(|x| x.call_id == "call_rej_notify"))
                .expect("notify denied result");
            let err_json: Value = serde_json::from_str(&notify_res.content).expect("JSON");
            assert_eq!(err_json["error"].as_str(), Some("Denied"));

            finish_turn(&q, p, &peer, &s2, "Not published because denied.");
            close(q);
        },
    );
}

#[test]
fn d09_strict_read_then_write_expiry_and_settings_change_c_normal_wp06() {
    bounded(
        "d09_strict_read_then_write_expiry_and_settings_change_c_normal_wp06",
        || {
            let _guard = ClockGuard;
            let t0 = now_ms().expect("now_ms");
            set_test_time(Some(t0));

            // Sub-case A: Approval expires across cold restart.
            let (_tmp_a, dir_a, creds_a, peer_a) = fresh_domain("d09-expire");
            let pa = creds_a.p.as_str();
            let q = open(&dir_a);
            let mut cfg = role_settings(&peer_a, Mode::Strict, 8);
            cfg.timeout_ms = 5_000;
            activate(&q, pa, "d09-exp-cfg", cfg);

            let r = q
                .accept_notice(
                    pa,
                    "d09-exp-accept",
                    "请只在本地提醒一次",
                    "origin-d09-exp",
                    "local-reminder",
                    "opp-d09-exp",
                )
                .expect("accept_notice");
            let s0 = q
                .claim_text(pa, "d09-exp-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, pa, &peer_a, &s0, "call_exp_list");
            let read_args = json!({ "ref": basis_ref }).to_string();
            let notify_args =
                json!({ "message": "D09 expiring reminder", "basis": basis_ref }).to_string();
            peer_a.reply(calls(&[
                ("call_exp_read", "log_read", &read_args),
                ("call_exp_notify", "master_notify", &notify_args),
            ]));
            assert_eq!(advance(&q, pa, &s1), Ok(Yield::Wait("Approval".into())));

            close(q);
            // Advance deterministic clock past approval deadline on both caller and writer threads.
            let expired_at = t0.saturating_add(6_000);
            set_test_time(Some(expired_at));
            let q = open(&dir_a);
            set_writer_time(&q, Some(expired_at));
            let t_exp = q.turn(pa, &r.source_id).expect("turn after restart");
            let binding = t_exp.pending.clone().expect("binding");
            let recheck = q.approval_recheck(pa, "d09-exp-recheck", &t_exp.step, &binding);
            set_writer_time(&q, None);
            recheck.expect("approval_recheck expired");
            let t_after = q.turn(pa, &r.source_id).expect("turn after expiry");
            assert_eq!(t_after.pending, None);
            assert!(
                t_after.waits.iter().any(|w| w == "ApprovalExpired"),
                "waits must record ApprovalExpired: {:?}",
                t_after.waits
            );
            assert_eq!(
                q.approval_decide(pa, "d09-late-approve", &t_after.step, &binding, true),
                Err(Error::Conflict)
            );
            assert_eq!(notice_count(&q.session(pa).expect("session")), 0);
            assert_eq!(q.session(pa).expect("session").consumed, 0);
            close(q);

            // Sub-case B: Settings changed invalidates pending approval across restart.
            set_test_time(Some(t0));
            let (_tmp_b, dir_b, creds_b, peer_b) = fresh_domain("d09-setchg");
            let pb = creds_b.p.as_str();
            let q = open(&dir_b);
            activate(
                &q,
                pb,
                "d09-sc-cfg1",
                role_settings(&peer_b, Mode::Strict, 8),
            );

            let r = q
                .accept_notice(
                    pb,
                    "d09-sc-accept",
                    "请只在本地提醒一次",
                    "origin-d09-sc",
                    "local-reminder",
                    "opp-d09-sc",
                )
                .expect("accept_notice");
            let s0 = q
                .claim_text(pb, "d09-sc-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, pb, &peer_b, &s0, "call_sc_list");
            let read_args = json!({ "ref": basis_ref }).to_string();
            let notify_args =
                json!({ "message": "D09 settings changed reminder", "basis": basis_ref })
                    .to_string();
            peer_b.reply(calls(&[
                ("call_sc_read", "log_read", &read_args),
                ("call_sc_notify", "master_notify", &notify_args),
            ]));
            assert_eq!(advance(&q, pb, &s1), Ok(Yield::Wait("Approval".into())));

            close(q);
            let q = open(&dir_b);
            activate(
                &q,
                pb,
                "d09-sc-cfg2",
                role_settings(&peer_b, Mode::Strict, 10),
            );
            let t_sc = q
                .turn(pb, &r.source_id)
                .expect("turn after settings change");
            let binding = t_sc.pending.clone().expect("binding");
            q.approval_recheck(pb, "d09-sc-recheck", &t_sc.step, &binding)
                .expect("approval_recheck settings changed");
            let t_after = q.turn(pb, &r.source_id).expect("turn after recheck");
            assert_eq!(t_after.pending, None);
            assert!(
                t_after.waits.iter().any(|w| w == "ApprovalSettingsChanged"),
                "waits must record ApprovalSettingsChanged: {:?}",
                t_after.waits
            );
            assert_eq!(notice_count(&q.session(pb).expect("session")), 0);
            assert_eq!(q.session(pb).expect("session").consumed, 0);
            close(q);
        },
    );
}

#[test]
fn d09_malformed_tool_group_no_partial_dispatch_c_normal_wp06() {
    bounded(
        "d09_malformed_tool_group_no_partial_dispatch_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d09-malformed");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d09-mal-cfg", role_settings(&peer, Mode::Strict, 8));

            // 1. Duplicate call_id in one tool group: rejected from Saved, zero partial dispatch.
            let r1 = q
                .accept_text(p, "d09-mal-accept-1", "Malformed duplicate group test")
                .expect("accept 1");
            let s1 = q
                .claim_text(p, "d09-mal-claim-1", &r1.source_id)
                .expect("claim 1");
            let stages = Stages::install();
            peer.reply(calls(&[
                ("dup-id", "log_list", "{}"),
                (
                    "dup-id",
                    "master_notify",
                    r#"{"message":"never","basis":"never"}"#,
                ),
            ]));
            assert_eq!(
                advance(&q, p, &s1),
                Ok(Yield::Wait("InvalidResponse".into())),
                "duplicate call_id group must be rejected before dispatch"
            );
            let t1 = q.turn(p, &r1.source_id).expect("turn 1");
            assert!(
                t1.reads.is_empty(),
                "zero ToolKeys registered on malformed group"
            );
            assert_eq!(stages.reads(), 0, "zero read I/O on malformed group");
            assert_eq!(notice_count(&q.session(p).expect("session")), 0);

            // 2. Truncated tool-call stream (no finish_reason, no [DONE]): zero dispatch.
            let r2 = q
                .accept_text(p, "d09-mal-accept-2", "Truncated tool stream test")
                .expect("accept 2");
            let s2 = q
                .claim_text(p, "d09-mal-claim-2", &r2.source_id)
                .expect("claim 2");
            peer.reply(stream(
                &[fragment(
                    0,
                    Some("trunc-1"),
                    Some("log_read"),
                    r#"{"ref":"partial""#,
                )],
                None,
            ));
            let res2 = advance(&q, p, &s2);
            assert!(
                matches!(
                    res2,
                    Ok(Yield::Wait(ref w)) if w == "InvalidResponse" || w == "Uncertain" || w == "Closed"
                ),
                "truncated stream must park without dispatch: {res2:?}"
            );
            let t2 = q.turn(p, &r2.source_id).expect("turn 2");
            assert!(
                t2.reads.is_empty(),
                "zero ToolKeys registered on truncated stream"
            );
            assert_eq!(stages.reads(), 0);

            // Independent B progresses cleanly.
            progress_b(&q, p, &peer, "d09-mal-b");
            close(q);
        },
    );
}

// =========================================================== d10: allowance

#[test]
fn d10_allowance_19_20_21_cold_restart_and_grant_c_normal_wp06() {
    bounded(
        "d10_allowance_19_20_21_cold_restart_and_grant_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d10-20");
            let p = creds.p.as_str();
            let q = open(&dir);
            let mut cfg = role_settings(&peer, Mode::Default, 20);
            cfg.auto_renew = None;
            cfg.retained_groups = 2;
            activate(&q, p, "d10-cfg", cfg);

            let r = q
                .accept_text(p, "d10-accept", "Allowance boundary check 19/20/21")
                .expect("accept");
            let mut step = q.claim_text(p, "d10-claim", &r.source_id).expect("claim");

            // Execute steps 1..=19.
            for i in 1..=19 {
                peer.reply(calls(&[(&format!("c-{i}"), "log_list", "{}")]));
                step = expect_next(advance(&q, p, &step), &format!("step {i}"));
            }
            let t19 = q.turn(p, &r.source_id).expect("turn at 19");
            assert_eq!(t19.used, 19);
            assert_eq!(t19.allowance, 20);
            assert_eq!(peer.count(), 19);

            // Execute step 20.
            let prior_step = step.clone();
            peer.reply(calls(&[("c-20", "log_list", "{}")]));
            step = expect_next(advance(&q, p, &step), "step 20");
            let t20 = q.turn(p, &r.source_id).expect("turn at 20");
            assert_eq!(t20.used, 20);
            assert_eq!(t20.allowance, 20);
            assert_eq!(peer.count(), 20);

            // Cold restart after step 20.
            close(q);
            let q = open(&dir);
            let t20_re = q.turn(p, &r.source_id).expect("turn 20 after reopen");
            assert_eq!(t20_re.used, 20);
            assert_eq!(t20_re.allowance, 20);

            // Attempt #21 must park on Quota with zero extra sends.
            assert_eq!(advance(&q, p, &step), Ok(Yield::Wait("Quota".into())));
            assert_eq!(
                peer.count(),
                20,
                "no attempt #21 before legitimate quota grant"
            );
            let t_parked = q.turn(p, &r.source_id).expect("turn parked at 20");
            assert_eq!(t_parked.used, 20);
            assert_eq!(t_parked.parked.as_deref(), Some("Quota"));

            // Invalid/unauthorized quota grants refused.
            assert_eq!(
                q.auto_grant_quota(p, "d10-auto-off", &t_parked.step),
                Err(Error::Denied)
            );
            assert_eq!(
                q.grant_quota(p, "d10-zero", &t_parked.step, 0),
                Err(Error::Invalid)
            );
            assert_ne!(
                prior_step, t_parked.step,
                "prior step must be stale relative to parked step"
            );
            assert_eq!(
                q.grant_quota(p, "d10-stale", &prior_step, 1),
                Err(Error::Conflict)
            );
            assert_eq!(peer.count(), 20);

            // Alternate turn B progresses while A is parked on Quota.
            progress_b(&q, p, &peer, "d10-b");
            let sends_after_b = peer.count();
            assert_eq!(sends_after_b, 21, "only B sent while A parked");

            // Legitimate quota grant of +1 unlocks attempt #21.
            q.grant_quota(p, "d10-grant-21", &t_parked.step, 1)
                .expect("grant_quota(1)");
            let t_granted = q.turn(p, &r.source_id).expect("turn after grant");
            assert_eq!(t_granted.allowance, 21);
            assert_eq!(t_granted.used, 20, "used count is never reset");

            let resumed = q
                .turn_resume(p, "d10-resume-21", &t_granted.step)
                .expect("resume");
            finish_turn(&q, p, &peer, &resumed, "Completed at step 21.");
            assert_eq!(peer.count(), sends_after_b + 1, "attempt #21 ran once");
            assert_eq!(q.turn(p, &r.source_id).expect("final turn").used, 21);
            close(q);
        },
    );
}

#[test]
fn d10_auto_renew_progress_and_no_progress_guard_c_normal_wp06() {
    bounded(
        "d10_auto_renew_progress_and_no_progress_guard_c_normal_wp06",
        || {
            // Sub-case A: No progress (repeated log_read of same offset) blocks auto-renew.
            let (_tmp_a, dir_a, creds_a, peer_a) = fresh_domain("d10-noprogress");
            let pa = creds_a.p.as_str();
            let q = open(&dir_a);
            let mut cfg = role_settings(&peer_a, Mode::Default, 2);
            cfg.page_bytes = 4;
            cfg.auto_renew = Some(AutoRenew {
                batch_size: 1,
                max_batches: 2,
                renewal_window_ms: 60_000,
            });
            activate(&q, pa, "d10-np-cfg", cfg);

            let r = q
                .accept_text(pa, "d10-np-accept", "abcdefghijkl")
                .expect("accept");
            let s0 = q
                .claim_text(pa, "d10-np-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, pa, &peer_a, &s0, "np_list");
            // Step 2 reads bytes 0..4 (first progress), hits Quota on step 3 attempt.
            peer_a.reply(calls(&[(
                "np_r1",
                "log_read",
                &json!({ "ref": basis_ref, "offset": 0 }).to_string(),
            )]));
            let s2 = expect_next(advance(&q, pa, &s1), "first read");
            assert_eq!(advance(&q, pa, &s2), Ok(Yield::Wait("Quota".into())));

            // First auto-renew succeeds because step 2 covered new bytes 0..4.
            let t_q1 = q.turn(pa, &r.source_id).expect("turn q1");
            q.auto_grant_quota(pa, "d10-np-ar1", &t_q1.step)
                .expect("first auto_grant_quota with progress");
            let s3 = q
                .turn_resume(
                    pa,
                    "d10-np-res1",
                    &q.turn(pa, &r.source_id).expect("turn").step,
                )
                .expect("resume 1");
            let t_r1 = q.turn(pa, &r.source_id).expect("turn after ar1");
            assert_eq!(t_r1.renewals, 1);
            assert_eq!(t_r1.allowance, 3);

            // Step 3 repeats offset 0 (no new bytes) -> hits Quota.
            peer_a.reply(calls(&[(
                "np_r2",
                "log_read",
                &json!({ "ref": basis_ref, "offset": 0 }).to_string(),
            )]));
            let s4 = expect_next(advance(&q, pa, &s3), "duplicate read");
            assert_eq!(advance(&q, pa, &s4), Ok(Yield::Wait("Quota".into())));

            // Second auto-renew MUST fail with NoProgress.
            let t_q2 = q.turn(pa, &r.source_id).expect("turn q2");
            assert_eq!(
                q.auto_grant_quota(pa, "d10-np-ar2", &t_q2.step),
                Err(Error::NoProgress),
                "repeated bytes must not trigger automatic quota renewal"
            );
            let t_q2_after = q.turn(pa, &r.source_id).expect("turn after blocked ar2");
            assert_eq!(t_q2_after.renewals, 1);
            assert_eq!(t_q2_after.allowance, 3);
            close(q);

            // Sub-case B: New progress allowed up to max_batches, then blocked.
            let (_tmp_b, dir_b, creds_b, peer_b) = fresh_domain("d10-maxbatch");
            let pb = creds_b.p.as_str();
            let q = open(&dir_b);
            let mut cfg = role_settings(&peer_b, Mode::Default, 2);
            cfg.page_bytes = 4;
            cfg.auto_renew = Some(AutoRenew {
                batch_size: 1,
                max_batches: 1,
                renewal_window_ms: 60_000,
            });
            activate(&q, pb, "d10-mb-cfg", cfg);

            let r = q
                .accept_text(pb, "d10-mb-accept", "0123456789abcdef")
                .expect("accept");
            let s0 = q
                .claim_text(pb, "d10-mb-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, pb, &peer_b, &s0, "mb_list");
            peer_b.reply(calls(&[(
                "mb_r1",
                "log_read",
                &json!({ "ref": basis_ref, "offset": 0 }).to_string(),
            )]));
            let s2 = expect_next(advance(&q, pb, &s1), "read 0..4");
            assert_eq!(advance(&q, pb, &s2), Ok(Yield::Wait("Quota".into())));

            let t_q1 = q.turn(pb, &r.source_id).expect("mb q1");
            q.auto_grant_quota(pb, "d10-mb-ar1", &t_q1.step)
                .expect("auto renew 1/1");
            let s3 = q
                .turn_resume(
                    pb,
                    "d10-mb-res1",
                    &q.turn(pb, &r.source_id).expect("turn").step,
                )
                .expect("resume");
            // Read new bytes 4..8, then hit Quota with renewals == max_batches.
            peer_b.reply(calls(&[(
                "mb_r2",
                "log_read",
                &json!({ "ref": basis_ref, "offset": 4 }).to_string(),
            )]));
            let s4 = expect_next(advance(&q, pb, &s3), "read 4..8");
            assert_eq!(advance(&q, pb, &s4), Ok(Yield::Wait("Quota".into())));

            let t_q2 = q.turn(pb, &r.source_id).expect("mb q2");
            assert_eq!(
                q.auto_grant_quota(pb, "d10-mb-ar2", &t_q2.step),
                Err(Error::NoProgress),
                "max_batches cap must block renewal even with new progress"
            );
            assert_eq!(q.turn(pb, &r.source_id).expect("final").renewals, 1);
            close(q);
        },
    );
}

#[test]
fn d10_grant_quota_does_not_clear_uncertain_c_normal_wp06() {
    bounded(
        "d10_grant_quota_does_not_clear_uncertain_c_normal_wp06",
        || {
            let (drop_port, drop_thread) = spawn_drop_peer();
            let tmp = tempfile::Builder::new()
                .prefix("wp06-roles-d10-unc-")
                .tempdir()
                .expect("tempdir");
            let dir = tmp.path().join("d");
            let (creds, _) = seed_with(&dir, "d10-unc-seed");
            let p = creds.p.as_str();
            let q = open(&dir);
            let mut cfg = text_settings(limits(drop_port));
            cfg.allowance = 1;
            activate(&q, p, "d10-unc-cfg", cfg);

            let r = q
                .accept_text(p, "d10-unc-accept", "Uncertain attempt test")
                .expect("accept");
            let s0 = q
                .claim_text(p, "d10-unc-claim", &r.source_id)
                .expect("claim");
            assert_eq!(
                advance(&q, p, &s0),
                Ok(Yield::Wait("Uncertain".into())),
                "dropped HTTP response leaves call Uncertain"
            );
            let _ = drop_thread.join();

            let t = q.turn(p, &r.source_id).expect("turn uncertain");
            assert_eq!(t.parked.as_deref(), Some("Uncertain"));
            assert_eq!(t.waits, vec!["Uncertain"]);
            let snap = q
                .call_snapshot(p, &s0.slot())
                .expect("call_snapshot")
                .expect("snapshot exists");
            assert_eq!(snap.state, CallState::Uncertain);

            // grant_quota cannot clear Uncertain; original attempt stays pending.
            assert_eq!(
                q.grant_quota(p, "d10-unc-grant", &t.step, 5),
                Err(Error::Conflict)
            );
            let t_after = q.turn(p, &r.source_id).expect("turn after grant attempt");
            assert_eq!(t_after.parked.as_deref(), Some("Uncertain"));
            let snap_after = q
                .call_snapshot(p, &s0.slot())
                .expect("call_snapshot after")
                .expect("snapshot still exists");
            assert_eq!(snap_after.state, CallState::Uncertain);
            close(q);
        },
    );
}

// =========================================== d12 & §5.9: controls & fairness

#[test]
fn d12_guidance_three_stages_and_cancel_preserves_committed_c_normal_wp06() {
    bounded(
        "d12_guidance_three_stages_and_cancel_preserves_committed_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d12-guide-cancel");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d12-gc-cfg", role_settings(&peer, Mode::Default, 8));

            // Turn A: guidance before send enters next wire body and confirms on output.
            let ra = q
                .accept_text(p, "d12-a-accept", "Guide target prompt")
                .expect("accept A");
            let sa0 = q
                .claim_text(p, "d12-a-claim", &ra.source_id)
                .expect("claim A");
            let marker = "GUIDE-MARKER-ALPHA-77";
            q.guide_turn(p, "d12-a-guide-1", &sa0, marker)
                .expect("guide_turn before encode");
            let ta_guided = q.turn(p, &ra.source_id).expect("turn A guided");
            assert!(ta_guided.controls.iter().any(|c| c == "GuidanceAccepted"));
            assert_eq!(
                q.guide_turn(p, "d12-a-guide-stale", &sa0, "stale guidance"),
                Err(Error::Conflict),
                "stale StepRef guidance refused"
            );

            // Next actual wire body contains guidance marker.
            finish_turn(&q, p, &peer, &ta_guided.step, "Followed guidance.");
            let wire_a = peer.bodies().last().cloned().expect("wire A");
            assert!(
                wire_contains(&wire_a, marker),
                "actual wire body must contain accepted guidance: {wire_a}"
            );
            let ta_done = q.turn(p, &ra.source_id).expect("turn A done");
            assert!(ta_done.controls.iter().any(|c| c == "GuidanceConfirmed"));

            // Turn C: commit a pure read, then cancel -> committed read preserved.
            let rc = q
                .accept_text(p, "d12-c-accept", "Cancel after committed read")
                .expect("accept C");
            let sc0 = q
                .claim_text(p, "d12-c-claim", &rc.source_id)
                .expect("claim C");
            let (sc1, basis_ref) = fetch_ref(&q, p, &peer, &sc0, "d12_c_list");
            peer.reply(calls(&[(
                "d12_c_read",
                "log_read",
                &json!({ "ref": basis_ref }).to_string(),
            )]));
            let sc2 = expect_next(advance(&q, p, &sc1), "committed read before cancel");
            let sends_before_cancel = peer.count();

            q.cancel_turn(p, "d12-c-cancel", &sc2).expect("cancel_turn");
            let tc_cancelled = q.turn(p, &rc.source_id).expect("turn C cancelled");
            assert_eq!(tc_cancelled.parked.as_deref(), Some("Cancelled"));
            assert_eq!(tc_cancelled.end_reason.as_deref(), Some("MasterCancelled"));
            assert!(
                tc_cancelled
                    .reads
                    .iter()
                    .any(|x| x.call_id == "d12_c_read" && x.result.is_some()),
                "cancellation must preserve already-committed tool results"
            );
            assert_eq!(
                q.turn_resume(p, "d12-c-resume", &tc_cancelled.step),
                Err(Error::Conflict)
            );
            assert_eq!(
                q.guide_turn(p, "d12-c-guide-after", &tc_cancelled.step, "too late"),
                Err(Error::Conflict)
            );
            assert_eq!(
                advance(&q, p, &tc_cancelled.step),
                Ok(Yield::Wait("Cancelled".into()))
            );
            assert_eq!(
                peer.count(),
                sends_before_cancel,
                "cancelled turn sends nothing"
            );

            // Alternate turn B progresses cleanly.
            progress_b(&q, p, &peer, "d12-b");
            close(q);
        },
    );
}

#[test]
fn d12_role_reply_exact_binding_and_unrelated_input_c_normal_wp06() {
    bounded(
        "d12_role_reply_exact_binding_and_unrelated_input_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d12-reply");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d12-rep-cfg", role_settings(&peer, Mode::Default, 8));

            let ra = q
                .accept_text(p, "d12-rep-a", "Turn A waiting for answer")
                .expect("accept A");
            let sa0 = q
                .claim_text(p, "d12-rep-claim-a", &ra.source_id)
                .expect("claim A");
            q.wait_reply(p, "d12-rep-wait", &sa0, "question-exact-1")
                .expect("wait_reply");
            let ta_wait = q.turn(p, &ra.source_id).expect("turn A waiting");
            assert_eq!(ta_wait.parked.as_deref(), Some("Reply"));
            assert_eq!(ta_wait.waits, vec!["Reply"]);

            // Unrelated input B is accepted while A waits.
            let rb = q
                .accept_text(p, "d12-rep-b", "Unrelated question B")
                .expect("accept B");
            let ans_text = "EXACT-REPLY-ANSWER-99";
            let r_ans = q
                .accept_text(p, "d12-rep-ans", ans_text)
                .expect("accept reply source");

            // Negative binding checks: wrong question ID, stale step, already-claimed owner.
            assert_eq!(
                q.reply_turn(
                    p,
                    "d12-rep-wrong-q",
                    &ta_wait.step,
                    "wrong-q",
                    &r_ans.source_id
                ),
                Err(Error::Conflict)
            );
            assert_eq!(
                q.reply_turn(
                    p,
                    "d12-rep-stale-s",
                    &sa0,
                    "question-exact-1",
                    &r_ans.source_id
                ),
                Err(Error::Conflict)
            );
            assert_eq!(
                q.reply_turn(
                    p,
                    "d12-rep-claimed-src",
                    &ta_wait.step,
                    "question-exact-1",
                    &ra.source_id
                ),
                Err(Error::Conflict)
            );
            let sess_mid = q.session(p).expect("session mid");
            assert!(
                !find_input(&sess_mid, &rb.source_id).closed,
                "unrelated B untouched"
            );
            assert!(
                !find_input(&sess_mid, &r_ans.source_id).closed,
                "reply not consumed on reject"
            );

            // Exact matching reply resolves Wait("Reply") and closes only the reply source.
            q.reply_turn(
                p,
                "d12-rep-ok",
                &ta_wait.step,
                "question-exact-1",
                &r_ans.source_id,
            )
            .expect("reply_turn exact");
            let sess_rep = q.session(p).expect("session after reply");
            assert!(find_input(&sess_rep, &r_ans.source_id).closed);
            assert!(find_input(&sess_rep, &r_ans.source_id).reviewed);
            assert!(
                !find_input(&sess_rep, &rb.source_id).closed,
                "unrelated B still open"
            );

            let resumed = q
                .turn_resume(
                    p,
                    "d12-rep-resume",
                    &q.turn(p, &ra.source_id).expect("turn A").step,
                )
                .expect("resume A");
            finish_turn(&q, p, &peer, &resumed, "Got the exact reply.");
            let wire_a = peer.bodies().last().cloned().expect("wire A after reply");
            assert!(
                wire_contains(&wire_a, ans_text),
                "reply text must enter resumed turn wire body"
            );

            // Unrelated B claims and answers independently after A closes.
            let sb = q
                .claim_text(p, "d12-rep-claim-b", &rb.source_id)
                .expect("claim B");
            finish_turn(&q, p, &peer, &sb, "B answered independently.");
            close(q);
        },
    );
}

#[test]
fn d12_turn_fairness_c46_across_cold_restart_c_normal_wp06() {
    bounded(
        "d12_turn_fairness_c46_across_cold_restart_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d12-fairness");
            let p = creds.p.as_str();
            let q = open(&dir);
            let mut cfg = role_settings(&peer, Mode::Default, 8);
            cfg.fair_batch = 2;
            activate(&q, p, "d12-fair-cfg", cfg);

            let r1 = q.accept_text(p, "f-1", "Fresh 1").expect("f1");
            let r2 = q.accept_text(p, "f-2", "Fresh 2").expect("f2");
            let r3 = q.accept_text(p, "f-3", "Fresh 3").expect("f3");

            // Claim fresh #1 (streak=1, last_resume=false) and park on Reply.
            let s1 = q.claim_text(p, "c-1", &r1.source_id).expect("claim 1");
            q.wait_reply(p, "w-1", &s1, "q1").expect("wait 1");

            // Claim fresh #2 (streak=2 == fair_batch, last_resume=false) and park on Reply.
            let s2 = q.claim_text(p, "c-2", &r2.source_id).expect("claim 2");
            q.wait_reply(p, "w-2", &s2, "q2").expect("wait 2");

            // Make r1 ready via exact reply.
            let ans1 = q.accept_text(p, "a-1", "Answer 1").expect("a1");
            q.reply_turn(
                p,
                "rep-1",
                &q.turn(p, &r1.source_id).expect("t1").step,
                "q1",
                &ans1.source_id,
            )
            .expect("reply 1");

            // Fresh #3 MUST be refused while ready r1 waits (streak == fair_batch).
            assert_eq!(
                q.claim_text(p, "c-3-blocked", &r3.source_id),
                Err(Error::Busy),
                "fair_batch=2 must yield to ready resume class"
            );

            // Cold restart preserves persistent fairness streak and ready head.
            close(q);
            let q = open(&dir);
            assert_eq!(
                q.claim_text(p, "c-3-still-blocked", &r3.source_id),
                Err(Error::Busy),
                "fairness streak must persist across cold restart"
            );

            // Resuming ready r1 succeeds (streak=1, last_resume=true).
            let res1 = q
                .turn_resume(p, "res-1", &q.turn(p, &r1.source_id).expect("t1").step)
                .expect("resume 1");
            finish_turn(&q, p, &peer, &res1, "Done 1");

            // Make r2 ready and resume (streak=2, last_resume=true).
            let ans2 = q.accept_text(p, "a-2", "Answer 2").expect("a2");
            q.reply_turn(
                p,
                "rep-2",
                &q.turn(p, &r2.source_id).expect("t2").step,
                "q2",
                &ans2.source_id,
            )
            .expect("reply 2");
            let res2 = q
                .turn_resume(p, "res-2", &q.turn(p, &r2.source_id).expect("t2").step)
                .expect("resume 2");
            finish_turn(&q, p, &peer, &res2, "Done 2");

            // Now fresh #3 is unblocked and completes.
            let s3 = q.claim_text(p, "c-3-ok", &r3.source_id).expect("claim 3");
            finish_turn(&q, p, &peer, &s3, "Done 3");
            close(q);
        },
    );
}

#[test]
fn d12_suspended_wakeup_and_partial_dependencies_c_normal_wp06() {
    bounded(
        "d12_suspended_wakeup_and_partial_dependencies_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d12-partial-deps");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate(&q, p, "d12-pd-cfg", role_settings(&peer, Mode::Default, 1));

            let r = q
                .accept_text(p, "pd-accept", "Turn with two dependencies")
                .expect("accept");
            let s0 = q.claim_text(p, "pd-claim", &r.source_id).expect("claim");
            // Spend 1 step to hit Quota wait.
            let (s1, _) = fetch_ref(&q, p, &peer, &s0, "pd_list");
            assert_eq!(advance(&q, p, &s1), Ok(Yield::Wait("Quota".into())));

            // Add a second dependency: Wait("Reply").
            let t_q = q.turn(p, &r.source_id).expect("turn quota");
            q.wait_reply(p, "pd-wait-reply", &t_q.step, "pd-q1")
                .expect("wait_reply while parked on Quota");
            let t_both = q.turn(p, &r.source_id).expect("turn both waits");
            assert_eq!(t_both.waits, vec!["Quota", "Reply"]);
            assert_eq!(
                q.turn_resume(p, "pd-resume-both", &t_both.step),
                Err(Error::Conflict)
            );

            // Resolve only Quota -> Reply still blocks resume.
            q.grant_quota(p, "pd-grant", &t_both.step, 2)
                .expect("grant_quota");
            let t_half = q.turn(p, &r.source_id).expect("turn half resolved");
            assert_eq!(t_half.waits, vec!["Reply"]);
            assert_eq!(t_half.parked.as_deref(), Some("Reply"));
            assert_eq!(
                q.turn_resume(p, "pd-resume-half", &t_half.step),
                Err(Error::Conflict),
                "partially resolved dependencies must not allow resume"
            );

            // Cold restart preserves remaining Reply dependency.
            close(q);
            let q = open(&dir);
            let t_re = q.turn(p, &r.source_id).expect("turn after reopen");
            assert_eq!(t_re.waits, vec!["Reply"]);
            assert_eq!(
                q.turn_resume(p, "pd-resume-reopen-half", &t_re.step),
                Err(Error::Conflict)
            );

            // Resolve Reply -> now resume succeeds and completes.
            let ans = q
                .accept_text(p, "pd-ans", "Final missing dependency answer")
                .expect("accept answer");
            q.reply_turn(p, "pd-reply", &t_re.step, "pd-q1", &ans.source_id)
                .expect("reply_turn");
            let resumed = q
                .turn_resume(
                    p,
                    "pd-resume-ok",
                    &q.turn(p, &r.source_id).expect("turn ready").step,
                )
                .expect("resume after all deps resolved");
            finish_turn(&q, p, &peer, &resumed, "All dependencies resolved.");
            close(q);
        },
    );
}

#[test]
fn d12_concurrent_guide_during_read_barrier_c_normal_wp06() {
    bounded(
        "d12_concurrent_guide_during_read_barrier_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d12-barrier");
            let p = creds.p.as_str();
            let q = Arc::new(open(&dir));
            activate(&q, p, "d12-bar-cfg", role_settings(&peer, Mode::Default, 8));

            let r = q
                .accept_text(p, "d12-bar-accept", "Barrier guidance concurrency test")
                .expect("accept");
            let s0 = q
                .claim_text(p, "d12-bar-claim", &r.source_id)
                .expect("claim");
            let (s1, basis_ref) = fetch_ref(&q, p, &peer, &s0, "bar_list");

            peer.reply(calls(&[(
                "bar_read",
                "log_read",
                &json!({ "ref": basis_ref }).to_string(),
            )]));

            let b_entered = Arc::new(Barrier::new(2));
            let b_release = Arc::new(Barrier::new(2));
            let (qw, token, step_w, e_w, r_w) = (
                Arc::clone(&q),
                p.to_owned(),
                s1.clone(),
                Arc::clone(&b_entered),
                Arc::clone(&b_release),
            );
            let worker = thread::spawn(move || {
                let once = std::cell::Cell::new(false);
                let _stages = Stages::install_with(move |stage| {
                    if stage == "before_read" && !once.get() {
                        once.set(true);
                        e_w.wait();
                        r_w.wait();
                    }
                });
                let res = advance(&qw, &token, &step_w);
                probe::observe(|_| {});
                res
            });

            // Wait deterministically until worker hits `before_read`.
            b_entered.wait();
            let sends_before_guide = peer.count();
            let mid_marker = "MID-READ-GUIDE-55";
            q.guide_turn(p, "d12-bar-guide", &s1, mid_marker)
                .expect("guide_turn during in-flight read must not deadlock");
            b_release.wait();

            let worker_res = worker.join().expect("worker join");
            // Concurrent guidance bumps step revision: the in-flight pure read settles
            // under check_registered, but closing the group with old s1 must return Conflict.
            assert_eq!(
                worker_res,
                Err(Error::Conflict),
                "closing group with pre-guidance step must return Conflict"
            );
            assert_eq!(
                peer.count(),
                sends_before_guide,
                "concurrent guidance must not trigger repeat provider send"
            );

            let t_after_guide = q.turn(p, &r.source_id).expect("turn after guide");
            assert_ne!(t_after_guide.step, s1, "guidance advanced step revision");
            assert!(
                t_after_guide
                    .reads
                    .iter()
                    .any(|x| x.call_id == "bar_read" && x.result.is_some() && x.attempts == 1),
                "in-flight pure read must settle once despite concurrent guidance"
            );

            // Settle host transition using ONLY the current step (zero resend).
            let s2 = expect_next(
                advance(&q, p, &t_after_guide.step),
                "close settled read with current step",
            );
            assert_eq!(
                peer.count(),
                sends_before_guide,
                "settling with current step must not repeat provider send"
            );
            finish_turn(&q, p, &peer, &s2, "Acknowledged mid-read guidance.");

            let last_wire = peer.bodies().last().cloned().expect("final wire");
            assert!(
                wire_contains(&last_wire, mid_marker),
                "mid-read guidance must appear in next actual wire body"
            );
            let t_final = q.turn(p, &r.source_id).expect("final turn");
            assert!(t_final.controls.iter().any(|c| c == "GuidanceConfirmed"));

            let q = Arc::try_unwrap(q).expect("single owner of Queue");
            close(q);
        },
    );
}
