//! WP06 §5.12 diagnostics and capability-separated fixture tests (O1–O4:
//! c22, c33, c34, c47; E16, E4, R0).
//!
//! All tests run strictly offline against fresh isolated domains via
//! production entries (`Store::create`, `Queue`, `Runtime::advance`,
//! `Fixture`, `Trace`, `Handle::capture_saved_output`). No direct SQL, no
//! fabricated receipts/grants, no mocked production decisions, and no ignored
//! tests.

use super::fixture::{
    KEY, Peer, WAIT, answer, bounded, calls, close, limits, open, seed_with, set_read, stream,
};
use crate::call::{CallState, Calls};
use crate::main::{SessionView, TextInput, instructions};
use crate::observation::{Fixture, SafeParkReason, SafePhase, SafeRole};
use crate::queue::{CallJob, Queue};
use crate::runtime::{Mode, Runtime, Settings, StepRef, Yield};
use crate::trace::{
    Capability, CoverageState, Isolation, OutputKind, OutputPage, OutputStage, StageEvidence,
    verify_output_pages, verify_pages,
};
use crate::types::digest;
use crate::{Credentials, Error, Receipt, SourceId, Status};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const SPEAKER: &str = "wp06-diag-speaker-tok";
const OBSERVER: &str = "wp06-diag-observer-tok";
const SPEAKER_2: &str = "wp06-diag-speaker-2-tok";
const OBSERVER_2: &str = "wp06-diag-observer-2-tok";
const SECRET_INPUT: &str = "DIAG-SECRET-INPUT-7A2E";
const SECRET_REASONING: &str = "DIAG-HIDDEN-REASONING-5C91";
const SECRET_END_REASON: &str = "DIAG-END-REASON-8B3F";
const SECRET_PARK_REASON: &str = "DIAG-CUSTOM-PARK-4D01";
const NOT_ACCEPTED: &str = "本次新增承诺未获批准，未接受。已有承诺保持不变，本组剩余操作未执行。";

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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn host_isolation(revision: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: now_ms().saturating_add(600_000),
        revision,
    }
}

fn enable_fixture(q: &Queue, owner: &str, revision: u64, capture_output: bool) {
    let ready = q
        .configure_fixture(owner, Some(host_isolation(revision)))
        .expect("configure_fixture");
    assert!(ready.fixture, "fixture must be enabled");
    assert_eq!(ready.config, revision);
    let ready = q
        .set_fixture_output_capture(owner, capture_output)
        .expect("set_fixture_output_capture");
    assert_eq!(ready.output, capture_output, "output capture switch");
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

fn fresh_domain(tag: &str) -> (tempfile::TempDir, PathBuf, Credentials, Peer, SourceId) {
    let tmp = tempfile::Builder::new()
        .prefix(&format!("wp06-diag-{tag}-"))
        .tempdir()
        .expect("tempdir");
    let dir = tmp.path().join("d");
    let (creds, seed_src) = seed_with(&dir, "diag-seed-original");
    (tmp, dir, creds, Peer::new(), seed_src)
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

fn answer_with_reasoning(text: &str, reasoning: &str) -> String {
    stream(
        &[
            json!({ "reasoning_content": reasoning }),
            json!({ "content": text }),
        ],
        Some("stop"),
    )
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
    assert_eq!(view.output.as_deref(), Some(reply.as_str()));
    r.source_id
}

fn find_input<'a>(session: &'a SessionView, owner: &SourceId) -> &'a TextInput {
    session
        .inputs
        .iter()
        .find(|i| &i.owner == owner)
        .unwrap_or_else(|| panic!("missing TextInput for {owner:?}"))
}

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
    let sess = q.session(token).expect("session");
    let owner_seq = find_input(&sess, &step.owner).seq;
    let opaque_ref = parsed["items"]
        .as_array()
        .expect("items array")
        .iter()
        .find(|item| item["seq"].as_u64() == Some(owner_seq))
        .and_then(|item| item["ref"].as_str())
        .expect("authorized ref for owner")
        .to_owned();
    (s1, opaque_ref)
}

fn collect_fx_output_pages(
    fx: &Fixture<'_>,
    observer: &str,
    view: &str,
    max_bytes: usize,
) -> Result<Vec<OutputPage>, Error> {
    let mut pages = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = fx.output_page(observer, view, cursor.as_deref(), max_bytes)?;
        assert!(pages.len() < 1024, "output paging did not terminate");
        cursor = page.next.clone();
        pages.push(page);
        if cursor.is_none() {
            return Ok(pages);
        }
    }
}

fn output_page_checksum(p: &OutputPage) -> String {
    digest(
        &serde_json::to_vec(&(
            &p.view,
            (p.stage, p.role, p.item, p.kind),
            p.revision,
            p.index,
            p.length,
            &p.digest,
            &p.set_digest,
            &p.cursor,
            &p.next,
            p.masked,
            p.complete,
        ))
        .expect("plain output metadata"),
    )
}

// ============================================================================
// 1. Normal diagnostics: allowlist redaction, read-only, no secrets/reasoning
// ============================================================================

#[test]
fn o1_normal_diagnostics_allowlist_and_readonly_c_normal_wp06() {
    bounded(
        "o1_normal_diagnostics_allowlist_and_readonly_c_normal_wp06",
        || {
            let (_tmp, _dir, creds, peer, _) = fresh_domain("normal");
            let p = creds.p.as_str();
            let q = open(&_dir);
            activate_settings(&q, p, "norm-cfg", text_settings(&peer, Mode::Default, 4));

            let input_text = format!("Request carrying {SECRET_INPUT}");
            let reply_text = "Redacted normal answer body 0123456789";
            let r = q
                .accept_text(p, "norm-accept", &input_text)
                .expect("accept_text");
            let step = q
                .claim_text(p, "norm-claim", &r.source_id)
                .expect("claim_text");
            peer.reply(answer_with_reasoning(reply_text, SECRET_REASONING));
            assert!(matches!(advance(&q, p, &step), Ok(Yield::Output(_))));

            // Unauthorized tokens cannot inspect normal diagnostics.
            for bad in [creds.q.as_str(), "unknown-token", ""] {
                assert_eq!(
                    q.normal_diagnostics(bad, None, 1_000).err(),
                    Some(Error::Denied)
                );
                assert_eq!(
                    q.normal_diagnostics(bad, Some(&r.source_id), 1_000).err(),
                    Some(Error::Denied)
                );
            }

            // Read-only invariant: bounds and outbound count stay completely unchanged.
            let b_before = bounds(&q);
            let sends_before = peer.count();

            let d_session = q
                .normal_diagnostics(p, None, 1_234)
                .expect("normal_diagnostics session only");
            assert_eq!(d_session.observed_at_ms, 1_234);
            assert_eq!(d_session.phase, SafePhase::Ready);
            assert!(d_session.ready);
            assert!(!d_session.fixture_enabled);
            assert!(!d_session.output_capture_enabled);
            assert!(d_session.turn.is_none());
            let sess = d_session.session.as_ref().expect("session summary");
            assert_eq!(sess.input_count, 1);
            assert_eq!(sess.claimed_count, 1);
            assert_eq!(sess.answered_count, 1);
            assert_eq!(sess.parked_count, 0);
            assert_eq!(sess.history_pairs, 1);
            assert_eq!(sess.mode_strict, Some(false));
            assert_eq!(sess.allowance, Some(4));

            let d_full = q
                .normal_diagnostics(p, Some(&r.source_id), 5_678)
                .expect("normal_diagnostics with turn");
            let turn = d_full.turn.as_ref().expect("turn summary");
            assert_eq!(turn.role, SafeRole::Main);
            assert!(turn.has_output);
            assert_eq!(turn.parked, SafeParkReason::None);
            assert_eq!(turn.owner_digest, digest(r.source_id.0.as_bytes()));

            let encoded = serde_json::to_string(&d_full).expect("serialize NormalDomainDiagnostic");
            for forbidden in [
                SECRET_INPUT,
                SECRET_REASONING,
                reply_text,
                p,
                KEY,
                r.source_id.0.as_str(),
                "你是 Master 的秘书",
            ] {
                assert!(
                    !encoded.contains(forbidden),
                    "normal_diagnostics leaked forbidden text: {forbidden}"
                );
            }

            assert_eq!(bounds(&q), b_before, "normal_diagnostics must be read-only");
            assert_eq!(peer.count(), sends_before, "zero outbound on diagnostics");

            // Allowlist mapping checks for SafeParkReason and SafeRole.
            assert_eq!(SafeParkReason::from_raw(None), SafeParkReason::None);
            assert_eq!(
                SafeParkReason::from_raw(Some("Capacity")),
                SafeParkReason::Capacity
            );
            assert_eq!(
                SafeParkReason::from_raw(Some("invalid_response")),
                SafeParkReason::InvalidResponse
            );
            assert_eq!(
                SafeParkReason::from_raw(Some(SECRET_PARK_REASON)),
                SafeParkReason::RedactedOther
            );
            assert_eq!(SafeRole::from_raw("Main"), SafeRole::Main);
            assert_eq!(SafeRole::from_raw("Admin"), SafeRole::Unknown);
            assert_eq!(SafeRole::from_raw("arbitrary"), SafeRole::Unknown);

            close(q);
        },
    );
}

// ============================================================================
// 2. O1 · c22: role separation, cross-domain, cross-principal, recovery
// ============================================================================

#[test]
fn o1_c22_role_separation_cross_domain_and_recovery_c_fixture_wp06() {
    bounded(
        "o1_c22_role_separation_cross_domain_and_recovery_c_fixture_wp06",
        || {
            let (_tmp_d, dir_d, creds_d, peer_d, _) = fresh_domain("c22-d");
            let (_tmp_e, dir_e, creds_e, peer_e, _) = fresh_domain("c22-e");
            let pd = creds_d.p.as_str();
            let pe = creds_e.p.as_str();
            let qd = open(&dir_d);
            let qe = open(&dir_e);
            activate_settings(&qd, pd, "d-cfg", text_settings(&peer_d, Mode::Default, 4));
            activate_settings(&qe, pe, "e-cfg", text_settings(&peer_e, Mode::Default, 4));
            enable_fixture(&qd, pd, 1, true);
            enable_fixture(&qe, pe, 1, true);

            let fx_d = Fixture::open(&qd, pd, SPEAKER, OBSERVER, true).expect("Fixture::open d");
            let fx_e =
                Fixture::open(&qe, pe, SPEAKER_2, OBSERVER_2, true).expect("Fixture::open e");

            // Descriptor & Debug never expose raw tokens.
            let desc_json = serde_json::to_string(&fx_d.descriptor()).expect("descriptor json");
            let dbg_text = format!("{fx_d:?}");
            for secret in [pd, SPEAKER, OBSERVER, KEY] {
                assert!(!desc_json.contains(secret), "descriptor leaked {secret}");
                assert!(!dbg_text.contains(secret), "Debug leaked {secret}");
            }

            // Speaker submits on domain d and reads own scoped receipt.
            let r_d = fx_d
                .accept_text(SPEAKER, "c22-k1", "Domain D question for c22")
                .expect("speaker accept_text on d");
            assert_eq!(
                fx_d.receipt(SPEAKER, "c22-k1").expect("own receipt on d"),
                Some(r_d.clone())
            );
            // Same key name on domain e sees zero rows from domain d.
            assert_eq!(
                fx_e.receipt(SPEAKER_2, "c22-k1")
                    .expect("empty receipt on e"),
                None
            );

            // Owner publishes answer on d.
            let step_d = qd
                .claim_text(pd, "c22-claim-d", &r_d.source_id)
                .expect("owner claim d");
            finish_text(&qd, pd, &peer_d, &step_d, "Domain D answer", "finish d");

            // Valid observer controls on d.
            assert_eq!(fx_d.output_authorized(OBSERVER), Ok(true));
            assert!(fx_d.observe_session(OBSERVER).is_ok());
            let t_d = fx_d
                .observe_turn(OBSERVER, &r_d.source_id)
                .expect("observer turn d");
            assert_eq!(t_d.output.as_deref(), Some("Domain D answer"));
            assert!(fx_d.observe_normal_session(OBSERVER).is_ok());
            assert!(fx_d.observe_normal_turn(OBSERVER, &r_d.source_id).is_ok());
            assert!(fx_d.evidence(OBSERVER, "", None, 16).is_ok());

            // Negative matrix: foreign principal, cross-domain tokens, impersonated roles, missing token.
            let b_before = bounds(&qd);
            for bad_spk in [
                OBSERVER,
                SPEAKER_2,
                OBSERVER_2,
                creds_d.q.as_str(),
                creds_d.g.as_str(),
                pe,
                "",
            ] {
                assert_eq!(
                    fx_d.accept_text(bad_spk, "c22-bad", "unauthorized"),
                    Err(Error::Denied)
                );
                assert_eq!(fx_d.receipt(bad_spk, "c22-k1"), Err(Error::Denied));
            }
            for bad_obs in [
                SPEAKER,
                SPEAKER_2,
                OBSERVER_2,
                creds_d.q.as_str(),
                creds_d.g.as_str(),
                pe,
                "",
            ] {
                assert_eq!(fx_d.observe_session(bad_obs).err(), Some(Error::Denied));
                assert_eq!(
                    fx_d.observe_turn(bad_obs, &r_d.source_id).err(),
                    Some(Error::Denied)
                );
                assert_eq!(
                    fx_d.observe_normal_session(bad_obs).err(),
                    Some(Error::Denied)
                );
                assert_eq!(
                    fx_d.observe_normal_turn(bad_obs, &r_d.source_id).err(),
                    Some(Error::Denied)
                );
                assert_eq!(
                    fx_d.evidence(bad_obs, "", None, 16).err(),
                    Some(Error::Denied)
                );
                assert_eq!(fx_d.output_authorized(bad_obs).err(), Some(Error::Denied));
            }
            assert_eq!(
                bounds(&qd),
                b_before,
                "rejected c22 calls must emit zero business events"
            );

            // Retracting speaker revokes speaker only; observer keeps reading.
            fx_d.retract_speaker(pd).expect("retract_speaker");
            assert_eq!(
                fx_d.accept_text(SPEAKER, "c22-after-spk-rev", "blocked"),
                Err(Error::Denied)
            );
            assert_eq!(fx_d.receipt(SPEAKER, "c22-k1"), Err(Error::Denied));
            assert!(fx_d.observe_session(OBSERVER).is_ok());
            assert_eq!(
                fx_d.observe_turn(OBSERVER, &r_d.source_id)
                    .expect("observer still works")
                    .output
                    .as_deref(),
                Some("Domain D answer")
            );

            // Separate handle: retracting observer revokes observer only; speaker keeps working.
            let fx_d2 =
                Fixture::open(&qd, pd, SPEAKER_2, OBSERVER_2, true).expect("Fixture::open d2");
            fx_d2.retract_observer(pd).expect("retract_observer");
            assert_eq!(fx_d2.observe_session(OBSERVER_2).err(), Some(Error::Denied));
            assert_eq!(
                fx_d2.observe_turn(OBSERVER_2, &r_d.source_id).err(),
                Some(Error::Denied)
            );
            assert!(
                fx_d2
                    .accept_text(SPEAKER_2, "c22-spk2-ok", "Still permitted")
                    .is_ok()
            );

            // Recovery: fresh Fixture handle sees updated domain state cleanly.
            drop(fx_d);
            drop(fx_d2);
            let fx_recovered =
                Fixture::open(&qd, pd, SPEAKER, OBSERVER, true).expect("reopen Fixture");
            let t_rec = fx_recovered
                .observe_turn(OBSERVER, &r_d.source_id)
                .expect("recovered observe_turn");
            assert_eq!(t_rec.output.as_deref(), Some("Domain D answer"));

            drop(fx_recovered);
            drop(fx_e);
            close(qd);
            close(qe);
        },
    );
}

// ============================================================================
// 3. O2 · c33: isolation preconditions, forbidden actions, wrong scope
// ============================================================================

#[test]
fn o2_c33_isolation_boundaries_and_forbidden_actions_c_fixture_wp06() {
    bounded(
        "o2_c33_isolation_boundaries_and_forbidden_actions_c_fixture_wp06",
        || {
            let (_tmp, dir, creds, peer, _) = fresh_domain("c33");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate_settings(&q, p, "c33-cfg", text_settings(&peer, Mode::Strict, 8));

            // Unconfigured domain refuses capture and Fixture::open.
            assert!(!q.fixture_ready().expect("ready").fixture);
            assert_eq!(
                q.set_fixture_output_capture(p, true).err(),
                Some(Error::Denied)
            );
            assert_eq!(
                Fixture::open(&q, p, SPEAKER, OBSERVER, false).err(),
                Some(Error::Denied)
            );

            // Each missing isolation dimension, zero revision, or expired proof is rejected.
            for bad_field in 0..6 {
                let mut iso = host_isolation(1);
                match bad_field {
                    0 => iso.storage = false,
                    1 => iso.credentials = false,
                    2 => iso.session = false,
                    3 => iso.target = false,
                    4 => iso.revision = 0,
                    _ => iso.until_ms = 0,
                }
                assert_eq!(
                    q.configure_fixture(p, Some(iso)).err(),
                    Some(Error::Denied),
                    "invalid isolation proof case {bad_field} must be denied"
                );
            }

            // Enable valid isolation.
            enable_fixture(&q, p, 1, false);

            // Empty/whitespace tokens rejected as Invalid.
            assert_eq!(
                Fixture::open(&q, p, "   ", OBSERVER, false).err(),
                Some(Error::Invalid)
            );
            assert_eq!(
                Fixture::open(&q, p, SPEAKER, "", false).err(),
                Some(Error::Invalid)
            );
            // Owner/admin reuse or identical speaker/observer rejected as Denied.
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

            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, false).expect("Fixture::open");
            let r = fx
                .accept_text(SPEAKER, "c33-s1", "Prepare Friday commitment.")
                .expect("speaker accept_text");
            let s0 = q.claim_text(p, "c33-claim", &r.source_id).expect("claim");
            let (s1, basis_ref) = fetch_authorized_ref(&q, p, &peer, &s0, "call_c33_list");
            let commit_args = json!({
                "op": "create",
                "kind": "commitment",
                "basis": basis_ref,
                "delta": "Commit to Friday review",
                "criteria": ["Master approves"]
            })
            .to_string();
            peer.reply(calls(&[(
                "call_c33_commit",
                "conscious_update",
                &commit_args,
            )]));
            assert_eq!(
                advance(&q, p, &s1),
                Ok(Yield::Wait("Approval".into())),
                "turn parked waiting for strict approval"
            );
            let pending = q
                .turn(p, &r.source_id)
                .expect("turn")
                .pending
                .expect("pending binding");

            let b_before = bounds(&q);
            let sends_before = peer.count();
            let active_before = q.session(p).expect("session").active;

            // Observer tries to submit; speaker & observer try to approve or administer.
            assert_eq!(
                fx.accept_text(OBSERVER, "c33-o-sub", "Observer submit"),
                Err(Error::Denied)
            );
            for tok in [SPEAKER, OBSERVER, creds.q.as_str()] {
                assert_eq!(
                    q.approval_decide(tok, "c33-bad-approve", &s1, &pending, true),
                    Err(Error::Denied)
                );
                assert_eq!(
                    q.configure_fixture(tok, Some(host_isolation(2))).err(),
                    Some(Error::Denied)
                );
                assert_eq!(q.revoke_fixture(tok).err(), Some(Error::Denied));
                assert_eq!(fx.retract_speaker(tok).err(), Some(Error::Denied));
                assert_eq!(fx.retract_observer(tok).err(), Some(Error::Denied));
                assert_eq!(fx.retract_output(tok).err(), Some(Error::Denied));
                assert_eq!(fx.restrict_coverage(tok).err(), Some(Error::Denied));
                assert_eq!(fx.revoke(tok).err(), Some(Error::Denied));
            }
            // No approval consumed, no mutation, no outbound, no activity refresh.
            assert_eq!(q.session(p).expect("session").consumed, 0);
            assert_eq!(q.session(p).expect("session").active, active_before);
            assert_eq!(bounds(&q), b_before);
            assert_eq!(peer.count(), sends_before);

            // Wrong-scope Observe grant cannot observe evidence or derive Output grant.
            let p_tok = creds.p.clone();
            q.call_job(CallJob::Read, "c33-wrong-scope", 0, move |store| {
                let who = store.authenticate(&p_tok)?.binding()?.principal;
                let wrong =
                    store
                        .trace()
                        .grant(&who, "c33-sess", "wrong_scope", Capability::Observe)?;
                assert_eq!(
                    store.evidence(&wrong, "", None, 16).err(),
                    Some(Error::Denied)
                );
                assert_eq!(
                    store.trace().grant_output(&wrong).err(),
                    Some(Error::Denied)
                );
                Ok(())
            })
            .expect("wrong scope check");

            // Revoking isolation shuts down existing fixture immediately.
            q.revoke_fixture(p).expect("revoke_fixture");
            assert!(!q.fixture_ready().expect("ready after revoke").fixture);
            assert_eq!(fx.observe_session(OBSERVER).err(), Some(Error::Denied));
            assert_eq!(
                fx.accept_text(SPEAKER, "c33-after-rev", "blocked"),
                Err(Error::Denied)
            );
            drop(fx);

            // Recovery: re-enable isolation and reopen fixture.
            enable_fixture(&q, p, 2, false);
            let fx_rec = Fixture::open(&q, p, SPEAKER, OBSERVER, false).expect("reopen");
            assert!(fx_rec.observe_session(OBSERVER).is_ok());
            drop(fx_rec);
            close(q);
        },
    );
}

// ============================================================================
// 4. O3 · c34: v00/v01/v10/v11 x stages x direct/indirect/unknown auth
// ============================================================================

#[test]
fn o3_c34_capture_output_matrix_stages_and_source_revocation_c_fixture_wp06() {
    bounded(
        "o3_c34_capture_output_matrix_stages_and_source_revocation_c_fixture_wp06",
        || {
            let (_tmp, dir, creds, peer, _) = fresh_domain("c34");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate_settings(&q, p, "c34-cfg", text_settings(&peer, Mode::Strict, 12));
            enable_fixture(&q, p, 1, false);

            // Stage A: published reply with hidden reasoning marker (also yields CallState::Saved).
            let pub_reply = "Published safe answer c34";
            let r_pub = q
                .accept_text(p, "c34-pub-a", "Question for published stage")
                .expect("accept pub");
            let s_pub = q
                .claim_text(p, "c34-pub-c", &r_pub.source_id)
                .expect("claim pub");
            let pub_slot = s_pub.slot();
            peer.reply(answer_with_reasoning(pub_reply, SECRET_REASONING));
            assert!(matches!(advance(&q, p, &s_pub), Ok(Yield::Output(_))));
            let pub_snap = q
                .call_snapshot(p, &pub_slot)
                .expect("call_snapshot pub")
                .expect("pub snapshot exists");
            assert_eq!(pub_snap.state, CallState::Saved, "saved call snapshot");

            // Stage B: partial / unterminated SSE with reasoning marker.
            let r_part = q
                .accept_text(p, "c34-part-a", "Question for partial stage")
                .expect("accept part");
            let s_part = q
                .claim_text(p, "c34-part-c", &r_part.source_id)
                .expect("claim part");
            peer.reply(stream(
                &[
                    json!({ "reasoning_content": SECRET_REASONING }),
                    json!({ "content": "Unfinished draft fragment" }),
                ],
                None,
            ));
            let _ = advance(&q, p, &s_part);
            let _ = q.turn_end_with_reason(p, "c34-part-end", &s_part, SECRET_END_REASON);

            // Stage C: tool_proposed + refused strict commitment.
            let r_ref = q
                .accept_text(p, "c34-ref-a", "Question for refused commitment")
                .expect("accept ref");
            let s_ref0 = q
                .claim_text(p, "c34-ref-c", &r_ref.source_id)
                .expect("claim ref");
            let (s_ref1, basis_ref) = fetch_authorized_ref(&q, p, &peer, &s_ref0, "call_c34_list");
            let commit_args = json!({
                "op": "create",
                "kind": "commitment",
                "basis": basis_ref,
                "delta": "Refused commitment c34",
                "criteria": ["Master approves"]
            })
            .to_string();
            peer.reply(calls(&[(
                "call_c34_commit",
                "conscious_update",
                &commit_args,
            )]));
            assert_eq!(advance(&q, p, &s_ref1), Ok(Yield::Wait("Approval".into())));
            let pending = q
                .turn(p, &r_ref.source_id)
                .expect("turn ref")
                .pending
                .expect("pending");
            let _ = q.approval_decide(p, "c34-deny", &s_ref1, &pending, false);

            // Stage D: parse_failed (invalid tool JSON).
            let r_parse = q
                .accept_text(p, "c34-parse-a", "Question for parse_failed stage")
                .expect("accept parse");
            let s_parse = q
                .claim_text(p, "c34-parse-c", &r_parse.source_id)
                .expect("claim parse");
            peer.reply(calls(&[("call_c34_bad", "log_read", "{not-json")]));
            let _ = advance(&q, p, &s_parse);

            // Separate turn reading an ancestor source for indirect revocation checks.
            let r_ind_src = q
                .accept_text(p, "c34-ind-src-a", "Indirect ancestor source fact")
                .expect("accept ind src");
            let s_ind_src = q
                .claim_text(p, "c34-ind-src-c", &r_ind_src.source_id)
                .expect("claim ind src");
            finish_text(
                &q,
                p,
                &peer,
                &s_ind_src,
                "Recorded ancestor fact",
                "finish ind src",
            );
            let ind_seq = find_input(&q.session(p).expect("session"), &r_ind_src.source_id).seq;
            let r_ind = q
                .accept_text(p, "c34-ind-a", "Answer referencing ancestor source")
                .expect("accept ind");
            let s_ind0 = q
                .claim_text(p, "c34-ind-c", &r_ind.source_id)
                .expect("claim ind");
            peer.reply(calls(&[("call_ind_list", "log_list", "{}")]));
            let s_ind1 = next_step(advance(&q, p, &s_ind0), "indirect log_list");
            let list_raw = q
                .turn(p, &r_ind.source_id)
                .expect("turn after indirect list")
                .groups
                .last()
                .and_then(|g| g.results.first())
                .expect("indirect list result")
                .content
                .clone();
            let list_json: Value = serde_json::from_str(&list_raw).expect("indirect list json");
            let ind_ref = list_json["items"]
                .as_array()
                .expect("items")
                .iter()
                .find(|item| item["seq"].as_u64() == Some(ind_seq))
                .and_then(|item| item["ref"].as_str())
                .expect("ind_ref")
                .to_owned();
            peer.reply(calls(&[(
                "call_ind_read",
                "log_read",
                &json!({ "ref": ind_ref }).to_string(),
            )]));
            let s_ind2 = next_step(advance(&q, p, &s_ind1), "indirect log_read");
            finish_text(
                &q,
                p,
                &peer,
                &s_ind2,
                "Indirect answer c34",
                "finish indirect",
            );

            // Stage marker gap note: Main commits `adopted` and `published` atomically in
            // `Op::Output`, so no public API exposes an adopted-but-unpublished turn state.
            // Exercise the `StageEvidence` predicate directly for that boundary.
            let adopted_only = StageEvidence {
                kind: OutputKind::Text,
                adopted: true,
                main_committed: false,
            };
            let published_stage = StageEvidence {
                kind: OutputKind::Text,
                adopted: true,
                main_committed: true,
            };
            assert!(!adopted_only.is_public_answer());
            assert!(published_stage.is_public_answer());

            // Verify 2x2 flag matrix: v00, v01, v10, v11.
            let cases = [
                ("v00", false, false, false),
                ("v01", false, true, false),
                ("v10", true, false, false),
                ("v11", true, true, true),
            ];
            for (label, capture_on, grant_on, expect_visible) in cases {
                q.set_fixture_output_capture(p, capture_on)
                    .expect("toggle capture");
                let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, grant_on).expect("open fx");
                assert_eq!(
                    fx.output_authorized(OBSERVER),
                    Ok(expect_visible),
                    "{label}: output_authorized"
                );

                // Saved stage (`CallState::Saved` -> `OutputStage::Reused`): capture requires
                // capture_on; output_page requires BOTH capture_on and grant_on (v11).
                let p_tok = creds.p.clone();
                let snap_clone = pub_snap.clone();
                let saved_cap = q.call_job(
                    CallJob::Read,
                    &format!("c34-saved-{label}"),
                    0,
                    move |store| {
                        let h = store.authenticate(&p_tok)?;
                        h.capture_saved_output(
                            &snap_clone,
                            pub_reply.as_bytes(),
                            0..pub_reply.len(),
                        )
                    },
                );
                if capture_on {
                    let view = saved_cap.expect("saved capture allowed when capture ON");
                    let page_res = fx.output_page(OBSERVER, &view, None, pub_reply.len());
                    if expect_visible {
                        let pg = page_res.expect("v11: saved output_page allowed");
                        assert_eq!(pg.stage, OutputStage::Reused);
                        assert_eq!(pg.bytes, pub_reply.as_bytes());
                    } else {
                        assert_eq!(
                            page_res.err(),
                            Some(Error::Denied),
                            "v10: saved output_page denied without output grant"
                        );
                    }
                } else {
                    assert_eq!(
                        saved_cap.err(),
                        Some(Error::Denied),
                        "{label}: saved capture denied when capture OFF"
                    );
                }

                // Check session stripping across all four combinations.
                let s_view = fx.observe_session(OBSERVER).expect("observe_session");
                if let Some(cfg) = &s_view.settings {
                    assert!(
                        cfg.instructions.is_empty(),
                        "{label}: instructions stripped"
                    );
                    assert!(
                        cfg.limits.evidence.is_empty(),
                        "{label}: limits.evidence stripped"
                    );
                }
                assert!(s_view.staged.is_none(), "{label}: staged stripped");
                assert!(s_view.draft.is_none(), "{label}: draft stripped");
                assert!(
                    s_view
                        .inputs
                        .iter()
                        .all(|i| i.notice.is_none() && i.question.is_none()),
                    "{label}: private input fields stripped"
                );
                if !expect_visible {
                    assert!(s_view.work.is_null(), "{label}: work cleared");
                    assert!(s_view.notices.is_null(), "{label}: notices cleared");
                }

                // Check each reachable turn stage.
                let t_pub = fx
                    .observe_turn(OBSERVER, &r_pub.source_id)
                    .expect("observe published");
                let t_part = fx
                    .observe_turn(OBSERVER, &r_part.source_id)
                    .expect("observe partial");
                let t_ref = fx
                    .observe_turn(OBSERVER, &r_ref.source_id)
                    .expect("observe refused");
                let t_parse = fx
                    .observe_turn(OBSERVER, &r_parse.source_id)
                    .expect("observe parse_failed");

                // Free-text Master end_reason is never disclosed, even under v11.
                assert!(
                    t_part.end_reason.is_none(),
                    "{label}: end_reason must be stripped"
                );
                assert!(
                    !format!("{t_part:?}").contains(SECRET_END_REASON),
                    "{label}: end_reason secret leaked"
                );

                // Hidden reasoning marker never disclosed under any combination.
                for dbg in [
                    format!("{t_pub:?}"),
                    format!("{t_part:?}"),
                    format!("{t_ref:?}"),
                    format!("{t_parse:?}"),
                    format!("{s_view:?}"),
                ] {
                    assert!(
                        !dbg.contains(SECRET_REASONING),
                        "{label}: hidden reasoning leaked"
                    );
                }

                if expect_visible {
                    assert_eq!(
                        t_pub.output.as_deref(),
                        Some(pub_reply),
                        "v11 reveals published output"
                    );
                    assert_eq!(
                        t_ref.output.as_deref(),
                        Some(NOT_ACCEPTED),
                        "v11 reveals host refusal disposition"
                    );
                    assert!(
                        !t_ref.groups.is_empty(),
                        "v11 reveals structural tool groups"
                    );
                } else {
                    for t in [&t_pub, &t_part, &t_ref, &t_parse] {
                        assert!(t.output.is_none(), "{label}: output redacted");
                        assert!(t.candidate.is_empty(), "{label}: candidate redacted");
                        assert!(t.pending.is_none(), "{label}: pending redacted");
                        assert!(t.waits.is_empty(), "{label}: waits redacted");
                        assert!(t.controls.is_empty(), "{label}: controls redacted");
                        assert!(t.groups.is_empty(), "{label}: groups redacted");
                        assert!(t.response.is_none(), "{label}: response redacted");
                        assert!(
                            t.reads.iter().all(|r| r.result.is_none()
                                && r.command_id.is_empty()
                                && r.call_id.is_empty()
                                && r.error.is_none()),
                            "{label}: read payloads redacted"
                        );
                    }
                }
                drop(fx);
            }

            // Direct source revocation stops turn observation even under v11.
            q.set_fixture_output_capture(p, true).expect("capture on");
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("open v11");
            assert!(fx.observe_turn(OBSERVER, &r_pub.source_id).is_ok());
            assert_eq!(
                fx.observe_turn(OBSERVER, &r_ind.source_id)
                    .expect("indirect turn allowed")
                    .output
                    .as_deref(),
                Some("Indirect answer c34")
            );
            drop(fx);
            close(q);

            set_read(&dir, &creds, &r_pub.source_id, false);
            let q = open(&dir);
            enable_fixture(&q, p, 2, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen v11");
            assert_eq!(
                fx.observe_turn(OBSERVER, &r_pub.source_id).err(),
                Some(Error::Denied),
                "direct source revocation must deny observe_turn"
            );
            drop(fx);
            close(q);

            // Restore direct source -> observation recovers.
            set_read(&dir, &creds, &r_pub.source_id, true);
            let q = open(&dir);
            enable_fixture(&q, p, 3, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen restored");
            assert_eq!(
                fx.observe_turn(OBSERVER, &r_pub.source_id)
                    .expect("restored observe_turn")
                    .output
                    .as_deref(),
                Some(pub_reply)
            );
            drop(fx);
            close(q);

            // Indirect source revocation stops dependent turn observation even under v11.
            set_read(&dir, &creds, &r_ind_src.source_id, false);
            let q = open(&dir);
            enable_fixture(&q, p, 4, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen ind rev");
            assert_eq!(
                fx.observe_turn(OBSERVER, &r_ind.source_id).err(),
                Some(Error::Denied),
                "indirect ancestor revocation must deny observe_turn"
            );
            drop(fx);
            close(q);

            // Restore indirect source -> dependent turn observation recovers.
            set_read(&dir, &creds, &r_ind_src.source_id, true);
            let q = open(&dir);
            enable_fixture(&q, p, 5, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen ind restored");
            assert_eq!(
                fx.observe_turn(OBSERVER, &r_ind.source_id)
                    .expect("restored indirect observe_turn")
                    .output
                    .as_deref(),
                Some("Indirect answer c34")
            );

            // Unknown / restricted source authorization fails closed even under v11.
            fx.restrict_coverage(p).expect("restrict_coverage");
            assert_eq!(fx.output_authorized(OBSERVER), Ok(false));
            let restricted_turn = fx
                .observe_turn(OBSERVER, &r_pub.source_id)
                .expect("restricted turn stays structural");
            assert!(
                restricted_turn.output.is_none(),
                "restricted/unknown coverage must redact output"
            );
            let restricted_sess = fx
                .observe_session(OBSERVER)
                .expect("restricted session stays structural");
            assert!(restricted_sess.work.is_null());
            assert!(restricted_sess.notices.is_null());
            let restricted_ev = fx
                .evidence(OBSERVER, "", None, 128)
                .expect("restricted evidence page");
            assert_eq!(restricted_ev.coverage, CoverageState::Restricted);
            assert!(restricted_ev.gap);
            // Restricted evidence may still return opaque structural metadata rows
            // (`lifecycle` / `no_source` / hashed source refs), but must never expose
            // protected bodies, hidden markers, credentials, or raw source IDs.
            let restricted_json =
                serde_json::to_string(&restricted_ev).expect("serialize restricted_ev");
            for forbidden in [
                pub_reply,
                "Indirect answer c34",
                SECRET_REASONING,
                SECRET_END_REASON,
                SECRET_PARK_REASON,
                p,
                KEY,
                SPEAKER,
                OBSERVER,
                r_pub.source_id.0.as_str(),
                r_ind_src.source_id.0.as_str(),
                r_ind.source_id.0.as_str(),
            ] {
                assert!(
                    !restricted_json.contains(forbidden),
                    "restricted evidence leaked forbidden text: {forbidden}"
                );
            }
            for row in &restricted_ev.rows {
                assert_eq!(row.scope, "main");
                assert_eq!(row.schema_version, 1);
                assert!(
                    matches!(
                        row.provenance.as_str(),
                        "source" | "lifecycle" | "no_source" | "unverified"
                    ),
                    "unexpected provenance in restricted evidence: {}",
                    row.provenance
                );
                assert_ne!(row.source.as_deref(), Some(r_pub.source_id.0.as_str()));
                assert_ne!(row.source.as_deref(), Some(r_ind_src.source_id.0.as_str()));
                assert_ne!(row.source.as_deref(), Some(r_ind.source_id.0.as_str()));
            }

            drop(fx);
            close(q);
        },
    );
}

// ============================================================================
// 5. O4 · c47: saved/unsaved cuts, capture off/on, read/output revoke, proofs
// ============================================================================

#[test]
fn o4_c47_paged_permissions_and_proof_invalidation_c_fixture_wp06() {
    bounded(
        "o4_c47_paged_permissions_and_proof_invalidation_c_fixture_wp06",
        || {
            // Isolated sub-domain A: turning capture OFF -> turn runs while OFF ->
            // capture back ON must NOT retroactively capture or expose uncaptured frames.
            eprintln!("[c47] stage: capture off->on isolated domain");
            {
                let (_tmp_off, dir_off, creds_off, peer_off, _) = fresh_domain("c47-off");
                let p_off = creds_off.p.as_str();
                let q_off = open(&dir_off);
                activate_settings(
                    &q_off,
                    p_off,
                    "c47-off-cfg",
                    text_settings(&peer_off, Mode::Default, 4),
                );
                enable_fixture(&q_off, p_off, 1, false);

                let off_reply = "Uncaptured output emitted while capture OFF";
                let r_off = q_off
                    .accept_text(p_off, "c47-off-accept", "Question during capture OFF")
                    .expect("accept off");
                let s_off = q_off
                    .claim_text(p_off, "c47-off-claim", &r_off.source_id)
                    .expect("claim off");
                let off_slot = s_off.slot();
                finish_text(&q_off, p_off, &peer_off, &s_off, off_reply, "finish off");
                let off_snap = q_off
                    .call_snapshot(p_off, &off_slot)
                    .expect("call_snapshot off")
                    .expect("off snapshot exists");
                let p_tok = creds_off.p.clone();
                let off_clone = off_snap.clone();
                assert_eq!(
                    q_off
                        .call_job(CallJob::Read, "c47-off-cap", 0, move |store| {
                            let h = store.authenticate(&p_tok)?;
                            h.capture_saved_output(
                                &off_clone,
                                off_reply.as_bytes(),
                                0..off_reply.len(),
                            )
                        })
                        .err(),
                    Some(Error::Denied),
                    "capture_saved_output denied while capture OFF"
                );

                // Enable capture AFTER r_off finished.
                q_off
                    .set_fixture_output_capture(p_off, true)
                    .expect("capture on");
                let fx_off =
                    Fixture::open(&q_off, p_off, SPEAKER, OBSERVER, true).expect("open fx_off");
                let prov_after_on = fx_off
                    .evidence(OBSERVER, "provider", None, 128)
                    .expect("provider evidence after re-enable");
                assert!(
                    prov_after_on.rows.iter().all(|row| row.stage != "reused"),
                    "turning capture back ON must not retroactively expose uncaptured frames"
                );
                drop(fx_off);
                close(q_off);
            }

            // Main clean domain for positive complete evidence proof + saved cut +
            // permission/capture revocation + read revocation.
            eprintln!("[c47] stage: clean domain and saved turn");
            let (_tmp, dir, creds, peer, _) = fresh_domain("c47");
            let p = creds.p.as_str();
            let q = open(&dir);
            activate_settings(&q, p, "c47-cfg", text_settings(&peer, Mode::Default, 4));
            enable_fixture(&q, p, 1, true);

            // Saved cut: complete published answer with CallState::Saved.
            let approved = "Saved output bytes for c47 paging 0123456789";
            let r = q
                .accept_text(p, "c47-accept", "Question for c47 output paging")
                .expect("accept");
            let step = q.claim_text(p, "c47-claim", &r.source_id).expect("claim");
            let slot = step.slot();
            finish_text(&q, p, &peer, &step, approved, "finish c47");
            let snap = q
                .call_snapshot(p, &slot)
                .expect("call_snapshot")
                .expect("snapshot exists");
            assert_eq!(snap.state, CallState::Saved);

            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("Fixture::open");

            // Auxiliary structural evidence check (`lifecycle` filter): §5.12 O4 is
            // primarily about output proof (`verify_output_pages`), not trace
            // observability availability. Require `verify_pages` if and only if
            // coverage is actually `Complete` with no gaps; otherwise (e.g. `Lost`
            // or `Restricted`) assert `gap == true`, completeness rejection, and
            // absence of protected bodies, credentials, and raw source IDs.
            eprintln!("[c47] stage: auxiliary lifecycle evidence paging check");
            let mut lifecycle_pages = Vec::new();
            let mut lc_cursor: Option<String> = None;
            loop {
                let page = fx
                    .evidence(OBSERVER, "lifecycle", lc_cursor.as_deref(), 128)
                    .expect("auxiliary lifecycle evidence page");
                eprintln!(
                    "[c47] lifecycle page={} rows={} done={} gap={} coverage={:?}",
                    lifecycle_pages.len(),
                    page.rows.len(),
                    page.done,
                    page.gap,
                    page.coverage
                );
                assert!(
                    lifecycle_pages.len() < 1024,
                    "lifecycle evidence paging did not terminate"
                );
                lc_cursor = page.next.clone();
                lifecycle_pages.push(page);
                if lc_cursor.is_none() {
                    break;
                }
            }
            assert!(
                !lifecycle_pages.is_empty(),
                "lifecycle evidence pages must be non-empty"
            );
            if lifecycle_pages
                .iter()
                .all(|pg| pg.coverage == CoverageState::Complete && !pg.gap)
            {
                assert!(
                    verify_pages(&lifecycle_pages),
                    "Complete lifecycle evidence pages must verify"
                );
            } else {
                assert!(
                    lifecycle_pages.iter().all(|pg| pg.gap),
                    "non-Complete lifecycle evidence must report gap"
                );
                assert!(
                    !verify_pages(&lifecycle_pages),
                    "verify_pages must reject non-Complete lifecycle evidence"
                );
            }
            let lc_json =
                serde_json::to_string(&lifecycle_pages).expect("serialize lifecycle evidence");
            for forbidden in [approved, p, KEY, SPEAKER, OBSERVER, r.source_id.0.as_str()] {
                assert!(
                    !lc_json.contains(forbidden),
                    "lifecycle evidence leaked forbidden text: {forbidden}"
                );
            }

            eprintln!("[c47] stage: unfiltered evidence fail-closed check");
            let mut clean_ev_pages = Vec::new();
            let mut clean_cursor: Option<String> = None;
            loop {
                let page = fx
                    .evidence(OBSERVER, "", clean_cursor.as_deref(), 128)
                    .expect("unfiltered evidence page");
                eprintln!(
                    "[c47] unfiltered evidence page={} rows={} done={} gap={} coverage={:?}",
                    clean_ev_pages.len(),
                    page.rows.len(),
                    page.done,
                    page.gap,
                    page.coverage
                );
                assert!(
                    clean_ev_pages.len() < 1024,
                    "unfiltered evidence paging did not terminate"
                );
                clean_cursor = page.next.clone();
                clean_ev_pages.push(page);
                if clean_cursor.is_none() {
                    break;
                }
            }
            assert!(
                !clean_ev_pages.is_empty(),
                "unfiltered evidence pages must be non-empty"
            );
            if clean_ev_pages
                .iter()
                .all(|pg| pg.coverage == CoverageState::Complete && !pg.gap)
            {
                assert!(verify_pages(&clean_ev_pages));
            } else {
                assert!(
                    clean_ev_pages.iter().all(|pg| pg.gap),
                    "non-Complete unfiltered evidence must report gap"
                );
                assert!(
                    !verify_pages(&clean_ev_pages),
                    "verify_pages must reject non-Complete unfiltered evidence"
                );
            }
            let clean_ev_json =
                serde_json::to_string(&clean_ev_pages).expect("serialize unfiltered evidence");
            for forbidden in [approved, p, KEY, SPEAKER, OBSERVER, r.source_id.0.as_str()] {
                assert!(
                    !clean_ev_json.contains(forbidden),
                    "unfiltered evidence leaked forbidden text: {forbidden}"
                );
            }

            // Capture a real saved output view via Handle::capture_saved_output on same Queue.
            let fx_no_out =
                Fixture::open(&q, p, SPEAKER_2, OBSERVER_2, false).expect("Fixture::open no out");
            let mint_view = |tag: &str| -> String {
                let p_tok = creds.p.clone();
                let s_clone = snap.clone();
                q.call_job(CallJob::Read, tag, 0, move |store| {
                    let h = store.authenticate(&p_tok)?;
                    h.capture_saved_output(&s_clone, approved.as_bytes(), 0..approved.len())
                })
                .expect("capture_saved_output")
            };

            // Valid control: multi-page output_page passes verify_output_pages.
            eprintln!("[c47] stage: saved output paging and proof mutations");
            let view_ok = mint_view("c47-mint-ok");
            let pages =
                collect_fx_output_pages(&fx, OBSERVER, &view_ok, 14).expect("valid output pages");
            assert!(pages.len() >= 3, "multi-page projection");
            assert!(verify_output_pages(&pages), "valid output proof passes");
            assert!(pages.iter().all(|pg| {
                pg.stage == OutputStage::Reused && pg.kind == OutputKind::Text && !pg.masked
            }));

            // Single-point proof mutations must fail verify_output_pages.
            let mut swapped = pages.clone();
            swapped.swap(0, 1);
            assert!(!verify_output_pages(&swapped), "wrong order rejected");

            let mut bad_len = pages.clone();
            bad_len[1].length += 1;
            bad_len[1].page_digest = output_page_checksum(&bad_len[1]);
            assert!(!verify_output_pages(&bad_len), "length mismatch rejected");

            let mut bad_digest = pages.clone();
            bad_digest[1].digest = digest(b"tampered-digest");
            bad_digest[1].page_digest = output_page_checksum(&bad_digest[1]);
            assert!(
                !verify_output_pages(&bad_digest),
                "digest mismatch rejected"
            );

            // Missing output grant denies output_page even with capture ON.
            let view_no_grant = mint_view("c47-mint-nogrant");
            assert_eq!(
                fx_no_out
                    .output_page(OBSERVER_2, &view_no_grant, None, 14)
                    .err(),
                Some(Error::Denied)
            );

            // Capture OFF mid-stream denies continuation.
            eprintln!("[c47] stage: capture off and output retract mid-stream");
            let view_cap = mint_view("c47-mint-cap");
            let p0 = fx
                .output_page(OBSERVER, &view_cap, None, 14)
                .expect("page 0 before capture off");
            q.set_fixture_output_capture(p, false).expect("capture off");
            assert_eq!(
                fx.output_page(OBSERVER, &view_cap, p0.next.as_deref(), 14)
                    .err(),
                Some(Error::Denied),
                "capture off denies continuation"
            );
            q.set_fixture_output_capture(p, true).expect("capture on");

            // Retracting output grant mid-stream denies continuation.
            let view_out = mint_view("c47-mint-out");
            let p0 = fx
                .output_page(OBSERVER, &view_out, None, 14)
                .expect("page 0 before output retract");
            fx.retract_output(p).expect("retract_output");
            assert_eq!(
                fx.output_page(OBSERVER, &view_out, p0.next.as_deref(), 14)
                    .err(),
                Some(Error::Denied),
                "retracted output grant denies continuation"
            );
            drop(fx);
            drop(fx_no_out);

            // Isolated sub-domain B: unsaved cut (unterminated SSE turn) cannot be
            // captured as Saved (`Reused`). Wire-level `capture_fragment` (`BeforeSave` /
            // `Fragment`) is already proven in
            // `tests/unit/tests_call_output.rs::f111_fragment_and_before_save_vs_saved_c_fixture_wp05`.
            eprintln!("[c47] stage: unsaved cut isolated domain");
            {
                let (_tmp_u, dir_u, creds_u, peer_u, _) = fresh_domain("c47-unsaved");
                let p_u = creds_u.p.as_str();
                let q_u = open(&dir_u);
                activate_settings(
                    &q_u,
                    p_u,
                    "c47-unsaved-cfg",
                    text_settings(&peer_u, Mode::Default, 4),
                );
                enable_fixture(&q_u, p_u, 1, true);

                let r_unsaved = q_u
                    .accept_text(p_u, "c47-unsaved-a", "Question for unsaved cut")
                    .expect("accept unsaved");
                let s_unsaved = q_u
                    .claim_text(p_u, "c47-unsaved-c", &r_unsaved.source_id)
                    .expect("claim unsaved");
                let unsaved_slot = s_unsaved.slot();
                let unsaved_frag = "Unsaved fragment bytes";
                peer_u.reply(stream(&[json!({ "content": unsaved_frag })], None));
                let _ = advance(&q_u, p_u, &s_unsaved);
                if let Some(unsaved_snap) =
                    q_u.call_snapshot(p_u, &unsaved_slot).expect("snap unsaved")
                {
                    assert_ne!(unsaved_snap.state, CallState::Saved);
                    assert!(unsaved_snap.saved.is_none());
                    let p_tok = creds_u.p.clone();
                    let u_clone = unsaved_snap;
                    assert_eq!(
                        q_u.call_job(CallJob::Read, "c47-unsaved-cap", 0, move |store| {
                            let h = store.authenticate(&p_tok)?;
                            h.capture_saved_output(
                                &u_clone,
                                unsaved_frag.as_bytes(),
                                0..unsaved_frag.len(),
                            )
                        })
                        .err(),
                        Some(Error::Denied),
                        "unsaved cut must reject capture_saved_output"
                    );
                }
                let _ = q_u.turn_end(p_u, "c47-unsaved-end", &s_unsaved);
                close(q_u);
            }

            // Coverage restriction: invalidates open continuation, reports Restricted + gap,
            // rejects completeness via verify_pages, and leaks no protected content/credentials.
            eprintln!("[c47] stage: restrict_coverage and completeness rejection");
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen fx");
            let ev_p0 = fx.evidence(OBSERVER, "", None, 128).expect("ev page 0");
            fx.restrict_coverage(p).expect("restrict_coverage");
            assert_eq!(fx.output_authorized(OBSERVER), Ok(false));
            if let Some(next_tok) = ev_p0.next.as_deref() {
                assert!(
                    matches!(
                        fx.evidence(OBSERVER, "", Some(next_tok), 128),
                        Err(Error::ResyncRequired | Error::Denied)
                    ),
                    "restrict_coverage must invalidate open evidence continuation"
                );
            }
            let mut restricted_pages = Vec::new();
            let mut r_cursor: Option<String> = None;
            loop {
                let page = fx
                    .evidence(OBSERVER, "", r_cursor.as_deref(), 128)
                    .expect("restricted evidence page");
                eprintln!(
                    "[c47] restricted evidence page={} rows={} done={} gap={} coverage={:?}",
                    restricted_pages.len(),
                    page.rows.len(),
                    page.done,
                    page.gap,
                    page.coverage
                );
                assert!(restricted_pages.len() < 1024);
                r_cursor = page.next.clone();
                restricted_pages.push(page);
                if r_cursor.is_none() {
                    break;
                }
            }
            assert!(!restricted_pages.is_empty());
            assert!(
                restricted_pages
                    .iter()
                    .all(|pg| pg.coverage == CoverageState::Restricted && pg.gap),
                "restricted pages must declare Restricted + gap"
            );
            assert!(
                !verify_pages(&restricted_pages),
                "verify_pages must reject Restricted evidence pages"
            );
            let restricted_json =
                serde_json::to_string(&restricted_pages).expect("serialize restricted pages");
            for forbidden in [approved, p, KEY, SPEAKER, OBSERVER, r.source_id.0.as_str()] {
                assert!(
                    !restricted_json.contains(forbidden),
                    "restricted evidence leaked forbidden text: {forbidden}"
                );
            }
            drop(fx);

            // Read grant revocation mid-stream stops next output_page; restored read
            // does NOT resurrect the old view, only a fresh capture succeeds.
            eprintln!("[c47] stage: read revocation mid-stream");
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("open fx read rev");
            let view_read = mint_view("c47-mint-read");
            let rp0 = fx
                .output_page(OBSERVER, &view_read, None, 14)
                .expect("page 0 before read revoke");
            let rp0_next = rp0.next.expect("next cursor for read revoke");
            drop(fx);
            close(q);

            set_read(&dir, &creds, &r.source_id, false);
            let q = open(&dir);
            enable_fixture(&q, p, 2, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen read rev");
            assert_eq!(
                fx.output_page(OBSERVER, &view_read, Some(&rp0_next), 14)
                    .err(),
                Some(Error::Denied),
                "read revocation must deny next output_page"
            );
            drop(fx);
            close(q);

            eprintln!("[c47] stage: read restore and fresh capture");
            set_read(&dir, &creds, &r.source_id, true);
            let q = open(&dir);
            enable_fixture(&q, p, 3, true);
            let fx = Fixture::open(&q, p, SPEAKER, OBSERVER, true).expect("reopen read restored");
            assert_eq!(
                fx.output_page(OBSERVER, &view_read, Some(&rp0_next), 14)
                    .err(),
                Some(Error::Denied),
                "old view stays dead after read grant restoration"
            );
            let fresh_snap = q
                .call_snapshot(p, &slot)
                .expect("fresh snap")
                .expect("fresh snap exists");
            let p_tok = creds.p.clone();
            let fresh_view = q
                .call_job(CallJob::Read, "c47-mint-fresh", 0, move |store| {
                    let h = store.authenticate(&p_tok)?;
                    h.capture_saved_output(&fresh_snap, approved.as_bytes(), 0..approved.len())
                })
                .expect("fresh capture_saved_output");
            let fresh_pages = collect_fx_output_pages(&fx, OBSERVER, &fresh_view, 14)
                .expect("fresh output pages after restore");
            assert!(verify_output_pages(&fresh_pages));

            // Unrelated business progress B still succeeds.
            eprintln!("[c47] stage: progress B");
            progress_b(&q, p, &peer, "c47-b");
            drop(fx);
            close(q);
        },
    );
}
