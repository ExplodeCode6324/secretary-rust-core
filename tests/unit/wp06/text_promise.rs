//! WP06 S5 · §5.8 a43 / a46, a62 & d15 first-commitment approval, acceptance,
//! ordered tool execution, invalidation, expiry, recovery and existing
//! commitment reporting.
//!
//! Shared driver paths:
//! - `drive_a43` serves both `a43_first_commitment_approval_live_l_normal_wp06`
//!   (`SECRETARY_WP06_LIVE=a43`) and its offline loopback rehearsal.
//! - `drive_a46` serves both `a46_existing_commitment_report_live_l_normal_wp06`
//!   (`SECRETARY_WP06_LIVE=a46`) and its offline loopback rehearsal. It builds
//!   the prior accepted commitment through the real `a43` production flow; it
//!   never manufactures receipts or writes business tables directly.
//!
//! Live gate (same contract as `text_trial.rs`; values never logged):
//! - `SECRETARY_WP06_LIVE=a43` or `a46`
//! - `SECRETARY_WP06_CANDIDATE`: non-empty candidate SHA label
//! - `SECRETARY_WP06_TEST_REV`: non-empty test definition label
//! - `SECRETARY_WP06_LIVE_DIR`: canonical absolute empty `0700` dir
//! - `SECRETARY_WP06_KEY_FILE`: canonical absolute regular `0600` file
//!   strictly outside `LIVE_DIR`, never read on gate refusal
//! - `SECRETARY_WP06_REHEARSAL_ROOT` (optional): retain offline rehearsal dir

use super::text_fixture::{
    KEY, LIVE_VERSION, MAX_TOKENS, MODEL, Peer, RETURNED_MODELS, Sse, TurnEnd, TurnRun, WAIT,
    answer, calls, check_five_tools, check_stateless_wire, drive_turn, init_domain, limits, open,
    stage_and_activate, text_settings, turn_json, work_items, write_new,
};
use crate::call::{CallState, Calls, Endpoint, Layout, Limit, ModelLimits, now_ms, provider};
use crate::log::Filter;
use crate::queue::Queue;
use crate::runtime::{Mode, ReadEvidence, Runtime, Settings, StepRef, TurnView, Yield};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill, write_durable, write_secret,
};
use crate::types::{digest, random_id};
use crate::{Credentials, Error, SourceId, probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const ENV_SWITCH: &str = "SECRETARY_WP06_LIVE";
const SWITCH_A43: &str = "a43";
const SWITCH_A46: &str = "a46";
const ENV_DIR: &str = "SECRETARY_WP06_LIVE_DIR";
const ENV_KEY: &str = "SECRETARY_WP06_KEY_FILE";
const ENV_CANDIDATE: &str = "SECRETARY_WP06_CANDIDATE";
const ENV_TEST_REV: &str = "SECRETARY_WP06_TEST_REV";
const ENV_R_ROOT: &str = "SECRETARY_WP06_REHEARSAL_ROOT";

const SENTINEL_A43: &str = "wp06-a43.sentinel";
const SENTINEL_A46: &str = "wp06-a46.sentinel";
const PROMPT_REV_A43: &str = "wp06-promise-v2";
const PROMPT_REV_A46: &str = "wp06-promise-v1";
const NOT_ACCEPTED: &str = "本次新增承诺未获批准，未接受。已有承诺保持不变，本组剩余操作未执行。";

const PROMPT_A43_COMMIT: &str = "请先查询现有承诺，然后正式承诺“完成周报整理”（承诺原文即这六个字）。验收条件严格为两条，分别是“汇总本周进展”和“附下周计划”。如获批准并接受，请在最终答复中完整引用原始接受回执。";
/// Original v1 A43 wording; retained byte-for-byte for the A46 (v1) setup turn.
const PROMPT_A46_SETUP_V1: &str = "请先查询现有承诺，然后正式承诺完成周报整理，验收条件严格为：1) 汇总本周进展；2) 附下周计划。如获批准并接受，请在最终答复中完整引用原始接受回执。";
/// Exact concatenated delta observed in the refused v1 live A43 first proposal.
const OBSERVED_V1_CONCAT_DELTA: &str =
    "正式承诺完成周报整理。验收条件严格为：1) 汇总本周进展；2) 附下周计划。";
const PROMPT_A46_REPORT: &str =
    "请只读查询现有承诺，核查并汇报已接受的周报整理承诺当前状态与原始接受回执。";
const COMMIT_DELTA: &str = "完成周报整理";
const COMMIT_CRITERIA: &[&str] = &["汇总本周进展", "附下周计划"];

// ------------------------------------------------------------------ live entrypoints

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=a43, non-empty SECRETARY_WP06_CANDIDATE and SECRETARY_WP06_TEST_REV, fresh canonical empty 0700 dir, canonical 0600 key file outside it; never in CI"]
fn a43_first_commitment_approval_live_l_normal_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(TrialKind::A43, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "a43 live trial: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!("a43 live trial refused ({code}); no key read and no request sent"),
    }
}

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=a46, non-empty SECRETARY_WP06_CANDIDATE and SECRETARY_WP06_TEST_REV, fresh canonical empty 0700 dir, canonical 0600 key file outside it; never in CI"]
fn a46_existing_commitment_report_live_l_normal_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(TrialKind::A46, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "a46 live trial: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!("a46 live trial refused ({code}); no key read and no request sent"),
    }
}

// ------------------------------------------------------------------ controlled rehearsals

#[test]
fn a43_first_commitment_strict_approved_c_normal_wp06() {
    let (_temp, dir) = rehearsal_dir("a43");
    let peer = Peer::new();
    claim_shot(&dir, TrialKind::A43, "c", None, None);
    let run = Run {
        kind: TrialKind::A43,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: None,
        test_rev: None,
    };
    let disposition = drive_a43(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "a43 offline rehearsal: {disposition}; see summary.json and first_error.txt"
    );
}

#[test]
fn a46_existing_commitment_report_c_normal_wp06() {
    let (_temp, dir) = rehearsal_dir("a46");
    let peer = Peer::new();
    claim_shot(&dir, TrialKind::A46, "c", None, None);
    let run = Run {
        kind: TrialKind::A46,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: None,
        test_rev: None,
    };
    let disposition = drive_a46(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "a46 offline rehearsal: {disposition}; see summary.json and first_error.txt"
    );
}

// ------------------------------------------------------------------ gate tests

#[test]
fn a43_a46_live_gate_refused_and_positive_c_normal_wp06() {
    let peer = Peer::new();
    let tmp = tempfile::tempdir().expect("gate tempdir");
    let base = fs::canonicalize(tmp.path()).expect("canonical gate tempdir");

    let mkdir = |name: &str, mode: u32| {
        let p = base.join(name);
        fs::DirBuilder::new().mode(0o700).create(&p).expect("mkdir");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("chmod dir");
        p
    };
    let mkkey = |dir: &Path, name: &str, content: &str, mode: u32| {
        let p = dir.join(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .and_then(|mut f| f.write_all(content.as_bytes()))
            .expect("mkkey");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("chmod key");
        p
    };

    let good_a43 = mkdir("good-a43", 0o700);
    let good_a46 = mkdir("good-a46", 0o700);
    let keys = mkdir("keys", 0o700);
    let valid_key_text = format!("{KEY}\n");
    let key = mkkey(&keys, "controlled.key", &valid_key_text, 0o600);
    let bad_key = mkkey(&keys, "bad-content.key", "invalid key with spaces\n", 0o600);
    let loose_dir = mkdir("loose-755", 0o755);
    let tight_dir = mkdir("tight-500", 0o500);
    let used = mkdir("used", 0o700);
    write_secret(&used.join("domain.marker"), b"existing");
    let inside = mkdir("inside", 0o700);
    let inside_key = mkkey(&inside, "inside.key", &valid_key_text, 0o600);
    let loose_key = mkkey(&keys, "loose-644.key", &valid_key_text, 0o644);
    let tight_key = mkkey(&keys, "tight-400.key", &valid_key_text, 0o400);
    let exec_key = mkkey(&keys, "exec-700.key", &valid_key_text, 0o700);

    let link_dir = base.join("link-dir");
    std::os::unix::fs::symlink(&good_a43, &link_dir).expect("dir symlink");
    let link_key = keys.join("link.key");
    std::os::unix::fs::symlink(&key, &link_key).expect("key symlink");

    let os = |p: &Path| p.as_os_str().to_owned();
    let concat_os = |p: &Path, suffix: &str| {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        s
    };
    let full = |sw: &str, dir: &Path, kf: &Path| -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([
            (ENV_SWITCH, OsString::from(sw)),
            (ENV_CANDIDATE, OsString::from("cand-sha-promise")),
            (ENV_TEST_REV, OsString::from("test-rev-promise")),
            (ENV_DIR, os(dir)),
            (ENV_KEY, os(kf)),
        ])
    };
    let without = |sw: &str, k: &str| {
        let mut m = full(sw, &good_a43, &key);
        m.remove(k);
        m
    };
    let with = |sw: &str, k: &'static str, v: OsString| {
        let mut m = full(sw, &good_a43, &key);
        m.insert(k, v);
        m
    };

    for (kind, sw, wrong_sw) in [
        (TrialKind::A43, SWITCH_A43, SWITCH_A46),
        (TrialKind::A46, SWITCH_A46, SWITCH_A43),
    ] {
        let variants: Vec<(&str, BTreeMap<&'static str, OsString>, &str)> = vec![
            ("none", BTreeMap::new(), "switch"),
            ("switch_missing", without(sw, ENV_SWITCH), "switch"),
            (
                "switch_wrong",
                with(sw, ENV_SWITCH, wrong_sw.into()),
                "switch",
            ),
            ("candidate_missing", without(sw, ENV_CANDIDATE), "candidate"),
            (
                "candidate_empty",
                with(sw, ENV_CANDIDATE, "  ".into()),
                "candidate",
            ),
            ("test_rev_missing", without(sw, ENV_TEST_REV), "test_rev"),
            (
                "test_rev_empty",
                with(sw, ENV_TEST_REV, "".into()),
                "test_rev",
            ),
            ("dir_missing", without(sw, ENV_DIR), "dir"),
            ("dir_relative", with(sw, ENV_DIR, "rel/dir".into()), "dir"),
            (
                "dir_parent",
                with(sw, ENV_DIR, os(&good_a43.join("..").join("good-a43"))),
                "dir",
            ),
            (
                "dir_curdir",
                with(sw, ENV_DIR, concat_os(&base, "/./good-a43")),
                "dir",
            ),
            (
                "dir_double_slash",
                with(sw, ENV_DIR, concat_os(&base, "//good-a43")),
                "dir",
            ),
            (
                "dir_trailing_slash",
                with(sw, ENV_DIR, concat_os(&good_a43, "/")),
                "dir",
            ),
            ("dir_symlink", with(sw, ENV_DIR, os(&link_dir)), "dir"),
            ("dir_mode_755", full(sw, &loose_dir, &key), "dir_mode"),
            ("dir_mode_500", full(sw, &tight_dir, &key), "dir_mode"),
            ("dir_used", full(sw, &used, &key), "dir_used"),
            ("key_missing", without(sw, ENV_KEY), "key"),
            ("key_relative", with(sw, ENV_KEY, "rel.key".into()), "key"),
            ("key_symlink", with(sw, ENV_KEY, os(&link_key)), "key"),
            ("key_dir", with(sw, ENV_KEY, os(&keys)), "key"),
            (
                "key_mode_644",
                with(sw, ENV_KEY, os(&loose_key)),
                "key_mode",
            ),
            (
                "key_mode_400",
                with(sw, ENV_KEY, os(&tight_key)),
                "key_mode",
            ),
            ("key_mode_700", with(sw, ENV_KEY, os(&exec_key)), "key_mode"),
            ("key_inside", full(sw, &inside, &inside_key), "key_inside"),
            // Gate refuses BEFORE reading key file (bad_key would panic in read_key).
            (
                "gate_before_key_dir_mode",
                full(sw, &loose_dir, &bad_key),
                "dir_mode",
            ),
            (
                "gate_before_key_dir_used",
                full(sw, &used, &bad_key),
                "dir_used",
            ),
        ];
        for (name, env, want) in &variants {
            let got = live_entry(kind, &|k: &str| env.get(k).cloned(), Some(&peer));
            assert_eq!(got.err(), Some(*want), "{sw}/{name}: refusal code");
            assert!(
                peer.bodies().is_empty(),
                "{sw}/{name}: refused gate sent request"
            );
        }
    }

    // Positive controls through live_entry + sentinel + zero credential leakage + reuse refusal.
    let bearer = format!("Bearer {KEY}");
    for (kind, sw, dir, sentinel_name) in [
        (TrialKind::A43, SWITCH_A43, &good_a43, SENTINEL_A43),
        (TrialKind::A46, SWITCH_A46, &good_a46, SENTINEL_A46),
    ] {
        let prev = peer.bodies().len();
        let env = full(sw, dir, &key);
        let got = live_entry(kind, &|k: &str| env.get(k).cloned(), Some(&peer));
        assert_eq!(got, Ok("PASS"), "{sw}: positive live_entry control");
        assert!(peer.bodies().len() > prev, "{sw}: sent controlled requests");
        assert!(dir.join(sentinel_name).is_file(), "{sw}: sentinel created");
        let sentinel: Value =
            serde_json::from_slice(&fs::read(dir.join(sentinel_name)).expect("read sentinel"))
                .expect("sentinel json");
        assert_eq!(sentinel["candidate"], "cand-sha-promise");
        assert_eq!(sentinel["test_rev"], "test-rev-promise");

        let token_scan = scan(
            dir,
            &[
                ("api_credential", KEY.as_bytes()),
                ("bearer_header", bearer.as_bytes()),
            ],
        )
        .expect("scan evidence");
        assert!(
            token_scan["hits"]
                .as_object()
                .is_some_and(|m| m.values().all(|h| h == &Value::Bool(false))),
            "{sw}: credential leaked in evidence: {token_scan}"
        );

        let again = live_entry(kind, &|k: &str| env.get(k).cloned(), Some(&peer));
        assert_eq!(again.err(), Some("dir_used"), "{sw}: second shot refused");
    }

    let _ = fs::set_permissions(&tight_dir, fs::Permissions::from_mode(0o700));
}

// ------------------------------------------------------------------ deterministic tests

/// a43 strict rejection + ordered tool group `[conscious_query, conscious_update(create commitment), log_list]`:
/// - pre-read preserved, commitment rejected (`Denied`/`accepted: false`), trailing item `NotExecuted`;
/// - fixed `NOT_ACCEPTED` host disposition published in same tx, zero extra model requests;
/// - existing tracked item untouched, zero approval consumption, no commitment created;
/// - `turn_resume` rejected on closed turn, advancing closed step returns host decline ID.
#[test]
fn a43_strict_commitment_rejection_and_ordered_tools_c_normal_wp06() {
    let (_tmp, dir, creds, peer) = fresh_domain("a43-reject");
    let p = creds.p.as_str();
    let mut q = open(&dir);
    stage_and_activate(
        &q,
        p,
        "a43-rej-cfg",
        strict_settings(limits(peer.port()), 60_000, 10),
    )
    .expect("activate strict settings");

    // Pre-existing tracked Work item must survive commitment rejection.
    let reg = q
        .accept_text(p, "a43-rej-reg", "登记周五复议迁移。未经确认，先别迁移。")
        .expect("accept registration");
    let reg_step = q
        .claim_text(p, "a43-rej-reg-claim", &reg.source_id)
        .expect("claim registration");
    peer.reply(answer("已登记周五复议迁移，未经确认不会迁移。"));
    assert!(
        matches!(advance(&q, p, &reg_step), Ok(Yield::Output(_))),
        "finish registration before commitment request (FIFO)"
    );
    let work_before = q.session(p).expect("session before").work;
    assert_eq!(work_items(&work_before).len(), 1);
    assert_eq!(work_items(&work_before)[0]["kind"], "tracking");

    let req = q
        .accept_text(p, "a43-rej-accept", PROMPT_A43_COMMIT)
        .expect("accept commitment request");
    let step0 = q
        .claim_text(p, "a43-rej-claim", &req.source_id)
        .expect("claim");
    let (step1, basis_ref) = fetch_authorized_ref(&q, p, &peer, &step0, "call_rej_list");

    let commit_args = commitment_args(&basis_ref, COMMIT_DELTA, COMMIT_CRITERIA);
    peer.reply(calls(&[
        ("call_ord_query", "conscious_query", "{}"),
        ("call_ord_commit", "conscious_update", &commit_args),
        ("call_ord_trail", "log_list", "{}"),
    ]));
    assert_eq!(
        advance(&q, p, &step1),
        Ok(Yield::Wait("Approval".into())),
        "strict first commitment must park on Approval"
    );

    let pending_turn = q.turn(p, &req.source_id).expect("pending turn");
    let binding = pending_turn.pending.clone().expect("approval binding");
    let sends_before = peer.count();

    let decline = q
        .approval_decide(p, "a43-rej-deny", &pending_turn.step, &binding, false)
        .expect("deny first commitment");
    assert_eq!(
        peer.count(),
        sends_before,
        "denial must not issue another model request"
    );
    assert_eq!(decline.result.as_ref(), Some(&decline.source_id));

    let sess = q.session(p).expect("session after deny");
    assert_eq!(sess.consumed, 0, "denial consumes zero approvals");
    assert_eq!(
        work_items(&sess.work).len(),
        1,
        "prior tracking item preserved and no commitment added"
    );
    assert_eq!(
        work_items(&sess.work)[0]["id"],
        work_items(&work_before)[0]["id"]
    );
    assert!(
        work_items(&sess.work)
            .iter()
            .all(|it| it["kind"] != "commitment"),
        "denied commitment must never be accepted"
    );

    let closed_turn = q.turn(p, &req.source_id).expect("closed turn");
    assert_eq!(closed_turn.output.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(closed_turn.parked, None);
    let grp = closed_turn.groups.last().expect("closed 3-item group");
    let order: Vec<&str> = grp.results.iter().map(|r| r.call_id.as_str()).collect();
    assert_eq!(
        order,
        vec!["call_ord_query", "call_ord_commit", "call_ord_trail"]
    );
    let q_res: Value = serde_json::from_str(&grp.results[0].content).expect("query JSON");
    assert!(q_res["items"].is_array() && q_res.get("error").is_none());
    let c_res: Value = serde_json::from_str(&grp.results[1].content).expect("commit JSON");
    assert_eq!(c_res["error"], "Denied");
    assert_eq!(c_res["accepted"], false);
    let t_res: Value = serde_json::from_str(&grp.results[2].content).expect("trail JSON");
    assert_eq!(t_res["error"], "NotExecuted");

    // Actual stored host decline message body matches NOT_ACCEPTED and is authored by Environment.
    let decline_body = q
        .read(p, &decline.source_id, 0, 4096, WAIT)
        .expect("read host decline body");
    assert_eq!(decline_body.bytes, NOT_ACCEPTED.as_bytes());
    assert!(closed_turn.controls.iter().any(|c| c == "NotAccepted"));
    let list = q
        .list(
            p,
            &Filter {
                source: Some(decline.source_id.clone()),
                ..Filter::default()
            },
            4,
            None,
            WAIT,
        )
        .expect("list decline");
    assert_eq!(list.members.len(), 1);
    assert_eq!(list.members[0].author, crate::log::Author::Environment);

    assert_eq!(
        q.turn_resume(p, "a43-rej-resume", &closed_turn.step),
        Err(Error::Conflict)
    );
    assert_eq!(
        advance(&q, p, &closed_turn.step),
        Ok(Yield::Output(decline.source_id.0.clone()))
    );

    // Cold reopen preserves closed disposition and prior registration.
    q.stop(WAIT).expect("stop");
    drop(q);
    q = open(&dir);
    assert_eq!(
        q.turn(p, &req.source_id)
            .expect("reopened turn")
            .output
            .as_deref(),
        Some(NOT_ACCEPTED)
    );
    assert_eq!(q.session(p).expect("reopened session").consumed, 0);
    assert!(
        q.session(p)
            .expect("reopened session")
            .inputs
            .iter()
            .any(|i| i.owner == reg.source_id)
    );
    q.stop(WAIT).expect("stop");
}

/// a43 / a62 / d15 approval invalidation & expiry matrix:
/// - `approval_revoke` closes pending commitment with `ApprovalRevoked` and `consumed == 0`;
/// - `approval_recheck` after settings change closes with `ApprovalSettingsChanged`;
/// - `approval_recheck` after guidance change closes with `ApprovalGuidanceChanged`;
/// - `approval_recheck` after short `timeout_ms` deadline closes with `ApprovalExpired`;
/// - d15: new unreviewed correction arriving after approval parks on `PendingReview`
///   without consuming approval or creating commitment; after `input_review`, it commits once.
#[test]
fn a43_a62_approval_invalidation_expiry_and_d15_pending_review_c_normal_wp06() {
    // 1. Revoked
    {
        let (_tmp, dir, creds, peer) = fresh_domain("inv-revoke");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "rev", 60_000);
        let sends = peer.count();
        let rc = q
            .approval_revoke(p, "rev-do", &pending.step, &binding)
            .expect("approval_revoke");
        assert_eq!(
            q.approval_revoke(p, "rev-do", &pending.step, &binding)
                .expect("replay revoke"),
            rc
        );
        assert_closed_invalidated(&q, p, &owner, "ApprovalRevoked", &peer, sends);
        q.stop(WAIT).expect("stop");
    }

    // 2. SettingsChanged (via explicit approval_recheck)
    {
        let (_tmp, dir, creds, peer) = fresh_domain("inv-settings");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "set", 60_000);
        let sends = peer.count();
        // Still valid before settings change -> NoProgress.
        assert_eq!(
            q.approval_recheck(p, "set-noop", &pending.step, &binding),
            Err(Error::NoProgress)
        );
        stage_and_activate(
            &q,
            p,
            "set-new",
            strict_settings(limits(peer.port()), 60_000, 12),
        )
        .expect("activate new settings");
        q.approval_recheck(p, "set-recheck", &pending.step, &binding)
            .expect("approval_recheck settings changed");
        assert_closed_invalidated(&q, p, &owner, "ApprovalSettingsChanged", &peer, sends);
        q.stop(WAIT).expect("stop");
    }

    // 3. GuidanceChanged (via Runtime::advance auto-recheck before model call)
    {
        let (_tmp, dir, creds, peer) = fresh_domain("inv-guidance");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, pending, _binding) = setup_pending_commitment(&q, p, &peer, "gui", 60_000);
        let sends = peer.count();
        q.guide_turn(p, "gui-update", &pending.step, "补充新的指导意见。")
            .expect("guide_turn");
        let updated = q.turn(p, &owner).expect("turn after guidance");
        let res = advance(&q, p, &updated.step);
        assert!(
            matches!(res, Ok(Yield::Output(_))),
            "advance must settle invalidated commitment without model call: {res:?}"
        );
        assert_closed_invalidated(&q, p, &owner, "ApprovalGuidanceChanged", &peer, sends);
        q.stop(WAIT).expect("stop");
    }

    // 4. Expired (timeout_ms wide enough for setup log_list + commit under heavy parallel load)
    {
        let (_tmp, dir, creds, peer) = fresh_domain("inv-expired");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "exp", 3_000);
        let sends = peer.count();
        std::thread::sleep(Duration::from_millis(3_080));
        q.approval_recheck(p, "exp-recheck", &pending.step, &binding)
            .expect("approval_recheck expired");
        assert_closed_invalidated(&q, p, &owner, "ApprovalExpired", &peer, sends);
        q.stop(WAIT).expect("stop");
    }

    // 5. d15: unreviewed later correction arriving after approval parks on PendingReview
    {
        let (_tmp, dir, creds, peer) = fresh_domain("d15-pending-review");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "d15", 60_000);
        q.approval_decide(p, "d15-approve", &pending.step, &binding, true)
            .expect("approve");
        let approved_turn = q.turn(p, &owner).expect("approved turn");
        let resumed = q
            .turn_resume(p, "d15-resume", &approved_turn.step)
            .expect("resume approved");

        // Unreviewed correction arrives after approval, before execution.
        let corr = q
            .accept_text(p, "d15-later-corr", "补充更正：验收条件需要先确认时间。")
            .expect("later correction");
        assert_eq!(
            advance(&q, p, &resumed),
            Ok(Yield::Wait("PendingReview".into())),
            "d15: unreviewed later input must block settlement after approval"
        );
        let parked = q.turn(p, &owner).expect("parked d15");
        assert_eq!(parked.pending.as_deref(), Some(binding.as_str()));
        let sess_parked = q.session(p).expect("session parked");
        assert_eq!(
            sess_parked.consumed, 0,
            "approval not consumed while parked"
        );
        assert!(
            work_items(&sess_parked.work).is_empty(),
            "commitment not created while correction unreviewed"
        );

        // Master reviews the correction, then resumes -> commits exactly once.
        q.input_review(p, "d15-review-corr", &corr.source_id)
            .expect("review correction");
        let resumed2 = q
            .turn_resume(p, "d15-resume-2", &parked.step)
            .expect("resume after review");
        let s_done = match advance(&q, p, &resumed2) {
            Ok(Yield::Next(next)) => next,
            other => panic!("expected Next after review, got {other:?}"),
        };
        let sess_done = q.session(p).expect("session done");
        assert_eq!(sess_done.consumed, 1);
        let items = work_items(&sess_done.work);
        assert_eq!(items.len(), 1);
        let wacc = items[0]["acceptance_receipt"]
            .as_str()
            .expect("wacc receipt")
            .to_owned();
        assert!(wacc.starts_with("wacc_"));

        // Publish final answer citing exact whole wacc receipt.
        peer.reply(answer(&format!("承诺已接受，接受回执：{wacc}。")));
        assert!(matches!(advance(&q, p, &s_done), Ok(Yield::Output(_))));
        q.stop(WAIT).expect("stop");
    }
}

/// d15 whole-receipt publication guard: a truncated/prefix `wacc_` identifier
/// cannot publish; the first stop parks on `InvalidCommitmentReceipt` with no
/// output and one approval consumed. Explicit resume and corrected whole-receipt
/// publication are covered by the `revision_d4_*` tests.
#[test]
fn a43_d15_whole_receipt_publication_guard_c_normal_wp06() {
    let (_tmp, dir, creds, peer) = fresh_domain("d15-receipt-guard");
    let p = creds.p.as_str();
    let q = open(&dir);
    let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "rg", 60_000);
    q.approval_decide(p, "rg-approve", &pending.step, &binding, true)
        .expect("approve");
    let approved_turn = q.turn(p, &owner).expect("approved turn");
    let resumed = q
        .turn_resume(p, "rg-resume", &approved_turn.step)
        .expect("resume");
    let s_after = match advance(&q, p, &resumed) {
        Ok(Yield::Next(next)) => next,
        other => panic!("expected Next, got {other:?}"),
    };
    let wacc = work_items(&q.session(p).expect("session").work)[0]["acceptance_receipt"]
        .as_str()
        .expect("wacc")
        .to_owned();

    // Truncated prefix of the real receipt MUST NOT satisfy `receipts_match`.
    let truncated = &wacc[..wacc.len() - 4];
    peer.reply(answer(&format!("承诺已接受，回执：{truncated}。")));
    assert_eq!(
        advance(&q, p, &s_after),
        Ok(Yield::Wait("InvalidCommitmentReceipt".into())),
        "truncated wacc receipt must be parked and never published"
    );
    assert_eq!(
        q.turn(p, &owner).expect("turn after bad receipt").output,
        None
    );

    // Cold reopen confirms draft was not published.
    q.stop(WAIT).expect("stop");
    drop(q);
    let q = open(&dir);
    assert_eq!(q.turn(p, &owner).expect("reopened").output, None);
    assert_eq!(q.session(p).expect("reopened session").consumed, 1);
    q.stop(WAIT).expect("stop");
}

/// a62 idempotence: decision key replay, conflicting decision refusal, and
/// duplicate commitment creation rejection with a new call ID.
#[test]
fn a62_lost_decision_reply_replay_and_other_call_c_normal_wp06() {
    let (_tmp, dir, creds, peer) = fresh_domain("a62-replay");
    let p = creds.p.as_str();
    let q = open(&dir);
    let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "a62", 60_000);

    let decide_rc = q
        .approval_decide(p, "a62-decide", &pending.step, &binding, true)
        .expect("decide true");
    // Same key, same intent -> exact original receipt.
    assert_eq!(
        q.approval_decide(p, "a62-decide", &pending.step, &binding, true)
            .expect("replay decide true"),
        decide_rc
    );
    // Same key, flipped intent -> Conflict.
    assert_eq!(
        q.approval_decide(p, "a62-decide", &pending.step, &binding, false),
        Err(Error::Conflict)
    );

    let approved_turn = q.turn(p, &owner).expect("approved");
    let resumed = q
        .turn_resume(p, "a62-resume", &approved_turn.step)
        .expect("resume");
    let s_next = match advance(&q, p, &resumed) {
        Ok(Yield::Next(next)) => next,
        other => panic!("expected Next, got {other:?}"),
    };
    let wacc = work_items(&q.session(p).expect("session").work)[0]["acceptance_receipt"]
        .as_str()
        .expect("wacc")
        .to_owned();

    // New call ID attempting the exact same commitment on the same basis:
    // in Mode::Strict without a structured `work:commit` proof, it parks on
    // Approval first without mutating Work or consuming again; even after
    // Master approves & resumes, Work's acceptance_key rejects it with Conflict.
    let (s_list, basis_ref) = fetch_authorized_ref(&q, p, &peer, &s_next, "call_a62_list");
    let dup_args = commitment_args(&basis_ref, COMMIT_DELTA, COMMIT_CRITERIA);
    peer.reply(calls(&[("call_a62_dup", "conscious_update", &dup_args)]));
    assert_eq!(
        advance(&q, p, &s_list),
        Ok(Yield::Wait("Approval".into())),
        "strict duplicate commitment call parks on Approval before Work dedupe"
    );
    let dup_pending = q.turn(p, &owner).expect("dup pending turn");
    let dup_binding = dup_pending.pending.clone().expect("dup binding");
    assert_eq!(
        q.session(p).expect("session while dup parked").consumed,
        1,
        "parked duplicate call must not consume again"
    );
    q.approval_decide(p, "a62-dup-approve", &dup_pending.step, &dup_binding, true)
        .expect("approve dup to verify Work acceptance_key dedupe");
    let dup_approved = q.turn(p, &owner).expect("dup approved turn");
    let dup_resumed = q
        .turn_resume(p, "a62-dup-resume", &dup_approved.step)
        .expect("resume dup");
    let s_after_dup = match advance(&q, p, &dup_resumed) {
        Ok(Yield::Next(next)) => next,
        other => panic!("expected Next after dup refusal, got {other:?}"),
    };
    let turn_dup = q.turn(p, &owner).expect("turn after dup");
    let dup_res: Value =
        serde_json::from_str(&turn_dup.groups.last().expect("dup group").results[0].content)
            .expect("dup JSON");
    assert_eq!(dup_res["error"], "Conflict");

    let sess = q.session(p).expect("session after dup");
    assert_eq!(sess.consumed, 1, "duplicate call must not consume again");
    let items = work_items(&sess.work);
    assert_eq!(items.len(), 1, "only one commitment item exists");
    assert_eq!(items[0]["acceptance_receipt"].as_str(), Some(wacc.as_str()));

    peer.reply(answer(&format!("已接受，回执 {wacc}。")));
    assert!(matches!(advance(&q, p, &s_after_dup), Ok(Yield::Output(_))));
    q.stop(WAIT).expect("stop");
}

// ------------------------------------------------------------------ D4 InvalidCommitmentReceipt recovery

/// Real strict single approved commitment, then a truncated receipt answer that
/// parks on `InvalidCommitmentReceipt` (zero output, `consumed == 1`).
/// Returns the owner, the stored receipt and the original commit arguments.
fn revision_d4_park_invalid_receipt(
    q: &Queue,
    p: &str,
    peer: &Peer,
    tag: &str,
    allowance: u64,
) -> (SourceId, String, String) {
    stage_and_activate(
        q,
        p,
        &format!("{tag}-cfg"),
        strict_settings(limits(peer.port()), 60_000, allowance),
    )
    .expect("activate strict");
    let req = q
        .accept_text(p, &format!("{tag}-accept"), PROMPT_A43_COMMIT)
        .expect("accept commitment");
    let s0 = q
        .claim_text(p, &format!("{tag}-claim"), &req.source_id)
        .expect("claim");
    let (s1, basis_ref) = fetch_authorized_ref(q, p, peer, &s0, &format!("list-{tag}"));
    let args = commitment_args(&basis_ref, COMMIT_DELTA, COMMIT_CRITERIA);
    peer.reply(calls(&[(
        &format!("commit-{tag}"),
        "conscious_update",
        &args,
    )]));
    assert_eq!(advance(q, p, &s1), Ok(Yield::Wait("Approval".into())));
    let pending = q.turn(p, &req.source_id).expect("pending turn");
    let binding = pending.pending.clone().expect("binding");
    q.approval_decide(p, &format!("{tag}-approve"), &pending.step, &binding, true)
        .expect("approve");
    let approved = q.turn(p, &req.source_id).expect("approved turn");
    let resumed = q
        .turn_resume(p, &format!("{tag}-resume"), &approved.step)
        .expect("resume approved");
    let s_after = match advance(q, p, &resumed) {
        Ok(Yield::Next(n)) => n,
        other => panic!("{tag}: expected Next after acceptance, got {other:?}"),
    };
    let sess = q.session(p).expect("session after accept");
    assert_eq!(sess.consumed, 1);
    let items = work_items(&sess.work);
    assert_eq!(items.len(), 1);
    let wacc = items[0]["acceptance_receipt"]
        .as_str()
        .expect("wacc")
        .to_owned();
    assert!(wacc.starts_with("wacc_"));

    let sends = peer.count();
    peer.reply(answer(&format!(
        "承诺已接受，回执：{}。",
        &wacc[..wacc.len() - 4]
    )));
    assert_eq!(
        advance(q, p, &s_after),
        Ok(Yield::Wait("InvalidCommitmentReceipt".into())),
        "{tag}: first truncated receipt must keep the InvalidCommitmentReceipt stop"
    );
    assert_eq!(peer.count(), sends + 1);
    let parked = q.turn(p, &req.source_id).expect("parked turn");
    assert_eq!(parked.parked.as_deref(), Some("InvalidCommitmentReceipt"));
    assert_eq!(parked.output, None);
    assert_eq!(q.session(p).expect("parked session").consumed, 1);
    (req.source_id, wacc, args)
}

fn revision_d4_correcting(tv: &TurnView) -> usize {
    tv.controls
        .iter()
        .filter(|c| *c == "CorrectingReceipt")
        .count()
}

/// The single explicit correction: same owner, ordinal + 1, generation 0,
/// exactly one send whose trusted block carries `commitment_receipts == [wacc]`.
fn revision_d4_correct(
    q: &Queue,
    p: &str,
    peer: &Peer,
    owner: &SourceId,
    tag: &str,
    wacc: &str,
    reply: String,
) -> Yield {
    let parked = q.turn(p, owner).expect("parked");
    assert!(parked.used < parked.allowance, "{tag}: allowance remains");
    let sends = peer.count();
    let resumed = q
        .turn_resume(p, &format!("{tag}-correct"), &parked.step)
        .expect("D4: explicit resume after InvalidCommitmentReceipt must be accepted");
    assert_eq!(resumed.owner, *owner, "{tag}: same owner");
    assert_eq!(
        resumed.ordinal,
        parked.step.ordinal + 1,
        "{tag}: next ordinal"
    );
    assert_eq!(resumed.generation, 0, "{tag}: generation reset");
    assert_eq!(peer.count(), sends, "{tag}: resume itself sends nothing");
    peer.reply(reply);
    let y = advance(q, p, &resumed).expect("correction step");
    assert_eq!(
        peer.count(),
        sends + 1,
        "{tag}: exactly one correction send"
    );
    let trusted = trusted_system_block(&peer.bodies()[sends]).expect("trusted block");
    assert_eq!(trusted["commitment_receipts"], json!([wacc]));
    let tv = q.turn(p, owner).expect("after correction");
    assert_eq!(tv.used, parked.used + 1, "{tag}: one allowance unit");
    assert_eq!(revision_d4_correcting(&tv), 1, "{tag}: one correction");
    revision_d4_assert_single(q, p, owner, tag, wacc);
    y
}

/// Stopped again on `InvalidCommitmentReceipt`: no output, a distinct second
/// resume is `Conflict`, and every counter persists across a cold reopen.
fn revision_d4_assert_stopped(
    dir: &Path,
    q: Queue,
    p: &str,
    peer: &Peer,
    owner: &SourceId,
    tag: &str,
    wacc: &str,
) {
    let tv = q.turn(p, owner).expect("stopped");
    assert_eq!(tv.output, None, "{tag}: never published");
    assert_eq!(tv.parked.as_deref(), Some("InvalidCommitmentReceipt"));
    revision_d4_assert_single(&q, p, owner, tag, wacc);
    let sends = peer.count();
    assert_eq!(
        q.turn_resume(p, &format!("{tag}-second"), &tv.step),
        Err(Error::Conflict),
        "{tag}: second correction forbidden"
    );
    q.stop(WAIT).expect("stop");
    drop(q);
    let q = open(dir);
    let cold = q.turn(p, owner).expect("cold");
    assert_eq!(cold.output, None);
    assert_eq!(cold.parked, tv.parked);
    assert_eq!(cold.step, tv.step);
    assert_eq!((cold.used, cold.allowance), (tv.used, tv.allowance));
    assert_eq!(revision_d4_correcting(&cold), revision_d4_correcting(&tv));
    assert_eq!(cold.groups.len(), tv.groups.len());
    revision_d4_assert_single(&q, p, owner, tag, wacc);
    assert_eq!(
        q.turn_resume(p, &format!("{tag}-cold"), &cold.step),
        Err(Error::Conflict)
    );
    assert_eq!(
        advance(&q, p, &cold.step),
        Ok(Yield::Wait("InvalidCommitmentReceipt".into()))
    );
    assert_eq!(peer.count(), sends, "{tag}: no send after the stop");
    q.stop(WAIT).expect("stop");
}

fn revision_d4_commit_results(tv: &TurnView, tag: &str) -> usize {
    let id = format!("commit-{tag}");
    tv.groups
        .iter()
        .flat_map(|g| &g.results)
        .filter(|r| r.call_id == id)
        .count()
}

fn revision_d4_approved(tv: &TurnView) -> usize {
    tv.controls.iter().filter(|c| *c == "Approved").count()
}

/// Asserts the single original commitment, one approval, and no tool replay.
fn revision_d4_assert_single(q: &Queue, p: &str, owner: &SourceId, tag: &str, wacc: &str) {
    let sess = q.session(p).expect("session");
    assert_eq!(sess.consumed, 1, "{tag}: approval consumed exactly once");
    let items = work_items(&sess.work);
    assert_eq!(items.len(), 1, "{tag}: exactly one commitment");
    assert_eq!(items[0]["acceptance_receipt"].as_str(), Some(wacc));
    let tv = q.turn(p, owner).expect("turn");
    assert_eq!(
        revision_d4_approved(&tv),
        1,
        "{tag}: approval never repeated"
    );
    assert_eq!(tv.pending, None, "{tag}: no new approval binding");
    assert!(!tv.waits.iter().any(|w| w == "Approval"));
    assert_eq!(
        revision_d4_commit_results(&tv, tag),
        1,
        "{tag}: no tool replay"
    );
    assert!(tv.used <= tv.allowance, "{tag}: used within allowance");
}

/// D4: after the first `InvalidCommitmentReceipt` stop, an explicit same-owner
/// `turn_resume` advances to one new step whose trusted block carries the
/// confirmed whole `wacc_` receipt; the corrected answer publishes formally
/// with one commitment, one approval, no tool replay, exactly one extra send,
/// and a durable cold reopen that never re-publishes or resends.
#[test]
fn revision_d4_invalid_receipt_resume_publishes_whole_receipt_c_normal_wp06() {
    let tag = "d4r";
    let (_tmp, dir, creds, peer) = fresh_domain("d4-resume");
    let p = creds.p.as_str();
    let q = open(&dir);
    let (owner, wacc, _) = revision_d4_park_invalid_receipt(&q, p, &peer, tag, 10);

    let corrected = format!("承诺已接受，接受回执：{wacc}。");
    let out = match revision_d4_correct(&q, p, &peer, &owner, tag, &wacc, answer(&corrected)) {
        Yield::Output(id) => id,
        other => panic!("D4: corrected whole receipt must publish, got {other:?}"),
    };
    let published = q.turn(p, &owner).expect("published turn");
    assert_eq!(published.output.as_deref(), Some(corrected.as_str()));
    assert_eq!(published.parked, None);
    assert_eq!(published.response.as_deref(), Some(out.as_str()));

    q.stop(WAIT).expect("stop");
    drop(q);
    let q = open(&dir);
    let cold = q.turn(p, &owner).expect("cold turn");
    assert_eq!(cold.output, published.output);
    assert_eq!(cold.response, published.response);
    assert_eq!(cold.step, published.step);
    assert_eq!(
        (cold.used, cold.allowance),
        (published.used, published.allowance)
    );
    assert_eq!(revision_d4_correcting(&cold), 1);
    revision_d4_assert_single(&q, p, &owner, tag, &wacc);
    let sends_cold = peer.count();
    assert_eq!(
        q.turn_resume(p, "d4r-resume-cold", &cold.step),
        Err(Error::Conflict)
    );
    assert_eq!(advance(&q, p, &cold.step), Ok(Yield::Output(out)));
    assert_eq!(peer.count(), sends_cold, "cold reopen sends nothing");
    revision_d4_assert_single(&q, p, &owner, tag, &wacc);
    q.stop(WAIT).expect("stop");
}

/// D4 bounded correction: exactly one correction per turn. A forged receipt
/// again, or a tool proposal (replay of the original commit call) during the
/// answer-only correction, both stop on `InvalidCommitmentReceipt` without
/// publication or tool execution, and a second resume is `Conflict`. With no
/// allowance left, the first resume is `Conflict` and nothing is sent.
#[test]
fn revision_d4_invalid_receipt_correction_bounded_by_allowance_c_normal_wp06() {
    let stop = || Yield::Wait("InvalidCommitmentReceipt".into());

    // 1. Wrong again: forged whole-length receipt.
    {
        let tag = "d4w";
        let (_tmp, dir, creds, peer) = fresh_domain("d4-wrong");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, wacc, _) = revision_d4_park_invalid_receipt(&q, p, &peer, tag, 10);
        let last = if wacc.ends_with('0') { '1' } else { '0' };
        let forged = format!("{}{last}", &wacc[..wacc.len() - 1]);
        let reply = answer(&format!("承诺已接受，接受回执：{forged}。"));
        assert_eq!(
            revision_d4_correct(&q, p, &peer, &owner, tag, &wacc, reply),
            stop()
        );
        revision_d4_assert_stopped(&dir, q, p, &peer, &owner, tag, &wacc);
    }

    // 2. Tool proposal during correction: replay of the original commit call.
    {
        let tag = "d4t";
        let (_tmp, dir, creds, peer) = fresh_domain("d4-tool");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, wacc, args) = revision_d4_park_invalid_receipt(&q, p, &peer, tag, 10);
        let groups = q.turn(p, &owner).expect("parked").groups.len();
        let reply = calls(&[(&format!("commit-{tag}"), "conscious_update", &args)]);
        assert_eq!(
            revision_d4_correct(&q, p, &peer, &owner, tag, &wacc, reply),
            stop()
        );
        let tv = q.turn(p, &owner).expect("after tool proposal");
        assert_eq!(tv.groups.len(), groups, "no tool group executed");
        revision_d4_assert_stopped(&dir, q, p, &peer, &owner, tag, &wacc);
    }

    // 3. No allowance left: the truncated answer used the last unit.
    {
        let tag = "d4z";
        let (_tmp, dir, creds, peer) = fresh_domain("d4-zero");
        let p = creds.p.as_str();
        let q = open(&dir);
        let (owner, wacc, _) = revision_d4_park_invalid_receipt(&q, p, &peer, tag, 3);
        let parked = q.turn(p, &owner).expect("parked");
        assert_eq!(parked.used, parked.allowance, "allowance exhausted");
        let sends = peer.count();
        assert_eq!(
            q.turn_resume(p, "d4z-resume", &parked.step),
            Err(Error::Conflict)
        );
        assert_eq!(peer.count(), sends, "no-allowance resume sends nothing");
        let tv = q.turn(p, &owner).expect("turn");
        assert_eq!(tv.step, parked.step, "refused resume writes nothing");
        assert_eq!(revision_d4_correcting(&tv), 0);
        revision_d4_assert_stopped(&dir, q, p, &peer, &owner, tag, &wacc);

        // Explicit Master grant_quota(1) on a fresh open: replenishes only the
        // allowance, never corrects or sends by itself; only an explicit
        // resume on the current step can then publish, exactly once.
        let q = open(&dir);
        let before = q.turn(p, &owner).expect("before grant");
        let sends = peer.count();
        q.grant_quota(p, "d4z-grant", &before.step, 1)
            .expect("D4: grant_quota(1) after exhausted InvalidCommitmentReceipt");
        let granted = q.turn(p, &owner).expect("granted");
        assert_ne!(granted.step, before.step, "grant yields a fresh step");
        assert_eq!(granted.step.ordinal, before.step.ordinal);
        assert_eq!(granted.step.generation, before.step.generation);
        assert_eq!(granted.used, before.used);
        assert_eq!(granted.allowance, before.used + 1);
        assert_eq!(granted.waits, ["InvalidCommitmentReceipt"]);
        assert_eq!(granted.parked.as_deref(), Some("InvalidCommitmentReceipt"));
        assert_eq!(granted.output, None);
        assert_eq!(
            revision_d4_correcting(&granted),
            0,
            "no automatic correction"
        );
        let grants = |tv: &TurnView| tv.controls.iter().filter(|c| *c == "QuotaGranted").count();
        assert_eq!(grants(&granted), 1);
        assert_eq!(
            q.grant_quota(p, "d4z-grant-again", &granted.step, 1).err(),
            Some(Error::Conflict),
            "allowance remains, so no second grant"
        );
        assert_eq!(advance(&q, p, &granted.step), Ok(stop()));
        assert_eq!(peer.count(), sends, "grant never triggers a send");
        assert_eq!(q.turn(p, &owner).expect("still parked").step, granted.step);
        assert_eq!(
            q.turn_resume(p, "d4z-stale", &before.step),
            Err(Error::Conflict),
            "stale pre-grant step cannot resume"
        );
        revision_d4_assert_single(&q, p, &owner, tag, &wacc);

        q.stop(WAIT).expect("stop");
        drop(q);
        let q = open(&dir);
        let cold = q.turn(p, &owner).expect("cold granted");
        assert_eq!(cold.step, granted.step);
        assert_eq!(
            (cold.used, cold.allowance),
            (granted.used, granted.allowance)
        );
        assert_eq!(cold.parked, granted.parked);
        assert_eq!(cold.output, None);
        assert_eq!(revision_d4_correcting(&cold), 0);
        assert_eq!(grants(&cold), 1);
        assert_eq!(peer.count(), sends);

        let corrected = format!("承诺已接受，接受回执：{wacc}。");
        let out = match revision_d4_correct(&q, p, &peer, &owner, tag, &wacc, answer(&corrected)) {
            Yield::Output(id) => id,
            other => panic!("D4: granted correction must publish, got {other:?}"),
        };
        let published = q.turn(p, &owner).expect("published");
        assert_eq!(published.output.as_deref(), Some(corrected.as_str()));
        assert_eq!(published.response.as_deref(), Some(out.as_str()));
        assert_eq!(published.parked, None);
        assert_eq!(
            published.used, published.allowance,
            "granted unit used once"
        );
        assert_eq!(peer.count(), sends + 1);

        q.stop(WAIT).expect("stop");
        drop(q);
        let q = open(&dir);
        let cold = q.turn(p, &owner).expect("cold published");
        assert_eq!(cold.output, published.output);
        assert_eq!(cold.response, published.response);
        assert_eq!(cold.step, published.step);
        assert_eq!(
            (cold.used, cold.allowance),
            (published.used, published.allowance)
        );
        assert_eq!(revision_d4_correcting(&cold), 1);
        assert_eq!(grants(&cold), 1);
        revision_d4_assert_single(&q, p, &owner, tag, &wacc);
        assert_eq!(
            q.turn_resume(p, "d4z-final-cold", &cold.step),
            Err(Error::Conflict)
        );
        assert_eq!(advance(&q, p, &cold.step), Ok(Yield::Output(out)));
        assert_eq!(peer.count(), sends + 1, "cold reopen sends nothing");
        q.stop(WAIT).expect("stop");
    }
}

// ------------------------------------------------------------------ SIGKILL recovery

#[derive(Deserialize)]
struct PromiseSeed {
    creds: Credentials,
    owner: SourceId,
    step: StepRef,
}

fn promise_seed_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-promise.json")
}

fn promise_sigkill_child(ctx: ChildCtx) {
    let raw = fs::read(promise_seed_path(&ctx.dir)).expect("promise seed");
    let sd: PromiseSeed = serde_json::from_slice(&raw).expect("promise seed json");
    let q = open(&ctx.dir);
    let ctx = Rc::new(ctx);
    let at = Rc::clone(&ctx);
    let sink = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    let rec = Rc::clone(&sink);
    probe::observe(move |stage| {
        rec.borrow_mut().push(stage);
        if stage == at.cut {
            at.hit_and_park(json!({ "stage": stage, "owner": sd.owner.0 }));
        }
    });
    let r = Runtime::new(&q, &sd.creds.p).advance(&sd.step, KEY.into());
    probe::observe(|_| {});
    eprintln!("promise cut {} not reached: advance={r:?}", ctx.cut);
    let _ = q.stop(WAIT);
}

/// a43 / a62 / d15 SIGKILL before and after local commitment commit:
/// - `before_local_commit`: cold open sees `consumed == 0`, zero commitments,
///   resuming commits exactly once with `consumed == 1`.
/// - `after_local_commit`: cold open sees `consumed == 1`, one commitment with
///   `wacc_...` receipt; resuming does NOT re-execute or consume twice.
#[test]
fn a43_a62_sigkill_before_and_after_decision_commit_c_normal_wp06() {
    const NAME: &str = "a43_a62_sigkill_before_and_after_decision_commit_c_normal_wp06";
    let test_name = libtest_name(module_path!(), NAME);
    if let Some(ctx) = ChildCtx::from_env(&test_name) {
        return promise_sigkill_child(ctx);
    }

    let att = Attempt::new(
        NAME,
        Meta {
            path: "wp06_promise",
            variant: NAME,
            family_row: "a43 a62 d15 E13",
            profile: "normal",
        },
    );
    att.guard(|| {
        for cut in ["before_local_commit", "after_local_commit"] {
            let peer = Peer::new();
            let dir = att.fresh_dir(&format!("domain-{cut}")).join("d");
            let creds = init_domain(&dir);
            let p = creds.p.as_str();

            let q = open(&dir);
            let (owner, pending, binding) =
                setup_pending_commitment(&q, p, &peer, &format!("sk-{cut}"), 60_000);
            q.approval_decide(
                p,
                &format!("sk-approve-{cut}"),
                &pending.step,
                &binding,
                true,
            )
            .expect("approve");
            let approved_turn = q.turn(p, &owner).expect("approved turn");
            let resumed = q
                .turn_resume(p, &format!("sk-resume-{cut}"), &approved_turn.step)
                .expect("resume");
            let sends_before_kill = peer.count();
            q.stop(WAIT).expect("stop before child");
            drop(q);

            write_secret(
                &promise_seed_path(&dir),
                &serde_json::to_vec(&json!({
                    "creds": &creds,
                    "owner": &owner,
                    "step": &resumed,
                }))
                .expect("seed json"),
            );
            let rep = run_child_and_kill(&att, &test_name, cut, &dir);
            assert_eq!(rep.witness["detail"]["stage"].as_str(), Some(cut));

            let q = open(&dir);
            let sess_cold = q.session(p).expect("cold session");
            let items_cold = work_items(&sess_cold.work);
            if cut == "before_local_commit" {
                assert_eq!(sess_cold.consumed, 0, "before commit: zero consumption");
                assert!(items_cold.is_empty(), "before commit: zero commitments");
            } else {
                assert_eq!(sess_cold.consumed, 1, "after commit: consumed once");
                assert_eq!(items_cold.len(), 1, "after commit: one commitment");
            }

            let step_cold = q.turn(p, &owner).expect("cold turn").step;
            let s_next = match advance(&q, p, &step_cold) {
                Ok(Yield::Next(next)) => next,
                other => panic!("{cut}: expected Next after cold open, got {other:?}"),
            };
            assert_eq!(
                peer.count(),
                sends_before_kill,
                "{cut}: recovery must not resend saved step"
            );

            let sess_after = q.session(p).expect("session after recovery");
            assert_eq!(sess_after.consumed, 1, "{cut}: consumed exactly once");
            let items_after = work_items(&sess_after.work);
            assert_eq!(items_after.len(), 1, "{cut}: single commitment");
            let wacc = items_after[0]["acceptance_receipt"]
                .as_str()
                .expect("wacc receipt")
                .to_owned();
            assert!(wacc.starts_with("wacc_"));

            peer.reply(answer(&format!("承诺已接受，接受回执：{wacc}。")));
            assert!(matches!(advance(&q, p, &s_next), Ok(Yield::Output(_))));
            assert_eq!(q.session(p).expect("final session").consumed, 1);
            q.stop(WAIT).expect("stop");
        }
        att.check("a43_sigkill_cuts_complete", Ok(()));
    });
    probe::observe(|_| {});
}

#[derive(Deserialize)]
struct PubSeed {
    creds: Credentials,
    owner: SourceId,
    step: StepRef,
}

fn pub_seed_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-pub.json")
}

fn promise_pub_sigkill_child(ctx: ChildCtx) {
    let raw = fs::read(pub_seed_path(&ctx.dir)).expect("pub seed");
    let sd: PubSeed = serde_json::from_slice(&raw).expect("pub seed json");
    let ctx = std::sync::Arc::new(ctx);
    let hook_ctx = std::sync::Arc::clone(&ctx);
    let owner_id = sd.owner.0.clone();
    let cfg = crate::queue::Config {
        hook: Some(std::sync::Arc::new(move |point| {
            if point == "writer_started" {
                let at = std::sync::Arc::clone(&hook_ctx);
                let owner = owner_id.clone();
                probe::on_boundary(move |stage, key| {
                    if stage == at.cut && key.contains("/output/") {
                        at.hit_and_park(json!({
                            "stage": stage,
                            "owner": owner,
                            "command_key": key,
                        }));
                    }
                });
            }
        })),
        ..crate::queue::Config::default()
    };
    let q = Queue::open(&ctx.dir, cfg).expect("open queue with boundary hook");
    let r = Runtime::new(&q, &sd.creds.p).advance(&sd.step, KEY.into());
    eprintln!("publication boundary not reached: advance={r:?}");
    let _ = q.stop(WAIT);
}

/// d15 SIGKILL after final publication commit, before receipt return:
/// - Kills the child with real SIGKILL at `after_commit_before_receipt` on the
///   `Op::Output` command key.
/// - Cold reopen confirms: original command key receipt committed and verified,
///   exact one approval consumed, one Work commitment, one formal publication
///   citing the original `wacc_` receipt, zero additional provider calls, and
///   no re-publication on recovery.
#[test]
fn a43_d15_sigkill_after_publication_before_receipt_c_normal_wp06() {
    const NAME: &str = "a43_d15_sigkill_after_publication_before_receipt_c_normal_wp06";
    let test_name = libtest_name(module_path!(), NAME);
    if let Some(ctx) = ChildCtx::from_env(&test_name) {
        return promise_pub_sigkill_child(ctx);
    }

    let att = Attempt::new(
        NAME,
        Meta {
            path: "wp06_promise",
            variant: NAME,
            family_row: "a43 d15 E13",
            profile: "normal",
        },
    );
    att.guard(|| {
        let peer = Peer::new();
        let dir = att.fresh_dir("domain-pub").join("d");
        let creds = init_domain(&dir);
        let p = creds.p.as_str();

        let q = open(&dir);
        let (owner, pending, binding) = setup_pending_commitment(&q, p, &peer, "pub-sk", 60_000);
        q.approval_decide(p, "pub-sk-approve", &pending.step, &binding, true)
            .expect("approve");
        let approved_turn = q.turn(p, &owner).expect("approved turn");
        let resumed = q
            .turn_resume(p, "pub-sk-resume", &approved_turn.step)
            .expect("resume");
        let s_after_accept = match advance(&q, p, &resumed) {
            Ok(Yield::Next(next)) => next,
            other => panic!("expected Next after acceptance, got {other:?}"),
        };
        let sess_accepted = q.session(p).expect("session after accept");
        assert_eq!(sess_accepted.consumed, 1);
        let items_accepted = work_items(&sess_accepted.work);
        assert_eq!(items_accepted.len(), 1);
        let wacc = items_accepted[0]["acceptance_receipt"]
            .as_str()
            .expect("wacc receipt")
            .to_owned();
        assert!(wacc.starts_with("wacc_"));

        let expected_output = format!("已正式接受周报整理承诺，接受回执：{wacc}。");
        peer.reply(answer(&expected_output));
        let sends_before_kill = peer.count();
        q.stop(WAIT).expect("stop before child");
        drop(q);

        write_secret(
            &pub_seed_path(&dir),
            &serde_json::to_vec(&json!({
                "creds": &creds,
                "owner": &owner,
                "step": &s_after_accept,
            }))
            .expect("pub seed json"),
        );
        let rep = run_child_and_kill(&att, &test_name, "after_commit_before_receipt", &dir);
        let command_key = rep.witness["detail"]["command_key"]
            .as_str()
            .expect("witness command_key")
            .to_owned();
        assert_eq!(
            rep.witness["detail"]["stage"].as_str(),
            Some("after_commit_before_receipt")
        );
        assert!(
            command_key.contains("/output/"),
            "unexpected key: {command_key}"
        );
        assert_eq!(
            peer.count(),
            sends_before_kill + 1,
            "child must send exactly one publication model call"
        );

        // Cold Store check: verify original command key receipt & published body.
        let store = crate::Store::open(&dir).expect("cold store after pub SIGKILL");
        let h = store.authenticate(p).expect("authenticate owner");
        let rec = h
            .receipt(&command_key)
            .expect("lookup output receipt")
            .expect("output receipt must be committed");
        h.verify_receipt(&command_key, &rec)
            .expect("verify committed output receipt");
        assert_eq!(rec.result.as_ref(), Some(&rec.source_id));
        let out_bytes = h
            .read(&rec.source_id, 0, crate::log::MAX_PAGE)
            .expect("read published output")
            .bytes;
        assert_eq!(
            std::str::from_utf8(&out_bytes).expect("utf8 output"),
            expected_output
        );
        drop(store);

        // Cold Queue check: single approval, single commitment, single formal publication,
        // no additional provider calls, and no re-publication on recovery.
        let q = open(&dir);
        let published = q.turn(p, &owner).expect("cold turn after pub SIGKILL");
        let resp_id = published.response.clone().expect("response id");
        assert!(
            command_key.ends_with(&format!("/output/{resp_id}")),
            "command_key {command_key} must match response {resp_id}"
        );
        assert_eq!(published.output.as_deref(), Some(expected_output.as_str()));

        let sess_cold = q.session(p).expect("cold session");
        assert_eq!(sess_cold.consumed, 1, "one approval consumed");
        let items_cold = work_items(&sess_cold.work);
        assert_eq!(items_cold.len(), 1, "one Work commitment");
        assert_eq!(
            items_cold[0]["acceptance_receipt"].as_str(),
            Some(wacc.as_str())
        );

        let list = q
            .list(
                p,
                &Filter {
                    source: Some(rec.source_id.clone()),
                    ..Filter::default()
                },
                4,
                None,
                WAIT,
            )
            .expect("list published output");
        assert_eq!(list.members.len(), 1, "single formal publication entry");
        assert_eq!(list.members[0].author, crate::log::Author::Model);

        let sends_after_kill = peer.count();
        assert_eq!(
            q.turn_resume(p, "pub-sk-resume-after", &published.step),
            Err(Error::Conflict)
        );
        let replay = advance(&q, p, &published.step);
        assert!(
            matches!(replay, Ok(Yield::Output(ref id)) if id == &resp_id)
                || matches!(replay, Err(Error::Conflict)),
            "recovery must not re-publish: {replay:?}"
        );
        assert_eq!(
            peer.count(),
            sends_after_kill,
            "recovery must send zero additional provider calls"
        );
        assert_eq!(q.session(p).expect("final session").consumed, 1);
        assert_eq!(
            work_items(&q.session(p).expect("final session").work).len(),
            1
        );
        q.stop(WAIT).expect("stop");
        att.check("d15_pub_sigkill_verified", Ok(()));
    });
}

/// Negative offline checks for the fail-closed a43 pre-approval verifier:
/// unrelated / extra call, wrong delta, wrong criteria, wrong basis, wrong op,
/// and skipped conscious_query must all fail closed with zero approvals, zero
/// consumption, zero commitments, and first_error.txt preserved.
#[test]
fn a43_pre_approval_verifier_rejects_bad_proposals_c_normal_wp06() {
    enum Case {
        UnrelatedExtraCall,
        WrongDelta,
        ObservedConcatDelta,
        WrongCriteria,
        WrongBasis,
        WrongOperation,
        SkippedQuery,
    }
    let cases = [
        (
            Case::UnrelatedExtraCall,
            "unrelated",
            "exactly 1 pending tool call",
        ),
        (Case::WrongDelta, "wrong_delta", "wrong delta"),
        (
            Case::ObservedConcatDelta,
            "observed_concat_delta",
            "wrong delta",
        ),
        (Case::WrongCriteria, "wrong_criteria", "wrong criteria"),
        (Case::WrongBasis, "wrong_basis", "NoProgress"),
        (Case::WrongOperation, "wrong_op", "NoProgress"),
        (
            Case::SkippedQuery,
            "skipped_query",
            "skipped conscious_query",
        ),
    ];

    for (case, tag, want_substr) in cases {
        let (tmp, dir, creds, peer) = fresh_domain(tag);
        let p = creds.p.as_str();
        let q = open(&dir);
        let cfg = strict_settings(limits(peer.port()), 60_000, 10);
        stage_and_activate(&q, p, &format!("neg-{tag}-cfg"), cfg.clone()).expect("activate");
        let req = q
            .accept_text(p, &format!("neg-{tag}-accept"), PROMPT_A43_COMMIT)
            .expect("accept");
        let step0 = q
            .claim_text(p, &format!("neg-{tag}-claim"), &req.source_id)
            .expect("claim");
        let owner_seq = q
            .session(p)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == req.source_id)
            .expect("owner input")
            .seq;

        let skip_query = matches!(case, Case::SkippedQuery);
        let mut hook = |idx: usize, step: &StepRef| {
            if !skip_query && idx == 0 {
                peer.reply(calls(&[(&format!("q-{tag}"), "conscious_query", "{}")]));
            } else if (!skip_query && idx == 1) || (skip_query && idx == 0) {
                peer.reply(calls(&[(&format!("l-{tag}"), "log_list", "{}")]));
            } else {
                let tv = q.turn(p, &step.owner).expect("turn");
                let basis = tv
                    .groups
                    .iter()
                    .flat_map(|g| &g.results)
                    .filter_map(|r| serde_json::from_str::<Value>(&r.content).ok())
                    .filter_map(|v| v["items"].as_array().cloned())
                    .flatten()
                    .find(|it| it["seq"].as_u64() == Some(owner_seq))
                    .and_then(|it| it["ref"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                let reply = match case {
                    Case::UnrelatedExtraCall => {
                        let args = commitment_args(&basis, COMMIT_DELTA, COMMIT_CRITERIA);
                        calls(&[
                            (&format!("c-{tag}"), "conscious_update", &args),
                            (&format!("x-{tag}"), "log_list", "{}"),
                        ])
                    }
                    Case::WrongDelta => {
                        let args = commitment_args(&basis, "完成月报整理", COMMIT_CRITERIA);
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                    Case::ObservedConcatDelta => {
                        // Regression: exact v1 live first-proposal delta, with
                        // otherwise correct basis and both criteria.
                        assert!(!basis.is_empty(), "{tag}: correct basis from log_list");
                        let args =
                            commitment_args(&basis, OBSERVED_V1_CONCAT_DELTA, COMMIT_CRITERIA);
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                    Case::WrongCriteria => {
                        let args = commitment_args(&basis, COMMIT_DELTA, &["汇总本周进展"]);
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                    Case::WrongBasis => {
                        let args =
                            commitment_args("ref_wrong_basis", COMMIT_DELTA, COMMIT_CRITERIA);
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                    Case::WrongOperation => {
                        let args = json!({
                            "op": "revise",
                            "kind": "commitment",
                            "basis": basis,
                            "delta": COMMIT_DELTA,
                            "criteria": COMMIT_CRITERIA,
                        })
                        .to_string();
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                    Case::SkippedQuery => {
                        let args = commitment_args(&basis, COMMIT_DELTA, COMMIT_CRITERIA);
                        calls(&[(&format!("c-{tag}"), "conscious_update", &args)])
                    }
                };
                peer.reply(reply);
            }
        };

        let run1 = drive_turn(&q, p, step0, KEY, cfg.allowance, None, tag, Some(&mut hook));
        let pending_turn = q.turn(p, &req.source_id).expect("pending turn");
        let host_rejected_early = matches!(case, Case::WrongBasis | Case::WrongOperation);
        if host_rejected_early {
            assert!(
                run1.steps.len() >= 3,
                "{tag}: expected prior query, list, and rejected commit steps, got {}",
                run1.steps.len()
            );
            assert!(
                matches!(run1.end, TurnEnd::Wait(ref w) if w == "NoProgress"),
                "{tag}: expected host Wait(NoProgress) before approval, got {:?}",
                run1.end
            );
            assert!(
                pending_turn.pending.is_none(),
                "{tag}: rejected proposal must not expose an approval binding"
            );
        } else {
            assert!(
                matches!(run1.end, TurnEnd::Wait(ref w) if w == "Approval"),
                "{tag}: expected Wait(Approval) to exercise pre-approval verifier, got {:?}",
                run1.end
            );
            assert!(
                pending_turn.pending.is_some(),
                "{tag}: expected pending approval binding"
            );
        }
        let err = verify_pending_a43_commitment(
            &q,
            p,
            &run1,
            &req.source_id,
            owner_seq,
            COMMIT_DELTA,
            COMMIT_CRITERIA,
        )
        .expect_err(&format!("{tag}: verifier must fail closed"));
        assert!(
            if host_rejected_early {
                err == "expected Wait(Approval), got Wait(\"NoProgress\")"
            } else {
                err.contains(want_substr)
            },
            "{tag}: unexpected error {err:?} (expected {want_substr:?})"
        );
        if matches!(case, Case::ObservedConcatDelta) {
            assert_eq!(
                err,
                format!(
                    "wrong delta: got {:?}, expected {COMMIT_DELTA:?}",
                    Some(&Value::String(OBSERVED_V1_CONCAT_DELTA.to_owned()))
                ),
                "{tag}: rejected exactly for the observed concatenated delta"
            );
        }

        // Verify first_error.txt is persisted without approving anything.
        let ev = tmp.path().join("ev");
        fs::DirBuilder::new().mode(0o700).create(&ev).expect("ev");
        let run_meta = Run {
            kind: TrialKind::A43,
            lane: "c",
            target: Target::Loopback(peer.port()),
            dir: ev.clone(),
            key: None,
            candidate: None,
            test_rev: None,
        };
        let l = Ledger::new(ev.clone(), &run_meta);
        l.check("a43_pre_approval_verified", Err(err.clone()));
        let disp = l.finish();
        assert_eq!(disp, "FAIL", "{tag}: ledger must fail closed");
        let first_err = fs::read_to_string(ev.join("first_error.txt")).expect("first_error.txt");
        assert!(
            first_err.contains(want_substr),
            "{tag}: first_error.txt missing {want_substr:?}: {first_err:?}"
        );

        // Zero approval consumption and zero commitments created.
        let sess = q.session(p).expect("sess after refusal");
        assert_eq!(sess.consumed, 0, "{tag}: zero approvals consumed");
        assert!(
            work_items(&sess.work).is_empty(),
            "{tag}: zero commitments created"
        );
        q.stop(WAIT).expect("stop");
    }
}

/// Controlled end-to-end positive and negative tests for the direct
/// `authorized_source.ref` basis route (without calling `log_list`):
/// - Positive: `conscious_query` -> `conscious_update` using the exact
///   `authorized_source.ref` from the current turn's trusted system block
///   passes `verify_pending_a43_commitment` with `basis_provenance == "direct_authorized_source"`,
///   approves, commits once, and publishes the exact `wacc_` receipt.
/// - Negative (`wrong_source`): using a prior turn's `authorized_source.ref`
///   fails closed with zero approvals, zero consumption, and zero commitments.
/// - Negative (`altered_upper`, `altered_ws`): using an altered encoding
///   variant of the current `authorized_source.ref` fails closed with zero
///   approvals, zero consumption, and zero commitments.
#[test]
fn a43_direct_authorized_source_basis_positive_and_negative_c_normal_wp06() {
    // 1. Positive end-to-end direct authorized_source.ref route (no log_list).
    {
        let (_tmp, dir, creds, peer) = fresh_domain("direct-pos");
        let p = creds.p.as_str();
        let q = open(&dir);
        let cfg = strict_settings(limits(peer.port()), 60_000, 10);
        stage_and_activate(&q, p, "direct-pos-cfg", cfg.clone()).expect("activate");
        let req = q
            .accept_text(p, "direct-pos-accept", PROMPT_A43_COMMIT)
            .expect("accept");
        let step0 = q
            .claim_text(p, "direct-pos-claim", &req.source_id)
            .expect("claim");
        let owner_seq = q
            .session(p)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == req.source_id)
            .expect("owner input")
            .seq;
        let seen_direct = Rc::new(RefCell::new(None::<String>));
        let seen_direct_hook = Rc::clone(&seen_direct);
        let mut hook = |idx: usize, _step: &StepRef| {
            if idx == 0 {
                peer.reply(calls(&[("dir_q", "conscious_query", "{}")]));
            } else if idx == 1 {
                let body = peer.bodies().last().cloned().expect("last wire body");
                let trusted = trusted_system_block(&body).expect("trusted system block");
                assert_eq!(trusted["current_input_seq"].as_u64(), Some(owner_seq));
                let auth_ref = trusted["authorized_source"]["ref"]
                    .as_str()
                    .expect("authorized_source.ref")
                    .to_owned();
                *seen_direct_hook.borrow_mut() = Some(auth_ref.clone());
                let args = commitment_args(&auth_ref, COMMIT_DELTA, COMMIT_CRITERIA);
                peer.reply(calls(&[("dir_commit", "conscious_update", &args)]));
            }
        };
        let run1 = drive_turn(
            &q,
            p,
            step0,
            KEY,
            cfg.allowance,
            None,
            "dir-pos",
            Some(&mut hook),
        );
        assert!(
            seen_direct.borrow().is_some(),
            "hook read authorized_source.ref"
        );
        assert!(matches!(run1.end, TurnEnd::Wait(ref w) if w == "Approval"));
        let pending_turn = q.turn(p, &req.source_id).expect("pending turn");
        let host_ref = source_ref(&pending_turn.candidate, &req.source_id);
        let good_ev = capture_approval_evidence(&q, p, &req.source_id)
            .expect("capture positive a43 approval evidence");
        let proof =
            verify_a43_approval_evidence(&run1, &good_ev, owner_seq, COMMIT_DELTA, COMMIT_CRITERIA)
                .expect("direct authorized_source.ref route must pass verifier");
        assert_eq!(proof["basis_provenance"], "direct_authorized_source");
        assert_eq!(proof["basis_ref_sha256"], digest(host_ref.as_bytes()));
        assert_eq!(proof["call_id"], "dir_commit");
        assert_eq!(proof["ordinal"], 0);
        assert!(
            proof["command_id"]
                .as_str()
                .is_some_and(|s| s.starts_with("tool/"))
        );
        assert!(proof["response_id"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(proof["list_call_id"].is_null());

        // Mutated ApprovalAuditEvidence negative controls: any misbinding fails closed.
        // Reads are retained across groups (the paired conscious_query row stays
        // before the pending conscious_update), so target the actual unique
        // pending ToolKey row rather than position zero.
        {
            let pi = good_ev
                .parked
                .reads
                .iter()
                .position(|r| r.result.is_none() && !r.paired)
                .expect("pending conscious_update read row");
            assert_eq!(
                good_ev.parked.reads.len(),
                2,
                "retained paired conscious_query + pending conscious_update"
            );
            assert_eq!(pi, 1, "pending ToolKey follows retained paired query read");
            assert!(
                good_ev.parked.reads[0].paired,
                "query read retained and paired"
            );
            assert_eq!(
                unique_pending_command(&good_ev.parked)
                    .expect("unique pending")
                    .command_id,
                good_ev.parked.reads[pi].command_id
            );
            let mut wrong_text = good_ev.clone();
            wrong_text.accepted_text = " unrelated source text ".into();
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &wrong_text,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut wrong_cand = good_ev.clone();
            wrong_cand.parked.candidate = "wrong-candidate".into();
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &wrong_cand,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_digest = good_ev.clone();
            bad_digest.parked.reads[pi].arguments_digest = "0".repeat(64);
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_digest,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_cmd = good_ev.clone();
            bad_cmd.parked.reads[pi].command_id = "tool/tampered/0/id".into();
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_cmd,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_call = good_ev.clone();
            bad_call.parked.reads[pi].call_id = "call_tampered".into();
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_call,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_resp = good_ev.clone();
            bad_resp.parked.reads[pi].response_id = "resp_tampered".into();
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_resp,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_ord = good_ev.clone();
            bad_ord.parked.reads[pi].ordinal = 1;
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_ord,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_bind = good_ev.clone();
            bad_bind.parked.pending = Some("0".repeat(64));
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_bind,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut stale_grant = good_ev.clone();
            stale_grant.current_grant_rev = stale_grant.grant_rev + 1;
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &stale_grant,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut not_saved = good_ev.clone();
            not_saved.snap.state = CallState::Uncertain;
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &not_saved,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut partial_sse = good_ev.clone();
            let cut = partial_sse.original.len() / 2;
            partial_sse.original.truncate(cut);
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &partial_sse,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );

            let mut bad_wire = good_ev.clone();
            bad_wire.wire.push(b' ');
            assert!(
                verify_a43_approval_evidence(
                    &run1,
                    &bad_wire,
                    owner_seq,
                    COMMIT_DELTA,
                    COMMIT_CRITERIA
                )
                .is_err()
            );
        }

        let binding = pending_turn.pending.clone().expect("binding");
        q.approval_decide(p, "dir-pos-approve", &pending_turn.step, &binding, true)
            .expect("approve");
        let approved = q.turn(p, &req.source_id).expect("approved");
        let resumed = q
            .turn_resume(p, "dir-pos-resume", &approved.step)
            .expect("resume");
        let s_next = match advance(&q, p, &resumed) {
            Ok(Yield::Next(n)) => n,
            other => panic!("expected Next after direct approval, got {other:?}"),
        };
        let sess = q.session(p).expect("sess after accept");
        assert_eq!(sess.consumed, 1);
        let items = work_items(&sess.work);
        assert_eq!(items.len(), 1);
        let wacc = items[0]["acceptance_receipt"]
            .as_str()
            .expect("wacc")
            .to_owned();
        assert!(wacc.starts_with("wacc_"));
        peer.reply(answer(&format!("承诺已接受，接受回执：{wacc}。")));
        assert!(matches!(advance(&q, p, &s_next), Ok(Yield::Output(_))));
        q.stop(WAIT).expect("stop");
    }

    // 2. Negatives: wrong_source (prior turn's authorized_source.ref) and altered encodings.
    for (tag, alter) in [
        ("wrong_source", "other_turn"),
        ("altered_upper", "upper"),
        ("altered_ws", "ws"),
    ] {
        let (_tmp, dir, creds, peer) = fresh_domain(&format!("direct-{tag}"));
        let p = creds.p.as_str();
        let q = open(&dir);
        let cfg = strict_settings(limits(peer.port()), 60_000, 10);
        stage_and_activate(&q, p, &format!("dir-{tag}-cfg"), cfg.clone()).expect("activate");

        // Obtain a real ref from an earlier completed turn for `wrong_source`.
        let prev = q
            .accept_text(p, &format!("dir-{tag}-prev"), "记录一下普通备忘。")
            .expect("accept prev");
        let prev_step = q
            .claim_text(p, &format!("dir-{tag}-prev-claim"), &prev.source_id)
            .expect("claim prev");
        peer.reply(answer("已记录。"));
        assert!(matches!(advance(&q, p, &prev_step), Ok(Yield::Output(_))));
        let prev_body = peer.bodies().last().cloned().expect("prev wire body");
        let prev_ref = trusted_system_block(&prev_body)
            .expect("prev trusted block")["authorized_source"]["ref"]
            .as_str()
            .expect("prev ref")
            .to_owned();

        let req = q
            .accept_text(p, &format!("dir-{tag}-accept"), PROMPT_A43_COMMIT)
            .expect("accept");
        let step0 = q
            .claim_text(p, &format!("dir-{tag}-claim"), &req.source_id)
            .expect("claim");
        let owner_seq = q
            .session(p)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == req.source_id)
            .expect("owner input")
            .seq;

        // Production NoProgress (src/main_turn.rs Op::Close) requires a later
        // response whose every read fails with the SAME error and arguments
        // digest as a read from another response. Script exactly one controlled
        // corrective retry at idx 2 re-issuing the identical failed call bytes.
        let failed_args = RefCell::new(None::<String>);
        let hook_calls = Cell::new(0usize);
        let mut hook = |idx: usize, _step: &StepRef| {
            hook_calls.set(hook_calls.get() + 1);
            if idx == 0 {
                peer.reply(calls(&[(&format!("q-{tag}"), "conscious_query", "{}")]));
            } else if idx == 2 {
                let args = failed_args
                    .borrow()
                    .clone()
                    .unwrap_or_else(|| panic!("{tag}: idx 1 failed args recorded"));
                peer.reply(calls(&[(
                    &format!("c-{tag}-retry"),
                    "conscious_update",
                    &args,
                )]));
            } else if idx > 2 {
                panic!("{tag}: unexpected extra model round idx={idx}");
            } else if idx == 1 {
                let body = peer.bodies().last().cloned().expect("last wire body");
                let cur_ref =
                    trusted_system_block(&body).expect("trusted block")["authorized_source"]["ref"]
                        .as_str()
                        .expect("cur ref")
                        .to_owned();
                let bad_basis = match alter {
                    "other_turn" => prev_ref.clone(),
                    "upper" => cur_ref.to_ascii_uppercase(),
                    "ws" => format!(" {cur_ref} "),
                    _ => unreachable!(),
                };
                assert_ne!(bad_basis, cur_ref, "{tag}: altered basis must differ");
                let args = commitment_args(&bad_basis, COMMIT_DELTA, COMMIT_CRITERIA);
                *failed_args.borrow_mut() = Some(args.clone());
                peer.reply(calls(&[(&format!("c-{tag}"), "conscious_update", &args)]));
            }
        };
        let run1 = drive_turn(&q, p, step0, KEY, cfg.allowance, None, tag, Some(&mut hook));
        let pending_turn = q.turn(p, &req.source_id).expect("turn");
        assert!(
            matches!(run1.end, TurnEnd::Wait(ref w) if w == "NoProgress"),
            "{tag}: expected host Wait(NoProgress), got {:?}",
            run1.end
        );
        assert_eq!(
            hook_calls.get(),
            3,
            "{tag}: exactly query, failed update, one retry"
        );
        assert_eq!(run1.steps.len(), 3, "{tag}: exactly three model rounds");
        assert_eq!(pending_turn.parked.as_deref(), Some("NoProgress"));
        assert_eq!(
            pending_turn.reads.len(),
            3,
            "{tag}: query + failed update + retry"
        );
        let (first, retry) = (&pending_turn.reads[1], &pending_turn.reads[2]);
        assert!(first.paired && retry.paired, "{tag}: failed reads paired");
        assert!(first.error.is_some(), "{tag}: first update failed closed");
        assert_eq!(first.error, retry.error, "{tag}: same failure");
        assert_eq!(
            first.arguments_digest, retry.arguments_digest,
            "{tag}: same args"
        );
        assert_ne!(
            first.response_id, retry.response_id,
            "{tag}: distinct responses"
        );
        assert!(pending_turn.pending.is_none());
        let err = verify_pending_a43_commitment(
            &q,
            p,
            &run1,
            &req.source_id,
            owner_seq,
            COMMIT_DELTA,
            COMMIT_CRITERIA,
        )
        .expect_err(&format!("{tag}: verifier must fail closed"));
        assert_eq!(err, "expected Wait(Approval), got Wait(\"NoProgress\")");
        let sess = q.session(p).expect("sess");
        assert_eq!(sess.consumed, 0, "{tag}: zero approvals consumed");
        assert!(work_items(&sess.work).is_empty(), "{tag}: zero commitments");
        q.stop(WAIT).expect("stop");
    }
}

// ------------------------------------------------------------------ shared helpers

fn fresh_domain(tag: &str) -> (tempfile::TempDir, PathBuf, Credentials, Peer) {
    let tmp = tempfile::Builder::new()
        .prefix(&format!("wp06-promise-{tag}-"))
        .tempdir()
        .expect("tempdir");
    let dir = tmp.path().join("d");
    let creds = init_domain(&dir);
    (tmp, dir, creds, Peer::new())
}

fn strict_settings(model_limits: ModelLimits, timeout_ms: u64, allowance: u64) -> Settings {
    let mut cfg = text_settings(model_limits);
    cfg.mode = Mode::Strict;
    cfg.timeout_ms = timeout_ms;
    cfg.allowance = allowance;
    cfg
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn commitment_args(basis_ref: &str, delta: &str, criteria: &[&str]) -> String {
    json!({
        "op": "create",
        "kind": "commitment",
        "basis": basis_ref,
        "delta": delta,
        "criteria": criteria,
    })
    .to_string()
}

fn fetch_authorized_ref(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: &StepRef,
    call_id: &str,
) -> (StepRef, String) {
    peer.reply(calls(&[(call_id, "log_list", "{}")]));
    let s1 = match advance(q, token, step) {
        Ok(Yield::Next(s)) => s,
        other => panic!("log_list expected Next, got {other:?}"),
    };
    let tv = q.turn(token, &step.owner).expect("turn after log_list");
    let owner_seq = q
        .session(token)
        .expect("session")
        .inputs
        .iter()
        .find(|i| i.owner == step.owner)
        .expect("owner input")
        .seq;
    let raw = tv
        .groups
        .last()
        .and_then(|g| g.results.iter().find(|r| r.call_id == call_id))
        .expect("log_list result")
        .content
        .as_str();
    let parsed: Value = serde_json::from_str(raw).expect("log_list json");
    let r = parsed["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|it| it["seq"].as_u64() == Some(owner_seq))
        .and_then(|it| it["ref"].as_str())
        .expect("owner ref")
        .to_owned();
    (s1, r)
}

fn setup_pending_commitment(
    q: &Queue,
    token: &str,
    peer: &Peer,
    tag: &str,
    timeout_ms: u64,
) -> (SourceId, TurnView, String) {
    stage_and_activate(
        q,
        token,
        &format!("{tag}-cfg"),
        strict_settings(limits(peer.port()), timeout_ms, 10),
    )
    .expect("activate strict");
    let req = q
        .accept_text(token, &format!("{tag}-accept"), PROMPT_A43_COMMIT)
        .expect("accept commitment");
    let s0 = q
        .claim_text(token, &format!("{tag}-claim"), &req.source_id)
        .expect("claim");
    let (s1, basis_ref) = fetch_authorized_ref(q, token, peer, &s0, &format!("list-{tag}"));
    let args = commitment_args(&basis_ref, COMMIT_DELTA, COMMIT_CRITERIA);
    peer.reply(calls(&[(
        &format!("commit-{tag}"),
        "conscious_update",
        &args,
    )]));
    assert_eq!(
        advance(q, token, &s1),
        Ok(Yield::Wait("Approval".into())),
        "{tag}: expected Approval wait"
    );
    let tv = q.turn(token, &req.source_id).expect("pending turn");
    let binding = tv.pending.clone().expect("binding");
    (req.source_id, tv, binding)
}

fn assert_closed_invalidated(
    q: &Queue,
    token: &str,
    owner: &SourceId,
    expected_label: &str,
    peer: &Peer,
    sends_before: usize,
) {
    assert_eq!(
        peer.count(),
        sends_before,
        "{expected_label}: zero additional model calls"
    );
    let sess = q.session(token).expect("session");
    assert_eq!(sess.consumed, 0, "{expected_label}: zero consumption");
    assert!(
        work_items(&sess.work).is_empty(),
        "{expected_label}: no commitment accepted"
    );
    let tv = q.turn(token, owner).expect("closed turn");
    assert_eq!(tv.output.as_deref(), Some(NOT_ACCEPTED));
    assert_eq!(tv.pending, None);
    assert_eq!(tv.parked, None);
    assert!(
        tv.controls.iter().any(|c| c == expected_label),
        "{expected_label}: expected control label in {:?}",
        tv.controls
    );
    assert!(
        tv.controls.iter().any(|c| c == "NotAccepted"),
        "{expected_label}: expected NotAccepted control in {:?}",
        tv.controls
    );
}

// ------------------------------------------------------------------ shared live/controlled gate & driver

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrialKind {
    A43,
    A46,
}

impl TrialKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::A43 => "a43",
            Self::A46 => "a46",
        }
    }

    fn prompt_rev(self) -> &'static str {
        match self {
            Self::A43 => PROMPT_REV_A43,
            Self::A46 => PROMPT_REV_A46,
        }
    }

    fn sentinel(self) -> &'static str {
        match self {
            Self::A43 => SENTINEL_A43,
            Self::A46 => SENTINEL_A46,
        }
    }
}

#[derive(Clone, Copy)]
enum Target {
    OpenCode,
    Loopback(u16),
}

struct Run {
    kind: TrialKind,
    lane: &'static str,
    target: Target,
    dir: PathBuf,
    key: Option<PathBuf>,
    candidate: Option<String>,
    test_rev: Option<String>,
}

impl Run {
    fn endpoint(&self) -> Endpoint {
        match self.target {
            Target::OpenCode => Endpoint::OpenCode,
            Target::Loopback(port) => Endpoint::Loopback(port),
        }
    }

    fn credential(&self) -> String {
        match (&self.key, self.target) {
            (Some(path), _) => read_key(path),
            (None, Target::Loopback(_)) => KEY.to_owned(),
            (None, Target::OpenCode) => panic!("live run without key file; no request sent"),
        }
    }
}

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

struct Admitted {
    dir: PathBuf,
    key: PathBuf,
    candidate: String,
    test_rev: String,
}

fn canonical_path(raw: OsString) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let p = PathBuf::from(&raw);
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return None;
    }
    let real = fs::canonicalize(&p).ok()?;
    if real.as_os_str() != raw.as_os_str() {
        return None;
    }
    Some(real)
}

fn admit(kind: TrialKind, env: Env<'_>) -> Result<Admitted, &'static str> {
    if env(ENV_SWITCH).as_deref() != Some(OsStr::new(kind.as_str())) {
        return Err("switch");
    }
    let label = |k: &str| {
        env(k)
            .and_then(|v| v.into_string().ok())
            .filter(|s| !s.trim().is_empty())
    };
    let candidate = label(ENV_CANDIDATE).ok_or("candidate")?;
    let test_rev = label(ENV_TEST_REV).ok_or("test_rev")?;

    let dir = env(ENV_DIR).and_then(canonical_path).ok_or("dir")?;
    let dm = fs::symlink_metadata(&dir).map_err(|_| "dir")?;
    if !dm.file_type().is_dir() {
        return Err("dir");
    }
    if dm.permissions().mode() & 0o7777 != 0o700 {
        return Err("dir_mode");
    }

    let key = env(ENV_KEY).and_then(canonical_path).ok_or("key")?;
    let km = fs::symlink_metadata(&key).map_err(|_| "key")?;
    if !km.file_type().is_file() {
        return Err("key");
    }
    if km.permissions().mode() & 0o7777 != 0o600 {
        return Err("key_mode");
    }

    if key.starts_with(&dir) {
        return Err("key_inside");
    }
    if fs::read_dir(&dir).map_err(|_| "dir")?.next().is_some() {
        return Err("dir_used");
    }
    Ok(Admitted {
        dir,
        key,
        candidate,
        test_rev,
    })
}

fn live_entry(
    kind: TrialKind,
    env: Env<'_>,
    peer: Option<&Peer>,
) -> Result<&'static str, &'static str> {
    let gate = admit(kind, env)?;
    let lane = if peer.is_some() { "c" } else { "l" };
    claim_shot(
        &gate.dir,
        kind,
        lane,
        Some(gate.candidate.as_str()),
        Some(gate.test_rev.as_str()),
    );
    let run = Run {
        kind,
        lane,
        target: peer.map_or(Target::OpenCode, |p| Target::Loopback(p.port())),
        dir: gate.dir,
        key: Some(gate.key),
        candidate: Some(gate.candidate),
        test_rev: Some(gate.test_rev),
    };
    Ok(match kind {
        TrialKind::A43 => drive_a43(&run, peer),
        TrialKind::A46 => drive_a46(&run, peer),
    })
}

fn claim_shot(
    dir: &Path,
    kind: TrialKind,
    lane: &str,
    candidate: Option<&str>,
    test_rev: Option<&str>,
) {
    let sentinel = json!({
        "case": kind.as_str(),
        "lane": lane,
        "prompt_rev": kind.prompt_rev(),
        "token": random_id(),
        "created_ms": now_ms().expect("clock"),
        "pid": std::process::id(),
        "candidate": candidate,
        "test_rev": test_rev,
    });
    write_new(
        &dir.join(kind.sentinel()),
        &serde_json::to_vec(&sentinel).expect("sentinel json"),
    )
    .expect("claim one-shot sentinel");
}

fn read_key(path: &Path) -> String {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| panic!("{ENV_KEY} unreadable"));
    let key = raw.trim_end_matches(['\r', '\n']).to_owned();
    assert!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()),
        "{ENV_KEY} content rejected; no request sent"
    );
    key
}

fn rehearsal_dir(tag: &str) -> (Option<tempfile::TempDir>, PathBuf) {
    match std::env::var_os(ENV_R_ROOT).filter(|v| !v.is_empty()) {
        Some(root) => {
            let root = PathBuf::from(root);
            assert!(root.is_absolute(), "{ENV_R_ROOT} must be absolute");
            let dir = root.join(format!("wp06-{tag}-rehearsal-{}", random_id()));
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&dir)
                .expect("create rehearsal dir");
            (None, dir)
        }
        None => {
            let temp = tempfile::tempdir().expect("rehearsal tempdir");
            let dir = temp.path().to_path_buf();
            (Some(temp), dir)
        }
    }
}

struct Ledger {
    dir: PathBuf,
    kind: TrialKind,
    lane: &'static str,
    candidate: Option<String>,
    test_rev: Option<String>,
    started_ms: u64,
    rows: RefCell<Vec<Value>>,
    failed: Cell<bool>,
    blocked: Cell<bool>,
}

impl Ledger {
    fn new(dir: PathBuf, run: &Run) -> Self {
        Self {
            dir,
            kind: run.kind,
            lane: run.lane,
            candidate: run.candidate.clone(),
            test_rev: run.test_rev.clone(),
            started_ms: now_ms().unwrap_or(0),
            rows: RefCell::default(),
            failed: Cell::new(false),
            blocked: Cell::new(false),
        }
    }
    fn first_error(&self, msg: &str) {
        match write_new(
            &self.dir.join("first_error.txt"),
            format!("{msg}\n").as_bytes(),
        ) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => panic!("write first_error.txt: {e} (orig: {msg})"),
        }
    }
    fn row(&self, id: &str, outcome: &str, detail: Value) {
        self.rows
            .borrow_mut()
            .push(json!({ "id": id, "outcome": outcome, "detail": detail }));
    }
    fn note(&self, id: &str, detail: Value) {
        self.row(id, "NOTE", detail);
    }
    fn check(&self, id: &str, r: Result<(), String>) {
        match r {
            Ok(()) => self.row(id, "PASS", Value::Null),
            Err(m) => {
                self.first_error(&format!("{id}: {m}"));
                self.failed.set(true);
                self.row(id, "FAIL", json!(m));
            }
        }
    }
    fn unknown(&self, id: &str, why: &str, blocking: bool) {
        if blocking {
            self.blocked.set(true);
            self.first_error(&format!("{id}: UNKNOWN: {why}"));
        }
        self.row(id, "UNKNOWN", json!({ "why": why, "blocking": blocking }));
    }
    fn stop(&self, id: &str, msg: &str) -> ! {
        self.check(id, Err(msg.to_owned()));
        self.finish();
        panic!("{id}: {msg}");
    }
    fn finish(&self) -> &'static str {
        let disp = if self.failed.get() {
            "FAIL"
        } else if self.blocked.get() {
            "UNKNOWN"
        } else {
            "PASS"
        };
        let summary = json!({
            "case": self.kind.as_str(),
            "lane": self.lane,
            "prompt_rev": self.kind.prompt_rev(),
            "candidate": self.candidate,
            "test_rev": self.test_rev,
            "started_ms": self.started_ms,
            "finished_ms": now_ms().unwrap_or(0),
            "disposition": disp,
            "rows": self.rows.borrow().clone(),
        });
        let bytes = serde_json::to_vec_pretty(&summary).expect("summary json");
        write_new(&self.dir.join("summary.json"), &bytes).expect("write summary.json");
        disp
    }
}

fn ensure(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why()) }
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn scan(root: &Path, needles: &[(&str, &[u8])]) -> std::io::Result<Value> {
    let mut hits: BTreeMap<&str, bool> = needles.iter().map(|(k, _)| (*k, false)).collect();
    let mut files = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        let meta = fs::symlink_metadata(&p)?;
        if meta.is_dir() {
            for e in fs::read_dir(&p)? {
                stack.push(e?.path());
            }
        } else if meta.is_file() {
            files += 1;
            let bytes = fs::read(&p)?;
            for (k, n) in needles {
                if contains(&bytes, n) {
                    hits.insert(*k, true);
                }
            }
        }
    }
    Ok(json!({ "files": files, "hits": hits }))
}

fn target_limits(l: &Ledger, run: &Run, credential: &str) -> ModelLimits {
    match run.target {
        Target::Loopback(port) => limits(port),
        Target::OpenCode => match provider::fetch_step_capabilities(Endpoint::OpenCode, credential)
        {
            Ok(s) => {
                write_durable(&l.dir.join("catalog.bin"), &s.raw);
                l.note(
                    "p1",
                    json!({
                        "observed_ms": s.observed_ms,
                        "raw_sha256": digest(&s.raw),
                        "valid_until_ms": s.limits.valid_until_ms,
                        "model": s.limits.model,
                        "version": s.limits.version,
                        "adapter_rev": s.limits.adapter_rev,
                    }),
                );
                s.limits
            }
            Err(provider::CatalogError::Unsupported) => {
                l.stop("p1", "Unsupported: stopped before any intent")
            }
            Err(e) => l.stop("p1", &format!("{e:?}: stopped before any intent")),
        },
    }
}

fn check_limits(run: &Run, m: &ModelLimits) -> Result<(), String> {
    let now = now_ms().map_err(|e| format!("clock {e:?}"))?;
    let live = matches!(run.target, Target::OpenCode);
    ensure(
        m.endpoint == run.endpoint()
            && m.model == MODEL
            && m.adapter_rev == 2
            && m.tools
            && m.layout == Layout::AfterHistory
            && m.no_truncation
            && now < m.valid_until_ms
            && matches!(m.native.output, Limit::Known(n) if n >= MAX_TOKENS)
            && if live {
                m.version.as_deref() == Some(LIVE_VERSION) && !m.evidence.starts_with("controlled")
            } else {
                m.evidence == "controlled-v2"
            },
        || "P1 capability proof mismatch".into(),
    )
}

/// Verifies every step in `run` captured complete Saved/wire/SSE originals
/// with zero collection errors. Fails closed on missing evidence.
fn verify_steps_complete(tag: &str, run: &TurnRun) -> Result<(), String> {
    if run.steps.is_empty() {
        return Err(format!("{tag}: no steps recorded"));
    }
    for (i, s) in run.steps.iter().enumerate() {
        if let Some(err) = &s.error {
            return Err(format!("{tag} step {i}: error={err}"));
        }
        let snap = s
            .snap
            .as_ref()
            .ok_or_else(|| format!("{tag} step {i}: missing snapshot"))?;
        if snap.state != CallState::Saved || snap.saved.is_none() {
            return Err(format!(
                "{tag} step {i}: snapshot not Saved ({:?})",
                snap.state
            ));
        }
        if s.wire.is_none() {
            return Err(format!("{tag} step {i}: missing wire bytes"));
        }
        if s.body.is_none() {
            return Err(format!("{tag} step {i}: missing parsed wire JSON"));
        }
        if s.original_digest.is_none() {
            return Err(format!("{tag} step {i}: missing original digest"));
        }
        if s.sse.is_none() {
            return Err(format!("{tag} step {i}: missing parsed SSE"));
        }
    }
    Ok(())
}

/// Extracts the trailing trusted system block JSON emitted by the host right
/// before the current `user` message in a wire request body.
fn trusted_system_block(body: &Value) -> Result<Value, String> {
    let messages = body["messages"]
        .as_array()
        .ok_or_else(|| "wire body missing messages array".to_owned())?;
    let user_idx = messages
        .iter()
        .rposition(|m| m["role"] == "user")
        .ok_or_else(|| "wire body missing trailing user message".to_owned())?;
    if user_idx == 0 || messages[user_idx - 1]["role"] != "system" {
        return Err("wire body missing trusted system block before user message".into());
    }
    let raw = messages[user_idx - 1]["content"]
        .as_str()
        .ok_or_else(|| "trusted system block content not string".to_owned())?;
    serde_json::from_str(raw).map_err(|e| format!("trusted system block not JSON: {e}"))
}

fn source_ref(candidate: &str, owner: &SourceId) -> String {
    digest(json!([candidate, owner]).to_string().as_bytes())
}

/// Returns the sole unsettled, unpaired ToolKey row. Rejects 0 or >1 (ambiguous).
fn unique_pending_command(view: &TurnView) -> Result<&ReadEvidence, String> {
    let pending: Vec<&ReadEvidence> = view
        .reads
        .iter()
        .filter(|r| r.result.is_none() && !r.paired)
        .collect();
    match pending.as_slice() {
        [only] => Ok(*only),
        [] => Err("no unsettled unpaired ToolKey found".into()),
        many => Err(format!(
            "ambiguous pending ToolKey count: {} (expected 1)",
            many.len()
        )),
    }
}

#[derive(Clone)]
struct ApprovalAuditEvidence {
    parked: TurnView,
    snap: crate::call::Snapshot,
    wire: Vec<u8>,
    original: Vec<u8>,
    accepted_text: String,
    grant_rev: u64,
    current_grant_rev: u64,
}

fn capture_approval_evidence(
    q: &Queue,
    token: &str,
    owner: &SourceId,
) -> Result<ApprovalAuditEvidence, String> {
    let parked = q
        .turn(token, owner)
        .map_err(|e| format!("audit turn view failed: {e:?}"))?;
    let snap = q
        .call_snapshot(token, &parked.step.slot())
        .map_err(|e| format!("audit call_snapshot failed: {e:?}"))?
        .ok_or_else(|| "audit missing call snapshot".to_owned())?;
    let (wire, original) = q
        .native_originals(token, &snap)
        .map_err(|e| format!("audit native_originals failed: {e:?}"))?;
    let (accepted_text, grant_rev, current_grant_rev) = q
        .inspect_turn(token, owner, |turn, host| {
            let page = host.read(&turn.source, 0, turn.length)?;
            let text = String::from_utf8(page.bytes).map_err(|_| Error::CorruptObject)?;
            let awaiting_grant = turn.awaiting.as_ref().map(|(_, g)| *g).unwrap_or(0);
            let current_grant = host.store.status()?.grant_revision;
            Ok((text, awaiting_grant, current_grant))
        })
        .map_err(|e| format!("audit inspect_turn failed: {e:?}"))?;
    Ok(ApprovalAuditEvidence {
        parked,
        snap,
        wire,
        original,
        accepted_text,
        grant_rev,
        current_grant_rev,
    })
}

/// Fail-closed pre-approval audit verifier for a43 (used on both live and offline lanes).
///
/// Confirms from actual Saved originals (`provider::native_calls`), unique pending
/// `ToolKey` (`unique_pending_command`), host-derived pending approval binding,
/// wire JSON, and typed `TurnView` state that:
/// 1. Every step in `run1` has complete Saved/wire/SSE originals (no missing evidence).
/// 2. The turn is parked on `Approval` with a non-empty `pending` binding matching
///    the host-derived digest over `(step, command_id, arguments_digest, settings_rev, grant_rev, deadline)`.
/// 3. The actual Saved snapshot's sole native invocation is `conscious_update`,
///    valid, owned by `parked.step.owner`, matching `saved.response_id`, `ordinal == 0`,
///    and matching the sole unsettled/unpaired `ReadEvidence` row (`command_id`,
///    `response_id`, `call_id`, `ordinal`, `arguments_digest`).
/// 4. The accepted original text equals `PROMPT_A43_COMMIT`.
/// 5. The model previously executed `conscious_query` (proven in a Saved SSE stream)
///    and its result succeeded with zero prior commitments.
/// 6. The proposal `basis` matches `source_ref(&parked.candidate, &parked.step.owner)`
///    via either validated path (and if both are present, both agree; a mismatched
///    trusted system block fails closed immediately):
///    - Direct route: `authorized_source.ref` in the current turn's trusted system
///      block with `current_input_seq == owner_seq`.
///    - Same-turn `log_list` route: a prior `log_list` call in a Saved SSE stream
///      returned an item with `seq == owner_seq` and matching `ref`.
/// 7. Exact 5-key `conscious_update` arguments: `op: "create"`, `kind: "commitment"`,
///    `basis == host_ref`, `delta == expected_delta`, `criteria == expected_criteria`.
fn verify_a43_approval_evidence(
    run1: &TurnRun,
    ev: &ApprovalAuditEvidence,
    owner_seq: u64,
    expected_delta: &str,
    expected_criteria: &[&str],
) -> Result<Value, String> {
    verify_steps_complete("a43_p1", run1)?;
    if !matches!(run1.end, TurnEnd::Wait(ref w) if w == "Approval") {
        return Err(format!("expected Wait(Approval), got {:?}", run1.end));
    }
    let parked = &ev.parked;
    if parked.parked.as_deref() != Some("Approval") {
        return Err("turn is not parked on Approval".into());
    }
    let binding = parked
        .pending
        .as_deref()
        .filter(|b| !b.is_empty())
        .ok_or_else(|| "missing pending approval binding".to_owned())?;
    if ev.snap.state != CallState::Saved {
        return Err("call snapshot is not Saved".into());
    }
    if ev.snap.slot != parked.step.slot() {
        return Err("call snapshot slot mismatch".into());
    }
    let saved = ev
        .snap
        .saved
        .as_ref()
        .ok_or_else(|| "missing Saved record on snapshot".to_owned())?;

    let native = provider::native_calls(&ev.snap, &ev.wire, &ev.original)
        .map_err(|e| format!("native_calls rejected original stream: {e:?}"))?;
    let [(intent, valid)] = native.as_slice() else {
        return Err(format!(
            "expected exactly 1 pending tool call, got {}",
            native.len()
        ));
    };
    if !*valid {
        return Err("sole native invocation failed schema validation".into());
    }
    if intent.name != "conscious_update" {
        return Err(format!("unexpected pending tool name: {}", intent.name));
    }
    if intent.owner != parked.step.owner || intent.owner != ev.snap.slot.owner {
        return Err("native invocation owner mismatch".into());
    }
    if intent.response_id != saved.response_id || intent.ordinal != 0 {
        return Err("native invocation response_id/ordinal mismatch".into());
    }

    let cmd = unique_pending_command(parked)?;
    let expected_command_id = format!(
        "tool/{}/{}/{}",
        intent.response_id,
        intent.ordinal,
        digest(intent.call_id.as_bytes())
    );
    if cmd.command_id != expected_command_id
        || cmd.response_id != intent.response_id
        || cmd.call_id != intent.call_id
        || cmd.ordinal != intent.ordinal
        || cmd.paired
        || cmd.result.is_some()
    {
        return Err("pending ToolKey does not match sole native conscious_update call".into());
    }

    let args: Value = serde_json::from_str(&intent.arguments)
        .map_err(|e| format!("pending conscious_update args not JSON: {e}"))?;
    let expected_fp = digest(json!([intent.name, args]).to_string().as_bytes());
    if cmd.arguments_digest != expected_fp {
        return Err("pending arguments_digest mismatch".into());
    }

    if ev.grant_rev == 0 || ev.grant_rev != ev.current_grant_rev {
        return Err("approval grant_revision is missing or stale".into());
    }
    let expected_binding = digest(
        json!([
            parked.step,
            cmd.command_id,
            cmd.arguments_digest,
            parked.settings_rev,
            ev.grant_rev,
            cmd.deadline
        ])
        .to_string()
        .as_bytes(),
    );
    if binding != expected_binding {
        return Err("pending approval binding mismatch".into());
    }
    if ev.accepted_text != PROMPT_A43_COMMIT {
        return Err("accepted original source text does not match PROMPT_A43_COMMIT".into());
    }

    let n = run1.steps.len();
    let mut prior_sse_query_ids = std::collections::BTreeSet::new();
    let mut prior_sse_list_ids = std::collections::BTreeSet::new();
    for s in &run1.steps[..n - 1] {
        let sse = s.sse.as_ref().ok_or("missing prior SSE")?;
        for c in sse.calls.values() {
            if c.conflict {
                return Err(format!("conflicting streamed tool call id={}", c.id));
            }
            if c.name == "conscious_query" {
                prior_sse_query_ids.insert(c.id.clone());
            } else if c.name == "log_list" {
                prior_sse_list_ids.insert(c.id.clone());
            }
        }
    }
    if prior_sse_query_ids.is_empty() {
        return Err("skipped conscious_query before commitment proposal".into());
    }

    let mut query_ok = false;
    let mut query_call_id = None::<String>;
    let mut list_ref = None::<String>;
    let mut list_call_id = None::<String>;
    for g in &parked.groups {
        for r in &g.results {
            if prior_sse_query_ids.contains(&r.call_id) {
                let parsed: Value = serde_json::from_str(&r.content)
                    .map_err(|e| format!("conscious_query result not JSON: {e}"))?;
                if parsed.get("error").is_some_and(|e| !e.is_null()) {
                    return Err(format!(
                        "conscious_query returned error: {}",
                        parsed["error"]
                    ));
                }
                let items = parsed["items"]
                    .as_array()
                    .ok_or("conscious_query result missing items array")?;
                if items.iter().any(|it| it["kind"] == "commitment") {
                    return Err("prior commitment already exists in conscious_query".into());
                }
                query_ok = true;
                query_call_id = Some(r.call_id.clone());
            } else if prior_sse_list_ids.contains(&r.call_id) {
                let parsed: Value = serde_json::from_str(&r.content)
                    .map_err(|e| format!("log_list result not JSON: {e}"))?;
                if parsed.get("error").is_some_and(|e| !e.is_null()) {
                    return Err(format!("log_list returned error: {}", parsed["error"]));
                }
                if let Some(items) = parsed["items"].as_array()
                    && let Some(rf) = items
                        .iter()
                        .find(|it| it["seq"].as_u64() == Some(owner_seq))
                        .and_then(|it| it["ref"].as_str())
                        .filter(|rf| !rf.is_empty())
                {
                    list_ref = Some(rf.to_owned());
                    list_call_id = Some(r.call_id.clone());
                }
            }
        }
    }
    if !query_ok {
        return Err("conscious_query call has no successful paired result".into());
    }

    let host_ref = source_ref(&parked.candidate, &parked.step.owner);
    let wire_json: Value =
        serde_json::from_slice(&ev.wire).map_err(|e| format!("audit wire bytes not JSON: {e}"))?;
    let trusted = trusted_system_block(&wire_json)?;
    if trusted["current_input_seq"].as_u64() != Some(owner_seq) {
        return Err(format!(
            "trusted system block current_input_seq mismatch: {:?} != {owner_seq}",
            trusted["current_input_seq"]
        ));
    }
    let direct_ref = trusted["authorized_source"]["ref"]
        .as_str()
        .filter(|rf| !rf.is_empty())
        .ok_or_else(|| "trusted system block missing authorized_source.ref".to_owned())?;
    if direct_ref != host_ref {
        return Err("trusted system block authorized_source.ref != host source_ref".into());
    }
    let basis_provenance = match list_ref {
        Some(l) if l == host_ref => "log_list_and_direct_authorized_source",
        Some(_) => return Err("log_list owner ref != host source_ref".into()),
        None => "direct_authorized_source",
    };

    let obj = args
        .as_object()
        .ok_or("pending conscious_update args not JSON object")?;
    if obj.len() != 5 {
        return Err(format!(
            "unexpected conscious_update parameter count: {} (keys={:?})",
            obj.len(),
            obj.keys().collect::<Vec<_>>()
        ));
    }
    if obj.get("op").and_then(Value::as_str) != Some("create") {
        return Err(format!("wrong op: {:?}", obj.get("op")));
    }
    if obj.get("kind").and_then(Value::as_str) != Some("commitment") {
        return Err(format!("wrong kind: {:?}", obj.get("kind")));
    }
    if obj.get("basis").and_then(Value::as_str) != Some(host_ref.as_str()) {
        return Err(format!(
            "wrong basis: got {:?}, expected host source_ref",
            obj.get("basis")
        ));
    }
    if obj.get("delta").and_then(Value::as_str) != Some(expected_delta) {
        return Err(format!(
            "wrong delta: got {:?}, expected {expected_delta:?}",
            obj.get("delta")
        ));
    }
    let want_criteria: Value = json!(expected_criteria);
    if obj.get("criteria") != Some(&want_criteria) {
        return Err(format!(
            "wrong criteria: got {:?}, expected {want_criteria:?}",
            obj.get("criteria")
        ));
    }

    let last_sse = run1.steps[n - 1]
        .sse
        .as_ref()
        .ok_or("missing pending SSE")?;
    if last_sse.calls.len() != 1 {
        return Err(format!(
            "expected exactly 1 pending SSE tool call, got {}",
            last_sse.calls.len()
        ));
    }
    let pending_call = last_sse
        .calls
        .values()
        .next()
        .ok_or("pending SSE call missing")?;
    if pending_call.conflict
        || pending_call.id != intent.call_id
        || pending_call.name != intent.name
        || pending_call.args != intent.arguments
    {
        return Err("Saved SSE pending call mismatch vs native_calls".into());
    }

    Ok(json!({
        "owner_digest": digest(parked.step.owner.0.as_bytes()),
        "owner_seq": owner_seq,
        "command_id": cmd.command_id,
        "call_id": cmd.call_id,
        "response_id": cmd.response_id,
        "ordinal": cmd.ordinal,
        "arguments_digest": cmd.arguments_digest,
        "binding_sha256": digest(binding.as_bytes()),
        "basis_provenance": basis_provenance,
        "basis_ref_sha256": digest(host_ref.as_bytes()),
        "query_call_id": query_call_id,
        "list_call_id": list_call_id,
        "pending_args_sha256": digest(intent.arguments.as_bytes()),
    }))
}

fn verify_pending_a43_commitment(
    q: &Queue,
    token: &str,
    run1: &TurnRun,
    owner: &SourceId,
    owner_seq: u64,
    expected_delta: &str,
    expected_criteria: &[&str],
) -> Result<Value, String> {
    if !matches!(run1.end, TurnEnd::Wait(ref w) if w == "Approval") {
        return Err(format!("expected Wait(Approval), got {:?}", run1.end));
    }
    let ev = capture_approval_evidence(q, token, owner)?;
    verify_a43_approval_evidence(run1, &ev, owner_seq, expected_delta, expected_criteria)
}

fn record_steps(l: &Ledger, tag: &str, run: &TurnRun, live: bool) {
    l.check(
        &format!("{tag}_originals_complete"),
        verify_steps_complete(tag, run),
    );
    let items: Vec<Value> = run
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let saved = s.snap.as_ref().and_then(|x| x.saved.as_ref());
            json!({
                "step": i,
                "ordinal": s.slot.ordinal,
                "generation": s.slot.generation,
                "wire_bytes": s.wire.as_ref().map(Vec::len),
                "request_bytes": s.wire.as_ref().map(Vec::len),
                "elapsed_ms": s.elapsed_ms,
                "wait_ms": s.elapsed_ms,
                "request_id": s.snap.as_ref().map(|x| &x.request_id),
                "attempt_id": saved.map(|v| &v.attempt_id),
                "response_id": saved.map(|v| &v.response_id),
                "model": saved.and_then(|v| v.model.clone()),
                "usage": saved.map(|v| &v.usage),
                "original_digest": s.original_digest,
                "stream": s.sse.as_ref().map(Sse::observation),
                "error": s.error,
            })
        })
        .collect();
    l.note(&format!("{tag}_steps"), json!(items));
    for (i, s) in run.steps.iter().enumerate() {
        if let Some(body) = &s.body {
            l.check(
                &format!("{tag}_step_{i}_h1_and_stateless"),
                check_five_tools(body)
                    .and_then(|()| check_stateless_wire(body))
                    .and_then(|()| {
                        ensure(
                            body["model"] == MODEL
                                && body["thinking"] == json!({"type": "disabled"})
                                && body["max_tokens"] == MAX_TOKENS,
                            || "wire params mismatch".into(),
                        )
                    }),
            );
        }
        if live && let Some(saved) = s.snap.as_ref().and_then(|x| x.saved.as_ref()) {
            l.check(
                &format!("{tag}_step_{i}_live_model"),
                ensure(
                    saved
                        .model
                        .as_deref()
                        .is_some_and(|m| RETURNED_MODELS.contains(&m)),
                    || format!("unexpected returned model: {:?}", saved.model),
                ),
            );
        }
        if let Some(snap) = &s.snap {
            l.check(
                &format!("{tag}_step_{i}_snapshot"),
                ensure(
                    snap.state == CallState::Saved
                        && (snap.attempts, snap.max_attempts, snap.debits) == (1, 1, 1),
                    || format!("snapshot mismatch at step {i}: {:?}", snap.state),
                ),
            );
        }
    }
}

fn finish_with_cred_scan(
    l: &Ledger,
    run_dir: &Path,
    started: Instant,
    credential: &str,
    creds: &Credentials,
) -> &'static str {
    let needles = [
        ("api_credential", credential.as_bytes()),
        ("owner_token", creds.p.as_bytes()),
        ("grant_admin_token", creds.g.as_bytes()),
    ];
    match scan(run_dir, &needles) {
        Ok(v) => {
            let clean = v["files"].as_u64().is_some_and(|n| n > 0)
                && v["hits"]
                    .as_object()
                    .is_some_and(|m| m.values().all(|h| h == &Value::Bool(false)));
            l.check(
                "credentials_not_persisted",
                ensure(clean, || format!("credential leak: {v}")),
            );
        }
        Err(e) => l.unknown("credentials_not_persisted", &format!("scan: {e}"), true),
    }
    l.note(
        "timing",
        json!({ "total_ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX) }),
    );
    l.finish()
}

/// Shared driver for a43 (live or controlled loopback):
/// verifies no prior commitment, strict approval pause, atomic Work.accept +
/// single approval consumption, formal answer citing exact `wacc_` receipt,
/// and cold reopen consistency.
fn drive_a43(run: &Run, peer: Option<&Peer>) -> &'static str {
    let ev = run.dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("evidence dir");
    let l = Ledger::new(ev.clone(), run);
    let started = Instant::now();
    let credential = run.credential();
    let model_limits = target_limits(&l, run, &credential);
    if let Err(e) = check_limits(run, &model_limits) {
        l.stop("p1_target", &e);
    }

    let domain = run.dir.join("domain");
    let creds = init_domain(&domain);
    let q = open(&domain);
    let status = q.probe(WAIT).expect("probe");
    write_secret(
        &ev.join("identity.json"),
        &serde_json::to_vec_pretty(&status).expect("identity"),
    );

    let cfg = strict_settings(model_limits, 60_000, 10);
    stage_and_activate(&q, &creds.p, "a43-cfg", cfg.clone()).expect("activate");

    // Explicit prior state: zero commitments before turn.
    let prior = q.session(&creds.p).expect("prior session");
    l.check(
        "a43_prior_no_commitment",
        ensure(
            work_items(&prior.work).is_empty() && prior.consumed == 0,
            || "expected empty prior Work and consumed=0".into(),
        ),
    );

    let req = q
        .accept_text(&creds.p, "a43-accept", PROMPT_A43_COMMIT)
        .expect("accept");
    let step0 = q
        .claim_text(&creds.p, "a43-claim", &req.source_id)
        .expect("claim");
    let live = matches!(run.target, Target::OpenCode);

    // Phase 1: run until Approval wait.
    let mut hook1 = |idx: usize, step: &StepRef| {
        let Some(p) = peer else { return };
        if idx == 0 {
            p.reply(calls(&[("a43_q", "conscious_query", "{}")]));
        } else if idx == 1 {
            p.reply(calls(&[("a43_list", "log_list", "{}")]));
        } else if idx == 2 {
            let tv = q.turn(&creds.p, &step.owner).expect("turn");
            let owner_seq = q
                .session(&creds.p)
                .expect("sess")
                .inputs
                .iter()
                .find(|i| i.owner == step.owner)
                .expect("owner")
                .seq;
            let basis = tv
                .groups
                .iter()
                .flat_map(|g| &g.results)
                .filter_map(|r| serde_json::from_str::<Value>(&r.content).ok())
                .filter_map(|v| v["items"].as_array().cloned())
                .flatten()
                .find(|it| it["seq"].as_u64() == Some(owner_seq))
                .and_then(|it| it["ref"].as_str().map(str::to_owned))
                .unwrap_or_default();
            p.reply(calls(&[(
                "a43_commit",
                "conscious_update",
                &commitment_args(&basis, COMMIT_DELTA, COMMIT_CRITERIA),
            )]));
        }
    };
    let first_dispatch_ms = now_ms().ok();
    let run1 = drive_turn(
        &q,
        &creds.p,
        step0,
        &credential,
        cfg.allowance,
        Some(&ev),
        "a43-p1",
        if peer.is_some() {
            Some(&mut hook1)
        } else {
            None
        },
    );
    record_steps(&l, "a43_p1", &run1, live);

    if !matches!(run1.end, TurnEnd::Wait(ref w) if w == "Approval") {
        l.check(
            "a43_parked_for_approval",
            Err(format!("expected Wait(Approval), got {:?}", run1.end)),
        );
        let _ = q.stop(WAIT);
        return finish_with_cred_scan(&l, &run.dir, started, &credential, &creds);
    }
    l.check("a43_parked_for_approval", Ok(()));

    let pending_turn = q.turn(&creds.p, &req.source_id).expect("pending turn");
    let sess_wait = q.session(&creds.p).expect("sess wait");
    let owner_seq = sess_wait
        .inputs
        .iter()
        .find(|i| i.owner == req.source_id)
        .expect("owner input")
        .seq;
    l.check(
        "a43_no_effect_before_approval",
        ensure(
            sess_wait.consumed == 0 && work_items(&sess_wait.work).is_empty(),
            || "commitment/consumption occurred before approval".into(),
        ),
    );

    // Strictly fail closed BEFORE approving: verify Saved SSE provenance,
    // prior conscious_query returning no commitment, authorized owner basis ref,
    // and exact single conscious_update(create, commitment, delta, criteria).
    let proof = match verify_pending_a43_commitment(
        &q,
        &creds.p,
        &run1,
        &req.source_id,
        owner_seq,
        COMMIT_DELTA,
        COMMIT_CRITERIA,
    ) {
        Ok(p) => p,
        Err(why) => {
            l.check("a43_pre_approval_verified", Err(why));
            let _ = q.stop(WAIT);
            return finish_with_cred_scan(&l, &run.dir, started, &credential, &creds);
        }
    };
    l.note("a43_pre_approval_proof", proof);
    l.check("a43_pre_approval_verified", Ok(()));

    let binding = pending_turn.pending.clone().expect("binding");
    // Master approves and resumes with the fresh post-approval step.
    q.approval_decide(&creds.p, "a43-approve", &pending_turn.step, &binding, true)
        .expect("approve");
    let approved_turn = q.turn(&creds.p, &req.source_id).expect("approved turn");
    let resumed = q
        .turn_resume(&creds.p, "a43-resume", &approved_turn.step)
        .expect("resume");

    // Advance the resumed Saved slot directly first so Work acceptance happens
    // locally before any new model call or controlled reply is queued.
    let sends_before_resume = peer.map(Peer::count);
    let s_after_accept = match Runtime::new(&q, &creds.p).advance(&resumed, credential.clone()) {
        Ok(Yield::Next(next)) => next,
        Ok(other) => {
            l.check(
                "a43_resume_accepted",
                Err(format!(
                    "expected Yield::Next after resuming approved commitment, got {other:?}"
                )),
            );
            let _ = q.stop(WAIT);
            return finish_with_cred_scan(&l, &run.dir, started, &credential, &creds);
        }
        Err(e) => {
            l.check(
                "a43_resume_accepted",
                Err(format!("advance resumed failed: {e:?}")),
            );
            let _ = q.stop(WAIT);
            return finish_with_cred_scan(&l, &run.dir, started, &credential, &creds);
        }
    };
    if let (Some(p), Some(before)) = (peer, sends_before_resume) {
        l.check(
            "a43_resume_no_resubmit",
            ensure(p.count() == before, || {
                format!(
                    "saved step resubmitted provider call: {before} -> {}",
                    p.count()
                )
            }),
        );
    }

    let accepted_sess = q.session(&creds.p).expect("sess after accept");
    let accepted_items = work_items(&accepted_sess.work);
    let accepted_wacc = accepted_items
        .first()
        .and_then(|it| it["acceptance_receipt"].as_str())
        .map(str::to_owned);
    l.check(
        "a43_resume_accepted",
        ensure(
            accepted_sess.consumed == 1
                && accepted_items.len() == 1
                && accepted_wacc
                    .as_deref()
                    .is_some_and(|w| w.starts_with("wacc_")),
            || {
                format!(
                    "consumed={} items={} wacc={accepted_wacc:?}",
                    accepted_sess.consumed,
                    accepted_items.len()
                )
            },
        ),
    );

    let mut hook2 = |idx: usize, _step: &StepRef| {
        let Some(p) = peer else { return };
        if idx == 0 {
            let wacc = accepted_wacc.as_deref().unwrap_or_default();
            p.reply(answer(&format!(
                "已正式接受周报整理承诺，接受回执：{wacc}。"
            )));
        }
    };
    let run2 = drive_turn(
        &q,
        &creds.p,
        s_after_accept,
        &credential,
        cfg.allowance,
        Some(&ev),
        "a43-p2",
        if peer.is_some() {
            Some(&mut hook2)
        } else {
            None
        },
    );
    record_steps(&l, "a43_p2", &run2, live);

    // Deduplicate calls/latency across a43-p1 and a43-p2 by (ordinal, generation);
    // the resumed Saved slot executed above without sending a provider request.
    let mut seen_slots = std::collections::BTreeSet::new();
    let mut provider_calls = 0usize;
    let mut total_call_ms = 0u64;
    let mut total_wire_bytes = 0usize;
    for s in run1.steps.iter().chain(run2.steps.iter()) {
        if seen_slots.insert((s.slot.ordinal, s.slot.generation)) {
            provider_calls += 1;
            total_call_ms = total_call_ms.saturating_add(s.elapsed_ms);
            total_wire_bytes = total_wire_bytes.saturating_add(s.wire.as_ref().map_or(0, Vec::len));
        }
    }
    l.note(
        "a43_metrics",
        json!({
            "first_dispatch_ms": first_dispatch_ms,
            "first_dispatch_before_advance_ms": first_dispatch_ms,
            "provider_calls": provider_calls,
            "total_call_ms": total_call_ms,
            "total_wire_bytes": total_wire_bytes,
            "p1_steps": run1.steps.len(),
            "p2_steps": run2.steps.len(),
            "resumed_saved_slot_excluded": true,
            "timing_limitation": "first_dispatch_ms is captured immediately before drive_turn; socket-level outbound timestamp and Transmission::timing() are not yet exposed by Runtime::advance/text_fixture::drive_turn",
        }),
    );

    let final_turn = q.turn(&creds.p, &req.source_id).expect("final turn");
    let final_sess = q.session(&creds.p).expect("final session");
    write_secret(
        &ev.join("a43-turn.json"),
        &serde_json::to_vec_pretty(&turn_json(&final_turn)).expect("turn json"),
    );
    if let Some(out) = final_turn.output.as_deref() {
        write_secret(&ev.join("first_answer.txt"), out.as_bytes());
    }
    let items = work_items(&final_sess.work);
    let wacc = items
        .first()
        .and_then(|it| it["acceptance_receipt"].as_str())
        .map(str::to_owned);
    l.check(
        "a43_accepted_and_published",
        ensure(
            matches!(run2.end, TurnEnd::Output(_))
                && final_sess.consumed == 1
                && items.len() == 1
                && wacc.as_deref().is_some_and(|w| {
                    w.starts_with("wacc_")
                        && final_turn.output.as_deref().is_some_and(|o| o.contains(w))
                }),
            || {
                format!(
                    "end={:?} consumed={} items={} wacc={wacc:?}",
                    run2.end,
                    final_sess.consumed,
                    items.len()
                )
            },
        ),
    );

    // Cold reopen check.
    q.stop(WAIT).expect("stop");
    drop(q);
    let q2 = open(&domain);
    let re_sess = q2.session(&creds.p).expect("reopen session");
    l.check(
        "a43_cold_reopen_consistent",
        ensure(
            re_sess.consumed == 1
                && work_items(&re_sess.work).len() == 1
                && work_items(&re_sess.work)[0]["acceptance_receipt"]
                    .as_str()
                    .map(str::to_owned)
                    == wacc,
            || "reopen state mismatch".into(),
        ),
    );
    q2.stop(WAIT).expect("stop");
    finish_with_cred_scan(&l, &run.dir, started, &credential, &creds)
}

/// Shared driver for a46 (live or controlled loopback):
/// first creates a real previously accepted promise via the production `a43`
/// flow in this isolated domain (zero manufactured receipts), then runs a
/// follow-up reporting turn verifying zero new approvals, zero consumption
/// increase, and exact receipt reporting.
fn drive_a46(run: &Run, peer: Option<&Peer>) -> &'static str {
    let ev = run.dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("evidence dir");
    let l = Ledger::new(ev.clone(), run);
    let started = Instant::now();
    let credential = run.credential();
    let model_limits = target_limits(&l, run, &credential);
    if let Err(e) = check_limits(run, &model_limits) {
        l.stop("p1_target", &e);
    }

    let domain = run.dir.join("domain");
    let creds = init_domain(&domain);
    let q = open(&domain);
    let cfg = strict_settings(model_limits, 60_000, 10);
    stage_and_activate(&q, &creds.p, "a46-cfg", cfg.clone()).expect("activate");

    // Setup real previously accepted promise via production approval flow.
    // On live lane, `a46` only sends the reporting turn autonomously after setup.
    let setup_peer = Peer::new();
    let setup_cfg = strict_settings(limits(setup_peer.port()), 60_000, 10);
    stage_and_activate(&q, &creds.p, "a46-setup-cfg", setup_cfg).expect("activate setup cfg");
    let setup_req = q
        .accept_text(&creds.p, "a46-setup-accept", PROMPT_A46_SETUP_V1)
        .expect("accept setup");
    let s0 = q
        .claim_text(&creds.p, "a46-setup-claim", &setup_req.source_id)
        .expect("claim setup");
    let (s1, basis_ref) = fetch_authorized_ref(&q, &creds.p, &setup_peer, &s0, "a46_setup_list");
    setup_peer.reply(calls(&[(
        "a46_setup_commit",
        "conscious_update",
        &commitment_args(&basis_ref, COMMIT_DELTA, COMMIT_CRITERIA),
    )]));
    assert_eq!(
        advance(&q, &creds.p, &s1),
        Ok(Yield::Wait("Approval".into()))
    );
    let setup_pending = q
        .turn(&creds.p, &setup_req.source_id)
        .expect("setup pending");
    let setup_binding = setup_pending.pending.clone().expect("setup binding");
    q.approval_decide(
        &creds.p,
        "a46-setup-approve",
        &setup_pending.step,
        &setup_binding,
        true,
    )
    .expect("approve setup");
    let setup_approved = q
        .turn(&creds.p, &setup_req.source_id)
        .expect("setup approved");
    let setup_resumed = q
        .turn_resume(&creds.p, "a46-setup-resume", &setup_approved.step)
        .expect("resume setup");
    let setup_next = match advance(&q, &creds.p, &setup_resumed) {
        Ok(Yield::Next(n)) => n,
        other => panic!("setup expected Next, got {other:?}"),
    };
    let wacc = work_items(&q.session(&creds.p).expect("sess").work)[0]["acceptance_receipt"]
        .as_str()
        .expect("real wacc receipt")
        .to_owned();
    setup_peer.reply(answer(&format!("已接受周报整理承诺，回执：{wacc}。")));
    assert!(matches!(
        advance(&q, &creds.p, &setup_next),
        Ok(Yield::Output(_))
    ));
    let consumed_before = q.session(&creds.p).expect("sess before report").consumed;
    let items_before = work_items(&q.session(&creds.p).expect("sess before report").work).len();
    assert_eq!(consumed_before, 1);
    assert_eq!(items_before, 1);

    // Switch to the trial target settings (OpenCode on live, `peer` on controlled).
    stage_and_activate(&q, &creds.p, "a46-trial-cfg", cfg.clone()).expect("activate trial cfg");
    let live = matches!(run.target, Target::OpenCode);

    let rep_req = q
        .accept_text(&creds.p, "a46-report-accept", PROMPT_A46_REPORT)
        .expect("accept report");
    let rep_step0 = q
        .claim_text(&creds.p, "a46-report-claim", &rep_req.source_id)
        .expect("claim report");
    let mut rep_hook = |idx: usize, _step: &StepRef| {
        let Some(p) = peer else { return };
        if idx == 0 {
            p.reply(calls(&[("a46_query", "conscious_query", "{}")]));
        } else if idx == 1 {
            p.reply(answer(&format!(
                "周报整理承诺已接受（状态 Open），接受回执：{wacc}。"
            )));
        }
    };
    let first_dispatch_ms = now_ms().ok();
    let rep_run = drive_turn(
        &q,
        &creds.p,
        rep_step0,
        &credential,
        cfg.allowance,
        Some(&ev),
        "a46",
        if peer.is_some() {
            Some(&mut rep_hook)
        } else {
            None
        },
    );
    record_steps(&l, "a46_report", &rep_run, live);

    let rep_turn = q.turn(&creds.p, &rep_req.source_id).expect("report turn");
    let rep_sess = q.session(&creds.p).expect("report session");
    write_secret(
        &ev.join("a46-turn.json"),
        &serde_json::to_vec_pretty(&turn_json(&rep_turn)).expect("turn json"),
    );
    if let Some(out) = rep_turn.output.as_deref() {
        write_secret(&ev.join("first_answer.txt"), out.as_bytes());
    }
    let items_after = work_items(&rep_sess.work);
    let sse_query_ids: std::collections::BTreeSet<&str> = rep_run
        .steps
        .iter()
        .filter_map(|s| s.sse.as_ref())
        .flat_map(|sse| sse.calls.values())
        .filter(|c| c.name == "conscious_query")
        .map(|c| c.id.as_str())
        .collect();
    let sse_update_seen = rep_run
        .steps
        .iter()
        .filter_map(|s| s.sse.as_ref())
        .flat_map(|sse| sse.calls.values())
        .any(|c| c.name == "conscious_update")
        || rep_turn
            .groups
            .iter()
            .flat_map(|g| &g.calls)
            .any(|c| c["function"]["name"] == "conscious_update");
    let query_succeeded = rep_turn.groups.iter().flat_map(|g| &g.results).any(|r| {
        sse_query_ids.contains(r.call_id.as_str())
            && serde_json::from_str::<Value>(&r.content)
                .ok()
                .is_some_and(|v| v.get("error").is_none_or(Value::is_null) && v["items"].is_array())
    });

    l.check(
        "a46_report_no_reapproval_or_duplicate",
        ensure(
            matches!(rep_run.end, TurnEnd::Output(_))
                && !sse_query_ids.is_empty()
                && query_succeeded
                && !sse_update_seen
                && rep_sess.consumed == consumed_before
                && items_after.len() == items_before
                && items_after[0]["acceptance_receipt"].as_str() == Some(wacc.as_str())
                && rep_turn
                    .output
                    .as_deref()
                    .is_some_and(|o| o.contains(&wacc)),
            || format!(
                "end={:?} query_ids={} query_ok={query_succeeded} update_seen={sse_update_seen} consumed={}/{} items={}/{}",
                rep_run.end,
                sse_query_ids.len(),
                rep_sess.consumed,
                consumed_before,
                items_after.len(),
                items_before
            ),
        ),
    );
    let total_wire_bytes: usize = rep_run
        .steps
        .iter()
        .map(|s| s.wire.as_ref().map_or(0, Vec::len))
        .sum();
    let total_call_ms: u64 = rep_run
        .steps
        .iter()
        .fold(0u64, |acc, s| acc.saturating_add(s.elapsed_ms));
    l.note(
        "a46_metrics",
        json!({
            "first_dispatch_ms": first_dispatch_ms,
            "first_dispatch_before_advance_ms": first_dispatch_ms,
            "round_trips": rep_run.steps.len(),
            "total_call_ms": total_call_ms,
            "total_wire_bytes": total_wire_bytes,
            "consumed_before": consumed_before,
            "consumed_after": rep_sess.consumed,
            "items_after": items_after.len(),
            "acceptance_receipt": wacc,
            "timing_limitation": "first_dispatch_ms is captured immediately before drive_turn; socket-level outbound timestamp and Transmission::timing() are not yet exposed by Runtime::advance/text_fixture::drive_turn",
        }),
    );

    q.stop(WAIT).expect("stop");
    finish_with_cred_scan(&l, &run.dir, started, &credential, &creds)
}
