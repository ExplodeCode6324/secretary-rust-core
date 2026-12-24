//! WP06 S2 text controls (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md
//! §5.15 c01, c24; §5.4 F1, F2; §5.12 O1, O2).
//!
//! Covers:
//! - c01: `accept_text` replay with unchanged bounds and revoked-replay refusal
//!   across `unclaimed`, `claimed`, and `finished` states, plus independent B.
//! - F1/F2: legal revision progression (`1 -> 2`), original-key replay with
//!   unchanged `tx_head`/`event_head`, `stale_rev` conflict, and missing
//!   `target`/`expected_rev` refusals via `settings_activate` and Work
//!   `conscious_update` using host-issued SHA-256 source digests.
//! - c24: host-configured `Fixture` isolation, closed/disabled state, cold
//!   reopen re-authorization, separated speaker (`s`) and observer (`o`)
//!   credentials, dual-gated output visibility (`set_fixture_output_capture` +
//!   `output: true`), no auto-opening, two independent keys competing with
//!   identical text (`park` and `refuse` prefixes, normal and `reverse` order),
//!   SIGKILL resumption, `crate::observation::verify_attribution` checks with
//!   bidirectional disposition mapping and single-field negative misses, and
//!   independent B progression.
//!
//! All state is built strictly through production APIs and scripted `Peer`
//! replies; no direct DB mutation and no synthetic evidence.

use super::fixture::{
    KEY, Peer, Stages, WAIT, answer, bounded, calls, close, limits, open, seed_with, set_read,
};
use crate::log::{Author, Filter};
use crate::main::{SessionView, TextInput, instructions};
use crate::observation::{Fixture, SafeParkReason, verify_attribution};
use crate::queue::Queue;
use crate::runtime::{Mode, Runtime, Settings, StepRef, TurnView, Yield};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill, write_secret,
};
use crate::trace::Isolation;
use crate::{Credentials, Error, Receipt, ReceiptOutcome, SourceId, Status, probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

const SPEAKER: &str = "wp06-s2-speaker-id";
const OBSERVER: &str = "wp06-s2-observer-id";
const SAME_TEXT: &str = "Competing identical prompt for c24 attribution check.";
const SECRET_MARKER: &str = "PRIVATE-S2-MARKER-9F4C";
const NOT_ACCEPTED: &str = "本次新增承诺未获批准，未接受。已有承诺保持不变，本组剩余操作未执行。";

// ----------------------------------------------------------------- helpers

type Bounds = (u64, u64, u64, u64, u64, u64);

fn bounds(q: &Queue) -> Bounds {
    let s: Status = q.probe(WAIT).expect("Queue::probe");
    (
        s.tx_head,
        s.event_head,
        s.events,
        s.sources,
        s.receipts,
        s.references,
    )
}

fn host_isolation(revision: u64) -> Isolation {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: now_ms.saturating_add(600_000),
        revision,
    }
}

fn enable_fixture(q: &Queue, owner: &str, revision: u64, capture_output: bool) {
    let ready = q
        .configure_fixture(owner, Some(host_isolation(revision)))
        .expect("configure_fixture");
    assert!(ready.fixture, "fixture must be enabled after configure");
    assert_eq!(ready.config, revision);
    let ready = q
        .set_fixture_output_capture(owner, capture_output)
        .expect("set_fixture_output_capture");
    assert_eq!(ready.output, capture_output, "output capture switch");
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn text_settings(peer: &Peer, mode: Mode, allowance: u64) -> Settings {
    let mut cfg = Settings::new(limits(peer.port()));
    cfg.mode = mode;
    cfg.allowance = allowance;
    cfg.instructions = instructions();
    cfg
}

fn activate_settings(q: &Queue, token: &str, tag: &str, cfg: Settings) -> (SourceId, Receipt) {
    let staged = q
        .settings_stage(token, &format!("{tag}-stage"), cfg)
        .expect("settings_stage")
        .source_id;
    let receipt = q
        .settings_activate(token, &format!("{tag}-activate"), &staged)
        .expect("settings_activate");
    (staged, receipt)
}

fn fresh_domain(tag: &str) -> (tempfile::TempDir, PathBuf, Credentials, Peer) {
    let tmp = tempfile::Builder::new()
        .prefix(&format!("wp06-s2-{tag}-"))
        .tempdir()
        .expect("tempdir");
    let dir = tmp.path().join("d");
    let (creds, _) = seed_with(&dir, "bootstrap-domain-seed");
    (tmp, dir, creds, Peer::new())
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn next_step(r: Result<Yield, Error>, what: &str) -> StepRef {
    match r {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: expected Yield::Next, got {other:?}"),
    }
}

fn finish_text(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: &StepRef,
    reply: &str,
    what: &str,
) -> String {
    let before = peer.count();
    peer.reply(answer(reply));
    let out = match advance(q, token, step) {
        Ok(Yield::Output(id)) => id,
        other => panic!("{what}: expected Yield::Output, got {other:?}"),
    };
    assert_eq!(peer.count(), before + 1, "{what}: exactly one send");
    out
}

/// Runs an independent question B to a published answer to prove unrelated
/// progress is never blocked by earlier replays, revocations, or parked turns.
fn progress_b(q: &Queue, token: &str, peer: &Peer, key_prefix: &str) -> SourceId {
    let text = format!("Independent question B ({key_prefix})");
    let reply = format!("Independent answer B ({key_prefix})");
    let r = q
        .accept_text(token, &format!("{key_prefix}-accept"), &text)
        .expect("accept B");
    let step = q
        .claim_text(token, &format!("{key_prefix}-claim"), &r.source_id)
        .expect("claim B");
    finish_text(q, token, peer, &step, &reply, key_prefix);
    let view = q.turn(token, &r.source_id).expect("turn B");
    assert_eq!(view.output.as_deref(), Some(reply.as_str()), "B output");
    r.source_id
}

fn find_input<'a>(session: &'a SessionView, owner: &SourceId) -> &'a TextInput {
    session
        .inputs
        .iter()
        .find(|i| &i.owner == owner)
        .unwrap_or_else(|| panic!("missing TextInput for {owner:?}"))
}

/// Issues one `log_list` call on `step` and extracts the host-authorized opaque
/// SHA-256 `ref` for `step.owner` (matching both `session.inputs[owner].seq`
/// and `authorized_source.ref` on the current wire, never a raw S1 UUID).
fn fetch_authorized_ref(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: &StepRef,
    call_id: &str,
) -> (StepRef, String) {
    peer.reply(calls(&[(call_id, "log_list", "{}")]));
    let s1 = next_step(advance(q, token, step), "log_list step");
    let v = q.turn(token, &step.owner).expect("turn after log_list");
    let raw = v
        .groups
        .last()
        .and_then(|g| g.results.iter().find(|r| r.call_id == call_id))
        .expect("log_list result")
        .content
        .as_str();
    let parsed: Value = serde_json::from_str(raw).expect("log_list JSON");
    let sess = q.session(token).expect("session for owner seq");
    let owner_seq = find_input(&sess, &step.owner).seq;
    let opaque_ref = parsed["items"]
        .as_array()
        .expect("log_list items array")
        .iter()
        .find(|item| item["seq"].as_u64() == Some(owner_seq))
        .and_then(|item| item["ref"].as_str())
        .unwrap_or_else(|| panic!("missing log_list ref for owner seq {owner_seq}: {parsed}"))
        .to_owned();
    let wire_ref = peer
        .bodies()
        .last()
        .and_then(|body| body["messages"].as_array().cloned())
        .and_then(|msgs| {
            msgs.into_iter().rev().find_map(|m| {
                if m["role"].as_str() != Some("system") {
                    return None;
                }
                let trusted: Value = serde_json::from_str(m["content"].as_str()?).ok()?;
                trusted["authorized_source"]["ref"]
                    .as_str()
                    .map(str::to_owned)
            })
        })
        .expect("authorized_source.ref on current wire");
    assert_eq!(
        opaque_ref, wire_ref,
        "log_list ref for owner seq {owner_seq} must match wire authorized_source.ref"
    );
    assert!(
        is_sha256_hex(&opaque_ref) && !opaque_ref.contains(&step.owner.0),
        "S2 candidate ref must be a 64-hex digest, not a raw S1 UUID: {opaque_ref}"
    );
    (s1, opaque_ref)
}

// ------------------------------------------------ c01: three-state accept

#[derive(Clone, Copy, PartialEq, Eq)]
enum AcceptState {
    Unclaimed,
    Claimed,
    Finished,
}

fn run_c01(state: AcceptState) {
    let (_tmp, dir, creds, peer) = fresh_domain("c01");
    let p = creds.p.as_str();
    let mut q = open(&dir);
    activate_settings(&q, p, "c01-cfg", text_settings(&peer, Mode::Default, 4));

    let key = "c01-accept-key";
    let text = format!("User request {SECRET_MARKER} for c01.");
    let r0 = q.accept_text(p, key, &text).expect("initial accept_text");
    assert_eq!(r0.command_id, key);
    assert_eq!(r0.outcome, ReceiptOutcome::Committed);
    assert_eq!(r0.followups.len(), 1, "async accept writes one followup");
    let owner = r0.source_id.clone();

    // Original is stored intact; TextInput never carries plaintext.
    let page = q.read(p, &owner, 0, 4096, WAIT).expect("read original");
    assert_eq!(page.bytes, text.as_bytes());
    let s0 = q.session(p).expect("session after accept");
    let inp0 = find_input(&s0, &owner);
    assert_eq!(
        (inp0.len, inp0.claimed, inp0.answered),
        (text.len(), false, false)
    );
    assert_eq!(s0.active, None, "accept_text must not auto-claim");
    assert!(
        !format!("{inp0:?}").contains(SECRET_MARKER),
        "TextInput must not leak plaintext"
    );

    // Move into the target prefix state.
    let claimed_step = match state {
        AcceptState::Unclaimed => None,
        AcceptState::Claimed => {
            let step = q.claim_text(p, "c01-claim", &owner).expect("claim_text");
            assert_eq!(
                q.claim_text(p, "c01-claim-dup", &owner),
                Err(Error::Conflict),
                "second claim with new key refused"
            );
            Some(step)
        }
        AcceptState::Finished => {
            let step = q.claim_text(p, "c01-claim", &owner).expect("claim_text");
            finish_text(&q, p, &peer, &step, "c01 finished reply", "c01 finish");
            Some(step)
        }
    };

    // Replay with the same key and text: exact original receipt, unchanged bounds.
    let b_before = bounds(&q);
    let sess_before = q.session(p).expect("session before replay");
    let turn_before = q.turn(p, &owner).expect("turn before replay");
    let sends_before = peer.count();

    let r1 = q.accept_text(p, key, &text).expect("replay accept_text");
    assert_eq!(r1, r0, "replay must return the exact original receipt");
    assert_eq!(bounds(&q), b_before, "replay must not move Store bounds");
    assert_eq!(q.session(p).expect("session after replay"), sess_before);
    assert_eq!(q.turn(p, &owner).expect("turn after replay"), turn_before);
    assert_eq!(peer.count(), sends_before, "replay sends nothing");

    // Replay with changed text under the same key: Conflict, unchanged bounds.
    assert_eq!(
        q.accept_text(p, key, "Altered text under original key"),
        Err(Error::Conflict)
    );
    assert_eq!(bounds(&q), b_before, "conflict replay leaves bounds intact");

    // Cold reopen preserves state and replay idempotence.
    close(q);
    q = open(&dir);
    let b_reopen = bounds(&q);
    assert_eq!(
        q.accept_text(p, key, &text).expect("replay after reopen"),
        r0
    );
    assert_eq!(bounds(&q), b_reopen, "reopen replay leaves bounds intact");
    if state == AcceptState::Unclaimed {
        assert_eq!(q.session(p).expect("reopen session").active, None);
    }

    // Revoke read grant on `owner`: subsequent replay MUST be refused and
    // leave business bounds unchanged.
    close(q);
    set_read(&dir, &creds, &owner, false);
    q = open(&dir);
    let b_revoked = bounds(&q);
    assert_eq!(
        q.accept_text(p, key, &text),
        Err(Error::Denied),
        "revoked replay must be refused"
    );
    assert_eq!(
        q.read(p, &owner, 0, 4096, WAIT),
        Err(Error::Denied),
        "revoked original unreadable"
    );
    assert_eq!(
        bounds(&q),
        b_revoked,
        "revoked refusal leaves bounds intact"
    );

    // Independent B progression while `owner` is revoked.
    if state == AcceptState::Claimed {
        let step = claimed_step.as_ref().expect("claimed step");
        let rb = q
            .accept_text(p, "c01-b-accept", "Independent B while A claimed")
            .expect("accept B while A claimed");
        assert_ne!(rb.source_id, owner);
        close(q);
        set_read(&dir, &creds, &owner, true);
        q = open(&dir);
        assert_eq!(
            q.accept_text(p, key, &text).expect("replay after restore"),
            r0
        );
        finish_text(&q, p, &peer, step, "A completed after restore", "finish A");
        let sb = q
            .claim_text(p, "c01-b-claim", &rb.source_id)
            .expect("claim B");
        finish_text(&q, p, &peer, &sb, "B answered after A", "finish B");
    } else {
        let b_owner = progress_b(&q, p, &peer, "c01-b");
        assert_ne!(b_owner, owner);
        close(q);
        set_read(&dir, &creds, &owner, true);
        q = open(&dir);
        let b_restored = bounds(&q);
        assert_eq!(
            q.accept_text(p, key, &text).expect("replay after restore"),
            r0
        );
        assert_eq!(
            bounds(&q),
            b_restored,
            "restored replay leaves bounds intact"
        );
    }

    close(q);
}

#[test]
fn c01_accept_text_unclaimed_replay_and_revoked_c_normal_wp06() {
    bounded(
        "c01_accept_text_unclaimed_replay_and_revoked_c_normal_wp06",
        || run_c01(AcceptState::Unclaimed),
    );
}

#[test]
fn c01_accept_text_claimed_replay_and_revoked_c_normal_wp06() {
    bounded(
        "c01_accept_text_claimed_replay_and_revoked_c_normal_wp06",
        || run_c01(AcceptState::Claimed),
    );
}

#[test]
fn c01_accept_text_finished_replay_and_revoked_c_normal_wp06() {
    bounded(
        "c01_accept_text_finished_replay_and_revoked_c_normal_wp06",
        || run_c01(AcceptState::Finished),
    );
}

// ----------------------------------------- F1 / F2: legal revision updates

/// F1 (§5.4 a12) on `settings_activate`: after advancing settings from rev1 to
/// rev2, replaying the rev1 activation key with its original intent returns the
/// original receipt, leaves `tx_head`/`event_head`/counts unchanged, and keeps
/// rev2 active. Changed intent under the old key returns `Conflict`.
#[test]
fn f1_settings_activate_revision_replay_and_conflict_c_normal_wp06() {
    bounded(
        "f1_settings_activate_revision_replay_and_conflict_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("f1-settings");
            let p = creds.p.as_str();
            let mut q = open(&dir);

            let (s1, r1) =
                activate_settings(&q, p, "f1-v1", text_settings(&peer, Mode::Default, 4));
            let rev1 = q.session(p).expect("session v1").settings_rev;
            assert!(rev1 >= 1, "initial settings revision is positive");

            let (s2, r2) =
                activate_settings(&q, p, "f1-v2", text_settings(&peer, Mode::Default, 6));
            let rev2 = q.session(p).expect("session v2").settings_rev;
            assert!(rev2 > rev1, "second activation advances settings_rev");
            assert_ne!(r1.tx_seq, r2.tx_seq);

            // Replay rev1 activation key with original staged source.
            let b_before = bounds(&q);
            let r1_again = q
                .settings_activate(p, "f1-v1-activate", &s1)
                .expect("replay rev1 settings_activate");
            assert_eq!(r1_again, r1, "exact original receipt on replay");
            assert_eq!(
                bounds(&q),
                b_before,
                "tx_seq/event_seq upper bounds unchanged"
            );
            assert_eq!(
                q.session(p).expect("session after replay").settings_rev,
                rev2,
                "active pointer stays at rev2"
            );

            // Same rev1 key with different intent (`s2`) -> Conflict, no events.
            assert_eq!(
                q.settings_activate(p, "f1-v1-activate", &s2),
                Err(Error::Conflict)
            );
            assert_eq!(bounds(&q), b_before);

            // Activating an already-consumed staged source with a fresh key -> Conflict.
            assert_eq!(
                q.settings_activate(p, "f1-stale-stage", &s1),
                Err(Error::Conflict)
            );
            assert_eq!(bounds(&q), b_before);

            // Cold reopen keeps rev2 and replay idempotence; independent B runs.
            close(q);
            q = open(&dir);
            let b_reopen = bounds(&q);
            assert_eq!(
                q.settings_activate(p, "f1-v1-activate", &s1)
                    .expect("replay after reopen"),
                r1
            );
            assert_eq!(bounds(&q), b_reopen);
            assert_eq!(q.session(p).expect("reopen session").settings_rev, rev2);
            progress_b(&q, p, &peer, "f1-settings-b");
            close(q);
        },
    );
}

/// F1/F2 (§5.4 a12/a15) on Work item via `conscious_update`:
/// - host-authorized `basis` is an S2 SHA-256 digest (forged S1 UUID refused);
/// - `create` (`kind: "tracking"`) sets `rev_first == 1`;
/// - `progress` with `expected_rev: 1` advances to `rev_next == 2`;
/// - `stale_rev` (`expected_rev: 1` at rev 2), `missing_target`, and
///   `missing_expected_rev` are all refused with zero partial Work mutation;
/// - cold reopen preserves rev 2 and independent B progresses.
#[test]
fn f1_f2_work_update_legal_revision_and_stale_refusal_c_normal_wp06() {
    bounded(
        "f1_f2_work_update_legal_revision_and_stale_refusal_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("f1-f2-work");
            let p = creds.p.as_str();
            let mut q = open(&dir);
            activate_settings(&q, p, "work-cfg", text_settings(&peer, Mode::Default, 12));

            // Neutral text avoids auto-registration via Work::register so
            // conscious_update(create) creates the first Work item cleanly.
            let r = q
                .accept_text(p, "work-accept", "Prepare the Q4 migration checklist.")
                .expect("accept_text");
            let work0 = q.session(p).expect("initial session").work;
            assert!(
                work0.is_null() || work0["items"].as_array().is_none_or(Vec::is_empty),
                "no auto-registered Work item expected before create"
            );

            let s0 = q
                .claim_text(p, "work-claim", &r.source_id)
                .expect("claim_text");
            let (s1, basis_ref) = fetch_authorized_ref(&q, p, &peer, &s0, "call_list");

            // Forged raw S1 UUID as `basis` must be rejected as UnauthorizedReference.
            let forged_basis_args = json!({
                "op": "create",
                "kind": "tracking",
                "basis": r.source_id.0,
                "delta": "Must reject raw S1 UUID basis"
            })
            .to_string();
            // Legal create using host-authorized S2 SHA-256 digest and valid Work kind.
            let create_args = json!({
                "op": "create",
                "kind": "tracking",
                "basis": basis_ref,
                "delta": "Migration checklist rev 1"
            })
            .to_string();
            peer.reply(calls(&[
                ("call_forged_basis", "conscious_update", &forged_basis_args),
                ("call_create", "conscious_update", &create_args),
            ]));
            let s2 = next_step(advance(&q, p, &s1), "work forged basis + create");

            let v_create = q.turn(p, &r.source_id).expect("turn after create");
            let forged_res = v_create
                .groups
                .last()
                .and_then(|g| g.results.iter().find(|x| x.call_id == "call_forged_basis"))
                .expect("forged basis result");
            let forged_json: Value =
                serde_json::from_str(&forged_res.content).expect("forged basis error JSON");
            assert_eq!(
                forged_json["error"].as_str(),
                Some("UnauthorizedReference"),
                "raw S1 UUID cannot authorize conscious_update"
            );

            let work1 = q.session(p).expect("session after create").work;
            let items1 = work1["items"].as_array().expect("Work.items array");
            assert_eq!(items1.len(), 1, "one created Work item");
            let item_id = items1[0]["id"].as_str().expect("Work item id").to_owned();
            assert_eq!(items1[0]["kind"].as_str(), Some("tracking"));
            assert_eq!(items1[0]["state"].as_str(), Some("Open"));
            assert_eq!(items1[0]["rev"].as_u64(), Some(1), "rev_first == 1");

            // rev_next == 2: legal progress update with expected_rev == 1.
            let prog_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": basis_ref,
                "delta": "Migration checklist rev 2"
            })
            .to_string();
            peer.reply(calls(&[("call_prog", "conscious_update", &prog_args)]));
            let s3 = next_step(advance(&q, p, &s2), "work progress 1->2");

            let work2 = q.session(p).expect("session after rev 2").work;
            let items2 = work2["items"].as_array().expect("Work.items at rev 2");
            assert_eq!(items2.len(), 1);
            assert_eq!(items2[0]["rev"].as_u64(), Some(2), "rev_next == 2");

            // F2 negative checks: stale_rev, missing_target, missing_expected_rev.
            let stale_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": basis_ref,
                "delta": "Stale rev 1 attempt"
            })
            .to_string();
            let no_target_args = json!({
                "op": "progress",
                "expected_rev": 2,
                "basis": basis_ref,
                "delta": "Missing target attempt"
            })
            .to_string();
            let no_rev_args = json!({
                "op": "progress",
                "target": item_id,
                "basis": basis_ref,
                "delta": "Missing expected_rev attempt"
            })
            .to_string();

            peer.reply(calls(&[
                ("call_stale", "conscious_update", &stale_args),
                ("call_no_target", "conscious_update", &no_target_args),
                ("call_no_rev", "conscious_update", &no_rev_args),
            ]));
            let s4 = next_step(advance(&q, p, &s3), "F2 negative group");

            // All three invalid/stale mutations must be rejected with zero Work change.
            let work_after = q.session(p).expect("session after F2 refusals").work;
            assert_eq!(work_after, work2, "F2 refusals must not mutate Work");
            let v = q.turn(p, &r.source_id).expect("turn view");
            let last_group = v.groups.last().expect("F2 group");
            for (cid, expected_err) in [
                ("call_stale", "Conflict"),
                ("call_no_target", "InvalidArguments"),
                ("call_no_rev", "InvalidArguments"),
            ] {
                let res = last_group
                    .results
                    .iter()
                    .find(|x| x.call_id == cid)
                    .unwrap_or_else(|| panic!("missing result for {cid}"));
                let body: Value = serde_json::from_str(&res.content).expect("tool error JSON");
                assert_eq!(
                    body["error"].as_str(),
                    Some(expected_err),
                    "{cid} error code"
                );
            }

            // Finish turn and verify cold reopen + consumed-step replay idempotence.
            let out_id = finish_text(&q, p, &peer, &s4, "Work updated to rev 2.", "finish work");
            let b_done = bounds(&q);
            let replay = advance(&q, p, &s2);
            assert!(
                matches!(replay, Err(_) | Ok(Yield::Wait(_))),
                "replaying old rev-1 step must not re-execute: {replay:?}"
            );
            assert_eq!(
                bounds(&q),
                b_done,
                "old step replay leaves bounds unchanged"
            );
            assert_eq!(
                q.session(p).expect("session after old step").work,
                work2,
                "Work remains at rev 2"
            );

            close(q);
            q = open(&dir);
            assert_eq!(q.session(p).expect("reopen work").work, work2);
            assert_eq!(
                advance(&q, p, &s4),
                Ok(Yield::Output(out_id)),
                "finished step idempotent after reopen"
            );
            progress_b(&q, p, &peer, "f2-work-b");
            close(q);
        },
    );
}

// ------------------------------------------------ c24: fixture & attribution

#[derive(Clone, Copy)]
enum FirstDisposition<'a> {
    Parked(SafeParkReason),
    HostDeclined(&'a str),
}

/// Verifies `crate::observation::verify_attribution` on two competing
/// identical-text submissions where `first` is either parked (`Quota`) or
/// closed by a host not-accepted disposition (`Control::Decline`) and `second`
/// is published by the model, checking:
/// - legal own inputs;
/// - bidirectional disposition mapping (`input <-> turn <-> disposition`);
/// - single-field missing/mismatched negative counterexamples (`other_turn`,
///   `other_input`, `other_disposition`, `same_text_only`).
fn assert_secure_mapping(
    r_first: &Receipt,
    r_second: &Receipt,
    sess: &SessionView,
    t_first: &TurnView,
    t_second: &TurnView,
    first_disp: FirstDisposition<'_>,
    ans_second: &str,
) {
    assert_ne!(r_first.source_id, r_second.source_id, "distinct owners");
    let i_first = find_input(sess, &r_first.source_id);
    let i_second = find_input(sess, &r_second.source_id);

    // 1. Production `verify_attribution` on legal own inputs.
    let c_first =
        verify_attribution(sess, t_first, &r_first.source_id).expect("verify_attribution(first)");
    assert_eq!(c_first.input_owner_digest, c_first.turn_owner_digest);
    assert_eq!(c_first.input_seq, i_first.seq);
    assert!(c_first.claimed);
    match first_disp {
        FirstDisposition::Parked(reason) => {
            assert!(!c_first.answered);
            assert!(!c_first.has_output_source);
            assert!(!c_first.has_turn_output);
            assert_eq!(c_first.parked, reason);
            assert!(!c_first.attributed, "parked turn is not attributed");
        }
        FirstDisposition::HostDeclined(host_msg) => {
            assert_ne!(
                host_msg, ans_second,
                "host refusal disposition must differ from model answer"
            );
            assert!(c_first.answered);
            assert!(c_first.has_output_source);
            assert!(c_first.has_turn_output);
            assert_eq!(c_first.parked, SafeParkReason::None);
            assert!(
                c_first.attributed,
                "host-declined turn is attributed to its host receipt"
            );
        }
    }

    let c_second = verify_attribution(sess, t_second, &r_second.source_id)
        .expect("verify_attribution(second)");
    assert_eq!(c_second.input_owner_digest, c_second.turn_owner_digest);
    assert_ne!(
        c_first.input_owner_digest, c_second.input_owner_digest,
        "distinct owner digests despite identical text"
    );
    assert_eq!(c_second.input_seq, i_second.seq);
    assert_ne!(c_first.input_seq, c_second.input_seq);
    assert!(c_second.claimed);
    assert!(c_second.answered);
    assert!(c_second.has_output_source);
    assert!(c_second.has_turn_output);
    assert_eq!(c_second.parked, SafeParkReason::None);
    assert!(c_second.attributed, "published turn is attributed");

    // 2. Bidirectional disposition agreement (`input <-> turn <-> output/park`).
    match first_disp {
        FirstDisposition::Parked(reason) => {
            assert!(!i_first.answered && i_first.output.is_none());
            assert_eq!(t_first.output, None);
            assert_eq!(SafeParkReason::from_raw(t_first.parked.as_deref()), reason);
        }
        FirstDisposition::HostDeclined(host_msg) => {
            assert!(i_first.closed && i_first.answered && i_first.output.is_some());
            assert_eq!(i_first.parked, None);
            assert_eq!(t_first.output.as_deref(), Some(host_msg));
            assert_eq!(t_first.parked, None);
            assert_ne!(
                i_first.output, i_second.output,
                "host decline receipt and second turn answer have distinct output source IDs"
            );
        }
    }
    assert!(i_second.answered && i_second.output.is_some());
    assert_eq!(t_second.output.as_deref(), Some(ans_second));
    assert_eq!(t_second.parked, None);

    // 3. Negative counterexample: `other_turn` (turn swapped to the other owner).
    assert_eq!(
        verify_attribution(sess, t_second, &r_first.source_id),
        Err(Error::Conflict),
        "swapped turn must be rejected with Conflict"
    );
    assert_eq!(
        verify_attribution(sess, t_first, &r_second.source_id),
        Err(Error::Conflict),
        "reverse swapped turn must be rejected with Conflict"
    );

    // 4. Negative counterexample: `other_input` (expected input missing from session).
    let mut sess_missing_first = sess.clone();
    sess_missing_first
        .inputs
        .retain(|i| i.owner != r_first.source_id);
    assert_eq!(
        verify_attribution(&sess_missing_first, t_first, &r_first.source_id),
        Err(Error::Conflict),
        "missing expected input in session must be rejected with Conflict"
    );

    // 5. Negative counterexample: `other_disposition` (single missing output
    // field cannot produce attribution).
    let mut t_second_no_out = t_second.clone();
    t_second_no_out.output = None;
    let c_missing_turn_out = verify_attribution(sess, &t_second_no_out, &r_second.source_id)
        .expect("missing turn output check");
    assert!(!c_missing_turn_out.has_turn_output && !c_missing_turn_out.attributed);

    let mut sess_no_out_src = sess.clone();
    for item in &mut sess_no_out_src.inputs {
        if item.owner == r_second.source_id {
            item.output = None;
        }
    }
    let c_missing_src_out = verify_attribution(&sess_no_out_src, t_second, &r_second.source_id)
        .expect("missing output source check");
    assert!(!c_missing_src_out.has_output_source && !c_missing_src_out.attributed);

    // 6. Negative counterexample: `same_text_only` (turn 2's output text cannot
    // be attributed to turn 1 without turn 1's own valid disposition).
    match first_disp {
        FirstDisposition::Parked(reason) => {
            let mut t_first_borrowed_text = t_first.clone();
            t_first_borrowed_text.output = t_second.output.clone();
            let c_borrowed = verify_attribution(sess, &t_first_borrowed_text, &r_first.source_id)
                .expect("same_text_only check");
            assert!(!c_borrowed.attributed && c_borrowed.parked == reason);
        }
        FirstDisposition::HostDeclined(host_msg) => {
            assert_eq!(t_first.output.as_deref(), Some(host_msg));
            assert_ne!(t_first.output.as_deref(), Some(ans_second));
            let mut sess_no_first_out = sess.clone();
            for item in &mut sess_no_first_out.inputs {
                if item.owner == r_first.source_id {
                    item.output = None;
                }
            }
            let mut t_first_borrowed_text = t_first.clone();
            t_first_borrowed_text.output = t_second.output.clone();
            let c_borrowed = verify_attribution(
                &sess_no_first_out,
                &t_first_borrowed_text,
                &r_first.source_id,
            )
            .expect("same_text_only host-declined check");
            assert!(!c_borrowed.has_output_source && !c_borrowed.attributed);
        }
    }
}

/// Fixture lifecycle, closed/disabled state, cold reopen re-authorization,
/// credential separation (`s` vs `o` vs owner/admin), dual-gated output
/// disclosure (`set_fixture_output_capture` + `output: true`), and no
/// auto-opening.
#[test]
fn c24_fixture_roles_and_no_auto_open_c_fixture_wp06() {
    bounded("c24_fixture_roles_and_no_auto_open_c_fixture_wp06", || {
        let (_tmp, dir, creds, peer) = fresh_domain("c24-roles");
        let p = creds.p.as_str();
        let q = open(&dir);
        activate_settings(&q, p, "roles-cfg", text_settings(&peer, Mode::Default, 4));

        // 1. Closed/disabled state: unconfigured domain refuses capture & Fixture::open.
        assert!(!q.fixture_ready().expect("ready before config").fixture);
        assert_eq!(
            q.set_fixture_output_capture(p, true).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, OBSERVER, true).err(),
            Some(Error::Denied)
        );

        // Invalid isolation proof (incomplete flag or zero revision) is rejected.
        let mut bad_iso = host_isolation(1);
        bad_iso.storage = false;
        assert_eq!(
            q.configure_fixture(p, Some(bad_iso)).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            q.configure_fixture(p, Some(host_isolation(0))).err(),
            Some(Error::Denied)
        );

        // Non-owner principals cannot configure fixture mode.
        assert_eq!(
            q.configure_fixture(&creds.q, Some(host_isolation(1))).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            q.configure_fixture(&creds.g, Some(host_isolation(1))).err(),
            Some(Error::Denied)
        );

        // Enable fixture isolation with output capture initially OFF.
        enable_fixture(&q, p, 1, false);

        // Non-owner cannot open a Fixture; duplicate or privileged speaker/observer
        // credentials are rejected.
        assert_eq!(
            Fixture::open(&q, &creds.q, SPEAKER, OBSERVER, true).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, &creds.g, SPEAKER, OBSERVER, true).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, SPEAKER, false).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, p, OBSERVER, false).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, p, false).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, &creds.g, OBSERVER, false).err(),
            Some(Error::Denied)
        );
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, &creds.g, false).err(),
            Some(Error::Denied)
        );

        let r = {
            let fx_no_out = Fixture::open(&q, p, SPEAKER, OBSERVER, false)
                .expect("Fixture::open(output=false)");
            let fx_with_out =
                Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture::open(output=true)");

            // Speaker submits text and can read its own scoped receipt.
            let r = fx_no_out
                .accept_text(SPEAKER, "fx-s-1", SAME_TEXT)
                .expect("speaker accept_text");
            assert_eq!(
                fx_no_out
                    .receipt(SPEAKER, "fx-s-1")
                    .expect("speaker receipt"),
                Some(r.clone())
            );

            // Role separation: observer and unauthorized principals cannot submit
            // or read speaker receipts; speaker cannot observe session or turn.
            for bad in [OBSERVER, creds.q.as_str(), creds.g.as_str()] {
                assert_eq!(
                    fx_no_out.accept_text(bad, "fx-bad-submit", SAME_TEXT),
                    Err(Error::Denied)
                );
                assert_eq!(fx_no_out.receipt(bad, "fx-s-1"), Err(Error::Denied));
            }
            for bad in [SPEAKER, creds.q.as_str(), creds.g.as_str()] {
                assert_eq!(fx_no_out.observe_session(bad).err(), Some(Error::Denied));
                assert_eq!(
                    fx_no_out.observe_turn(bad, &r.source_id).err(),
                    Some(Error::Denied)
                );
            }

            // Neither `s` nor `o` has Queue control/claim/admin privileges.
            for role_tok in [SPEAKER, OBSERVER] {
                assert_eq!(
                    q.claim_text(role_tok, "fx-bad-claim", &r.source_id),
                    Err(Error::Denied)
                );
                assert_eq!(
                    q.settings_stage(
                        role_tok,
                        "fx-bad-stage",
                        text_settings(&peer, Mode::Default, 2)
                    ),
                    Err(Error::Denied)
                );
            }

            // Observation does not auto-open/auto-claim or mutate Store bounds.
            let b0 = bounds(&q);
            let s_obs = fx_no_out
                .observe_session(OBSERVER)
                .expect("o observe_session");
            let t_obs = fx_no_out
                .observe_turn(OBSERVER, &r.source_id)
                .expect("o observe_turn");
            assert_eq!(s_obs.active, None, "observation must not auto-open");
            assert!(!find_input(&s_obs, &r.source_id).claimed);
            assert_eq!(t_obs.output, None);
            assert_eq!(
                bounds(&q),
                b0,
                "read-only observation leaves bounds unchanged"
            );
            assert_eq!(peer.count(), 0, "no auto-send on accept or observe");

            // Owner claims and publishes the reply.
            let step = q
                .claim_text(p, "fx-claim-1", &r.source_id)
                .expect("owner claim");
            finish_text(&q, p, &peer, &step, "Published fixture reply", "finish fx");

            // Output visibility matrix: requires BOTH capture=true AND output=true.
            assert_eq!(fx_no_out.output_authorized(OBSERVER), Ok(false));
            assert_eq!(fx_with_out.output_authorized(OBSERVER), Ok(false));
            assert_eq!(
                fx_no_out
                    .observe_turn(OBSERVER, &r.source_id)
                    .expect("capture=false, grant=false")
                    .output,
                None
            );
            assert_eq!(
                fx_with_out
                    .observe_turn(OBSERVER, &r.source_id)
                    .expect("capture=false, grant=true")
                    .output,
                None
            );

            // Turn capture ON: only `fx_with_out` may see published output.
            q.set_fixture_output_capture(p, true)
                .expect("enable output capture");
            assert_eq!(fx_no_out.output_authorized(OBSERVER), Ok(false));
            assert_eq!(fx_with_out.output_authorized(OBSERVER), Ok(true));
            assert_eq!(
                fx_no_out
                    .observe_turn(OBSERVER, &r.source_id)
                    .expect("capture=true, grant=false")
                    .output,
                None
            );
            assert_eq!(
                fx_with_out
                    .observe_turn(OBSERVER, &r.source_id)
                    .expect("capture=true, grant=true")
                    .output
                    .as_deref(),
                Some("Published fixture reply")
            );

            // Retracting output grant suppresses output while keeping structural observation.
            fx_with_out.retract_output(p).expect("retract_output");
            assert_eq!(fx_with_out.output_authorized(OBSERVER), Ok(false));
            assert_eq!(
                fx_with_out
                    .observe_turn(OBSERVER, &r.source_id)
                    .expect("structural turn after retract_output")
                    .output,
                None
            );

            // Explicit revocation closes active fixtures and blocks reopening.
            q.revoke_fixture(p).expect("revoke_fixture");
            assert!(!q.fixture_ready().expect("ready after revoke").fixture);
            assert_eq!(
                fx_no_out.observe_session(OBSERVER).err(),
                Some(Error::Denied)
            );
            assert_eq!(
                fx_no_out.accept_text(SPEAKER, "fx-after-revoke", SAME_TEXT),
                Err(Error::Denied)
            );
            assert_eq!(
                Fixture::open(&q, p, SPEAKER, OBSERVER, true).err(),
                Some(Error::Denied)
            );

            // Re-enable before closing so cold reopen verifies proof is not inherited.
            enable_fixture(&q, p, 2, true);
            r
        };
        close(q);

        // 2. Cold reopen: fixture authorization is NOT inherited across boot.
        let q = open(&dir);
        assert!(
            !q.fixture_ready().expect("ready after cold reopen").fixture,
            "cold reopen must reset fixture isolation state"
        );
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, OBSERVER, true).err(),
            Some(Error::Denied),
            "Fixture::open must fail until re-authorized after cold reopen"
        );

        // Re-authorizing after cold reopen restores observation and output visibility.
        enable_fixture(&q, p, 3, true);
        {
            let fx_reopen = Fixture::open(&q, p, SPEAKER, OBSERVER, true)
                .expect("Fixture::open after re-authorization");
            let t_reopen = fx_reopen
                .observe_turn(OBSERVER, &r.source_id)
                .expect("observe after re-authorization");
            assert_eq!(t_reopen.output.as_deref(), Some("Published fixture reply"));
            let sess_reopen = fx_reopen
                .observe_session(OBSERVER)
                .expect("session after re-authorization");
            let chk = verify_attribution(&sess_reopen, &t_reopen, &r.source_id)
                .expect("verify_attribution after reopen");
            assert!(chk.attributed && chk.parked == SafeParkReason::None);
        }

        progress_b(&q, p, &peer, "roles-b");
        close(q);
    });
}

/// c24 `park` prefix: two independent keys submit identical text while both
/// remain unclaimed; first parks on `Quota`, second answers first; secure
/// mapping (`verify_attribution` + single-field misses) passes; independent B
/// progresses. `reverse` swaps which key arrives first.
fn run_c24_park(reverse: bool) {
    let (_tmp, dir, creds, peer) = fresh_domain(if reverse { "c24-park-rev" } else { "c24-park" });
    let p = creds.p.as_str();
    let q = open(&dir);
    // Allowance = 1 lets turn 1 run one tool step and then park on Quota.
    activate_settings(&q, p, "park-cfg", text_settings(&peer, Mode::Default, 1));
    enable_fixture(&q, p, 1, true);
    let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture::open");

    let (k_first, k_second) = if reverse {
        ("c24-key-2", "c24-key-1")
    } else {
        ("c24-key-1", "c24-key-2")
    };

    // Two independent keys submit the exact same text before either is claimed.
    let r_first = fx
        .accept_text(SPEAKER, k_first, SAME_TEXT)
        .expect("accept first key");
    let r_second = fx
        .accept_text(SPEAKER, k_second, SAME_TEXT)
        .expect("accept second key");
    assert_ne!(
        r_first.source_id, r_second.source_id,
        "distinct keys produce distinct owners"
    );
    assert_eq!(
        fx.receipt(SPEAKER, k_first).expect("first receipt"),
        Some(r_first.clone())
    );
    assert_eq!(
        fx.receipt(SPEAKER, k_second).expect("second receipt"),
        Some(r_second.clone())
    );

    let sess0 = fx
        .observe_session(OBSERVER)
        .expect("observe initial session");
    assert_eq!(
        sess0.active, None,
        "no auto-opening after competing accepts"
    );
    assert!(
        find_input(&sess0, &r_first.source_id).seq < find_input(&sess0, &r_second.source_id).seq,
        "FIFO sequence order matches arrival"
    );

    // Out-of-order claim of second before first is refused (FIFO).
    assert_eq!(
        q.claim_text(p, "c24-early-second", &r_second.source_id),
        Err(Error::Conflict)
    );

    // Claim first, consume its 1-step allowance via `log_list`, then park on Quota.
    let step1_0 = q
        .claim_text(p, "c24-claim-first", &r_first.source_id)
        .expect("claim first");
    let (step1_1, _) = fetch_authorized_ref(&q, p, &peer, &step1_0, "call_p1");
    assert_eq!(
        advance(&q, p, &step1_1),
        Ok(Yield::Wait("Quota".into())),
        "first turn parks on Quota"
    );

    // Second turn claims and answers first while first remains parked.
    let step2 = q
        .claim_text(p, "c24-claim-second", &r_second.source_id)
        .expect("claim second");
    let ans2 = if reverse {
        "Second turn answered (reverse)"
    } else {
        "Second turn answered (forward)"
    };
    finish_text(&q, p, &peer, &step2, ans2, "finish second");

    // Cross-owner step forgery is rejected by host.
    let mut forged = step2.clone();
    forged.owner = r_first.source_id.clone();
    assert!(matches!(
        advance(&q, p, &forged),
        Err(_) | Ok(Yield::Wait(_))
    ));

    // Verify observed views via production `verify_attribution` + negative misses.
    let sess = fx.observe_session(OBSERVER).expect("observe session");
    let t_first = fx
        .observe_turn(OBSERVER, &r_first.source_id)
        .expect("observe first turn");
    let t_second = fx
        .observe_turn(OBSERVER, &r_second.source_id)
        .expect("observe second turn");
    assert_secure_mapping(
        &r_first,
        &r_second,
        &sess,
        &t_first,
        &t_second,
        FirstDisposition::Parked(SafeParkReason::Quota),
        ans2,
    );

    // Independent B progresses without disturbing first or second.
    progress_b(&q, p, &peer, "c24-park-b");
    assert_eq!(
        fx.observe_turn(OBSERVER, &r_first.source_id)
            .expect("first after B")
            .output,
        None
    );

    drop(fx);
    close(q);
}

#[test]
fn c24_competing_same_text_park_own_and_negatives_c_fixture_wp06() {
    bounded(
        "c24_competing_same_text_park_own_and_negatives_c_fixture_wp06",
        || run_c24_park(false),
    );
}

#[test]
fn c24_competing_same_text_park_reverse_c_fixture_wp06() {
    bounded(
        "c24_competing_same_text_park_reverse_c_fixture_wp06",
        || run_c24_park(true),
    );
}

/// c24 `refuse` prefix (WP06-C c50 / conscious-work): in `Mode::Strict`,
/// first turn issues a 3-item tool group (completed pre-read, pending
/// first-time commitment, trailing unexecuted item). When Master definitely
/// refuses via `approval_decide(..., false)`, the same transaction must save
/// the unaccepted disposition, close the original turn and its input, close
/// the tool group in original order (preserving pre-read, recording refusal,
/// marking trailing item unexecuted), accept no commitment, and issue zero
/// new model requests—without requiring `turn_resume`. Second identical-text
/// turn then answers; cold reopen preserves the closed disposition; B runs.
fn run_c24_refuse(reverse: bool) {
    let (_tmp, dir, creds, peer) = fresh_domain(if reverse {
        "c24-refuse-rev"
    } else {
        "c24-refuse"
    });
    let p = creds.p.as_str();
    let q = open(&dir);
    activate_settings(&q, p, "refuse-cfg", text_settings(&peer, Mode::Strict, 8));
    enable_fixture(&q, p, 1, true);
    let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture::open");

    let (k1, k2) = if reverse {
        ("c24-ref-k2", "c24-ref-k1")
    } else {
        ("c24-ref-k1", "c24-ref-k2")
    };
    let r1 = fx.accept_text(SPEAKER, k1, SAME_TEXT).expect("accept 1");
    let r2 = fx.accept_text(SPEAKER, k2, SAME_TEXT).expect("accept 2");
    assert_ne!(r1.source_id, r2.source_id);

    // Mark later input reviewed so turn 1 reaches strict approval instead of PendingReview.
    q.input_review(p, "c24-review-2", &r2.source_id)
        .expect("input_review");

    let s1_0 = q
        .claim_text(p, "c24-ref-claim-1", &r1.source_id)
        .expect("claim 1");
    let (s1_1, basis_ref) = fetch_authorized_ref(&q, p, &peer, &s1_0, "call_ref_list");

    // 3-item strict group: completed pre-read, pending first-time commitment, trailing item.
    let commit_args = json!({
        "op": "create",
        "kind": "commitment",
        "basis": basis_ref,
        "delta": "Commit to Friday migration",
        "criteria": ["Master explicitly approves"]
    })
    .to_string();
    peer.reply(calls(&[
        ("call_pre_read", "conscious_query", "{}"),
        ("call_commit", "conscious_update", &commit_args),
        ("call_trailing", "log_list", "{}"),
    ]));
    assert_eq!(
        advance(&q, p, &s1_1),
        Ok(Yield::Wait("Approval".into())),
        "strict first commitment parks for approval before decision"
    );

    let t1_pending = q.turn(p, &r1.source_id).expect("turn 1 pending");
    let binding = t1_pending
        .pending
        .clone()
        .expect("exact approval binding present");

    // Neither speaker `s` nor observer `o` may decide approval.
    for role_tok in [SPEAKER, OBSERVER] {
        assert_eq!(
            q.approval_decide(role_tok, "bad-decide", &t1_pending.step, &binding, true),
            Err(Error::Denied)
        );
    }

    // Master definitely refuses the first-time commitment (`Control::Decline`).
    let sends_before_decide = peer.count();
    let decline = q
        .approval_decide(p, "c24-deny-commit", &t1_pending.step, &binding, false)
        .expect("Master denies commitment");
    assert_eq!(
        decline.result.as_ref(),
        Some(&decline.source_id),
        "Control::Decline receipt points to the stored host disposition source"
    );

    // Same-tx invariants immediately after `approval_decide(..., false)`:
    // zero new model requests, host Environment NOT_ACCEPTED disposition saved
    // (`input.answered = true`, `input.output = Some(decline.source_id)`,
    // `t.output = Some(NOT_ACCEPTED)`, `t.parked = None`), turn & owning input
    // closed, tool group closed in original order with trailing item refused,
    // and no commitment accepted.
    assert_eq!(
        peer.count(),
        sends_before_decide,
        "strict first-commitment refusal must not issue a new model request"
    );
    let decline_page = q
        .read(p, &decline.source_id, 0, 4096, WAIT)
        .expect("read stored host refusal disposition");
    assert_eq!(
        decline_page.bytes,
        NOT_ACCEPTED.as_bytes(),
        "stored host disposition matches fixed NOT_ACCEPTED text"
    );
    let decline_list = q
        .list(
            p,
            &Filter {
                source: Some(decline.source_id.clone()),
                ..Filter::default()
            },
            10,
            None,
            WAIT,
        )
        .expect("list stored host refusal entry");
    assert_eq!(decline_list.members.len(), 1);
    assert_eq!(
        decline_list.members[0].author,
        Author::Environment,
        "host refusal disposition must be authored by Environment, not Model"
    );

    let sess_denied = q.session(p).expect("session after deny");
    assert_eq!(sess_denied.consumed, 0, "refusal consumes zero approvals");
    assert_eq!(
        sess_denied.active, None,
        "refused strict first commitment closes the active turn in the same tx"
    );
    let i1_denied = find_input(&sess_denied, &r1.source_id);
    assert!(
        i1_denied.closed && i1_denied.answered,
        "refused strict first commitment closes and answers its owning input with host disposition"
    );
    assert_eq!(
        i1_denied.output.as_ref(),
        Some(&decline.source_id),
        "owning input output points to host decline receipt"
    );
    assert_eq!(i1_denied.parked, None, "owning input is no longer parked");
    assert!(i1_denied.waits.is_empty());
    let i2_denied = find_input(&sess_denied, &r2.source_id);
    assert!(
        !i2_denied.closed
            && !i2_denied.claimed
            && !i2_denied.answered
            && i2_denied.output.is_none(),
        "only the owning input is closed"
    );
    assert!(
        sess_denied.work.is_null()
            || sess_denied.work["items"]
                .as_array()
                .is_none_or(|items| items.iter().all(|i| i["kind"] != "commitment")),
        "refused commitment must not be accepted: {}",
        sess_denied.work
    );

    let t1_denied = q.turn(p, &r1.source_id).expect("turn 1 after deny");
    assert_eq!(t1_denied.pending, None, "approval wait cleared in same tx");
    assert_eq!(
        t1_denied.output.as_deref(),
        Some(NOT_ACCEPTED),
        "turn output holds fixed host NOT_ACCEPTED disposition"
    );
    assert_eq!(t1_denied.parked, None, "closed turn is not parked");
    assert!(t1_denied.waits.is_empty());
    assert_eq!(
        t1_denied.controls.last().map(String::as_str),
        Some("NotAccepted"),
        "NotAccepted control recorded on turn"
    );
    assert_eq!(
        t1_denied.groups.len(),
        2,
        "initial log_list group plus closed 3-item strict group"
    );
    let closed_group = t1_denied.groups.last().expect("closed strict group");
    assert_eq!(closed_group.calls.len(), 3);
    assert_eq!(
        closed_group.results.len(),
        3,
        "tool group must close all 3 items in original order"
    );
    let result_ids: Vec<&str> = closed_group
        .results
        .iter()
        .map(|r| r.call_id.as_str())
        .collect();
    assert_eq!(
        result_ids,
        vec!["call_pre_read", "call_commit", "call_trailing"],
        "closed tool group must preserve original call order"
    );
    let pre_read_json: Value =
        serde_json::from_str(&closed_group.results[0].content).expect("pre-read JSON");
    assert!(
        pre_read_json.get("items").is_some() && pre_read_json.get("error").is_none(),
        "completed pre-read result must be preserved: {pre_read_json}"
    );
    let commit_res_json: Value =
        serde_json::from_str(&closed_group.results[1].content).expect("commitment refusal JSON");
    assert_eq!(commit_res_json["error"].as_str(), Some("Denied"));
    assert_eq!(commit_res_json["accepted"].as_bool(), Some(false));
    assert!(commit_res_json.get("id").is_none());
    let trailing_json: Value =
        serde_json::from_str(&closed_group.results[2].content).expect("trailing item JSON");
    assert_eq!(trailing_json["error"].as_str(), Some("NotExecuted"));
    assert!(trailing_json.get("items").is_none());

    // Retrying the original step or replaying the refusal key must not issue
    // any new model request; replaying the decline key returns the exact same
    // receipt/ID, and advancing the closed step returns the host
    // `decline.source_id.0` (distinct from the old model `response_id`).
    let old_model_resp_id = t1_denied
        .reads
        .last()
        .expect("pending commitment read evidence")
        .response_id
        .clone();
    assert_ne!(
        decline.source_id.0, old_model_resp_id,
        "host decline disposition ID must differ from the old model response ID"
    );
    assert_eq!(
        q.approval_decide(p, "c24-deny-commit", &t1_pending.step, &binding, false)
            .expect("replay decline key"),
        decline,
        "replaying refusal key returns exact same host receipt and source ID"
    );
    assert_eq!(
        q.turn_resume(p, "c24-resume-closed", &t1_denied.step),
        Err(Error::Conflict),
        "closed strict-refusal turn must reject turn_resume"
    );
    assert_eq!(
        advance(&q, p, &t1_pending.step),
        Err(Error::Conflict),
        "stale pre-decline step is rejected without sending"
    );
    let retry_out = advance(&q, p, &t1_denied.step);
    assert_eq!(
        retry_out,
        Ok(Yield::Output(decline.source_id.0.clone())),
        "retrying closed step returns host decline source ID without new model send"
    );
    assert_ne!(
        retry_out,
        Ok(Yield::Output(old_model_resp_id.clone())),
        "retrying closed step must not return the old model response ID"
    );
    assert_eq!(
        peer.count(),
        sends_before_decide,
        "retrying original step must not issue any new model request"
    );
    let t1_after_retry = q.turn(p, &r1.source_id).expect("turn 1 after retry");
    assert_eq!(t1_after_retry.output.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(
        find_input(&q.session(p).expect("session after retry"), &r1.source_id).output,
        Some(decline.source_id.clone())
    );

    // Second turn (identical text) claims and answers normally.
    let s2 = q
        .claim_text(p, "c24-ref-claim-2", &r2.source_id)
        .expect("claim 2");
    let ans2 = if reverse {
        "Refuse-prefix second answer (reverse)"
    } else {
        "Refuse-prefix second answer (forward)"
    };
    finish_text(&q, p, &peer, &s2, ans2, "finish 2");
    assert_eq!(
        peer.count(),
        sends_before_decide + 1,
        "only turn 2 sends a model request"
    );

    let sess = fx.observe_session(OBSERVER).expect("observe session");
    let t1_obs = fx
        .observe_turn(OBSERVER, &r1.source_id)
        .expect("observe t1");
    let t2_obs = fx
        .observe_turn(OBSERVER, &r2.source_id)
        .expect("observe t2");
    assert_ne!(
        t1_obs.output.as_deref(),
        Some(ans2),
        "refused turn must never carry any model affirmative reply"
    );
    assert_secure_mapping(
        &r1,
        &r2,
        &sess,
        &t1_obs,
        &t2_obs,
        FirstDisposition::HostDeclined(NOT_ACCEPTED),
        ans2,
    );

    // Cold reopen preserves the stored host refusal text/ID without new model requests.
    drop(fx);
    close(q);
    let q = open(&dir);
    enable_fixture(&q, p, 2, true);
    let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture reopen");
    let sess_re = fx.observe_session(OBSERVER).expect("reopen session");
    let t1_re = fx.observe_turn(OBSERVER, &r1.source_id).expect("reopen t1");
    let t2_re = fx.observe_turn(OBSERVER, &r2.source_id).expect("reopen t2");
    let i1_re = find_input(&sess_re, &r1.source_id);
    assert!(i1_re.closed && i1_re.answered);
    assert_eq!(i1_re.output.as_ref(), Some(&decline.source_id));
    assert_eq!(i1_re.parked, None);
    assert_eq!(t1_re.output.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(t1_re.parked, None);
    assert_eq!(
        q.read(p, &decline.source_id, 0, 4096, WAIT)
            .expect("read decline after reopen")
            .bytes,
        NOT_ACCEPTED.as_bytes()
    );
    assert_eq!(t1_re.groups.len(), 2);
    assert_eq!(t1_re.groups.last().expect("reopen group").results.len(), 3);
    assert_secure_mapping(
        &r1,
        &r2,
        &sess_re,
        &t1_re,
        &t2_re,
        FirstDisposition::HostDeclined(NOT_ACCEPTED),
        ans2,
    );
    let reopen_retry_out = advance(&q, p, &t1_re.step);
    assert_eq!(
        reopen_retry_out,
        Ok(Yield::Output(decline.source_id.0.clone())),
        "retrying closed step after cold reopen returns host decline source ID"
    );
    assert_ne!(
        reopen_retry_out,
        Ok(Yield::Output(old_model_resp_id)),
        "retrying closed step after cold reopen must not return the old model response ID"
    );
    assert_eq!(
        peer.count(),
        sends_before_decide + 1,
        "cold reopen issues no new model request"
    );

    // Independent B progresses cleanly.
    progress_b(&q, p, &peer, "c24-refuse-b");
    drop(fx);
    close(q);
}

#[test]
fn c24_competing_same_text_refuse_commitment_c_fixture_wp06() {
    bounded(
        "c24_competing_same_text_refuse_commitment_c_fixture_wp06",
        || run_c24_refuse(false),
    );
}

#[test]
fn c24_competing_same_text_refuse_reverse_c_fixture_wp06() {
    bounded(
        "c24_competing_same_text_refuse_reverse_c_fixture_wp06",
        || run_c24_refuse(true),
    );
}

// ----------------------------------------- c24: SIGKILL resumption

#[derive(Deserialize)]
struct C24Seed {
    creds: Credentials,
    second_owner: SourceId,
}

fn c24_seed_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-c24.json")
}

fn c24_child(ctx: ChildCtx) {
    let raw = std::fs::read(c24_seed_path(&ctx.dir)).expect("c24 child seed");
    let sd: C24Seed = serde_json::from_slice(&raw).expect("c24 child seed json");
    let q = open(&ctx.dir);
    let view = q
        .turn(&sd.creds.p, &sd.second_owner)
        .expect("child turn view");
    let owner_str = sd.second_owner.0.clone();
    let ctx = Rc::new(ctx);
    let at = Rc::clone(&ctx);
    let _stages = Stages::install_with(move |stage| {
        if stage == at.cut {
            at.hit_and_park(json!({ "stage": stage, "owner": owner_str }));
        }
    });
    let r = Runtime::new(&q, &sd.creds.p).advance(&view.step, KEY.into());
    probe::observe(|_| {});
    eprintln!("c24 cut {} not reached: advance={r:?}", ctx.cut);
    let _ = q.stop(WAIT);
}

/// c24 SIGKILL resumption: turn 1 is parked on `Quota`, turn 2 (identical text)
/// is interrupted by SIGKILL at `after_settle` during its tool step; cold open
/// requires fixture re-authorization, preserves turn 1 parked with no
/// auto-opening, resumes turn 2 without resending step 0, passes
/// `verify_attribution` (`own` + negative single misses), and completes
/// independent B.
#[test]
fn c24_competing_same_text_sigkill_resume_c_fixture_wp06() {
    const NAME: &str = "c24_competing_same_text_sigkill_resume_c_fixture_wp06";
    let test_name = libtest_name(module_path!(), NAME);
    if let Some(ctx) = ChildCtx::from_env(&test_name) {
        return c24_child(ctx);
    }

    let att = Attempt::new(
        NAME,
        Meta {
            path: "wp06_c24",
            variant: NAME,
            family_row: "c24 FX-04 E16",
            profile: "fixture",
        },
    );
    att.guard(|| {
        let peer = Peer::new();
        let dir = att.fresh_dir("domain").join("d");
        let (creds, _) = seed_with(&dir, "c24-sigkill-seed");
        let p = creds.p.as_str();

        // Setup: activate settings (allowance=1 for turn 1 to park), enable
        // fixture, submit two competing identical-text inputs, park turn 1.
        let q = open(&dir);
        activate_settings(&q, p, "sk-cfg-1", text_settings(&peer, Mode::Default, 1));
        enable_fixture(&q, p, 1, true);
        let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture::open");
        let r1 = fx
            .accept_text(SPEAKER, "sk-k1", SAME_TEXT)
            .expect("accept 1");
        let r2 = fx
            .accept_text(SPEAKER, "sk-k2", SAME_TEXT)
            .expect("accept 2");

        let s1_0 = q
            .claim_text(p, "sk-claim-1", &r1.source_id)
            .expect("claim 1");
        let (s1_1, _) = fetch_authorized_ref(&q, p, &peer, &s1_0, "call_sk_1");
        assert_eq!(advance(&q, p, &s1_1), Ok(Yield::Wait("Quota".into())));

        // Raise allowance to 4 so turn 2 can run tool step + final answer.
        activate_settings(&q, p, "sk-cfg-2", text_settings(&peer, Mode::Default, 4));
        let _s2_0 = q
            .claim_text(p, "sk-claim-2", &r2.source_id)
            .expect("claim 2");
        assert_eq!(peer.count(), 1, "only turn 1 sent before kill");
        drop(fx);
        close(q);

        // Child runs turn 2 step 0 (`log_list`) and is SIGKILLed at `after_settle`.
        peer.reply(calls(&[("call_sk_2", "log_list", "{}")]));
        write_secret(
            &c24_seed_path(&dir),
            &serde_json::to_vec(&json!({ "creds": &creds, "second_owner": &r2.source_id }))
                .expect("seed json"),
        );
        let rep = run_child_and_kill(&att, &test_name, "after_settle", &dir);
        assert_eq!(
            rep.witness["detail"]["stage"].as_str(),
            Some("after_settle")
        );
        assert_eq!(peer.count(), 2, "child sent turn 2 step 0 once");

        // Cold open: fixture must be re-authorized; turn 1 stays parked, turn 2
        // recovers without resending step 0.
        let q = open(&dir);
        assert_eq!(
            Fixture::open(&q, p, SPEAKER, OBSERVER, true).err(),
            Some(Error::Denied),
            "SIGKILL cold reopen must require fixture re-authorization"
        );
        enable_fixture(&q, p, 2, true);
        let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture reopen");
        let t1_cold = fx.observe_turn(OBSERVER, &r1.source_id).expect("t1 cold");
        assert_eq!(t1_cold.parked.as_deref(), Some("Quota"));
        assert_eq!(t1_cold.output, None);

        let t2_cold = q.turn(p, &r2.source_id).expect("t2 cold");
        let s2_1 = next_step(advance(&q, p, &t2_cold.step), "recover turn 2 step 0");
        assert_eq!(peer.count(), 2, "recovery must not resend turn 2 step 0");

        let ans2 = "Turn 2 answer after SIGKILL recovery";
        finish_text(&q, p, &peer, &s2_1, ans2, "finish turn 2 after SIGKILL");
        assert_eq!(peer.count(), 3);

        // Production `verify_attribution` + negative single misses + independent B.
        let sess = fx
            .observe_session(OBSERVER)
            .expect("session after recovery");
        let t1_fin = fx.observe_turn(OBSERVER, &r1.source_id).expect("t1 final");
        let t2_fin = fx.observe_turn(OBSERVER, &r2.source_id).expect("t2 final");
        assert_secure_mapping(
            &r1,
            &r2,
            &sess,
            &t1_fin,
            &t2_fin,
            FirstDisposition::Parked(SafeParkReason::Quota),
            ans2,
        );

        progress_b(&q, p, &peer, "c24-sigkill-b");
        att.check("c24_sigkill_complete", Ok(()));
        drop(fx);
        close(q);
    });
    probe::observe(|_| {});
}

// ---------------------------------- d01: cross-source progress controls

fn tool_result_json(q: &Queue, token: &str, owner: &SourceId, call_id: &str) -> Value {
    let v = q.turn(token, owner).expect("turn view for tool result");
    let raw = v
        .groups
        .last()
        .and_then(|g| g.results.iter().find(|r| r.call_id == call_id))
        .unwrap_or_else(|| panic!("missing tool result for {call_id}"))
        .content
        .as_str();
    serde_json::from_str(raw).expect("tool result JSON")
}

fn assert_error_with_guidance(res: &Value, expected_code: &str, what: &str) {
    assert_eq!(
        res["error"].as_str(),
        Some(expected_code),
        "{what} error code: {res}"
    );
    assert!(
        res["guidance"]
            .as_str()
            .is_some_and(|g| !g.trim().is_empty()),
        "{what} must include non-empty guidance: {res}"
    );
}

fn last_trusted_json(peer: &Peer) -> Value {
    peer.bodies()
        .last()
        .and_then(|body| body["messages"].as_array().cloned())
        .and_then(|msgs| {
            msgs.into_iter().rev().find_map(|m| {
                if m["role"].as_str() != Some("system") {
                    return None;
                }
                let trusted: Value = serde_json::from_str(m["content"].as_str()?).ok()?;
                let has_auth = trusted.get("authorized_source").is_some();
                has_auth.then_some(trusted)
            })
        })
        .expect("trusted system JSON on current wire")
}

/// Lists authorized sources on the current turn and returns the host-issued
/// opaque SHA-256 `ref` matching `target_seq` (works for older originals too).
fn fetch_listed_ref_for_seq(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: &StepRef,
    call_id: &str,
    target_seq: u64,
) -> (StepRef, String) {
    peer.reply(calls(&[(call_id, "log_list", "{}")]));
    let s1 = next_step(advance(q, token, step), "log_list for target seq");
    let parsed = tool_result_json(q, token, &step.owner, call_id);
    let opaque_ref = parsed["items"]
        .as_array()
        .expect("log_list items array")
        .iter()
        .find(|item| item["seq"].as_u64() == Some(target_seq))
        .and_then(|item| item["ref"].as_str())
        .unwrap_or_else(|| panic!("missing log_list ref for seq {target_seq}: {parsed}"))
        .to_owned();
    assert!(
        is_sha256_hex(&opaque_ref),
        "listed source ref must be a 64-hex digest: {opaque_ref}"
    );
    (s1, opaque_ref)
}

fn register_and_finish(
    q: &Queue,
    token: &str,
    peer: &Peer,
    key_prefix: &str,
    text: &str,
) -> (Receipt, u64) {
    let r = q
        .accept_text(token, &format!("{key_prefix}-accept"), text)
        .expect("accept registration");
    let seq = find_input(
        &q.session(token).expect("session after accept"),
        &r.source_id,
    )
    .seq;
    let s0 = q
        .claim_text(token, &format!("{key_prefix}-claim"), &r.source_id)
        .expect("claim registration");
    let (s1, _basis_ref) = fetch_authorized_ref(q, token, peer, &s0, &format!("{key_prefix}_list"));
    finish_text(q, token, peer, &s1, "Registered.", key_prefix);
    (r, seq)
}

/// d01 positive control + summary semantics + reuse/stale negative checks:
/// - registering `登记庭院修整。` creates one protected `tracking` item at
///   `rev == 1` with no acceptance criteria; on the wire, `Work.summary`
///   reports `outstanding_items == 1` and `outstanding_criteria_count == 0`.
/// - a later Master input explicitly naming the unique item and stating
///   progress (`请更新庭院修整进展，已完成测量。`) allows one cross-source
///   `conscious_update(progress)` advancing `rev` from `1 -> 2`.
/// - reusing that same newer source with `expected_rev == 2` to fabricate a
///   second progress is rejected with `MissingAuthorization` + non-empty
///   `guidance`, leaving full `Work` unchanged.
/// - stale `expected_rev == 1` is still rejected with `Conflict`.
/// - cold reopen preserves full `Work` and finished step idempotence.
#[test]
fn d01_cross_source_progress_positive_and_reopen_c_normal_wp06() {
    bounded(
        "d01_cross_source_progress_positive_and_reopen_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d01-pos");
            let p = creds.p.as_str();
            let mut q = open(&dir);
            activate_settings(
                &q,
                p,
                "d01-pos-cfg",
                text_settings(&peer, Mode::Default, 10),
            );

            register_and_finish(&q, p, &peer, "d01-pos-r1", "登记庭院修整。");
            let work1 = q.session(p).expect("session after register").work;
            let items1 = work1["items"]
                .as_array()
                .expect("Work.items after register");
            assert_eq!(items1.len(), 1, "exactly one registered Work item");
            let item_id = items1[0]["id"].as_str().expect("item id").to_owned();
            assert_eq!(items1[0]["kind"].as_str(), Some("tracking"));
            assert_eq!(items1[0]["state"].as_str(), Some("Open"));
            assert_eq!(items1[0]["rev"].as_u64(), Some(1));
            assert_eq!(items1[0]["protected"].as_bool(), Some(true));
            assert!(
                items1[0]["criteria"].as_array().is_some_and(Vec::is_empty),
                "registered tracking item has zero acceptance criteria"
            );

            let r2 = q
                .accept_text(p, "d01-pos-r2-accept", "请更新庭院修整进展，已完成测量。")
                .expect("accept progress instruction");
            let s0 = q
                .claim_text(p, "d01-pos-r2-claim", &r2.source_id)
                .expect("claim progress turn");
            let (s1, basis_r2) = fetch_authorized_ref(&q, p, &peer, &s0, "d01_pos_list_r2");

            // Protected open item with zero criteria: outstanding_items=1 vs criteria=0.
            let trusted = last_trusted_json(&peer);
            assert_eq!(
                trusted["work"]["outstanding_items"].as_u64(),
                Some(1),
                "Work.summary must count open criterion-free protected item as outstanding"
            );
            assert_eq!(
                trusted["work"]["outstanding_criteria_count"].as_u64(),
                Some(0),
                "Work.summary must report zero outstanding criteria"
            );
            assert_eq!(trusted["work"]["protected_count"].as_u64(), Some(1));

            let prog_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": basis_r2,
                "delta": "已完成测量"
            })
            .to_string();
            peer.reply(calls(&[("d01_pos_prog", "conscious_update", &prog_args)]));
            let s2 = next_step(advance(&q, p, &s1), "d01 positive progress");

            let res_json = tool_result_json(&q, p, &r2.source_id, "d01_pos_prog");
            assert!(
                res_json.get("error").is_none(),
                "cross-source unique progress must succeed: {res_json}"
            );
            assert_eq!(res_json["id"].as_str(), Some(item_id.as_str()));
            assert_eq!(res_json["rev"].as_u64(), Some(2));
            assert_eq!(res_json["protected"].as_bool(), Some(true));

            let work2 = q.session(p).expect("session after progress").work;
            let items2 = work2["items"]
                .as_array()
                .expect("Work.items after progress");
            assert_eq!(items2.len(), 1, "progress must not create extra Work items");
            assert_eq!(items2[0]["id"].as_str(), Some(item_id.as_str()));
            assert_eq!(items2[0]["rev"].as_u64(), Some(2));
            assert_eq!(items2[0]["state"].as_str(), Some("Open"));
            assert_eq!(items2[0]["protected"].as_bool(), Some(true));
            assert!(
                items2[0]["history"]
                    .as_array()
                    .is_some_and(|h| h.iter().any(|n| n["delta"].as_str() == Some("已完成测量"))),
                "history must persist progress delta"
            );

            // Reusing the same cross-source progress input with latest rev=2 to
            // fabricate another progress must fail with MissingAuthorization + guidance.
            let reuse_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 2,
                "basis": basis_r2,
                "delta": "再次捏造进展"
            })
            .to_string();
            let stale_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": basis_r2,
                "delta": "已完成测量"
            })
            .to_string();
            peer.reply(calls(&[
                ("d01_reuse_prog", "conscious_update", &reuse_args),
                ("d01_stale_prog", "conscious_update", &stale_args),
            ]));
            let s3 = next_step(advance(&q, p, &s2), "d01 reuse + stale checks");

            let reuse_json = tool_result_json(&q, p, &r2.source_id, "d01_reuse_prog");
            assert_error_with_guidance(&reuse_json, "MissingAuthorization", "cross-source reuse");
            let stale_json = tool_result_json(&q, p, &r2.source_id, "d01_stale_prog");
            assert_eq!(
                stale_json["error"].as_str(),
                Some("Conflict"),
                "stale expected_rev must still return Conflict: {stale_json}"
            );
            assert_eq!(
                q.session(p).expect("work after reuse+stale").work,
                work2,
                "rejected reuse and stale attempts must leave full Work unchanged"
            );

            let out_id = finish_text(&q, p, &peer, &s3, "Progress recorded.", "d01 pos finish");
            close(q);
            q = open(&dir);
            assert_eq!(q.session(p).expect("reopen work").work, work2);
            assert_eq!(
                advance(&q, p, &s3),
                Ok(Yield::Output(out_id)),
                "finished step idempotent after reopen"
            );
            progress_b(&q, p, &peer, "d01-pos-b");
            close(q);
        },
    );
}

/// d01 single-variable negative controls: unrelated input, interrogative text,
/// model-fabricated `delta`, and ambiguous duplicate-title items must each
/// fail with `MissingAuthorization` and non-empty `guidance`. Because
/// `accept_text` legitimately records authorization proofs in `Work.proofs`,
/// each check asserts `items`/`receipts` equal the baseline first, snapshots
/// full `Work` right before the rejected tool call, and asserts exact full
/// `Work` equality after rejection and on cold reopen.
#[test]
fn d01_cross_source_progress_negative_controls_c_normal_wp06() {
    bounded(
        "d01_cross_source_progress_negative_controls_c_normal_wp06",
        || {
            // Part A: unrelated input, interrogative text, fabricated delta.
            let (_tmp, dir, creds, peer) = fresh_domain("d01-neg");
            let p = creds.p.as_str();
            let mut q = open(&dir);
            activate_settings(
                &q,
                p,
                "d01-neg-cfg",
                text_settings(&peer, Mode::Default, 12),
            );

            register_and_finish(&q, p, &peer, "d01-neg-r1", "登记庭院修整。");
            let work_init = q.session(p).expect("base session").work;
            let items_init = work_init["items"].as_array().expect("base items").clone();
            let receipts_init = work_init["receipts"].clone();
            assert_eq!(items_init.len(), 1);
            let item_id = items_init[0]["id"].as_str().expect("item id").to_owned();

            let cases = [
                ("unrelated", "今天天气不错，顺便买点咖啡豆。", "已完成测量"),
                (
                    "question",
                    "请更新庭院修整进展，已完成测量吗？",
                    "已完成测量",
                ),
                (
                    "fabricated_delta",
                    "请更新庭院修整进展，已完成测量。",
                    "已全部竣工并付款",
                ),
            ];

            let mut last_work_before_action = work_init.clone();
            for (label, text, delta) in cases {
                let r = q
                    .accept_text(p, &format!("d01-neg-{label}-accept"), text)
                    .expect("accept negative input");
                let work_before_action = q.session(p).expect("work before action").work;
                assert_eq!(
                    work_before_action["items"].as_array(),
                    Some(&items_init),
                    "{label} accept must not change Work.items"
                );
                assert_eq!(
                    work_before_action["receipts"], receipts_init,
                    "{label} accept must not change Work.receipts"
                );

                let s0 = q
                    .claim_text(p, &format!("d01-neg-{label}-claim"), &r.source_id)
                    .expect("claim negative turn");
                let call_list_id = format!("d01_neg_list_{label}");
                let (s1, current_basis) = fetch_authorized_ref(&q, p, &peer, &s0, &call_list_id);

                let args = json!({
                    "op": "progress",
                    "target": item_id,
                    "expected_rev": 1,
                    "basis": current_basis,
                    "delta": delta
                })
                .to_string();
                let call_id = format!("d01_neg_{label}");
                peer.reply(calls(&[(&call_id, "conscious_update", &args)]));
                let s2 = next_step(advance(&q, p, &s1), &format!("d01 neg {label}"));

                let res_json = tool_result_json(&q, p, &r.source_id, &call_id);
                assert_error_with_guidance(&res_json, "MissingAuthorization", label);
                assert_eq!(
                    q.session(p).expect("work after reject").work,
                    work_before_action,
                    "{label} must not mutate full Work relative to before-action snapshot"
                );
                last_work_before_action = work_before_action;
                finish_text(&q, p, &peer, &s2, "Rejected.", &format!("finish {label}"));
            }

            close(q);
            q = open(&dir);
            assert_eq!(
                q.session(p).expect("reopen neg work").work,
                last_work_before_action,
                "cold reopen preserves exact last Work snapshot"
            );
            close(q);

            // Part B: ambiguous duplicate-title items cannot be updated by title match.
            let (_tmp2, dir2, creds2, peer2) = fresh_domain("d01-dup");
            let p2 = creds2.p.as_str();
            let mut q2 = open(&dir2);
            activate_settings(
                &q2,
                p2,
                "d01-dup-cfg",
                text_settings(&peer2, Mode::Default, 8),
            );
            register_and_finish(&q2, p2, &peer2, "d01-dup-r1", "登记庭院修整。");
            register_and_finish(&q2, p2, &peer2, "d01-dup-r2", "登记庭院修整。");

            let work_dup_init = q2.session(p2).expect("dup session").work;
            let dup_items_init = work_dup_init["items"]
                .as_array()
                .expect("dup items")
                .clone();
            let dup_receipts_init = work_dup_init["receipts"].clone();
            assert_eq!(
                dup_items_init.len(),
                2,
                "two distinct protected items registered"
            );
            let first_dup_id = dup_items_init[0]["id"]
                .as_str()
                .expect("first dup id")
                .to_owned();

            let r3 = q2
                .accept_text(p2, "d01-dup-r3-accept", "请更新庭院修整进展，已完成测量。")
                .expect("accept ambiguous progress");
            let work_before_dup = q2.session(p2).expect("work before dup action").work;
            assert_eq!(work_before_dup["items"].as_array(), Some(&dup_items_init));
            assert_eq!(work_before_dup["receipts"], dup_receipts_init);

            let s0 = q2
                .claim_text(p2, "d01-dup-r3-claim", &r3.source_id)
                .expect("claim ambiguous turn");
            let (s1, basis_r3) = fetch_authorized_ref(&q2, p2, &peer2, &s0, "d01_dup_list");

            let dup_args = json!({
                "op": "progress",
                "target": first_dup_id,
                "expected_rev": 1,
                "basis": basis_r3,
                "delta": "已完成测量"
            })
            .to_string();
            peer2.reply(calls(&[("d01_dup_prog", "conscious_update", &dup_args)]));
            let s2 = next_step(advance(&q2, p2, &s1), "d01 ambiguous progress");

            let dup_res = tool_result_json(&q2, p2, &r3.source_id, "d01_dup_prog");
            assert_error_with_guidance(
                &dup_res,
                "MissingAuthorization",
                "ambiguous duplicate title",
            );
            assert_eq!(
                q2.session(p2).expect("work after dup reject").work,
                work_before_dup,
                "ambiguous reject must not mutate full Work"
            );
            finish_text(&q2, p2, &peer2, &s2, "Ambiguous.", "d01 dup finish");
            close(q2);
            q2 = open(&dir2);
            assert_eq!(
                q2.session(p2).expect("reopen dup work").work,
                work_before_dup
            );
            close(q2);
        },
    );
}

/// d01 `PendingReview` + `NoProgress` explicit end + strict recovery:
/// - citing the current turn's listed ref for the old registration source
///   while a newer unreviewed input exists returns `PendingReview` with
///   non-empty `guidance` (leaving full `Work` equal to before-action);
/// - repeating the exact same failing call triggers `Yield::Wait("NoProgress")`;
/// - `turn_resume` is refused (`Conflict`) because `waits` holds `NoProgress`,
///   so Master explicitly ends the turn via `turn_end`;
/// - after reviewing the later input and handling it, a fresh normal request
///   in `Mode::Strict` requires explicit Master approval (`approval_decide`),
///   then advances `rev` from `1 -> 2` and survives cold reopen.
#[test]
fn d01_pending_review_noprogress_and_repair_c_normal_wp06() {
    bounded(
        "d01_pending_review_noprogress_and_repair_c_normal_wp06",
        || {
            let (_tmp, dir, creds, peer) = fresh_domain("d01-pending");
            let p = creds.p.as_str();
            let mut q = open(&dir);
            activate_settings(
                &q,
                p,
                "d01-pend-cfg",
                text_settings(&peer, Mode::Strict, 12),
            );

            let (_r1, r1_seq) = register_and_finish(&q, p, &peer, "d01-pend-r1", "登记庭院修整。");
            let work_init = q.session(p).expect("base session").work;
            let items_init = work_init["items"].as_array().expect("base items").clone();
            let receipts_init = work_init["receipts"].clone();
            let item_id = items_init[0]["id"].as_str().expect("item id").to_owned();

            let r2 = q
                .accept_text(p, "d01-pend-r2-accept", "请更新庭院修整进展，已完成测量。")
                .expect("accept progress turn");
            let r3 = q
                .accept_text(p, "d01-pend-r3-accept", "补充备注：请先核对尺寸。")
                .expect("accept later unreviewed input");
            let work_before_action = q.session(p).expect("work before PendingReview").work;
            assert_eq!(work_before_action["items"].as_array(), Some(&items_init));
            assert_eq!(work_before_action["receipts"], receipts_init);

            let s0 = q
                .claim_text(p, "d01-pend-r2-claim", &r2.source_id)
                .expect("claim progress turn");
            // Fetch current turn's host-authorized ref for the OLD registration seq.
            let (s1, old_r1_ref_in_r2) =
                fetch_listed_ref_for_seq(&q, p, &peer, &s0, "d01_pend_list", r1_seq);

            let old_basis_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": old_r1_ref_in_r2,
                "delta": "已完成测量"
            })
            .to_string();

            peer.reply(calls(&[(
                "d01_pend_1",
                "conscious_update",
                &old_basis_args,
            )]));
            let s2 = next_step(advance(&q, p, &s1), "first PendingReview call");
            let err1 = tool_result_json(&q, p, &r2.source_id, "d01_pend_1");
            assert_error_with_guidance(&err1, "PendingReview", "first old-basis call");
            assert_eq!(
                q.session(p).expect("work after first PendingReview").work,
                work_before_action,
                "PendingReview must not mutate full Work"
            );

            // Repeating the exact same failing call must trigger NoProgress.
            peer.reply(calls(&[(
                "d01_pend_2",
                "conscious_update",
                &old_basis_args,
            )]));
            assert_eq!(
                advance(&q, p, &s2),
                Ok(Yield::Wait("NoProgress".into())),
                "repeated identical PendingReview failure must trigger NoProgress"
            );
            let err2 = tool_result_json(&q, p, &r2.source_id, "d01_pend_2");
            assert_error_with_guidance(&err2, "PendingReview", "repeated old-basis call");
            assert_eq!(
                q.session(p).expect("work after NoProgress").work,
                work_before_action,
                "NoProgress must leave full Work unchanged"
            );

            // `Control::Resume` rejects non-empty waits containing NoProgress.
            let t2_parked = q.turn(p, &r2.source_id).expect("parked turn 2");
            assert_eq!(
                q.turn_resume(p, "d01-pend-resume-refused", &t2_parked.step),
                Err(Error::Conflict),
                "NoProgress wait must not be directly resumable"
            );
            q.turn_end(p, "d01-pend-end", &t2_parked.step)
                .expect("explicitly end NoProgress turn");
            assert_eq!(q.session(p).expect("session after turn_end").active, None);
            assert_eq!(
                q.turn(p, &r2.source_id)
                    .expect("ended turn 2")
                    .parked
                    .as_deref(),
                Some("Cancelled")
            );

            // Review r3 and finish it before claiming the fresh recovery request (FIFO).
            q.input_review(p, "d01-pend-review-r3", &r3.source_id)
                .expect("review later input");
            let s3 = q
                .claim_text(p, "d01-pend-r3-claim", &r3.source_id)
                .expect("claim r3");
            finish_text(&q, p, &peer, &s3, "Noted.", "d01 pend finish r3");

            // Independent fresh normal request in Mode::Strict requires explicit approval.
            let r4 = q
                .accept_text(p, "d01-pend-r4-accept", "请更新庭院修整进展，已完成测量。")
                .expect("accept fresh recovery request");
            let s4_0 = q
                .claim_text(p, "d01-pend-r4-claim", &r4.source_id)
                .expect("claim r4");
            let (s4_1, basis_r4) = fetch_authorized_ref(&q, p, &peer, &s4_0, "d01_pend_list_r4");

            let ok_args = json!({
                "op": "progress",
                "target": item_id,
                "expected_rev": 1,
                "basis": basis_r4,
                "delta": "已完成测量"
            })
            .to_string();
            peer.reply(calls(&[("d01_pend_ok", "conscious_update", &ok_args)]));
            assert_eq!(
                advance(&q, p, &s4_1),
                Ok(Yield::Wait("Approval".into())),
                "Mode::Strict cross-source progress must await explicit approval"
            );

            assert_eq!(
                q.session(p).expect("session before approve").consumed,
                0,
                "rejected PendingReview/NoProgress controls must consume zero approvals"
            );
            let sends_before_approve = peer.count();
            let t4_pending = q.turn(p, &r4.source_id).expect("turn 4 pending approval");
            let binding = t4_pending.pending.clone().expect("approval binding");
            q.approval_decide(p, "d01-pend-approve", &t4_pending.step, &binding, true)
                .expect("Master explicitly approves progress");
            let t4_approved = q.turn(p, &r4.source_id).expect("turn 4 after approve");
            assert_ne!(
                t4_approved.step, t4_pending.step,
                "approval_decide advances the turn step revision"
            );
            assert_eq!(
                q.turn_resume(p, "d01-pend-r4-stale-resume", &t4_pending.step),
                Err(Error::Conflict),
                "stale pre-approval step must be rejected by turn_resume"
            );
            let s4_resumed = q
                .turn_resume(p, "d01-pend-r4-resume", &t4_approved.step)
                .expect("resume approved turn 4");
            let s4_2 = next_step(advance(&q, p, &s4_resumed), "settle approved progress");
            assert_eq!(
                q.session(p).expect("session after approve").consumed,
                1,
                "approved progress must consume exactly one approval"
            );
            assert_eq!(
                peer.count(),
                sends_before_approve,
                "approval decide, resume and settle must not issue extra HTTP requests"
            );

            let ok_json = tool_result_json(&q, p, &r4.source_id, "d01_pend_ok");
            assert!(
                ok_json.get("error").is_none(),
                "approved progress must succeed once later input is reviewed: {ok_json}"
            );
            assert_eq!(ok_json["rev"].as_u64(), Some(2));

            let work_final = q.session(p).expect("work after repair").work;
            assert_eq!(work_final["items"].as_array().map(Vec::len), Some(1));
            assert_eq!(work_final["items"][0]["rev"].as_u64(), Some(2));

            finish_text(&q, p, &peer, &s4_2, "Repaired.", "d01 pend finish r4");
            close(q);
            q = open(&dir);
            assert_eq!(q.session(p).expect("reopen repaired work").work, work_final);
            progress_b(&q, p, &peer, "d01-pend-b");
            close(q);
        },
    );
}
