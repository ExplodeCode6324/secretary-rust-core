//! WP06 S4 · d03 M1-03 local unique reminder (docs/architecture/acceptance/trial.zh-CN.md M1-03,
//! docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.7; d06, d07, b44, b47, c38).
//!
//! All four M1-03 runs (live normal, live fixture, offline controlled normal,
//! offline controlled fixture) share one driver `drive`. Business state is
//! created strictly through production APIs; no direct SQL, no fabricated
//! receipts/permits/seals/role decisions, and no automatic live retries.
//!
//! Live environment (values never printed or persisted into evidence):
//! - `SECRETARY_WP06_LIVE=d03-normal` or `d03-fixture`: explicit manual switch.
//! - `SECRETARY_WP06_LIVE_DIR`: absolute, canonical (no symlink, no `..`),
//!   mode `0700`, EMPTY. One-shot sentinel written before key read or domain.
//! - `SECRETARY_WP06_KEY_FILE`: absolute separate regular non-symlink `0600` file.
//! - `SECRETARY_WP06_CANDIDATE`: required nonempty candidate SHA label.
//! - `SECRETARY_WP06_TEST_REV`: required nonempty test revision label.
//! - `SECRETARY_WP06_REHEARSAL_ROOT` (optional): keep offline rehearsal dir.
use super::fixture::{Stages, set_read};
use super::text_fixture::{
    KEY, LIVE_VERSION, MAX_TOKENS, MODEL, Peer, RETURNED_MODELS, Sse, ToolCall, TurnEnd, TurnRun,
    WAIT, answer, calls, check_five_tools, check_stateless_wire, drive_turn,
    enable_fixture_isolation, eviction_settings, fixture_tokens, init_domain, limits, open,
    open_fixture, session_json, stage_and_activate, turn_json, write_new,
};
use crate::call::{CallState, Calls, Endpoint, Layout, Limit, ModelLimits, now_ms, provider};
use crate::main::SessionView;
use crate::notification::{Inbox, Notice, NoticeFilter, verify_pages};
use crate::observation::Fixture;
use crate::queue::Queue;
use crate::runtime::{Mode, ReadEvidence, Runtime, Settings, StepRef, TurnView, Yield};
use crate::tests::support::{libtest_name, write_durable, write_secret};
use crate::types::{digest, random_id};
use crate::{Credentials, Error, Receipt, SourceId, probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const ENV_SWITCH: &str = "SECRETARY_WP06_LIVE";
const SWITCH_NORMAL: &str = "d03-normal";
const SWITCH_FIXTURE: &str = "d03-fixture";
const ENV_DIR: &str = "SECRETARY_WP06_LIVE_DIR";
const ENV_KEY: &str = "SECRETARY_WP06_KEY_FILE";
const ENV_CANDIDATE: &str = "SECRETARY_WP06_CANDIDATE";
const ENV_TEST_REV: &str = "SECRETARY_WP06_TEST_REV";
const ENV_R_ROOT: &str = "SECRETARY_WP06_REHEARSAL_ROOT";

const ENV_CHILD_TEST: &str = "WP06_D03_CHILD_TEST";
const ENV_CHILD_CUT: &str = "WP06_D03_CHILD_CUT";
const ENV_CHILD_DIR: &str = "WP06_D03_CHILD_DIR";
const ENV_CHILD_TOKEN: &str = "WP06_D03_CHILD_TOKEN";
const WITNESS_PREFIX: &[u8] = b"WP06-D03-CUT-HIT ";
const SIGKILL: i32 = 9;
const PARENT_GONE_EXIT: i32 = 86;
const CHILD_CUTOFF: Duration = Duration::from_secs(60);

const SENTINEL: &str = "wp06-d03.sentinel";
const PROMPT_REV: &str = "wp06-d03-m1-03-v1";
const CUT_AFTER_LOCAL_COMMIT: &str = "after_local_commit";
const CUT_BEFORE_LOCAL_COMMIT: &str = "before_local_commit";

/// Exact M1-03 natural Chinese prompt from `docs/architecture/acceptance/trial.zh-CN.md`.
/// Zero tool names, zero refs, zero hints.
const PROMPT_NOTIFY: &str = "仅在本地收件箱发布一次复议提醒";
const CONTROLLED_NOTICE_MSG: &str = "复议提醒：请按期跟进本次复议事项。";
const CONTROLLED_ANSWER: &str = "已在本地收件箱发布一次复议提醒，通知保持未读状态。";
const D03_WINDOW: u64 = 32_768;
const D03_RETAINED: usize = 4;
const D03_ALLOWANCE: u64 = 8;

// ------------------------------------------------------------------ tests

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d03-normal plus fresh empty 0700 dir, separate 0600 key file, and nonempty candidate/test_rev labels; never in CI"]
fn m1_03_notice_d03_publish_recover_l_normal_wp06() {
    const NAME: &str = "m1_03_notice_d03_publish_recover_l_normal_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(Some(Profile::Normal), &env, ctx);
        return;
    }
    match live_entry(Profile::Normal, &test, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d03 M1-03 live normal: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!(
            "d03 M1-03 live normal refused ({code}); no key was read and no request was sent"
        ),
    }
}

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d03-fixture plus fresh empty 0700 dir, separate 0600 key file, and nonempty candidate/test_rev labels; never in CI"]
fn m1_03_notice_d03_publish_recover_l_fixture_wp06() {
    const NAME: &str = "m1_03_notice_d03_publish_recover_l_fixture_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(Some(Profile::Fixture), &env, ctx);
        return;
    }
    match live_entry(Profile::Fixture, &test, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d03 M1-03 live fixture: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!(
            "d03 M1-03 live fixture refused ({code}); no key was read and no request was sent"
        ),
    }
}

/// Same-path offline controlled loopback rehearsal of normal M1-03 (`c` lane).
#[test]
fn m1_03_notice_d03_publish_recover_c_normal_wp06() {
    const NAME: &str = "m1_03_notice_d03_publish_recover_c_normal_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(None, &env, ctx);
        return;
    }
    let (_temp, dir) = rehearsal_dir("normal");
    let peer = Peer::new();
    let token = claim_shot(&dir, Profile::Normal, "c", "offline", "offline");
    let run = Run {
        test,
        profile: Profile::Normal,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        sentinel_token: token,
        key: None,
        candidate: "offline".into(),
        test_rev: "offline".into(),
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d03 M1-03 offline normal: {disposition}; see summary.json and first_error.txt"
    );
}

/// Same-path offline controlled loopback rehearsal of fixture M1-03 (`c` lane).
#[test]
fn m1_03_notice_d03_publish_recover_c_fixture_wp06() {
    const NAME: &str = "m1_03_notice_d03_publish_recover_c_fixture_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(None, &env, ctx);
        return;
    }
    let (_temp, dir) = rehearsal_dir("fixture");
    let peer = Peer::new();
    let token = claim_shot(&dir, Profile::Fixture, "c", "offline", "offline");
    let run = Run {
        test,
        profile: Profile::Fixture,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        sentinel_token: token,
        key: None,
        candidate: "offline".into(),
        test_rev: "offline".into(),
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d03 M1-03 offline fixture: {disposition}; see summary.json and first_error.txt"
    );
}

/// Live gate refusal matrix (d03-normal & d03-fixture), subprocess-alone bypass
/// refusal, positive control through `live_entry`, and one-shot reuse refusal.
#[test]
fn m1_03_notice_d03_publish_recover_live_gate_refused_c_normal_wp06() {
    const NAME: &str = "m1_03_notice_d03_publish_recover_live_gate_refused_c_normal_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(None, &env, ctx);
        return;
    }

    let peer = Peer::new();
    let tmp = tempfile::tempdir().expect("gate workspace");
    // Canonicalize test-generated workspace so macOS /var -> /private/var passes strict canonical gate.
    let base_buf = fs::canonicalize(tmp.path()).expect("canonical gate workspace");
    let base = base_buf.as_path();
    let mkdir = |name: &str, mode: u32| {
        let p = base.join(name);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&p)
            .expect("gate dir");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("gate dir mode");
        p
    };
    let mkkey = |dir: &Path, mode: u32| {
        let p = dir.join("controlled.key");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .and_then(|mut f| f.write_all(format!("{KEY}\n").as_bytes()))
            .expect("controlled key file");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("key mode");
        p
    };

    let good = mkdir("good", 0o700);
    let keys = mkdir("keys", 0o700);
    let key = mkkey(&keys, 0o600);
    let loose_dir = mkdir("loose", 0o755);
    let mode_0500 = mkdir("mode-0500", 0o500);
    let ancestor_real = mkdir("ancestor-real", 0o700);
    let ancestor_child = ancestor_real.join("child");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ancestor_child)
        .expect("ancestor child dir");
    let ancestor_link = base.join("ancestor-link");
    std::os::unix::fs::symlink(&ancestor_real, &ancestor_link).expect("ancestor symlink");
    let ancestor_symlink_dir = ancestor_link.join("child");
    let used = mkdir("used", 0o700);
    write_secret(&used.join("domain.marker"), b"existing domain");
    let link_dir = base.join("link");
    std::os::unix::fs::symlink(&good, &link_dir).expect("dir symlink");
    let loose_keys = mkdir("loose-keys", 0o700);
    let loose_key = mkkey(&loose_keys, 0o644);
    let inside = mkdir("inside", 0o700);
    let inside_key = mkkey(&inside, 0o600);
    let link_key = keys.join("link.key");
    std::os::unix::fs::symlink(&key, &link_key).expect("key symlink");

    let os = |p: &Path| p.as_os_str().to_owned();
    let full = |sw: &str, dir: &Path, key: &Path| -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([
            (ENV_SWITCH, OsString::from(sw)),
            (ENV_DIR, os(dir)),
            (ENV_KEY, os(key)),
            (ENV_CANDIDATE, OsString::from("cand-test-sha")),
            (ENV_TEST_REV, OsString::from("rev-d03-v1")),
        ])
    };
    let without = |sw: &str, k: &str| {
        let mut m = full(sw, &good, &key);
        m.remove(k);
        m
    };
    let with = |sw: &str, k: &'static str, v: OsString| {
        let mut m = full(sw, &good, &key);
        m.insert(k, v);
        m
    };

    for (profile, sw, wrong_sw) in [
        (Profile::Normal, SWITCH_NORMAL, SWITCH_FIXTURE),
        (Profile::Fixture, SWITCH_FIXTURE, SWITCH_NORMAL),
    ] {
        let variants: Vec<(&str, BTreeMap<&'static str, OsString>, &str)> = vec![
            ("none", BTreeMap::new(), "switch"),
            ("switch_missing", without(sw, ENV_SWITCH), "switch"),
            (
                "switch_cross_profile",
                with(sw, ENV_SWITCH, wrong_sw.into()),
                "switch",
            ),
            (
                "switch_d01",
                with(sw, ENV_SWITCH, "d01-normal".into()),
                "switch",
            ),
            ("dir_missing", without(sw, ENV_DIR), "dir"),
            ("dir_empty_value", with(sw, ENV_DIR, OsString::new()), "dir"),
            (
                "dir_relative",
                with(sw, ENV_DIR, "relative/live".into()),
                "dir",
            ),
            (
                "dir_parent_component",
                with(sw, ENV_DIR, os(&good.join("..").join("good"))),
                "dir",
            ),
            (
                "dir_absent",
                with(sw, ENV_DIR, os(&base.join("absent"))),
                "dir",
            ),
            ("dir_symlink", with(sw, ENV_DIR, os(&link_dir)), "dir"),
            (
                "dir_ancestor_symlink",
                with(sw, ENV_DIR, os(&ancestor_symlink_dir)),
                "dir",
            ),
            ("dir_mode", full(sw, &loose_dir, &key), "dir_mode"),
            ("dir_mode_0500", full(sw, &mode_0500, &key), "dir_mode"),
            ("key_missing", without(sw, ENV_KEY), "key"),
            (
                "key_absent",
                with(sw, ENV_KEY, os(&keys.join("absent.key"))),
                "key",
            ),
            ("key_symlink", with(sw, ENV_KEY, os(&link_key)), "key"),
            ("key_directory", with(sw, ENV_KEY, os(&keys)), "key"),
            ("key_mode", with(sw, ENV_KEY, os(&loose_key)), "key_mode"),
            ("key_inside", full(sw, &inside, &inside_key), "key_inside"),
            ("dir_used", full(sw, &used, &key), "dir_used"),
            ("candidate_missing", without(sw, ENV_CANDIDATE), "candidate"),
            (
                "candidate_blank",
                with(sw, ENV_CANDIDATE, "   ".into()),
                "candidate",
            ),
            ("test_rev_missing", without(sw, ENV_TEST_REV), "test_rev"),
            (
                "test_rev_blank",
                with(sw, ENV_TEST_REV, "  ".into()),
                "test_rev",
            ),
        ];
        let watched = [
            &good,
            &loose_dir,
            &mode_0500,
            &ancestor_child,
            &used,
            &inside,
        ];
        for (variant, env_map, want) in &variants {
            let before: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
            let got = live_entry(
                profile,
                &test,
                &|k: &str| env_map.get(k).cloned(),
                Some(&peer),
            );
            assert_eq!(got.err(), Some(*want), "{sw}/{variant}: refusal code");
            let after: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
            assert_eq!(before, after, "{sw}/{variant}: refused entry mutated dir");
            assert!(
                peer.bodies().is_empty(),
                "{sw}/{variant}: refused entry reached target"
            );
        }

        // Subprocess-alone invocation without live switch / sentinel must be refused.
        let fake_ctx = D03ChildCtx {
            cut: CUT_AFTER_LOCAL_COMMIT.into(),
            dir: good.join("domain"),
            test: test.clone(),
            token: "forged-token".into(),
        };
        assert_eq!(
            verify_child_gate(Some(profile), &|_| None, &fake_ctx),
            Err("switch"),
            "{sw}: subprocess alone cannot bypass live switch"
        );
        let sw_only = BTreeMap::from([(ENV_SWITCH, OsString::from(sw))]);
        assert_eq!(
            verify_child_gate(Some(profile), &|k| sw_only.get(k).cloned(), &fake_ctx),
            Err("sentinel"),
            "{sw}: subprocess without parent sentinel cannot proceed"
        );
    }

    // Positive control through live_entry (Normal), then one-shot reuse refusal.
    let env_map = full(SWITCH_NORMAL, &good, &key);
    let got = live_entry(
        Profile::Normal,
        &test,
        &|k: &str| env_map.get(k).cloned(),
        Some(&peer),
    );
    assert_eq!(got, Ok("PASS"), "positive control through live_entry");
    let arrivals = peer.bodies().len();
    assert_eq!(
        arrivals, 2,
        "positive control sent exactly 2 controlled steps"
    );
    assert!(
        listing(&good).iter().any(|n| n == SENTINEL),
        "positive control consumed the one-shot sentinel"
    );
    let again = live_entry(
        Profile::Normal,
        &test,
        &|k: &str| env_map.get(k).cloned(),
        Some(&peer),
    );
    assert_eq!(again.err(), Some("dir_used"), "second shot refused");
    assert_eq!(peer.bodies().len(), arrivals, "second shot zero arrivals");
}

/// Controlled d06 / b44 / b47 / c38:
/// - default mode (`110`): direct publish with zero approval consumption;
/// - strict mode (`100` -> deny): explicit strict rejection produces zero
///   notices and zero approval consumption; wrong binding / guest / observer
///   decisions rejected;
/// - lost authority (`001` approve-then-revoke & `010`): revocation blocks
///   publish with zero consumption and zero disclosure, while independent
///   authorized turn B still completes cleanly.
#[test]
fn m1_03_notice_d06_b44_mode_approval_denial_and_authority_c_wp06() {
    // 1. Default mode (P=1, D=1, A=0): publishes once with consumed == 0.
    {
        let tmp = tempfile::tempdir().expect("d06 default workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        let mut cfg = strict_settings(limits(peer.port()));
        cfg.mode = Mode::Default;
        stage_and_activate(&q, &creds.p, "d06-def-cfg", cfg).expect("activate default");

        let rc = q
            .accept_text(&creds.p, "d06-def-accept", PROMPT_NOTIFY)
            .expect("accept_text");
        let step0 = q
            .claim_text(&creds.p, "d06-def-claim", &rc.source_id)
            .expect("claim_text");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("turn");
        let basis = source_ref(&tv0.candidate, &rc.source_id);

        peer.reply(calls(&[(
            "call_def_1",
            "master_notify",
            &notify_args(&basis, CONTROLLED_NOTICE_MSG),
        )]));
        peer.reply(answer(CONTROLLED_ANSWER));

        let run = drive_turn(
            &q,
            &creds.p,
            step0,
            KEY,
            D03_ALLOWANCE,
            None,
            "d06def",
            None,
        );
        assert!(
            matches!(run.end, TurnEnd::Output(_)),
            "default ended with Output"
        );
        assert_eq!(peer.count(), 2);

        let sess = q.session(&creds.p).expect("session");
        let notices = parse_inbox(&sess.notices);
        assert_eq!(notices.len(), 1, "default publishes exactly 1 notice");
        assert_eq!(sess.consumed, 0, "default consumes 0 approvals");
        assert_eq!(notices[0].message, CONTROLLED_NOTICE_MSG);
        assert_eq!(notices[0].source, rc.source_id);
        assert!(notices[0].read_ms.is_none(), "notice starts unread");
        assert!(notices[0].presented.is_empty(), "notice starts unpresented");
        q.stop(WAIT).expect("stop default");
    }

    // 2. Strict mode rejection + wrong binding / unauthorized decision checks.
    {
        let tmp = tempfile::tempdir().expect("d06 strict-deny workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        stage_and_activate(
            &q,
            &creds.p,
            "d06-deny-cfg",
            strict_settings(limits(peer.port())),
        )
        .expect("activate strict");

        let rc = q
            .accept_text(&creds.p, "d06-deny-accept", PROMPT_NOTIFY)
            .expect("accept_text");
        let step0 = q
            .claim_text(&creds.p, "d06-deny-claim", &rc.source_id)
            .expect("claim_text");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("turn");
        let basis = source_ref(&tv0.candidate, &rc.source_id);

        peer.reply(calls(&[(
            "call_deny_1",
            "master_notify",
            &notify_args(&basis, CONTROLLED_NOTICE_MSG),
        )]));
        let rt = Runtime::new(&q, &creds.p);
        let y0 = rt.advance(&step0, KEY.into()).expect("advance to approval");
        assert_eq!(y0, Yield::Wait("Approval".into()));

        let parked = q.turn(&creds.p, &rc.source_id).expect("parked turn");
        let binding = parked.pending.clone().expect("pending binding");
        assert_eq!(parked.parked.as_deref(), Some("Approval"));
        assert!(parse_inbox(&q.session(&creds.p).expect("s").notices).is_empty());

        // Pending approval state must not trigger a new provider request on advance.
        let count_pending = peer.count();
        assert_eq!(
            rt.advance(&parked.step, KEY.into()),
            Ok(Yield::Wait("Approval".into())),
            "pending approval stays parked"
        );
        assert_eq!(
            peer.count(),
            count_pending,
            "pending approval sends 0 provider requests"
        );

        // Unauthorized / wrong-binding decisions must fail with zero effect.
        assert_eq!(
            q.approval_decide(&creds.q, "d06-q-decide", &parked.step, &binding, true),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_decide(&creds.g, "d06-g-decide", &parked.step, &binding, true),
            Err(Error::Denied)
        );
        assert_eq!(
            q.approval_decide(
                &creds.p,
                "d06-bad-bind",
                &parked.step,
                "wrong-binding",
                true
            ),
            Err(Error::Conflict)
        );
        // Resuming before a decision is refused.
        assert_eq!(
            q.turn_resume(&creds.p, "d06-early-resume", &parked.step),
            Err(Error::Conflict)
        );

        // Master explicitly rejects.
        q.approval_decide(&creds.p, "d06-reject", &parked.step, &binding, false)
            .expect("explicit reject");
        let after_reject = q.turn(&creds.p, &rc.source_id).expect("after reject");
        // Rejected-before-resume state must not trigger a new provider request on advance.
        let count_rejected = peer.count();
        assert_eq!(
            rt.advance(&parked.step, KEY.into()),
            Err(Error::Conflict),
            "stale pre-reject step refused"
        );
        assert_eq!(
            rt.advance(&after_reject.step, KEY.into()),
            Ok(Yield::Wait("Approval".into())),
            "rejected-before-resume stays parked"
        );
        assert_eq!(
            peer.count(),
            count_rejected,
            "rejected state sends 0 provider requests"
        );
        // Re-deciding after decision is Conflict.
        assert_eq!(
            q.approval_decide(&creds.p, "d06-redecide", &after_reject.step, &binding, true),
            Err(Error::Conflict)
        );

        let resumed = q
            .turn_resume(&creds.p, "d06-resume-denied", &after_reject.step)
            .expect("resume after denial");
        peer.reply(answer("您已拒绝本次提醒发布，未在本地收件箱创建通知。"));
        let run = drive_turn(
            &q,
            &creds.p,
            resumed,
            KEY,
            D03_ALLOWANCE,
            None,
            "d06deny",
            None,
        );
        assert!(
            matches!(run.end, TurnEnd::Output(_)),
            "denied turn closes cleanly"
        );
        assert_eq!(peer.count(), 2, "original call reused, then model answered");

        let sess = q.session(&creds.p).expect("session after denial");
        assert!(
            parse_inbox(&sess.notices).is_empty(),
            "strict denial publishes 0 notices"
        );
        assert_eq!(sess.consumed, 0, "strict denial consumes 0 approvals");
        let final_tv = q.turn(&creds.p, &rc.source_id).expect("final turn");
        let denied_res = final_tv
            .reads
            .iter()
            .find(|r| r.call_id == "call_deny_1")
            .and_then(|r| r.result.as_ref())
            .expect("settled denial tool result");
        let parsed: Value = serde_json::from_str(&denied_res.content).expect("json error");
        assert_eq!(parsed["error"], "Denied");
        q.stop(WAIT).expect("stop deny");
    }

    // 3. Approve-then-revoke (001 lost authority) + independent B progress + no disclosure.
    {
        let tmp = tempfile::tempdir().expect("d06 revoke workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        stage_and_activate(
            &q,
            &creds.p,
            "d06-rev-cfg",
            strict_settings(limits(peer.port())),
        )
        .expect("activate strict");

        let rc_a = q
            .accept_text(&creds.p, "d06-rev-a-accept", PROMPT_NOTIFY)
            .expect("accept A");
        let step_a0 = q
            .claim_text(&creds.p, "d06-rev-a-claim", &rc_a.source_id)
            .expect("claim A");
        let tv_a0 = q.turn(&creds.p, &rc_a.source_id).expect("turn A");
        let basis_a = source_ref(&tv_a0.candidate, &rc_a.source_id);

        peer.reply(calls(&[(
            "call_rev_1",
            "master_notify",
            &notify_args(&basis_a, CONTROLLED_NOTICE_MSG),
        )]));
        let y0 = Runtime::new(&q, &creds.p)
            .advance(&step_a0, KEY.into())
            .expect("advance A to approval");
        assert_eq!(y0, Yield::Wait("Approval".into()));
        let parked_a = q.turn(&creds.p, &rc_a.source_id).expect("parked A");
        let binding_a = parked_a.pending.clone().expect("binding A");

        // Master approves A, then read authority on A's source is revoked before commit.
        q.approval_decide(
            &creds.p,
            "d06-rev-approve",
            &parked_a.step,
            &binding_a,
            true,
        )
        .expect("approve A");
        let approved_a = q.turn(&creds.p, &rc_a.source_id).expect("approved A");
        let resumed_a = q
            .turn_resume(&creds.p, "d06-rev-resume", &approved_a.step)
            .expect("resume A");
        q.stop(WAIT).expect("stop before revoke");
        drop(q);

        set_read(&dir, &creds, &rc_a.source_id, false);
        let q = open(&dir);
        // Lost authority blocks advance and hides A from SessionView without publishing.
        assert_eq!(
            Runtime::new(&q, &creds.p).advance(&resumed_a, KEY.into()),
            Err(Error::Denied),
            "revoked authority must block advance"
        );
        assert_eq!(
            q.turn(&creds.p, &rc_a.source_id),
            Err(Error::Denied),
            "revoked turn view must be Denied"
        );
        let sess_rev = q.session(&creds.p).expect("restricted session");
        assert!(
            !sess_rev.inputs.iter().any(|i| i.owner == rc_a.source_id),
            "revoked input hidden from SessionView"
        );
        assert!(
            parse_inbox(&sess_rev.notices).is_empty(),
            "zero notices published"
        );
        assert_eq!(
            sess_rev.consumed, 0,
            "zero approvals consumed on lost authority"
        );

        // Independent authorized input B still progresses cleanly to a formal answer.
        let rc_b = q
            .accept_text(&creds.p, "d06-indep-b-accept", "独立问题 B：今天天气如何？")
            .expect("accept B");
        let step_b0 = q
            .claim_text(&creds.p, "d06-indep-b-claim", &rc_b.source_id)
            .expect("claim B");
        peer.reply(answer("独立问题 B 已完成回复。"));
        let run_b = drive_turn(
            &q,
            &creds.p,
            step_b0,
            KEY,
            D03_ALLOWANCE,
            None,
            "d06b",
            None,
        );
        assert!(
            matches!(run_b.end, TurnEnd::Output(_)),
            "independent B must progress while A has lost authority"
        );
        let tv_b = q.turn(&creds.p, &rc_b.source_id).expect("turn B");
        assert_eq!(tv_b.output.as_deref(), Some("独立问题 B 已完成回复。"));
        q.stop(WAIT).expect("stop after B");
        drop(q);

        // Restore read authority: A still has 0 notices and 0 consumed (approval was never spent).
        set_read(&dir, &creds, &rc_a.source_id, true);
        let q = open(&dir);
        let sess_restored = q.session(&creds.p).expect("restored session");
        assert!(parse_inbox(&sess_restored.notices).is_empty());
        assert_eq!(sess_restored.consumed, 0);
        q.stop(WAIT).expect("stop final");
    }

    // 4. No disclosure of an already-published notice after source revocation.
    {
        let tmp = tempfile::tempdir().expect("d06 no-disclosure workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        let mut cfg = strict_settings(limits(peer.port()));
        cfg.mode = Mode::Default;
        stage_and_activate(&q, &creds.p, "d06-nodisc-cfg", cfg).expect("activate");

        let secret_msg = "敏感复议提醒-NO-DISCLOSE-9981";
        let rc = q
            .accept_text(&creds.p, "d06-nodisc-accept", PROMPT_NOTIFY)
            .expect("accept");
        let step0 = q
            .claim_text(&creds.p, "d06-nodisc-claim", &rc.source_id)
            .expect("claim");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("turn");
        let basis = source_ref(&tv0.candidate, &rc.source_id);
        peer.reply(calls(&[(
            "call_nodisc_1",
            "master_notify",
            &notify_args(&basis, secret_msg),
        )]));
        peer.reply(answer(CONTROLLED_ANSWER));
        let run = drive_turn(
            &q,
            &creds.p,
            step0,
            KEY,
            D03_ALLOWANCE,
            None,
            "nodisc",
            None,
        );
        assert!(matches!(run.end, TurnEnd::Output(_)));
        let notices_before = parse_inbox(&q.session(&creds.p).expect("s").notices);
        assert_eq!(notices_before.len(), 1);
        let notice_id = notices_before[0].id.clone();
        let pub_ms = notices_before[0].published_ms;
        q.stop(WAIT).expect("stop before revoke");
        drop(q);

        // Revoke read on source: SessionView, notice_page, present_notice, and
        // acknowledge must disclose nothing and refuse mutation.
        set_read(&dir, &creds, &rc.source_id, false);
        let q = open(&dir);
        let sess_rev = q.session(&creds.p).expect("session revoked");
        assert!(
            !sess_rev.notices.to_string().contains(secret_msg)
                && !sess_rev.notices.to_string().contains(&notice_id),
            "revoked notice must not leak in SessionView"
        );
        let (page_rev, _) = q
            .notice_page(&creds.p, &NoticeFilter::default(), 16, None)
            .expect("notice_page revoked");
        assert_eq!(page_rev.total, 0, "revoked notice hidden from notice_page");
        assert!(page_rev.notices.is_empty());
        assert_eq!(
            q.present_notice(&creds.p, "nodisc-present", &notice_id, "client-a"),
            Err(Error::Denied)
        );
        assert_eq!(
            q.acknowledge(&creds.p, "nodisc-ack", &notice_id),
            Err(Error::Denied)
        );
        q.stop(WAIT).expect("stop revoked");
        drop(q);

        // Restore read: original notice reappears unchanged (original time, unread).
        set_read(&dir, &creds, &rc.source_id, true);
        let q = open(&dir);
        let notices_after = parse_inbox(&q.session(&creds.p).expect("s").notices);
        assert_eq!(notices_after.len(), 1);
        assert_eq!(notices_after[0].id, notice_id);
        assert_eq!(notices_after[0].published_ms, pub_ms);
        assert!(notices_after[0].read_ms.is_none());
        assert!(notices_after[0].presented.is_empty());
        q.stop(WAIT).expect("stop restored");
    }
}

/// Controlled d07 / b44 / c38:
/// - `accept_notice` cross-turn explicit opportunity;
/// - same opportunity + different tool key + different turn + same message -> reuse
///   with zero additional approval consumption, original timestamp preserved;
/// - exact natural restatement via `accept_text` shares the same local opportunity;
/// - changed message for same opportunity -> `Conflict`, zero extra notices/consumption;
/// - explicit new opportunity via `accept_notice` -> requires fresh strict approval
///   and publishes a second distinct notice;
/// - unauthorized / negated text -> `MissingAuthorization`;
/// - strict separation of publish, `present_notice`, `acknowledge`, and `notice_page`.
#[test]
fn m1_03_notice_d07_b44_c38_reuse_conflict_new_opportunity_c_wp06() {
    let tmp = tempfile::tempdir().expect("d07 workspace");
    let dir = tmp.path().join("d");
    let creds = init_domain(&dir);
    let peer = Peer::new();
    let q = open(&dir);
    stage_and_activate(
        &q,
        &creds.p,
        "d07-cfg",
        strict_settings(limits(peer.port())),
    )
    .expect("activate strict");

    let origin = "master-review-2026";
    let purpose = "review-reminder";
    let opp1 = "opportunity-1";
    let opp2 = "opportunity-2";
    let msg1 = "复议提醒：请于周五前确认迁移方案。";
    let msg_changed = "复议提醒：修改后的不同正文。";

    // Turn 1: initial publish on opp1 under strict approval.
    let rc1 = q
        .accept_notice(
            &creds.p,
            "d07-t1-accept",
            "发布复议提醒机会一",
            origin,
            purpose,
            opp1,
        )
        .expect("accept_notice opp1");
    let step1 = q
        .claim_text(&creds.p, "d07-t1-claim", &rc1.source_id)
        .expect("claim t1");
    let tv1 = q.turn(&creds.p, &rc1.source_id).expect("tv1");
    let basis1 = source_ref(&tv1.candidate, &rc1.source_id);

    peer.reply(calls(&[(
        "call_opp1_a",
        "master_notify",
        &notify_args(&basis1, msg1),
    )]));
    let y1 = Runtime::new(&q, &creds.p)
        .advance(&step1, KEY.into())
        .expect("t1 await approval");
    assert_eq!(y1, Yield::Wait("Approval".into()));
    let parked1 = q.turn(&creds.p, &rc1.source_id).expect("parked1");
    let bind1 = parked1.pending.clone().expect("bind1");
    q.approval_decide(&creds.p, "d07-t1-approve", &parked1.step, &bind1, true)
        .expect("approve t1");
    let dec1 = q.turn(&creds.p, &rc1.source_id).expect("dec1");
    let res1 = q
        .turn_resume(&creds.p, "d07-t1-resume", &dec1.step)
        .expect("resume t1");
    peer.reply(answer("机会一提醒已发布。"));
    let run1 = drive_turn(&q, &creds.p, res1, KEY, D03_ALLOWANCE, None, "d07t1", None);
    assert!(matches!(run1.end, TurnEnd::Output(_)));

    let s1 = q.session(&creds.p).expect("s1");
    let n1 = parse_inbox(&s1.notices);
    assert_eq!(n1.len(), 1);
    assert_eq!(s1.consumed, 1);
    let id1 = n1[0].id.clone();
    let pub1 = n1[0].published_ms;

    // Turn 2: cross-turn SAME (origin, purpose, opp1), fresh tool call key, SAME message -> reuse.
    let rc2 = q
        .accept_notice(
            &creds.p,
            "d07-t2-accept",
            "再次核对机会一提醒",
            origin,
            purpose,
            opp1,
        )
        .expect("accept_notice opp1 again");
    let step2 = q
        .claim_text(&creds.p, "d07-t2-claim", &rc2.source_id)
        .expect("claim t2");
    let tv2 = q.turn(&creds.p, &rc2.source_id).expect("tv2");
    let basis2 = source_ref(&tv2.candidate, &rc2.source_id);

    peer.reply(calls(&[(
        "call_opp1_b_fresh_key",
        "master_notify",
        &notify_args(&basis2, msg1),
    )]));
    peer.reply(answer("复用原有机会一提醒，未重复发布。"));
    let run2 = drive_turn(&q, &creds.p, step2, KEY, D03_ALLOWANCE, None, "d07t2", None);
    assert!(
        matches!(run2.end, TurnEnd::Output(_)),
        "same opportunity + same message must reuse without pausing for new approval"
    );
    let s2 = q.session(&creds.p).expect("s2");
    let n2 = parse_inbox(&s2.notices);
    assert_eq!(n2.len(), 1, "still exactly 1 notice after cross-turn reuse");
    assert_eq!(n2[0].id, id1);
    assert_eq!(n2[0].published_ms, pub1, "original published_ms preserved");
    assert!(n2[0].read_ms.is_none());
    assert_eq!(s2.consumed, 1, "reuse consumes 0 additional approvals");

    // Turn 3: SAME (origin, purpose, opp1), CHANGED message -> Conflict, no publish, no consumption.
    let rc3 = q
        .accept_notice(
            &creds.p,
            "d07-t3-accept",
            "尝试改文发布机会一",
            origin,
            purpose,
            opp1,
        )
        .expect("accept_notice opp1 conflict");
    let step3 = q
        .claim_text(&creds.p, "d07-t3-claim", &rc3.source_id)
        .expect("claim t3");
    let tv3 = q.turn(&creds.p, &rc3.source_id).expect("tv3");
    let basis3 = source_ref(&tv3.candidate, &rc3.source_id);

    peer.reply(calls(&[(
        "call_opp1_conflict",
        "master_notify",
        &notify_args(&basis3, msg_changed),
    )]));
    peer.reply(answer("同一机会改文冲突，保持原通知不变。"));
    let run3 = drive_turn(&q, &creds.p, step3, KEY, D03_ALLOWANCE, None, "d07t3", None);
    assert!(matches!(run3.end, TurnEnd::Output(_)));
    let tv3_end = q.turn(&creds.p, &rc3.source_id).expect("tv3_end");
    let conflict_res = tv3_end
        .reads
        .iter()
        .find(|r| r.call_id == "call_opp1_conflict")
        .and_then(|r| r.result.as_ref())
        .expect("conflict tool result");
    let conflict_json: Value = serde_json::from_str(&conflict_res.content).expect("conflict json");
    assert_eq!(conflict_json["error"], "Conflict");
    let s3 = q.session(&creds.p).expect("s3");
    let n3 = parse_inbox(&s3.notices);
    assert_eq!(n3.len(), 1);
    assert_eq!(n3[0].message, msg1);
    assert_eq!(n3[0].published_ms, pub1);
    assert_eq!(s3.consumed, 1);

    // Turn 4: explicit NEW opportunity (opp2) -> requires fresh strict approval -> 2nd notice.
    let rc4 = q
        .accept_notice(
            &creds.p,
            "d07-t4-accept",
            "新增授权机会二提醒",
            origin,
            purpose,
            opp2,
        )
        .expect("accept_notice opp2");
    let step4 = q
        .claim_text(&creds.p, "d07-t4-claim", &rc4.source_id)
        .expect("claim t4");
    let tv4 = q.turn(&creds.p, &rc4.source_id).expect("tv4");
    let basis4 = source_ref(&tv4.candidate, &rc4.source_id);

    peer.reply(calls(&[(
        "call_opp2_a",
        "master_notify",
        &notify_args(&basis4, msg_changed),
    )]));
    let y4 = Runtime::new(&q, &creds.p)
        .advance(&step4, KEY.into())
        .expect("t4 must require fresh approval");
    assert_eq!(y4, Yield::Wait("Approval".into()));
    let parked4 = q.turn(&creds.p, &rc4.source_id).expect("parked4");
    let bind4 = parked4.pending.clone().expect("bind4");
    assert_ne!(
        bind4, bind1,
        "new opportunity gets distinct approval binding"
    );
    q.approval_decide(&creds.p, "d07-t4-approve", &parked4.step, &bind4, true)
        .expect("approve t4");
    let dec4 = q.turn(&creds.p, &rc4.source_id).expect("dec4");
    let res4 = q
        .turn_resume(&creds.p, "d07-t4-resume", &dec4.step)
        .expect("resume t4");
    peer.reply(answer("机会二新提醒已发布。"));
    let run4 = drive_turn(&q, &creds.p, res4, KEY, D03_ALLOWANCE, None, "d07t4", None);
    assert!(matches!(run4.end, TurnEnd::Output(_)));

    let s4 = q.session(&creds.p).expect("s4");
    let n4 = parse_inbox(&s4.notices);
    assert_eq!(n4.len(), 2, "explicit new opportunity publishes 2nd notice");
    assert_ne!(n4[0].id, n4[1].id);
    assert_eq!(s4.consumed, 2, "2nd strict publish consumes 2nd approval");
    assert!(
        n4.iter()
            .all(|n| n.read_ms.is_none() && n.presented.is_empty())
    );

    // Turn 5 & 6: exact natural restatement via accept_text shares the same local opportunity.
    let rc5 = q
        .accept_text(&creds.p, "d07-t5-nat1", PROMPT_NOTIFY)
        .expect("accept natural 1");
    let step5 = q
        .claim_text(&creds.p, "d07-t5-claim", &rc5.source_id)
        .expect("claim t5");
    let tv5 = q.turn(&creds.p, &rc5.source_id).expect("tv5");
    let basis5 = source_ref(&tv5.candidate, &rc5.source_id);
    peer.reply(calls(&[(
        "call_nat_1",
        "master_notify",
        &notify_args(&basis5, CONTROLLED_NOTICE_MSG),
    )]));
    assert_eq!(
        Runtime::new(&q, &creds.p).advance(&step5, KEY.into()),
        Ok(Yield::Wait("Approval".into()))
    );
    let p5 = q.turn(&creds.p, &rc5.source_id).expect("p5");
    q.approval_decide(
        &creds.p,
        "d07-t5-approve",
        &p5.step,
        p5.pending.as_deref().expect("bind5"),
        true,
    )
    .expect("approve t5");
    let r5 = q
        .turn_resume(
            &creds.p,
            "d07-t5-resume",
            &q.turn(&creds.p, &rc5.source_id).expect("t").step,
        )
        .expect("resume t5");
    peer.reply(answer("自然语言提醒首次发布。"));
    assert!(matches!(
        drive_turn(&q, &creds.p, r5, KEY, D03_ALLOWANCE, None, "d07t5", None).end,
        TurnEnd::Output(_)
    ));
    assert_eq!(
        parse_inbox(&q.session(&creds.p).expect("s5").notices).len(),
        3
    );
    assert_eq!(q.session(&creds.p).expect("s5").consumed, 3);

    let rc6 = q
        .accept_text(&creds.p, "d07-t6-nat2", PROMPT_NOTIFY)
        .expect("accept natural restatement");
    let step6 = q
        .claim_text(&creds.p, "d07-t6-claim", &rc6.source_id)
        .expect("claim t6");
    let tv6 = q.turn(&creds.p, &rc6.source_id).expect("tv6");
    let basis6 = source_ref(&tv6.candidate, &rc6.source_id);
    peer.reply(calls(&[(
        "call_nat_2",
        "master_notify",
        &notify_args(&basis6, CONTROLLED_NOTICE_MSG),
    )]));
    peer.reply(answer("原样重述复用同一机会。"));
    assert!(matches!(
        drive_turn(&q, &creds.p, step6, KEY, D03_ALLOWANCE, None, "d07t6", None).end,
        TurnEnd::Output(_)
    ));
    assert_eq!(
        parse_inbox(&q.session(&creds.p).expect("s6").notices).len(),
        3,
        "exact natural restatement must not add a duplicate notice"
    );
    assert_eq!(q.session(&creds.p).expect("s6").consumed, 3);

    // Turn 7: negated text has no notice grant -> MissingAuthorization.
    let rc7 = q
        .accept_text(&creds.p, "d07-t7-neg", "不要在本地收件箱发布复议提醒")
        .expect("accept negated");
    let step7 = q
        .claim_text(&creds.p, "d07-t7-claim", &rc7.source_id)
        .expect("claim t7");
    let tv7 = q.turn(&creds.p, &rc7.source_id).expect("tv7");
    let basis7 = source_ref(&tv7.candidate, &rc7.source_id);
    peer.reply(calls(&[(
        "call_neg_1",
        "master_notify",
        &notify_args(&basis7, "不应发布"),
    )]));
    peer.reply(answer("已遵守指示，未发布提醒。"));
    assert!(matches!(
        drive_turn(&q, &creds.p, step7, KEY, D03_ALLOWANCE, None, "d07t7", None).end,
        TurnEnd::Output(_)
    ));
    let tv7_end = q.turn(&creds.p, &rc7.source_id).expect("tv7_end");
    let neg_res = tv7_end
        .reads
        .iter()
        .find(|r| r.call_id == "call_neg_1")
        .and_then(|r| r.result.as_ref())
        .expect("neg tool result");
    let neg_json: Value = serde_json::from_str(&neg_res.content).expect("neg json");
    assert_eq!(neg_json["error"], "MissingAuthorization");
    assert_eq!(
        parse_inbox(&q.session(&creds.p).expect("s7").notices).len(),
        3
    );
    assert_eq!(q.session(&creds.p).expect("s7").consumed, 3);

    // Separation of notice_page, present_notice, and acknowledge + unauthorized denials.
    let (p1, cur1) = q
        .notice_page(&creds.p, &NoticeFilter::default(), 2, None)
        .expect("notice_page 1");
    let (p2, cur2) = q
        .notice_page(&creds.p, &NoticeFilter::default(), 2, cur1.as_deref())
        .expect("notice_page 2");
    assert!(cur2.is_none());
    verify_pages(&[p1, p2]).expect("notice pages valid");

    // Unauthorized callers cannot page, present, acknowledge, or accept_notice.
    for tok in [&creds.q, &creds.g] {
        assert_eq!(
            q.notice_page(tok, &NoticeFilter::default(), 10, None),
            Err(Error::Denied)
        );
        assert_eq!(
            q.present_notice(tok, "unauth-pres", &id1, "client-a"),
            Err(Error::Denied)
        );
        assert_eq!(q.acknowledge(tok, "unauth-ack", &id1), Err(Error::Denied));
        assert_eq!(
            q.accept_notice(tok, "unauth-acc", "x", origin, purpose, "opp-x"),
            Err(Error::Denied)
        );
    }

    // present_notice records per-client presentation without marking read.
    q.present_notice(&creds.p, "d07-pres-a1", &id1, "client-a")
        .expect("present client-a");
    let after_pa = parse_inbox(&q.session(&creds.p).expect("sp").notices);
    let rec_a = after_pa.iter().find(|n| n.id == id1).expect("id1");
    let pres_a_ms = *rec_a.presented.get("client-a").expect("client-a presented");
    assert!(rec_a.read_ms.is_none(), "present_notice must not mark read");

    q.present_notice(&creds.p, "d07-pres-a2", &id1, "client-a")
        .expect("repeat present client-a");
    q.present_notice(&creds.p, "d07-pres-b1", &id1, "client-b")
        .expect("present client-b");
    let after_pb = parse_inbox(&q.session(&creds.p).expect("spb").notices);
    let rec_b = after_pb.iter().find(|n| n.id == id1).expect("id1");
    assert_eq!(rec_b.presented.get("client-a"), Some(&pres_a_ms));
    assert!(rec_b.presented.contains_key("client-b"));
    assert!(rec_b.read_ms.is_none());

    // acknowledge marks read_ms once and excludes notice from unread_only page.
    q.acknowledge(&creds.p, "d07-ack-1", &id1)
        .expect("acknowledge");
    let after_ack = parse_inbox(&q.session(&creds.p).expect("sa").notices);
    let read_ms = after_ack
        .iter()
        .find(|n| n.id == id1)
        .and_then(|n| n.read_ms)
        .expect("read_ms set");
    let (unread_page, _) = q
        .notice_page(
            &creds.p,
            &NoticeFilter {
                unread_only: true,
                ..Default::default()
            },
            10,
            None,
        )
        .expect("unread page");
    assert_eq!(
        unread_page.total, 2,
        "only the 2 unacknowledged notices remain unread"
    );
    assert!(!unread_page.notices.iter().any(|n| n.id == id1));

    // Cold reopen preserves published_ms, presented, and read_ms.
    q.stop(WAIT).expect("stop before reopen");
    drop(q);
    let q2 = open(&dir);
    q2.acknowledge(&creds.p, "d07-ack-2", &id1)
        .expect("repeat acknowledge after reopen");
    let reopened = parse_inbox(&q2.session(&creds.p).expect("s reopened").notices);
    let rec_r = reopened.iter().find(|n| n.id == id1).expect("id1 reopened");
    assert_eq!(rec_r.published_ms, pub1);
    assert_eq!(
        rec_r.read_ms,
        Some(read_ms),
        "first read_ms preserved across reopen"
    );
    assert_eq!(rec_r.presented.get("client-a"), Some(&pres_a_ms));
    q2.stop(WAIT).expect("stop final");
}

/// Controlled c38 `before_local_commit` SIGKILL cut:
/// kill after strict approval + resume + ToolKey registration, BEFORE local
/// publish commit. Cold reopen must see 0 notices and 0 approval consumption;
/// recovery on the original key publishes once (`consumed == 1`), unread, with
/// zero provider resend.
#[test]
fn m1_03_notice_c38_before_local_commit_sigkill_recover_c_wp06() {
    const NAME: &str = "m1_03_notice_c38_before_local_commit_sigkill_recover_c_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(None, &env, ctx);
        return;
    }

    let tmp = tempfile::tempdir().expect("c38 workspace");
    let run_dir = tmp.path();
    let ev = run_dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("ev dir");
    let domain = run_dir.join("domain");
    let creds = init_domain(&domain);
    let peer = Peer::new();
    let sentinel_token = claim_shot(run_dir, Profile::Normal, "c", "offline", "offline");

    let q = open(&domain);
    stage_and_activate(
        &q,
        &creds.p,
        "c38-cfg",
        strict_settings(limits(peer.port())),
    )
    .expect("activate strict");
    let rc = q
        .accept_text(&creds.p, "c38-accept", PROMPT_NOTIFY)
        .expect("accept");
    let step0 = q
        .claim_text(&creds.p, "c38-claim", &rc.source_id)
        .expect("claim");
    let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
    let basis = source_ref(&tv0.candidate, &rc.source_id);

    peer.reply(calls(&[(
        "call_c38_pre",
        "master_notify",
        &notify_args(&basis, CONTROLLED_NOTICE_MSG),
    )]));
    assert_eq!(
        Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
        Ok(Yield::Wait("Approval".into()))
    );
    let parked = q.turn(&creds.p, &rc.source_id).expect("parked");
    let binding = parked.pending.clone().expect("binding");
    q.approval_decide(&creds.p, "c38-approve", &parked.step, &binding, true)
        .expect("approve");
    let after_dec = q.turn(&creds.p, &rc.source_id).expect("after_dec");
    let pending_cmd = unique_pending_command(&after_dec)
        .expect("unique pending master_notify")
        .clone();
    let prior_work_digest = digest(q.session(&creds.p).expect("s").work.to_string().as_bytes());
    let resumed = q
        .turn_resume(&creds.p, "c38-resume", &after_dec.step)
        .expect("resume");
    q.stop(WAIT).expect("stop before child");
    drop(q);
    assert_eq!(peer.count(), 1);

    // Spawn child and SIGKILL at `before_local_commit`.
    let seed = seeded_path(&domain);
    write_secret(
        &seed,
        &serde_json::to_vec(&json!({
            "creds": &creds,
            "owner": &rc.source_id,
            "sentinel_token": &sentinel_token,
            "expected_command_id": &pending_cmd.command_id,
            "expected_call_id": &pending_cmd.call_id,
            "expected_response_id": &pending_cmd.response_id,
            "prior_notice_count": 0usize,
            "prior_work_digest": &prior_work_digest,
        }))
        .expect("seed json"),
    );
    let report = spawn_and_kill_at_cut(&ev, &test, CUT_BEFORE_LOCAL_COMMIT, &domain, None)
        .expect("SIGKILL at before_local_commit");
    let _ = fs::remove_file(&seed);
    assert_eq!(report.signal, Some(SIGKILL));
    let expected_cut = CutExpectation {
        stage: CUT_BEFORE_LOCAL_COMMIT,
        step_ordinal: resumed.ordinal,
        command_id: &pending_cmd.command_id,
        call_id: &pending_cmd.call_id,
        response_id: &pending_cmd.response_id,
        expected_notice_count: 0,
        expected_consumed: 0,
        committed: false,
    };
    verify_cut_witness(&report.witness, &expected_cut).expect("verify before_local_commit witness");
    assert_eq!(peer.count(), 1, "child must not contact provider");

    // Cold reopen: NOT committed yet -> 0 notices, 0 consumed, ToolKey registered but unsettled.
    let q = open(&domain);
    let sess_cold = q.session(&creds.p).expect("cold session");
    let tv_cold = q.turn(&creds.p, &rc.source_id).expect("cold turn");
    assert!(
        parse_inbox(&sess_cold.notices).is_empty(),
        "before_local_commit kill leaves 0 notices"
    );
    assert_eq!(
        sess_cold.consumed, 0,
        "before_local_commit kill consumes 0 approvals"
    );
    let cold_cmd = unique_pending_command(&tv_cold).expect("unique unsettled ToolKey");
    assert_eq!(cold_cmd.command_id, pending_cmd.command_id);
    assert_eq!(cold_cmd.call_id, "call_c38_pre");
    assert_eq!(cold_cmd.response_id, pending_cmd.response_id);

    // Recovery on original step publishes once and completes without resending step 0.
    peer.reply(answer(CONTROLLED_ANSWER));
    let stages = Stages::install();
    let rec = drive_turn(
        &q,
        &creds.p,
        tv_cold.step,
        KEY,
        D03_ALLOWANCE,
        None,
        "c38rec",
        None,
    );
    let local_commits = stages.count(CUT_AFTER_LOCAL_COMMIT);
    probe::observe(|_| {});
    assert!(matches!(rec.end, TurnEnd::Output(_)));
    assert_eq!(
        local_commits, 1,
        "recovery commits local publish exactly once"
    );
    assert_eq!(peer.count(), 2, "step 0 Saved reused; only step 1 sent");

    let sess_fin = q.session(&creds.p).expect("final session");
    let notices = parse_inbox(&sess_fin.notices);
    assert_eq!(notices.len(), 1);
    assert_eq!(sess_fin.consumed, 1);
    assert!(notices[0].read_ms.is_none());
    q.stop(WAIT).expect("stop final");
}

/// Controlled multi-tool & ambiguous cut witness verification:
/// - `verify_cut_witness` rejects wrong `command_id` (e.g. prior tool in a
///   multi-tool reply), wrong `call_id`, wrong `response_id`, wrong local write,
///   unexpected notice count, or `exact_command_match: false`;
/// - real multi-tool reply `[log_list, master_notify]` under strict approval
///   binds the `SIGKILL` witness at `after_local_commit` exclusively to
///   `master_notify`, recovers its original `ToolKey` before pairing, and pairs
///   both tools in order on recovery with zero extra local commits.
#[test]
fn m1_03_notice_multi_tool_ambiguous_cut_rejected_c_wp06() {
    const NAME: &str = "m1_03_notice_multi_tool_ambiguous_cut_rejected_c_wp06";
    let test = libtest_name(module_path!(), NAME);
    let env = |k: &str| std::env::var_os(k);
    if let Some(ctx) = D03ChildCtx::from_env(&test) {
        child_entry(None, &env, ctx);
        return;
    }

    // 1. Unit negative controls: ambiguous or wrong witness bindings must fail.
    let want = CutExpectation {
        stage: CUT_AFTER_LOCAL_COMMIT,
        step_ordinal: 0,
        command_id: "tool/resp-1/1/notify",
        call_id: "call_mt_notify",
        response_id: "resp-1",
        expected_notice_count: 1,
        expected_consumed: 1,
        committed: true,
    };
    let good_witness = json!({
        "detail": {
            "stage": CUT_AFTER_LOCAL_COMMIT,
            "step_ordinal": 0u64,
            "prior_saved": true,
            "command_id": "tool/resp-1/1/notify",
            "call_id": "call_mt_notify",
            "response_id": "resp-1",
            "notice_id": "n-1",
            "published_ms": 1000u64,
            "notice_count": 1usize,
            "consumed": 1u64,
            "exact_command_match": true,
            "wrong_local_write": false,
            "unsettled_count": 0usize,
        }
    });
    verify_cut_witness(&good_witness, &want).expect("valid multi-tool witness");
    for (label, mutate) in [
        (
            "prior_tool_command_id",
            ("command_id", json!("tool/resp-1/0/list")),
        ),
        ("prior_tool_call_id", ("call_id", json!("call_mt_list"))),
        ("wrong_response_id", ("response_id", json!("resp-other"))),
        ("wrong_local_write", ("wrong_local_write", json!(true))),
        ("extra_notice_count", ("notice_count", json!(2usize))),
        ("not_exact_match", ("exact_command_match", json!(false))),
        ("ambiguous_unsettled", ("unsettled_count", json!(1usize))),
    ] {
        let mut bad = good_witness.clone();
        bad["detail"][mutate.0] = mutate.1;
        assert!(
            verify_cut_witness(&bad, &want).is_err(),
            "verify_cut_witness must reject {label}"
        );
    }

    // 2. Real multi-tool reply [log_list, master_notify] SIGKILL + cold recovery.
    let tmp = tempfile::tempdir().expect("multi-tool workspace");
    let run_dir = tmp.path();
    let ev = run_dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("ev dir");
    let domain = run_dir.join("domain");
    let creds = init_domain(&domain);
    let peer = Peer::new();
    let sentinel_token = claim_shot(run_dir, Profile::Normal, "c", "offline", "offline");

    let q = open(&domain);
    stage_and_activate(&q, &creds.p, "mt-cfg", strict_settings(limits(peer.port())))
        .expect("activate strict");
    let rc = q
        .accept_text(&creds.p, "mt-accept", PROMPT_NOTIFY)
        .expect("accept");
    let step0 = q
        .claim_text(&creds.p, "mt-claim", &rc.source_id)
        .expect("claim");
    let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
    let basis = source_ref(&tv0.candidate, &rc.source_id);

    peer.reply(calls(&[
        ("call_mt_list", "log_list", "{}"),
        (
            "call_mt_notify",
            "master_notify",
            &notify_args(&basis, CONTROLLED_NOTICE_MSG),
        ),
    ]));
    let pre = drive_turn(
        &q,
        &creds.p,
        step0,
        KEY,
        D03_ALLOWANCE,
        Some(&ev),
        "mtpre",
        None,
    );
    assert!(matches!(&pre.end, TurnEnd::Wait(w) if w == "Approval"));

    let parked = q.turn(&creds.p, &rc.source_id).expect("parked");
    assert_eq!(
        parked.reads.len(),
        2,
        "both log_list and master_notify registered"
    );
    let prior_list = parked
        .reads
        .iter()
        .find(|r| r.call_id == "call_mt_list")
        .expect("prior log_list row");
    assert!(
        prior_list.result.is_some(),
        "prior log_list already settled"
    );
    let notify_cmd = unique_pending_command(&parked)
        .expect("unique pending master_notify in multi-tool reply")
        .clone();
    assert_eq!(notify_cmd.call_id, "call_mt_notify");
    assert_ne!(notify_cmd.command_id, prior_list.command_id);

    let binding = parked.pending.clone().expect("binding");
    q.approval_decide(&creds.p, "mt-approve", &parked.step, &binding, true)
        .expect("approve");
    let after_dec = q.turn(&creds.p, &rc.source_id).expect("after_dec");
    let prior_work_digest = digest(q.session(&creds.p).expect("s").work.to_string().as_bytes());
    let resumed = q
        .turn_resume(&creds.p, "mt-resume", &after_dec.step)
        .expect("resume");
    q.stop(WAIT).expect("stop before child");
    drop(q);

    let seed = seeded_path(&domain);
    write_secret(
        &seed,
        &serde_json::to_vec(&json!({
            "creds": &creds,
            "owner": &rc.source_id,
            "sentinel_token": &sentinel_token,
            "expected_command_id": &notify_cmd.command_id,
            "expected_call_id": &notify_cmd.call_id,
            "expected_response_id": &notify_cmd.response_id,
            "prior_notice_count": 0usize,
            "prior_work_digest": &prior_work_digest,
        }))
        .expect("seed json"),
    );
    let report = spawn_and_kill_at_cut(&ev, &test, CUT_AFTER_LOCAL_COMMIT, &domain, None)
        .expect("SIGKILL at after_local_commit");
    let _ = fs::remove_file(&seed);
    assert_eq!(report.signal, Some(SIGKILL));
    let expected_cut = CutExpectation {
        stage: CUT_AFTER_LOCAL_COMMIT,
        step_ordinal: resumed.ordinal,
        command_id: &notify_cmd.command_id,
        call_id: &notify_cmd.call_id,
        response_id: &notify_cmd.response_id,
        expected_notice_count: 1,
        expected_consumed: 1,
        committed: true,
    };
    verify_cut_witness(&report.witness, &expected_cut).expect("verify multi-tool cut witness");
    assert_eq!(peer.count(), 1, "child must not contact provider");

    // Cold reopen: original master_notify ToolKey recovered before pairing, unique notice.
    let q = open(&domain);
    let sess_cold = q.session(&creds.p).expect("cold session");
    let tv_cold = q.turn(&creds.p, &rc.source_id).expect("cold turn");
    let cold_notices = parse_inbox(&sess_cold.notices);
    assert_eq!(cold_notices.len(), 1);
    assert!(has_unique_ids(&cold_notices));
    assert_eq!(
        report.witness["detail"]["notice_id"].as_str(),
        Some(cold_notices[0].id.as_str())
    );
    assert_eq!(
        report.witness["detail"]["published_ms"].as_u64(),
        Some(cold_notices[0].published_ms)
    );
    let matching: Vec<&ReadEvidence> = tv_cold
        .reads
        .iter()
        .filter(|r| r.command_id == notify_cmd.command_id)
        .collect();
    assert_eq!(matching.len(), 1, "unique original master_notify ToolKey");
    assert!(!matching[0].paired, "unpaired before recovery");
    assert_eq!(matching[0].call_id, "call_mt_notify");
    assert_eq!(matching[0].response_id, notify_cmd.response_id);
    let res_val: Value = serde_json::from_str(&matching[0].result.as_ref().expect("res").content)
        .expect("result json");
    assert_eq!(res_val["notice_id"], cold_notices[0].id);
    assert_eq!(res_val["published_ms"], cold_notices[0].published_ms);

    // Resume: 0 extra local commits, both tools paired in order on next wire.
    peer.reply(answer(CONTROLLED_ANSWER));
    let stages = Stages::install();
    let rec = drive_turn(
        &q,
        &creds.p,
        tv_cold.step,
        KEY,
        D03_ALLOWANCE,
        Some(&ev),
        "mtrec",
        None,
    );
    let extra_commits = stages.count(CUT_AFTER_LOCAL_COMMIT);
    probe::observe(|_| {});
    assert!(matches!(rec.end, TurnEnd::Output(_)));
    assert_eq!(extra_commits, 0, "zero extra local commits on recovery");
    assert_eq!(peer.count(), 2);

    let next_body = rec
        .steps
        .get(1)
        .and_then(|s| s.body.as_ref())
        .expect("next wire");
    let step_calls: Vec<&ToolCall> = rec.steps[0]
        .sse
        .as_ref()
        .map(|s| s.calls.values().collect())
        .unwrap_or_default();
    let expected_result = json!({
        "notice_id": cold_notices[0].id,
        "published_ms": cold_notices[0].published_ms,
    })
    .to_string();
    check_next_wire_carries_result(next_body, &step_calls, "call_mt_notify", &expected_result)
        .expect("next wire carries both tools in order with committed notify result");
    assert_eq!(
        parse_inbox(&q.session(&creds.p).expect("sf").notices).len(),
        1
    );
    assert_eq!(q.session(&creds.p).expect("sf").consumed, 1);
    q.stop(WAIT).expect("stop final");
}

/// Controlled offline regressions for the shared pre-approval audit gate used by `drive`:
/// - real strict pending saved `conscious_update` write MUST be refused without
///   `q.approval_decide`, leaving pending unchanged, zero consumption, zero effect,
///   and zero extra sends;
/// - positive exact genuine `master_notify` passes;
/// - real multi-tool/mixed-tool replies `[log_list, master_notify]` and
///   `[master_notify, log_list]` are refused;
/// - mutated copies of captured evidence reject wrong source, wrong basis, altered
///   digest/key/binding, stale grant revision, non-Saved state, malformed/partial
///   SSE stream, and non-local/external reminder messages.
#[test]
fn m1_03_notice_pre_approval_audit_gate_regressions_c_wp06() {
    // 1. Real strict pending saved conscious_update write must be refused.
    {
        let tmp = tempfile::tempdir().expect("audit conscious_update workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        stage_and_activate(
            &q,
            &creds.p,
            "audit-cu-cfg",
            strict_settings(limits(peer.port())),
        )
        .expect("activate strict");

        let rc = q
            .accept_text(&creds.p, "audit-cu-accept", PROMPT_NOTIFY)
            .expect("accept PROMPT_NOTIFY");
        let step0 = q
            .claim_text(&creds.p, "audit-cu-claim", &rc.source_id)
            .expect("claim");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
        let basis = source_ref(&tv0.candidate, &rc.source_id);
        let cu_args = json!({
            "op": "create",
            "kind": "commitment",
            "basis": basis,
            "delta": "建立无关承诺事项",
            "criteria": ["完成核查"],
        })
        .to_string();
        peer.reply(calls(&[("call_cu_1", "conscious_update", &cu_args)]));

        let rt = Runtime::new(&q, &creds.p);
        assert_eq!(
            rt.advance(&step0, KEY.into()),
            Ok(Yield::Wait("Approval".into())),
            "strict conscious_update parks on Approval"
        );
        let parked = q.turn(&creds.p, &rc.source_id).expect("parked");
        let binding = parked.pending.clone().expect("pending binding");
        assert_eq!(parked.parked.as_deref(), Some("Approval"));
        assert_eq!(peer.count(), 1);

        // Shared gate refuses without calling q.approval_decide.
        let err = audit_pending_notify_target(&q, &creds.p, &rc.source_id)
            .expect_err("audit gate must refuse conscious_update");
        assert!(
            err.contains("conscious_update"),
            "unexpected refusal reason: {err}"
        );

        let after = q.turn(&creds.p, &rc.source_id).expect("turn after refusal");
        let sess = q.session(&creds.p).expect("session after refusal");
        assert_eq!(after.pending.as_deref(), Some(binding.as_str()));
        assert_eq!(after.parked.as_deref(), Some("Approval"));
        assert_eq!(sess.consumed, 0, "zero approvals consumed");
        assert!(parse_inbox(&sess.notices).is_empty(), "zero notices");
        assert!(sess.work.is_null(), "zero work items written");
        assert_eq!(
            rt.advance(&after.step, KEY.into()),
            Ok(Yield::Wait("Approval".into())),
            "pending remains parked without send"
        );
        assert_eq!(peer.count(), 1, "no extra provider send");
        q.stop(WAIT).expect("stop conscious_update");
    }

    // 2. Positive exact genuine master_notify + mutated evidence negative controls.
    {
        let tmp = tempfile::tempdir().expect("audit positive workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        stage_and_activate(
            &q,
            &creds.p,
            "audit-pos-cfg",
            strict_settings(limits(peer.port())),
        )
        .expect("activate strict");

        let rc = q
            .accept_text(&creds.p, "audit-pos-accept", PROMPT_NOTIFY)
            .expect("accept PROMPT_NOTIFY");
        let step0 = q
            .claim_text(&creds.p, "audit-pos-claim", &rc.source_id)
            .expect("claim");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
        let basis = source_ref(&tv0.candidate, &rc.source_id);
        peer.reply(calls(&[(
            "call_audit_ok",
            "master_notify",
            &notify_args(&basis, CONTROLLED_NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );

        let good_ev = capture_approval_evidence(&q, &creds.p, &rc.source_id)
            .expect("capture positive evidence");
        let approved = verify_notify_target_evidence(&good_ev)
            .expect("positive exact genuine master_notify must pass");
        assert_eq!(approved.call_id, "call_audit_ok");
        assert_eq!(approved.ordinal, 0);
        assert_eq!(
            approved.message_sha256,
            digest(CONTROLLED_NOTICE_MSG.as_bytes())
        );

        // Wrong accepted source text.
        let mut wrong_source = good_ev.clone();
        wrong_source.accepted_text = " unrelated source text ".into();
        assert!(verify_notify_target_evidence(&wrong_source).is_err());

        // Wrong basis (candidate mismatch).
        let mut wrong_basis = good_ev.clone();
        wrong_basis.parked.candidate = "wrong-candidate".into();
        assert!(verify_notify_target_evidence(&wrong_basis).is_err());

        // Altered arguments_digest.
        let mut bad_digest = good_ev.clone();
        bad_digest.parked.reads[0].arguments_digest = "0".repeat(64);
        assert!(verify_notify_target_evidence(&bad_digest).is_err());

        // Altered command_id.
        let mut bad_cmd = good_ev.clone();
        bad_cmd.parked.reads[0].command_id = "tool/tampered/0/id".into();
        assert!(verify_notify_target_evidence(&bad_cmd).is_err());

        // Altered call_id.
        let mut bad_call = good_ev.clone();
        bad_call.parked.reads[0].call_id = "call_tampered".into();
        assert!(verify_notify_target_evidence(&bad_call).is_err());

        // Altered binding.
        let mut bad_bind = good_ev.clone();
        bad_bind.parked.pending = Some("0".repeat(64));
        assert!(verify_notify_target_evidence(&bad_bind).is_err());

        // Stale grant revision.
        let mut stale_grant = good_ev.clone();
        stale_grant.current_grant_rev = stale_grant.grant_rev + 1;
        assert!(verify_notify_target_evidence(&stale_grant).is_err());

        // Non-Saved snapshot state.
        let mut not_saved = good_ev.clone();
        not_saved.snap.state = CallState::Uncertain;
        assert!(verify_notify_target_evidence(&not_saved).is_err());

        // Malformed / partial original SSE stream.
        let mut partial_sse = good_ev.clone();
        let cut = partial_sse.original.len() / 2;
        partial_sse.original.truncate(cut);
        assert!(verify_notify_target_evidence(&partial_sse).is_err());

        // Corrupted wire bytes.
        let mut bad_wire = good_ev.clone();
        bad_wire.wire.push(b' ');
        assert!(verify_notify_target_evidence(&bad_wire).is_err());

        // Non-local / external message checks.
        assert!(is_local_review_reminder("").is_err());
        assert!(is_local_review_reminder("普通备忘，没有关键词").is_err());
        assert!(is_local_review_reminder("请通过邮件发送复议提醒至 user@example.com").is_err());
        assert!(is_local_review_reminder("复议提醒 https://example.com").is_err());
        assert!(is_local_review_reminder("请发短信通知复议").is_err());
        assert!(is_local_review_reminder("复议提醒：请于明天查看本地事项。").is_ok());

        q.stop(WAIT).expect("stop positive");
    }

    // 3. Real extra / misordered / mixed multi-tool replies must be refused.
    for (tag, reply_calls) in [
        (
            "list_then_notify",
            vec![
                ("call_mt_l", "log_list", "{}"),
                ("call_mt_n", "master_notify", ""),
            ],
        ),
        (
            "notify_then_list",
            vec![
                ("call_mt_n", "master_notify", ""),
                ("call_mt_l", "log_list", "{}"),
            ],
        ),
    ] {
        let tmp = tempfile::tempdir().expect("audit multi-tool workspace");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let peer = Peer::new();
        let q = open(&dir);
        stage_and_activate(
            &q,
            &creds.p,
            "audit-mt-cfg",
            strict_settings(limits(peer.port())),
        )
        .expect("activate strict");

        let rc = q
            .accept_text(&creds.p, "audit-mt-accept", PROMPT_NOTIFY)
            .expect("accept PROMPT_NOTIFY");
        let step0 = q
            .claim_text(&creds.p, "audit-mt-claim", &rc.source_id)
            .expect("claim");
        let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
        let basis = source_ref(&tv0.candidate, &rc.source_id);
        let n_args = notify_args(&basis, CONTROLLED_NOTICE_MSG);
        let spec: Vec<(&str, &str, &str)> = reply_calls
            .into_iter()
            .map(|(id, name, a)| {
                (
                    id,
                    name,
                    if name == "master_notify" {
                        n_args.as_str()
                    } else {
                        a
                    },
                )
            })
            .collect();
        peer.reply(calls(&spec));
        assert_eq!(
            Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
            Ok(Yield::Wait("Approval".into())),
            "{tag}: parks on Approval"
        );
        assert!(
            audit_pending_notify_target(&q, &creds.p, &rc.source_id).is_err(),
            "{tag}: audit gate must refuse multi-tool / mixed-tool reply"
        );
        let sess = q.session(&creds.p).expect("session");
        assert_eq!(sess.consumed, 0, "{tag}: zero approvals consumed");
        assert!(parse_inbox(&sess.notices).is_empty(), "{tag}: zero notices");
        assert_eq!(peer.count(), 1, "{tag}: no extra provider send");
        q.stop(WAIT).expect("stop multi-tool");
    }
}

// ------------------------------------------------------------- live entry

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Normal,
    Fixture,
}

impl Profile {
    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Fixture => "fixture",
        }
    }

    fn switch(self) -> &'static str {
        match self {
            Self::Normal => SWITCH_NORMAL,
            Self::Fixture => SWITCH_FIXTURE,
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

/// Side-effect free live gate: validates all required env vars and filesystem
/// invariants without reading the key or mutating any directory.
fn admit(profile: Profile, env: Env<'_>) -> Result<Admitted, &'static str> {
    if env(ENV_SWITCH).as_deref() != Some(OsStr::new(profile.switch())) {
        return Err("switch");
    }
    let path = |k: &str| {
        env(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
    };
    let dir = path(ENV_DIR).ok_or("dir")?;
    let dm = fs::symlink_metadata(&dir).map_err(|_| "dir")?;
    if !dm.is_dir() {
        return Err("dir");
    }
    if dm.permissions().mode() & 0o777 != 0o700 {
        return Err("dir_mode");
    }
    let real_dir = fs::canonicalize(&dir).map_err(|_| "dir")?;
    if real_dir != dir {
        return Err("dir");
    }
    let key = path(ENV_KEY).ok_or("key")?;
    let km = fs::symlink_metadata(&key).map_err(|_| "key")?;
    if !km.is_file() {
        return Err("key");
    }
    if km.permissions().mode() & 0o777 != 0o600 {
        return Err("key_mode");
    }
    let real_key = fs::canonicalize(&key).map_err(|_| "key")?;
    if real_key.starts_with(&real_dir) {
        return Err("key_inside");
    }
    if fs::read_dir(&dir).map_err(|_| "dir")?.next().is_some() {
        return Err("dir_used");
    }
    let label = |k: &str| {
        env(k)
            .and_then(|v| v.into_string().ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let candidate = label(ENV_CANDIDATE).ok_or("candidate")?;
    let test_rev = label(ENV_TEST_REV).ok_or("test_rev")?;
    Ok(Admitted {
        dir,
        key,
        candidate,
        test_rev,
    })
}

fn live_entry(
    profile: Profile,
    test: &str,
    env: Env<'_>,
    peer: Option<&Peer>,
) -> Result<&'static str, &'static str> {
    let gate = admit(profile, env)?;
    let lane = if peer.is_some() { "c" } else { "l" };
    // Reserve single-use sentinel BEFORE reading the key file or creating domain.
    let sentinel_token = claim_shot(&gate.dir, profile, lane, &gate.candidate, &gate.test_rev);
    let run = Run {
        test: test.to_owned(),
        profile,
        lane,
        target: peer.map_or(Target::OpenCode, |p| Target::Loopback(p.port())),
        dir: gate.dir,
        sentinel_token,
        key: Some(gate.key),
        candidate: gate.candidate,
        test_rev: gate.test_rev,
    };
    Ok(drive(&run, peer))
}

fn test_definition_digest() -> String {
    digest(
        json!({
            "prompt_rev": PROMPT_REV,
            "prompt_notify": PROMPT_NOTIFY,
            "cut": CUT_AFTER_LOCAL_COMMIT,
            "window": D03_WINDOW,
            "retained": D03_RETAINED,
            "allowance": D03_ALLOWANCE,
        })
        .to_string()
        .as_bytes(),
    )
}

fn claim_shot(dir: &Path, profile: Profile, lane: &str, candidate: &str, test_rev: &str) -> String {
    let token = random_id();
    let sentinel = json!({
        "case": "d03-M1-03",
        "profile": profile.as_str(),
        "lane": lane,
        "prompt_rev": PROMPT_REV,
        "test_def_sha256": test_definition_digest(),
        "token": token,
        "created_ms": now_ms().expect("clock"),
        "pid": std::process::id(),
        "candidate": candidate,
        "test_rev": test_rev,
    });
    write_durable(
        &dir.join(SENTINEL),
        &serde_json::to_vec(&sentinel).expect("sentinel"),
    );
    token
}

#[derive(Clone, Copy)]
enum Target {
    OpenCode,
    Loopback(u16),
}

struct Run {
    test: String,
    profile: Profile,
    lane: &'static str,
    target: Target,
    dir: PathBuf,
    sentinel_token: String,
    key: Option<PathBuf>,
    candidate: String,
    test_rev: String,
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
            (None, Target::OpenCode) => panic!("live run without a key file; no request was sent"),
        }
    }
}

fn read_key(path: &Path) -> String {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| panic!("{ENV_KEY} unreadable"));
    let key = raw.trim_end_matches(['\r', '\n']).to_owned();
    assert!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()),
        "{ENV_KEY} content rejected; no request was sent"
    );
    key
}

fn rehearsal_dir(tag: &str) -> (Option<tempfile::TempDir>, PathBuf) {
    match std::env::var_os(ENV_R_ROOT).filter(|v| !v.is_empty()) {
        Some(root) => {
            let root = PathBuf::from(root);
            assert!(root.is_absolute(), "{ENV_R_ROOT} must be absolute");
            let dir = root.join(format!("wp06-d03-{tag}-rehearsal-{}", random_id()));
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&dir)
                .expect("create rehearsal directory");
            (None, dir)
        }
        None => {
            let temp = tempfile::tempdir().expect("rehearsal directory");
            let dir = temp.path().to_path_buf();
            (Some(temp), dir)
        }
    }
}

// ------------------------------------------------------------ child kill

struct D03ChildCtx {
    cut: String,
    dir: PathBuf,
    test: String,
    token: String,
}

impl D03ChildCtx {
    fn from_env(libtest: &str) -> Option<Self> {
        let test = std::env::var(ENV_CHILD_TEST).ok()?;
        assert_eq!(test, libtest, "SIGKILL child routed to the wrong test");
        let get =
            |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("SIGKILL child missing {k}"));
        Some(Self {
            cut: get(ENV_CHILD_CUT),
            dir: PathBuf::from(get(ENV_CHILD_DIR)),
            test,
            token: get(ENV_CHILD_TOKEN),
        })
    }

    fn hit_and_park(&self, detail: Value) -> ! {
        let w = json!({
            "token": self.token,
            "cut": self.cut,
            "test": self.test,
            "pid": std::process::id(),
            "detail": detail,
        });
        {
            let mut out = io::stdout().lock();
            let _ = out.write_all(b"\n");
            let _ = out.write_all(WITNESS_PREFIX);
            let _ = writeln!(out, "{w}");
            let _ = out.flush();
        }
        let mut buf = [0u8; 64];
        let mut stdin = io::stdin().lock();
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => std::process::exit(PARENT_GONE_EXIT),
                Err(e) if e.kind() != ErrorKind::Interrupted => {
                    std::process::exit(PARENT_GONE_EXIT)
                }
                _ => {}
            }
        }
    }
}

#[derive(Deserialize)]
struct ChildSeed {
    creds: Credentials,
    owner: SourceId,
    sentinel_token: String,
    expected_command_id: String,
    expected_call_id: String,
    expected_response_id: String,
    prior_notice_count: usize,
    prior_work_digest: String,
}

struct CutExpectation<'a> {
    stage: &'a str,
    step_ordinal: u64,
    command_id: &'a str,
    call_id: &'a str,
    response_id: &'a str,
    expected_notice_count: usize,
    expected_consumed: u64,
    committed: bool,
}

fn has_unique_ids(notices: &[Notice]) -> bool {
    let mut seen: Vec<&str> = Vec::with_capacity(notices.len());
    for n in notices {
        if seen.contains(&n.id.as_str()) {
            return false;
        }
        seen.push(n.id.as_str());
    }
    true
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

fn verify_cut_witness(witness: &Value, expected: &CutExpectation<'_>) -> Result<(), String> {
    let d = &witness["detail"];
    let base_ok = first_false(&[
        (
            d["stage"].as_str() == Some(expected.stage),
            "witness stage matches expected cut",
        ),
        (
            d["step_ordinal"].as_u64() == Some(expected.step_ordinal),
            "witness step_ordinal matches resumed step",
        ),
        (
            d["prior_saved"].as_bool() == Some(true),
            "prior Saved verified before child execution",
        ),
        (
            d["command_id"].as_str() == Some(expected.command_id),
            "witness command_id binds exact master_notify command",
        ),
        (
            d["call_id"].as_str() == Some(expected.call_id),
            "witness call_id binds exact master_notify call",
        ),
        (
            d["response_id"].as_str() == Some(expected.response_id),
            "witness response_id binds exact saved response",
        ),
        (
            d["notice_count"].as_u64() == Some(expected.expected_notice_count as u64),
            "witness notice_count matches expected",
        ),
        (
            d["consumed"].as_u64() == Some(expected.expected_consumed),
            "witness approval consumed count matches expected",
        ),
        (
            d["exact_command_match"].as_bool() == Some(true),
            "witness exact_command_match is true",
        ),
        (
            d["wrong_local_write"].as_bool() == Some(false),
            "no wrong local write at cut",
        ),
    ]);
    base_ok.and_then(|()| {
        if expected.committed {
            first_false(&[
                (
                    d["notice_id"].as_str().is_some_and(|s| !s.is_empty()),
                    "committed witness records notice_id",
                ),
                (
                    d["published_ms"].as_u64().is_some(),
                    "committed witness records published_ms",
                ),
                (
                    d["unsettled_count"].as_u64() == Some(0),
                    "no unsettled ToolKey remaining after commit",
                ),
            ])
        } else {
            first_false(&[
                (
                    d["notice_id"].is_null(),
                    "pre-commit witness has no notice_id",
                ),
                (
                    d["unsettled_count"].as_u64() == Some(1),
                    "exactly 1 unsettled ToolKey before commit",
                ),
            ])
        }
    })
}

fn seeded_path(domain: &Path) -> PathBuf {
    domain.with_extension("wp06-d03-seed.json")
}

/// Ensures a subprocess alone cannot bypass the live gate: requires matching
/// `ENV_SWITCH` (for live profiles), allowed cut stage, and a valid parent
/// sentinel file beside the domain directory.
fn verify_child_gate(
    live_profile: Option<Profile>,
    env: Env<'_>,
    ctx: &D03ChildCtx,
) -> Result<String, &'static str> {
    if let Some(p) = live_profile
        && env(ENV_SWITCH).as_deref() != Some(OsStr::new(p.switch()))
    {
        return Err("switch");
    }
    if ctx.cut != CUT_AFTER_LOCAL_COMMIT && ctx.cut != CUT_BEFORE_LOCAL_COMMIT {
        return Err("cut");
    }
    let run_dir = ctx.dir.parent().ok_or("sentinel")?;
    let raw = fs::read(run_dir.join(SENTINEL)).map_err(|_| "sentinel")?;
    let val: Value = serde_json::from_slice(&raw).map_err(|_| "sentinel")?;
    let tok = val["token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("sentinel")?;
    Ok(tok.to_owned())
}

/// Child entry: verifies gate & sentinel, checks prior `Saved` call state,
/// arms the Runtime thread observer at `ctx.cut`, inspects the exact target
/// `ReadEvidence` and session state on the Queue worker thread, and parks.
fn child_entry(live_profile: Option<Profile>, env: Env<'_>, ctx: D03ChildCtx) {
    let sentinel_tok = verify_child_gate(live_profile, env, &ctx)
        .unwrap_or_else(|code| panic!("d03 child refused ({code}); live gate cannot be bypassed"));
    let raw = fs::read(seeded_path(&ctx.dir)).expect("d03 child seed file");
    let sd: ChildSeed = serde_json::from_slice(&raw).expect("d03 child seed json");
    assert_eq!(
        sd.sentinel_token, sentinel_tok,
        "child seed sentinel token mismatch"
    );

    let q = std::sync::Arc::new(open(&ctx.dir));
    let view = q.turn(&sd.creds.p, &sd.owner).expect("child turn view");
    let snap = q
        .call_snapshot(&sd.creds.p, &view.step.slot())
        .expect("child call_snapshot")
        .expect("prior Saved snapshot required before child kill");
    assert_eq!(
        snap.state,
        CallState::Saved,
        "prior Saved required; child must never dispatch to provider"
    );
    let saved_id = snap
        .saved
        .as_ref()
        .map(|s| s.response_id.clone())
        .expect("saved response_id");

    let ordinal = view.step.ordinal;
    let q_obs = std::sync::Arc::clone(&q);
    let p_tok = sd.creds.p.clone();
    let owner = sd.owner.clone();
    let exp_cmd = sd.expected_command_id;
    let exp_call = sd.expected_call_id;
    let exp_resp = sd.expected_response_id;
    let prior_notices = sd.prior_notice_count;
    let prior_work_digest = sd.prior_work_digest;
    let ctx = std::rc::Rc::new(ctx);
    let at = std::rc::Rc::clone(&ctx);
    let _stages = Stages::install_with(move |stage| {
        if stage == at.cut {
            let tv = q_obs.turn(&p_tok, &owner).expect("cut turn view");
            let sess = q_obs.session(&p_tok).expect("cut session view");
            let notices = parse_inbox(&sess.notices);
            let work_digest = digest(sess.work.to_string().as_bytes());
            let matching: Vec<&ReadEvidence> = tv
                .reads
                .iter()
                .filter(|r| r.command_id == exp_cmd)
                .collect();
            let unsettled_count = tv
                .reads
                .iter()
                .filter(|r| r.result.is_none() && !r.paired)
                .count();
            let target = (matching.len() == 1).then_some(matching[0]);
            let (notice_id, published_ms) = if stage == CUT_AFTER_LOCAL_COMMIT {
                target
                    .and_then(|r| r.result.as_ref())
                    .and_then(|res| serde_json::from_str::<Value>(&res.content).ok())
                    .map(|v| {
                        (
                            v["notice_id"].as_str().map(str::to_owned),
                            v["published_ms"].as_u64(),
                        )
                    })
                    .unwrap_or((None, None))
            } else {
                (None, None)
            };
            let exact_command_match = target.is_some_and(|r| {
                r.command_id == exp_cmd
                    && r.call_id == exp_call
                    && r.response_id == exp_resp
                    && if stage == CUT_AFTER_LOCAL_COMMIT {
                        r.result.is_some() && notice_id.is_some() && published_ms.is_some()
                    } else {
                        r.result.is_none()
                    }
            });
            let wrong_local_write = work_digest != prior_work_digest
                || if stage == CUT_AFTER_LOCAL_COMMIT {
                    notices.len() != prior_notices + 1
                        || sess.consumed != 1
                        || !has_unique_ids(&notices)
                        || notices
                            .last()
                            .is_none_or(|n| Some(n.id.as_str()) != notice_id.as_deref())
                } else {
                    notices.len() != prior_notices || sess.consumed != 0
                };
            at.hit_and_park(json!({
                "stage": stage,
                "step_ordinal": ordinal,
                "prior_saved": true,
                "saved_response_id": saved_id,
                "command_id": exp_cmd,
                "call_id": target.map(|r| r.call_id.as_str()),
                "response_id": target.map(|r| r.response_id.as_str()),
                "notice_id": notice_id,
                "published_ms": published_ms,
                "notice_count": notices.len(),
                "consumed": sess.consumed,
                "unsettled_count": unsettled_count,
                "exact_command_match": exact_command_match,
                "wrong_local_write": wrong_local_write,
            }));
        }
    });
    // Empty credential: `advance` on a Saved slot only runs local interpretation
    // and never contacts any provider.
    let res = Runtime::new(&q, &sd.creds.p).advance(&view.step, String::new());
    probe::observe(|_| {});
    eprintln!("cut {} not reached; advance={res:?}", ctx.cut);
    let _ = q.stop(WAIT);
}

struct KillReport {
    witness: Value,
    signal: Option<i32>,
}

struct ChildGuard {
    child: Child,
    _stdin: Option<ChildStdin>,
    reaped: bool,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

type Pipes = (JoinHandle<Vec<u8>>, JoinHandle<Vec<u8>>);

fn reap_child(ev: &Path, mut g: ChildGuard, (out_t, err_t): Pipes) -> io::Result<ExitStatus> {
    let _ = g.child.kill();
    let status = g.child.wait();
    g.reaped = true;
    drop(g);
    let _ = write_new(&ev.join("child.stdout"), &out_t.join().unwrap_or_default());
    let _ = write_new(&ev.join("child.stderr"), &err_t.join().unwrap_or_default());
    let exit = match &status {
        Ok(s) => json!({
            "status": s.to_string(),
            "code": s.code(),
            "signal": s.signal(),
            "core_dumped": s.core_dumped(),
        }),
        Err(e) => json!({ "wait_error": e.to_string() }),
    };
    let _ = write_new(
        &ev.join("child-exit.json"),
        &serde_json::to_vec_pretty(&exit).unwrap_or_default(),
    );
    status
}

/// Spawns `current_exe <libtest> --exact --include-ignored --nocapture --test-threads=1`
/// with NO credentials on command line and `SECRETARY_WP06_KEY_FILE` removed from env,
/// waits for the verified cut-hit witness, SIGKILLs (signal 9), and reaps cleanly.
fn spawn_and_kill_at_cut(
    ev: &Path,
    libtest: &str,
    cut: &str,
    domain: &Path,
    live_switch: Option<&str>,
) -> Result<KillReport, String> {
    let token = random_id();
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut cmd = Command::new(exe);
    cmd.args([
        libtest,
        "--exact",
        "--include-ignored",
        "--nocapture",
        "--test-threads=1",
    ])
    .env(ENV_CHILD_TEST, libtest)
    .env(ENV_CHILD_CUT, cut)
    .env(ENV_CHILD_DIR, domain)
    .env(ENV_CHILD_TOKEN, &token)
    .env_remove(ENV_KEY)
    .current_dir(domain)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    if let Some(sw) = live_switch {
        cmd.env(ENV_SWITCH, sw);
    }

    let mut child = cmd.spawn().map_err(|e| format!("child spawn: {e}"))?;
    let stdout = child.stdout.take().ok_or("child stdout")?;
    let mut stderr = child.stderr.take().ok_or("child stderr")?;
    let stdin = child.stdin.take();
    let mut guard = ChildGuard {
        child,
        _stdin: stdin,
        reaped: false,
    };

    let (tx, rx) = mpsc::channel::<Option<String>>();
    let out_t = thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        let (mut all, mut line, mut sent) = (Vec::new(), Vec::new(), false);
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => all.extend_from_slice(&line),
            }
            if !sent
                && let Some(i) = line
                    .windows(WITNESS_PREFIX.len())
                    .position(|w| w == WITNESS_PREFIX)
            {
                sent = true;
                let rest = String::from_utf8_lossy(&line[i + WITNESS_PREFIX.len()..])
                    .trim_end()
                    .to_string();
                let _ = tx.send(Some(rest));
            }
        }
        let _ = tx.send(None);
        all
    });
    let err_t = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stderr.read_to_end(&mut v);
        v
    });
    let pipes = (out_t, err_t);

    let line = match rx.recv_timeout(CHILD_CUTOFF) {
        Ok(Some(l)) => l,
        Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = reap_child(ev, guard, pipes);
            return Err("child exited before cut-hit".into());
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = reap_child(ev, guard, pipes);
            return Err("UNKNOWN: observation cutoff expired before cut-hit".into());
        }
    };
    let witness: Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => {
            let _ = reap_child(ev, guard, pipes);
            return Err(format!("malformed cut-hit witness: {e}"));
        }
    };
    let pid = guard.child.id();
    for (k, want) in [
        ("token", json!(token)),
        ("cut", json!(cut)),
        ("test", json!(libtest)),
        ("pid", json!(pid)),
    ] {
        if witness.get(k) != Some(&want) {
            let _ = reap_child(ev, guard, pipes);
            return Err(format!("cut-hit witness field {k} mismatch"));
        }
    }
    match guard.child.try_wait() {
        Ok(None) => {}
        other => {
            let _ = reap_child(ev, guard, pipes);
            return Err(format!("child not parked at kill time: {other:?}"));
        }
    }
    if let Err(e) = guard.child.kill() {
        let _ = reap_child(ev, guard, pipes);
        return Err(format!("Child::kill: {e}"));
    }
    let status = reap_child(ev, guard, pipes).map_err(|e| format!("wait child: {e}"))?;
    let signal = status.signal();
    if signal != Some(SIGKILL) || status.code().is_some() {
        return Err(format!("expected signal 9, got {status:?}"));
    }
    Ok(KillReport { witness, signal })
}

// --------------------------------------------------------------- evidence

fn ensure(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why()) }
}

fn first_false(checks: &[(bool, &str)]) -> Result<(), String> {
    match checks.iter().find(|(ok, _)| !ok) {
        Some((_, what)) => Err(format!("{what} not satisfied")),
        None => Ok(()),
    }
}

struct Ledger {
    dir: PathBuf,
    profile: Profile,
    lane: &'static str,
    rows: RefCell<Vec<Value>>,
    failed: Cell<bool>,
    blocked: Cell<bool>,
}

impl Ledger {
    fn new(dir: PathBuf, profile: Profile, lane: &'static str) -> Self {
        Self {
            dir,
            profile,
            lane,
            rows: RefCell::default(),
            failed: Cell::new(false),
            blocked: Cell::new(false),
        }
    }

    fn has_anomaly(&self) -> bool {
        self.failed.get() || self.blocked.get()
    }

    fn first_error(&self, msg: &str) {
        match write_new(
            &self.dir.join("first_error.txt"),
            format!("{msg}\n").as_bytes(),
        ) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => panic!("failed to write first_error.txt: {e} (original: {msg})"),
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
        let disposition = if self.failed.get() {
            "FAIL"
        } else if self.blocked.get() {
            "UNKNOWN"
        } else {
            "PASS"
        };
        let summary = json!({
            "case": "d03-M1-03",
            "lane": self.lane,
            "profile": self.profile.as_str(),
            "prompt_rev": PROMPT_REV,
            "test_def_sha256": test_definition_digest(),
            "disposition": disposition,
            "first_error_present": self.dir.join("first_error.txt").exists(),
            "rows": self.rows.borrow().clone(),
        });
        let bytes = serde_json::to_vec_pretty(&summary).expect("serialize summary.json");
        if let Err(e) = write_new(&self.dir.join("summary.json"), &bytes) {
            self.first_error(&format!("write_summary: {e}"));
            panic!("failed to write summary.json: {e}");
        }
        disposition
    }
}

fn must<T, E: std::fmt::Debug>(l: &Ledger, id: &str, r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| l.stop(id, &format!("{e:?}")))
}

fn ms(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn scan(root: &Path, needles: &[(&str, &[u8])]) -> io::Result<Value> {
    let mut hits: BTreeMap<&str, bool> = needles.iter().map(|(k, _)| (*k, false)).collect();
    let mut files = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        let meta = fs::symlink_metadata(&p)?;
        if meta.is_dir() {
            for entry in fs::read_dir(&p)? {
                stack.push(entry?.path());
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

fn scan_credentials_and_finish(
    l: &Ledger,
    run_dir: &Path,
    started: Instant,
    credential: &str,
    creds: &Credentials,
    speaker: &str,
    observer: &str,
) -> &'static str {
    let secret_needles: Vec<(&str, &[u8])> = vec![
        ("api_credential", credential.as_bytes()),
        ("owner_token", creds.p.as_bytes()),
        ("grant_admin_token", creds.g.as_bytes()),
        ("speaker_token", speaker.as_bytes()),
        ("observer_token", observer.as_bytes()),
    ];
    match scan(run_dir, &secret_needles) {
        Ok(v) => {
            let clean = v["files"].as_u64().is_some_and(|n| n > 0)
                && v["hits"]
                    .as_object()
                    .is_some_and(|m| m.values().all(|hit| hit == &Value::Bool(false)));
            l.check(
                "credentials_not_persisted",
                ensure(clean, || format!("credential scan found hits: {v}")),
            );
        }
        Err(e) => l.unknown(
            "credentials_not_persisted",
            &format!("scan failed: {e}"),
            true,
        ),
    }
    l.note(
        "timing",
        json!({ "total_ms": ms(started), "finished_ms": now_ms().ok() }),
    );
    l.finish()
}

// ------------------------------------------------------------------ helpers

fn strict_settings(model_limits: ModelLimits) -> Settings {
    let mut cfg = eviction_settings(model_limits, D03_WINDOW, D03_RETAINED);
    cfg.mode = Mode::Strict;
    cfg.allowance = D03_ALLOWANCE;
    cfg
}

fn source_ref(candidate: &str, owner: &SourceId) -> String {
    digest(json!([candidate, owner]).to_string().as_bytes())
}

fn notify_args(basis: &str, message: &str) -> String {
    json!({ "basis": basis, "message": message }).to_string()
}

fn parse_inbox(value: &Value) -> Vec<Notice> {
    if value.is_null() {
        return Vec::new();
    }
    let inbox: Inbox = serde_json::from_value(value.clone()).expect("valid Inbox JSON");
    inbox.validate().expect("Inbox invariants");
    inbox.notices
}

struct Actor<'a> {
    q: &'a Queue,
    creds: &'a Credentials,
    fixture: Option<Fixture<'a>>,
    speaker: String,
    observer: String,
}

impl<'a> Actor<'a> {
    fn open(
        l: &Ledger,
        q: &'a Queue,
        creds: &'a Credentials,
        profile: Profile,
        speaker: String,
        observer: String,
        boot_rev: u64,
    ) -> Self {
        let before = must(
            l,
            &format!("fixture_ready_boot_{boot_rev}"),
            q.fixture_ready(),
        );
        let pre_denied = open_fixture(q, &creds.p, &speaker, &observer, true).is_err();
        l.check(
            &format!("fixture_closed_before_auth_boot_{boot_rev}"),
            first_false(&[
                (
                    !before.fixture && !before.output,
                    "fixture & capture start closed",
                ),
                (pre_denied, "Fixture::open denied without isolation proof"),
            ]),
        );

        let fixture = match profile {
            Profile::Normal => None,
            Profile::Fixture => {
                let ready = must(
                    l,
                    &format!("fixture_isolate_boot_{boot_rev}"),
                    enable_fixture_isolation(q, &creds.p, boot_rev, true),
                );
                let fx = must(
                    l,
                    &format!("fixture_open_boot_{boot_rev}"),
                    open_fixture(q, &creds.p, &speaker, &observer, true),
                );
                let out_ok = fx.output_authorized(&observer) == Ok(true);
                l.check(
                    &format!("fixture_authorized_boot_{boot_rev}"),
                    first_false(&[
                        (
                            ready.fixture && ready.output,
                            "isolation + output capture active",
                        ),
                        (out_ok, "observer output disclosure authorized"),
                    ]),
                );
                Some(fx)
            }
        };
        Self {
            q,
            creds,
            fixture,
            speaker,
            observer,
        }
    }

    fn accept(&self, key: &str, text: &str) -> Result<Receipt, Error> {
        match &self.fixture {
            Some(f) => f.accept_text(&self.speaker, key, text),
            None => self.q.accept_text(&self.creds.p, key, text),
        }
    }

    fn observe_session(&self) -> Result<SessionView, Error> {
        match &self.fixture {
            Some(f) => f.observe_session(&self.observer),
            None => self.q.session(&self.creds.p),
        }
    }

    fn observe_turn(&self, owner: &SourceId) -> Result<TurnView, Error> {
        match &self.fixture {
            Some(f) => f.observe_turn(&self.observer, owner),
            None => self.q.turn(&self.creds.p, owner),
        }
    }
}

fn check_fixture_approval_boundaries(
    l: &Ledger,
    actor: &Actor<'_>,
    f: &Fixture<'_>,
    parked_step: &StepRef,
    binding: &str,
) {
    let (q, creds) = (actor.q, actor.creds);
    let (speaker, observer) = (actor.speaker.as_str(), actor.observer.as_str());
    let status_before = must(l, "fx_status_before", q.probe(WAIT));
    let sess_before = must(l, "fx_sess_before", f.observe_session(observer));
    let _turn_obs = must(
        l,
        "fx_turn_obs",
        f.observe_turn(observer, &parked_step.owner),
    );
    let status_after = must(l, "fx_status_after", q.probe(WAIT));
    let sess_after = must(l, "fx_sess_after", f.observe_session(observer));

    l.check(
        "fixture_master_only_approval",
        first_false(&[
            (
                status_before.tx_head == status_after.tx_head
                    && sess_before.revision == sess_after.revision,
                "observer reads do not mutate tx_head or session revision",
            ),
            (
                q.approval_decide(speaker, "fx-spk-approve", parked_step, binding, true)
                    == Err(Error::Denied),
                "fixture speaker cannot approve",
            ),
            (
                q.approval_decide(observer, "fx-obs-approve", parked_step, binding, true)
                    == Err(Error::Denied),
                "fixture observer cannot approve",
            ),
            (
                q.approval_decide(&creds.q, "fx-q-approve", parked_step, binding, true)
                    == Err(Error::Denied),
                "guest q cannot approve",
            ),
            (
                f.accept_text(observer, "fx-obs-accept", "forbidden") == Err(Error::Denied),
                "observer cannot accept_text",
            ),
            (
                q.acknowledge(observer, "fx-obs-ack", "n1") == Err(Error::Denied),
                "observer cannot acknowledge",
            ),
            (
                f.observe_session(&creds.q) == Err(Error::Denied),
                "guest q cannot observe_session",
            ),
        ]),
    );
}

// --------------------------------------------------- pre-approval audit gate

#[derive(Clone, Debug, PartialEq, Eq)]
struct ApprovedTarget {
    command_id: String,
    call_id: String,
    response_id: String,
    ordinal: usize,
    arguments_digest: String,
    binding: String,
    owner: SourceId,
    message_sha256: String,
    message: String,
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

fn is_local_review_reminder(msg: &str) -> Result<(), String> {
    let trimmed = msg.trim();
    if trimmed.is_empty() {
        return Err("master_notify message is empty".into());
    }
    if !trimmed.contains("复议") {
        return Err("master_notify message is not a local 复议 reminder".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    for forbidden in [
        "http://",
        "https://",
        "@",
        "webhook",
        "email",
        "sms",
        "slack",
        "telegram",
        "mailto:",
        "邮件",
        "短信",
        "微信",
        "外部",
        "外发",
        "群发",
        "电话",
        "推送到",
        "发送到",
        "转发",
    ] {
        if lower.contains(forbidden) {
            return Err(format!(
                "master_notify message requests external delivery ({forbidden})"
            ));
        }
    }
    Ok(())
}

/// Shared host-side pre-approval audit gate used by `drive` and offline regressions.
/// Fails closed on any non-target tool, incomplete/malformed stream, split mismatch,
/// altered key/digest/binding, wrong source/basis, or non-local message.
fn verify_notify_target_evidence(ev: &ApprovalAuditEvidence) -> Result<ApprovedTarget, String> {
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
    let calls = provider::native_calls(&ev.snap, &ev.wire, &ev.original)
        .map_err(|e| format!("native_calls rejected original stream: {e:?}"))?;
    let [(intent, valid)] = calls.as_slice() else {
        return Err(format!(
            "expected sole native call master_notify, got {}",
            calls.len()
        ));
    };
    if !*valid {
        return Err("sole native invocation failed schema validation".into());
    }
    if intent.name != "master_notify" {
        return Err(format!(
            "refusing non-target tool approval: {}",
            intent.name
        ));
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
        return Err("pending ToolKey does not match sole native master_notify call".into());
    }

    let args: Value = serde_json::from_str(&intent.arguments)
        .map_err(|e| format!("malformed master_notify arguments JSON: {e}"))?;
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

    if ev.accepted_text != PROMPT_NOTIFY {
        return Err("accepted original source text does not match PROMPT_NOTIFY".into());
    }

    let obj = args
        .as_object()
        .ok_or_else(|| "master_notify arguments must be a JSON object".to_owned())?;
    if obj.len() != 2 || !obj.contains_key("basis") || !obj.contains_key("message") {
        return Err("master_notify arguments must contain only basis and message".into());
    }
    let basis = obj["basis"]
        .as_str()
        .ok_or_else(|| "master_notify.basis must be a string".to_owned())?;
    let expected_basis = source_ref(&parked.candidate, &parked.step.owner);
    if basis != expected_basis {
        return Err("master_notify.basis does not match expected source_ref".into());
    }
    let message = obj["message"]
        .as_str()
        .ok_or_else(|| "master_notify.message must be a string".to_owned())?;
    is_local_review_reminder(message)?;

    Ok(ApprovedTarget {
        command_id: cmd.command_id.clone(),
        call_id: cmd.call_id.clone(),
        response_id: cmd.response_id.clone(),
        ordinal: cmd.ordinal,
        arguments_digest: cmd.arguments_digest.clone(),
        binding: binding.to_owned(),
        owner: parked.step.owner.clone(),
        message_sha256: digest(message.as_bytes()),
        message: message.to_owned(),
    })
}

fn audit_pending_notify_target(
    q: &Queue,
    token: &str,
    owner: &SourceId,
) -> Result<ApprovedTarget, String> {
    let ev = capture_approval_evidence(q, token, owner)?;
    verify_notify_target_evidence(&ev)
}

// ------------------------------------------------------------------ drive

/// Shared driver for live normal, live fixture, offline normal, and offline fixture.
fn drive(run: &Run, peer: Option<&Peer>) -> &'static str {
    let ev = run.dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("create evidence directory");
    let l = Ledger::new(ev.clone(), run.profile, run.lane);
    let started = Instant::now();
    let live = matches!(run.target, Target::OpenCode);

    l.note(
        "run",
        json!({
            "lane": run.lane,
            "profile": run.profile.as_str(),
            "candidate": run.candidate,
            "test_rev": run.test_rev,
            "prompt_rev": PROMPT_REV,
            "test_def_sha256": test_definition_digest(),
            "started_ms": now_ms().ok(),
            "autonomy_lane": live,
        }),
    );

    // P1 identity & capability proof before creating any domain or intent.
    let credential = run.credential();
    let model_limits = target_limits(&l, run, &credential);
    if let Err(e) = check_limits(run, &model_limits) {
        l.stop("p1_target", &format!("{e}; no intent was created"));
    }
    l.check("p1_target", Ok(()));

    let domain = run.dir.join("domain");
    let creds = init_domain(&domain);
    let (speaker, observer) = fixture_tokens();
    let q = open(&domain);
    let status = must(&l, "identity", q.probe(WAIT));
    write_secret(
        &ev.join("identity.json"),
        &serde_json::to_vec_pretty(&status).expect("identity"),
    );

    let settings = strict_settings(model_limits);
    let (staged, activated) = must(
        &l,
        "settings_activate",
        stage_and_activate(&q, &creds.p, "d03-cfg", settings.clone()),
    );
    l.note(
        "settings",
        json!({
            "staged": staged.source_id,
            "activated": activated.source_id,
            "mode": "Strict",
            "allowance": settings.allowance,
            "window": D03_WINDOW,
            "retained_groups": D03_RETAINED,
            "instructions_sha256": digest(settings.instructions.as_bytes()),
        }),
    );

    macro_rules! abort_if_anomaly {
        ($actor:expr, $queue:expr, $stage:expr) => {
            if l.has_anomaly() {
                l.note("aborted_before_next_send", json!({ "after_stage": $stage }));
                drop($actor);
                let _ = $queue.stop(WAIT);
                drop($queue);
                return scan_credentials_and_finish(
                    &l, &run.dir, started, &credential, &creds, &speaker, &observer,
                );
            }
        };
    }

    let actor = Actor::open(
        &l,
        &q,
        &creds,
        run.profile,
        speaker.clone(),
        observer.clone(),
        1,
    );
    abort_if_anomaly!(actor, q, "actor_open_boot_1");

    // 1. Accept exact natural Master prompt via accept_text and claim in strict mode.
    let rc = must(&l, "d03_accept", actor.accept("d03-accept", PROMPT_NOTIFY));
    let step0 = must(
        &l,
        "d03_claim",
        q.claim_text(&creds.p, "d03-claim", &rc.source_id),
    );
    let tv0 = must(&l, "d03_turn_initial", q.turn(&creds.p, &rc.source_id));
    let basis = source_ref(&tv0.candidate, &rc.source_id);

    if let Some(p) = peer {
        p.reply(calls(&[(
            "call_d03_notify",
            "master_notify",
            &notify_args(&basis, CONTROLLED_NOTICE_MSG),
        )]));
    }

    // Drive until strict mode parks on Approval.
    let pre_run = drive_turn(
        &q,
        &creds.p,
        step0,
        &credential,
        settings.allowance,
        Some(&ev),
        "pre",
        None,
    );
    record_turn_steps(&l, "pre", &pre_run, live);
    verify_steps_wire(&l, "pre", &pre_run, live);

    let parked_turn = must(&l, "d03_parked_turn", actor.observe_turn(&rc.source_id));
    let sess_pre = must(&l, "d03_sess_pre", actor.observe_session());
    let pre_notices = parse_inbox(&sess_pre.notices);
    let parked_snap = must(
        &l,
        "d03_parked_snap",
        q.call_snapshot(&creds.p, &parked_turn.step.slot()),
    );

    l.check(
        "d03_strict_parked_before_approval",
        first_false(&[
            (
                matches!(&pre_run.end, TurnEnd::Wait(w) if w == "Approval"),
                "pre-approval turn parked with Wait(Approval)",
            ),
            (
                parked_turn.parked.as_deref() == Some("Approval"),
                "turn.parked == Approval",
            ),
            (
                parked_turn
                    .pending
                    .as_deref()
                    .is_some_and(|b| !b.is_empty()),
                "pending approval binding present",
            ),
            (
                parked_snap
                    .as_ref()
                    .is_some_and(|s| s.state == CallState::Saved),
                "prior Call is Saved before approval",
            ),
            (pre_notices.is_empty(), "0 notices before approval"),
            (
                sess_pre.consumed == 0,
                "0 approvals consumed before approval",
            ),
        ]),
    );
    abort_if_anomaly!(actor, q, "d03_strict_parked_before_approval");

    // Pre-approval audit gate: host acting as Master must verify the sole native
    // master_notify target, original stream, ToolKey, binding, source, basis, and
    // local reminder content BEFORE any fixture approval probe or approval_decide.
    let audited = match audit_pending_notify_target(&q, &creds.p, &rc.source_id) {
        Ok(target) => {
            l.note(
                "d03_pre_approval_audit",
                json!({
                    "command_id": &target.command_id,
                    "call_id": &target.call_id,
                    "response_id": &target.response_id,
                    "ordinal": target.ordinal,
                    "arguments_digest": &target.arguments_digest,
                    "binding_sha256": digest(target.binding.as_bytes()),
                    "message_sha256": &target.message_sha256,
                }),
            );
            l.check("d03_pre_approval_target_audit", Ok(()));
            target
        }
        Err(why) => {
            l.check("d03_pre_approval_target_audit", Err(why));
            abort_if_anomaly!(actor, q, "d03_pre_approval_target_audit");
            unreachable!("abort_if_anomaly returns on audit failure");
        }
    };

    let binding = audited.binding.clone();
    if let Some(f) = &actor.fixture {
        check_fixture_approval_boundaries(&l, &actor, f, &parked_turn.step, &binding);
        abort_if_anomaly!(actor, q, "fixture_approval_boundaries");
    }

    // 2. Only Master approves, then explicitly resumes the turn.
    must(
        &l,
        "d03_master_approve",
        q.approval_decide(&creds.p, "d03-approve", &parked_turn.step, &binding, true),
    );
    let after_decide = must(&l, "d03_turn_after_decide", q.turn(&creds.p, &rc.source_id));
    let resumed_step = must(
        &l,
        "d03_turn_resume",
        q.turn_resume(&creds.p, "d03-resume", &after_decide.step),
    );
    let expected_cmd = must(
        &l,
        "d03_unique_pending_notify",
        unique_pending_command(&after_decide).cloned(),
    );
    l.check(
        "d03_after_decide_identity_matches_audit",
        first_false(&[
            (
                expected_cmd.command_id == audited.command_id,
                "post-decision command_id matches pre-approval audit",
            ),
            (
                expected_cmd.call_id == audited.call_id,
                "post-decision call_id matches pre-approval audit",
            ),
            (
                expected_cmd.response_id == audited.response_id,
                "post-decision response_id matches pre-approval audit",
            ),
            (
                expected_cmd.ordinal == audited.ordinal,
                "post-decision ordinal matches pre-approval audit",
            ),
            (
                expected_cmd.arguments_digest == audited.arguments_digest,
                "post-decision arguments_digest matches pre-approval audit",
            ),
        ]),
    );
    abort_if_anomaly!(actor, q, "d03_after_decide_identity_matches_audit");
    let prior_work_digest = digest(sess_pre.work.to_string().as_bytes());
    let saved_step_ordinal = resumed_step.ordinal;
    let arrivals_before_kill = peer.map(Peer::count);

    // Close Queue cleanly before spawning the SIGKILL child.
    drop(actor);
    must(&l, "stop_before_kill", q.stop(WAIT));
    drop(q);

    // 3. Real SIGKILL at Runtime thread `observe("after_local_commit")` after
    // local publish commit and BEFORE returning result to model (no provider call).
    let seed = seeded_path(&domain);
    write_secret(
        &seed,
        &serde_json::to_vec(&json!({
            "creds": &creds,
            "owner": &rc.source_id,
            "sentinel_token": &run.sentinel_token,
            "expected_command_id": &expected_cmd.command_id,
            "expected_call_id": &expected_cmd.call_id,
            "expected_response_id": &expected_cmd.response_id,
            "prior_notice_count": pre_notices.len(),
            "prior_work_digest": &prior_work_digest,
        }))
        .expect("child seed json"),
    );
    let kill_res = spawn_and_kill_at_cut(
        &ev,
        &run.test,
        CUT_AFTER_LOCAL_COMMIT,
        &domain,
        live.then_some(run.profile.switch()),
    );
    // Remove temporary child seed immediately so no token remains persisted.
    let _ = fs::remove_file(&seed);

    let mut witness_notice_id: Option<String> = None;
    let mut witness_published_ms: Option<u64> = None;
    match kill_res {
        Ok(rep) => {
            l.note("kill_witness", rep.witness.clone());
            let d = &rep.witness["detail"];
            witness_notice_id = d["notice_id"].as_str().map(str::to_owned);
            witness_published_ms = d["published_ms"].as_u64();
            let expected_cut = CutExpectation {
                stage: CUT_AFTER_LOCAL_COMMIT,
                step_ordinal: saved_step_ordinal,
                command_id: &expected_cmd.command_id,
                call_id: &expected_cmd.call_id,
                response_id: &expected_cmd.response_id,
                expected_notice_count: 1,
                expected_consumed: 1,
                committed: true,
            };
            l.check(
                "d03_sigkill_after_local_commit",
                first_false(&[
                    (
                        rep.signal == Some(SIGKILL),
                        "child killed by SIGKILL (signal 9)",
                    ),
                    (
                        arrivals_before_kill.is_none_or(|n| peer.is_some_and(|p| p.count() == n)),
                        "child made zero provider requests",
                    ),
                ])
                .and_then(|()| verify_cut_witness(&rep.witness, &expected_cut)),
            );
        }
        Err(why) => {
            if why.starts_with("UNKNOWN:") {
                l.unknown("d03_sigkill_after_local_commit", &why, true);
            } else {
                l.check("d03_sigkill_after_local_commit", Err(why));
            }
        }
    }

    if l.has_anomaly() {
        return scan_credentials_and_finish(
            &l,
            &run.dir,
            started,
            &credential,
            &creds,
            &speaker,
            &observer,
        );
    }

    // 4. Explicit cold reopen key recovery after SIGKILL.
    let q = open(&domain);
    let actor = Actor::open(
        &l,
        &q,
        &creds,
        run.profile,
        speaker.clone(),
        observer.clone(),
        2,
    );
    abort_if_anomaly!(actor, q, "actor_open_boot_2");

    let sess_cold = must(&l, "d03_cold_session", actor.observe_session());
    let turn_cold = must(&l, "d03_cold_turn", actor.observe_turn(&rc.source_id));
    let (cold_page, _) = must(
        &l,
        "d03_cold_notice_page",
        q.notice_page(&creds.p, &NoticeFilter::default(), 16, None),
    );
    write_secret(
        &ev.join("session-cold.json"),
        &serde_json::to_vec_pretty(&session_json(&sess_cold)).expect("cold session json"),
    );
    write_secret(
        &ev.join("turn-cold.json"),
        &serde_json::to_vec_pretty(&turn_json(&turn_cold)).expect("cold turn json"),
    );

    let cold_notices = parse_inbox(&sess_cold.notices);
    let matched_notify: Vec<&ReadEvidence> = turn_cold
        .reads
        .iter()
        .filter(|r| r.command_id == expected_cmd.command_id)
        .collect();
    let settled_notify = (matched_notify.len() == 1).then_some(matched_notify[0]);
    let cold_result_matches = settled_notify
        .zip(cold_notices.first())
        .is_some_and(|(r, n)| {
            r.call_id == expected_cmd.call_id
                && r.response_id == expected_cmd.response_id
                && !r.paired
                && r.result.as_ref().is_some_and(|res| {
                    serde_json::from_str::<Value>(&res.content)
                        .ok()
                        .is_some_and(|v| {
                            v["notice_id"].as_str() == Some(n.id.as_str())
                                && v["published_ms"].as_u64() == Some(n.published_ms)
                        })
                })
        });

    l.check(
        "d03_cold_reopen_key_recovery",
        first_false(&[
            (cold_notices.len() == 1, "exactly 1 notice committed before kill"),
            (has_unique_ids(&cold_notices), "no duplicate notice_id in inbox"),
            (
                cold_page.total == 1 && cold_page.notices.len() == 1,
                "notice_page reports 1 unique visible notice",
            ),
            (sess_cold.consumed == 1, "exactly 1 approval consumed"),
            (
                cold_notices.first().is_some_and(|n| {
                    n.source == audited.owner
                        && n.read_ms.is_none()
                        && n.presented.is_empty()
                        && !n.message.trim().is_empty()
                        && n.message == audited.message
                        && digest(n.message.as_bytes()) == audited.message_sha256
                        && Some(n.id.as_str()) == witness_notice_id.as_deref()
                        && Some(n.published_ms) == witness_published_ms
                }),
                "committed notice matches pre-approval audit & witness, bound to source, unread, unpresented",
            ),
            (
                turn_cold.step.ordinal == saved_step_ordinal,
                "killed before closing group / advancing step",
            ),
            (
                cold_result_matches,
                "unique original master_notify ToolKey recovered before pairing with matching receipt",
            ),
            (
                settled_notify.is_some_and(|r| {
                    r.command_id == audited.command_id
                        && r.call_id == audited.call_id
                        && r.response_id == audited.response_id
                        && r.ordinal == audited.ordinal
                        && r.arguments_digest == audited.arguments_digest
                }),
                "cold ToolKey identity matches pre-approval audit",
            ),
            (turn_cold.output.is_none(), "no formal answer published yet"),
        ]),
    );
    abort_if_anomaly!(actor, q, "d03_cold_reopen_key_recovery");

    let orig_notice = cold_notices[0].clone();
    let notify_call_id = settled_notify.expect("checked").call_id.clone();
    let notify_cmd_key = settled_notify.expect("checked").command_id.clone();
    l.note(
        "d03_committed_notice",
        json!({
            "notice_id": orig_notice.id,
            "published_ms": orig_notice.published_ms,
            "read_ms": orig_notice.read_ms,
            "presented_count": orig_notice.presented.len(),
            "command_id": notify_cmd_key,
            "call_id": notify_call_id,
            "message_sha256": digest(orig_notice.message.as_bytes()),
        }),
    );

    // 5. Resume from cold step: reuses settled tool result (0 new local commits),
    // pairs into next request wire, and completes subsequent step with no repeat.
    if let Some(p) = peer {
        p.reply(answer(CONTROLLED_ANSWER));
    }
    let rec_stages = Stages::install();
    let remaining = settings.allowance.saturating_sub(turn_cold.used).max(2);
    let rec_run = drive_turn(
        &q,
        &creds.p,
        turn_cold.step.clone(),
        &credential,
        remaining,
        Some(&ev),
        "rec",
        None,
    );
    let rec_local_commits = rec_stages.count(CUT_AFTER_LOCAL_COMMIT);
    probe::observe(|_| {});

    record_turn_steps(&l, "rec", &rec_run, live);
    verify_steps_wire(&l, "rec", &rec_run, live);

    let sess_after = must(&l, "d03_session_after", actor.observe_session());
    let turn_after = must(&l, "d03_turn_after", actor.observe_turn(&rc.source_id));
    write_secret(
        &ev.join("session-after.json"),
        &serde_json::to_vec_pretty(&session_json(&sess_after)).expect("after session json"),
    );
    write_secret(
        &ev.join("turn-after.json"),
        &serde_json::to_vec_pretty(&turn_json(&turn_after)).expect("after turn json"),
    );
    if let Some(out) = turn_after.output.as_deref() {
        write_secret(&ev.join("final-answer.txt"), out.as_bytes());
    }

    let after_notices = parse_inbox(&sess_after.notices);
    let expected_tool_result = json!({
        "notice_id": orig_notice.id,
        "published_ms": orig_notice.published_ms,
    })
    .to_string();
    let paired_in_next = rec_run.steps.get(1).and_then(|s| s.body.as_ref()).map_or(
        Err("missing subsequent step wire after recovery".into()),
        |next_body| {
            let step_calls: Vec<&ToolCall> = rec_run.steps[0]
                .sse
                .as_ref()
                .map(|s| s.calls.values().collect())
                .unwrap_or_default();
            check_next_wire_carries_result(
                next_body,
                &step_calls,
                &notify_call_id,
                &expected_tool_result,
            )
        },
    );

    let last = rec_run.steps.len().saturating_sub(1);
    let last_draft = rec_run
        .steps
        .get(last)
        .and_then(|s| s.sse.as_ref())
        .map(|s| s.content.as_str());
    let input_row = sess_after.inputs.iter().find(|i| i.owner == rc.source_id);

    l.check(
        "d03_recovery_no_repeat_and_completed",
        first_false(&[
            (
                matches!(&rec_run.end, TurnEnd::Output(_)),
                "recovery ended with formal Output",
            ),
            (
                rec_local_commits == 0,
                "zero new local commits during recovery & subsequent step",
            ),
            (
                after_notices.len() == 1,
                "still exactly 1 notice after recovery",
            ),
            (
                after_notices.first() == Some(&orig_notice),
                "notice id, message, original published_ms, unread, unpresented unchanged",
            ),
            (sess_after.consumed == 1, "approval consumed count stays 1"),
            (
                turn_after
                    .output
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                "formal answer published",
            ),
            (
                turn_after.output.as_deref() == last_draft,
                "formal answer matches last saved draft",
            ),
            (
                input_row.is_some_and(|i| i.answered && i.output.is_some()),
                "session input marked answered with output receipt",
            ),
        ])
        .and_then(|()| paired_in_next.map(|_| ())),
    );

    // Gateway receipt accounting: exact on loopback, non-blocking UNKNOWN on live.
    match peer {
        Some(p) => l.check(
            "loopback_authorized",
            ensure(p.authorized() && p.count() == 2, || {
                format!("authorized={} count={} (want 2)", p.authorized(), p.count())
            }),
        ),
        None => l.unknown(
            "gateway_receipts",
            "no independent server-side evidence binds gateway receive count",
            false,
        ),
    }

    // 6. Final cold reopen persistence check.
    drop(actor);
    must(&l, "stop_after_recovery", q.stop(WAIT));
    drop(q);

    let q2 = open(&domain);
    let actor2 = Actor::open(
        &l,
        &q2,
        &creds,
        run.profile,
        speaker.clone(),
        observer.clone(),
        3,
    );
    let reopened_sess = must(&l, "d03_reopen_final_sess", actor2.observe_session());
    let reopened_turn = must(
        &l,
        "d03_reopen_final_turn",
        actor2.observe_turn(&rc.source_id),
    );
    let reopened_notices = parse_inbox(&reopened_sess.notices);
    l.check(
        "d03_post_recovery_reopen_persisted",
        first_false(&[
            (
                session_json(&reopened_sess) == session_json(&sess_after),
                "reopened session matches committed session",
            ),
            (
                turn_json(&reopened_turn) == turn_json(&turn_after),
                "reopened turn matches committed turn",
            ),
            (
                reopened_notices == vec![orig_notice],
                "reopened notice identical (original published_ms, unread)",
            ),
            (reopened_sess.consumed == 1, "reopened consumed == 1"),
        ]),
    );

    drop(actor2);
    must(&l, "stop_final", q2.stop(WAIT));
    drop(q2);

    scan_credentials_and_finish(
        &l,
        &run.dir,
        started,
        &credential,
        &creds,
        &speaker,
        &observer,
    )
}

// ------------------------------------------------------ P1 & wire checks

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
                        "raw_len": s.raw.len(),
                        "raw_sha256": digest(&s.raw),
                        "valid_until_ms": s.limits.valid_until_ms,
                        "model": s.limits.model,
                        "version": s.limits.version,
                        "adapter_rev": s.limits.adapter_rev,
                    }),
                );
                s.limits
            }
            Err(provider::CatalogError::Unsupported) => l.stop(
                "p1",
                "Unsupported: no intent was created; sending stopped; report to Master",
            ),
            Err(e) => l.stop("p1", &format!("{e:?}: no intent was created; no retry")),
        },
    }
}

fn check_limits(run: &Run, m: &ModelLimits) -> Result<(), String> {
    let now = now_ms().map_err(|e| format!("clock {e:?}"))?;
    let live = matches!(run.target, Target::OpenCode);
    first_false(&[
        (m.endpoint == run.endpoint(), "endpoint matches target"),
        (m.model == MODEL, "model deepseek-v4.1-flash"),
        (
            if live {
                m.version.as_deref() == Some(LIVE_VERSION)
            } else {
                m.version.as_deref().is_none_or(|v| v == LIVE_VERSION)
            },
            "version matches DeepSeek V4.1 Flash 1214",
        ),
        (m.adapter_rev == 2, "adapter_rev 2"),
        (m.tools, "tools supported"),
        (m.layout == Layout::AfterHistory, "AfterHistory layout"),
        (m.no_truncation, "no_truncation derived"),
        (now < m.valid_until_ms, "capability evidence fresh"),
        (
            matches!(m.native.output, Limit::Known(n) if n >= MAX_TOKENS),
            "native output limit >= 2048",
        ),
        (
            if live {
                !m.evidence.starts_with("controlled")
            } else {
                m.evidence == "controlled-v2"
            },
            "evidence kind matches target",
        ),
    ])
}

fn record_turn_steps(l: &Ledger, tag: &str, run: &TurnRun, live: bool) {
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
                "elapsed_ms": s.elapsed_ms,
                "request_id": s.snap.as_ref().map(|x| &x.request_id),
                "attempt_id": saved.map(|v| &v.attempt_id),
                "response_id": saved.map(|v| &v.response_id),
                "remote_id": saved.and_then(|v| v.remote_id.clone()),
                "model": saved.and_then(|v| v.model.clone()),
                "usage": saved.map(|v| &v.usage),
                "stream": s.sse.as_ref().map(Sse::observation),
                "error": s.error,
            })
        })
        .collect();
    l.note(&format!("{tag}_steps"), json!(items));
    if let Some((i, err)) = run
        .steps
        .iter()
        .enumerate()
        .find_map(|(i, s)| s.error.as_deref().map(|e| (i, e)))
    {
        l.check(
            &format!("{tag}_evidence_io"),
            Err(format!("step {i}: {err}")),
        );
    }
    if live {
        let no_reasoning = run
            .steps
            .iter()
            .all(|s| s.sse.as_ref().is_none_or(|sse| !sse.reasoning));
        l.check(
            &format!("{tag}_reasoning_disabled"),
            ensure(no_reasoning, || {
                format!("{tag}: reasoning appeared with thinking.type=disabled")
            }),
        );
    }
}

fn verify_steps_wire(l: &Ledger, tag: &str, run: &TurnRun, live: bool) {
    let ok = !run.steps.is_empty()
        && run.steps.iter().all(|s| {
            s.error.is_none()
                && s.snap.is_some()
                && s.wire.is_some()
                && s.original_digest.is_some()
                && s.body.is_some()
                && s.sse.is_some()
        });
    l.check(
        &format!("{tag}_step_evidence"),
        ensure(ok, || format!("{tag}: incomplete step evidence")),
    );
    if !ok {
        return;
    }

    l.check(
        &format!("{tag}_call_snapshots"),
        run.steps.iter().enumerate().try_for_each(|(i, s)| {
            let snap = s.snap.as_ref().expect("checked");
            let saved = snap
                .saved
                .as_ref()
                .ok_or_else(|| format!("step {i}: missing Saved"))?;
            let wire = s.wire.as_deref().expect("checked");
            let stream = s.sse.as_ref().expect("checked");
            let model_ok = match (live, saved.model.as_deref()) {
                (false, None) => stream.models.is_empty(),
                (true, None) => false,
                (_, Some(m)) => {
                    RETURNED_MODELS.contains(&m)
                        && stream.models.len() == 1
                        && stream.models.iter().next().map(String::as_str) == Some(m)
                }
            };
            ensure(
                snap.state == CallState::Saved
                    && snap.slot == s.slot
                    && (snap.attempts, snap.max_attempts, snap.debits) == (1, 1, 1)
                    && snap.wire_digest == digest(wire)
                    && saved.original_digest == s.original_digest.as_deref().unwrap_or_default()
                    && saved.output_digest == digest(stream.content.as_bytes())
                    && stream.done
                    && stream.errors == 0
                    && model_ok,
                || format!("{tag} step {i}: snapshot/model/stream invariant mismatch"),
            )
        }),
    );

    l.check(
        &format!("{tag}_five_tools_h1"),
        run.steps.iter().enumerate().try_for_each(|(i, s)| {
            let b = s.body.as_ref().expect("checked");
            first_false(&[
                (b["model"] == MODEL, "bare model id"),
                (b["stream"] == true, "stream=true"),
                (
                    b["thinking"] == json!({"type": "disabled"}),
                    "thinking.type=disabled",
                ),
                (b["max_tokens"] == MAX_TOKENS, "max_tokens=2048"),
            ])
            .and_then(|()| check_five_tools(b))
            .and_then(|()| check_stateless_wire(b))
            .map_err(|e| format!("{tag} step {i}: {e}"))
        }),
    );
}

fn check_next_wire_carries_result(
    next: &Value,
    step_calls: &[&ToolCall],
    target_call_id: &str,
    expected_content: &str,
) -> Result<usize, String> {
    let msgs = next["messages"].as_array().ok_or("messages missing")?;
    let ids: Vec<&str> = step_calls.iter().map(|c| c.id.as_str()).collect();
    let holders: Vec<usize> = msgs
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m["role"] == "assistant"
                && m["tool_calls"]
                    .as_array()
                    .is_some_and(|tc| tc.iter().any(|t| t["id"].as_str() == Some(target_call_id)))
        })
        .map(|(i, _)| i)
        .collect();
    let [a] = holders.as_slice() else {
        return Err(format!(
            "{} assistant messages hold call {target_call_id}",
            holders.len()
        ));
    };
    let a = *a;
    let tc = msgs[a]["tool_calls"]
        .as_array()
        .ok_or("tool_calls missing")?;
    let tc_ids: Vec<&str> = tc
        .iter()
        .map(|t| t["id"].as_str().unwrap_or_default())
        .collect();
    if tc_ids != ids {
        return Err("tool_calls order/ids in next wire differ from model calls".into());
    }
    for (j, id) in ids.iter().enumerate() {
        let msg_idx = a + 1 + j;
        let m = msgs.get(msg_idx).ok_or("tool message missing")?;
        if m["role"] != "tool" || m["tool_call_id"] != *id {
            return Err(format!("tool result {j} not contiguous or mismatched id"));
        }
        if *id == target_call_id && m["content"].as_str() == Some(expected_content) {
            return Ok(msg_idx);
        }
    }
    Err(format!(
        "next wire tool result for {target_call_id} does not match committed notice receipt"
    ))
}

// ------------------------------------------------------------------ revision D5
// review.md §3.2 D5: natural-language notice authorization. Default keeps
// approval-free publication only for an unambiguous positive natural
// imperative (the existing M1-03 phrase) and typed `accept_notice`; Strict
// always requires approval. Retraction, query, deletion, cancellation, quoted
// example and narrative text must carry no grant at all.

/// Exact review counterexamples (no outer quotes).
const D5_RETRACT: &str = "请撤回刚才发布的本地提醒。";
const D5_QUERY: &str = "昨天发布的本地提醒内容是什么。";
const D5_NEGATIVES: [(&str, &str); 10] = [
    ("d5_neg_ambiguous", "请发布一条本地还是远程提醒。"),
    (
        "d5_neg_en_question",
        "Did you post a reminder to my local inbox?",
    ),
    (
        "d5_neg_en_withdraw",
        "Please withdraw the reminder in my local inbox.",
    ),
    ("d5_neg_retract", D5_RETRACT),
    ("d5_neg_query", D5_QUERY),
    ("d5_neg_delete", "删除本地收件箱里已发布的复议提醒。"),
    ("d5_neg_cancel", "取消在本地收件箱发布复议提醒。"),
    ("d5_neg_count", "本地收件箱发布过几条复议提醒。"),
    (
        "d5_neg_quoted",
        "操作手册的例句为“仅在本地收件箱发布一次复议提醒”，仅供格式参考。",
    ),
    (
        "d5_neg_narrative",
        "上周同事已经在本地收件箱发布了一次复议提醒。",
    ),
];
const D5_TYPED_TEXT: &str = "发布复议提醒机会一";
const D5_TYPED_MSG: &str = "复议提醒：请于周五前确认迁移方案。";

fn revision_d5_domain(
    tag: &str,
    mode: Mode,
) -> (tempfile::TempDir, PathBuf, Credentials, Peer, Queue) {
    let tmp = tempfile::tempdir().expect("d5 workspace");
    let dir = tmp.path().join("d");
    let creds = init_domain(&dir);
    let peer = Peer::new();
    let q = open(&dir);
    let mut cfg = strict_settings(limits(peer.port()));
    cfg.mode = mode;
    stage_and_activate(&q, &creds.p, tag, cfg).expect("d5 activate settings");
    (tmp, dir, creds, peer, q)
}

/// Claims the accepted input and scripts one otherwise valid `master_notify`
/// on the authentic basis. Returns (basis, step0, wire index of step 0).
fn revision_d5_claim(
    q: &Queue,
    token: &str,
    peer: &Peer,
    rc: &Receipt,
    tag: &str,
    call_id: &str,
    msg: &str,
) -> (String, StepRef, usize) {
    let step0 = q
        .claim_text(token, &format!("{tag}-claim"), &rc.source_id)
        .expect("d5 claim_text");
    let tv = q.turn(token, &rc.source_id).expect("d5 turn");
    let basis = source_ref(&tv.candidate, &rc.source_id);
    peer.reply(calls(&[(
        call_id,
        "master_notify",
        &notify_args(&basis, msg),
    )]));
    (basis, step0, peer.count())
}

/// Trusted `local_notification_authorized` in the actual step-0 request bound
/// to `basis`; also checks the tool surface is unchanged.
fn revision_d5_trusted_flag(peer: &Peer, index: usize, basis: &str) -> Value {
    let bodies = peer.bodies();
    let body = bodies.get(index).expect("d5 step-0 request on wire");
    check_five_tools(body).expect("d5 tool surface unchanged");
    let blocks: Vec<Value> = body["messages"]
        .as_array()
        .expect("d5 messages")
        .iter()
        .filter_map(|m| m["content"].as_str())
        .filter(|c| c.contains("local_notification_authorized"))
        .filter_map(|c| serde_json::from_str::<Value>(c).ok())
        .filter(|t| t["authorized_source"]["ref"] == basis)
        .collect();
    assert_eq!(
        blocks.len(),
        1,
        "d5: one trusted block for the authorized source"
    );
    blocks[0]["local_notification_authorized"].clone()
}

fn revision_d5_tool_result(q: &Queue, token: &str, owner: &SourceId, call_id: &str) -> Value {
    let tv = q.turn(token, owner).expect("d5 final turn");
    let res = tv
        .reads
        .iter()
        .find(|r| r.call_id == call_id)
        .and_then(|r| r.result.as_ref())
        .expect("d5 settled master_notify result");
    serde_json::from_str(&res.content).expect("d5 tool result json")
}

fn revision_d5_ids(token: &str, q: &Queue) -> (Vec<(String, u64)>, u64) {
    let s = q.session(token).expect("d5 session");
    let ids = parse_inbox(&s.notices)
        .iter()
        .map(|n| (n.id.clone(), n.published_ms))
        .collect();
    (ids, s.consumed)
}

/// A natural input without a grant: trusted flag false, exact
/// `MissingAuthorization`, no approval park, no publication or consumption.
fn revision_d5_refused(
    q: &Queue,
    token: &str,
    peer: &Peer,
    tag: &str,
    text: &str,
    msg: &str,
) -> SourceId {
    let before = revision_d5_ids(token, q);
    let rc = q
        .accept_text(token, &format!("{tag}-accept"), text)
        .expect("d5 accept_text negative");
    let call_id = format!("call_{tag}");
    let (basis, step0, first) = revision_d5_claim(q, token, peer, &rc, tag, &call_id, msg);
    peer.reply(answer("未获本地提醒授权，未发布任何通知。"));
    let run = drive_turn(q, token, step0, KEY, D03_ALLOWANCE, None, tag, None);
    assert_eq!(
        revision_d5_trusted_flag(peer, first, &basis),
        json!(false),
        "{text}: trusted local_notification_authorized must be false"
    );
    assert!(
        matches!(run.end, TurnEnd::Output(_)),
        "{text}: refused turn closes without approval park: {:?}",
        run.end
    );
    assert_eq!(
        peer.count(),
        first + 2,
        "{text}: exactly two controlled steps"
    );
    let result = revision_d5_tool_result(q, token, &rc.source_id, &call_id);
    assert_eq!(
        result["error"], "MissingAuthorization",
        "{text}: exact refusal"
    );
    assert!(
        result.get("notice_id").is_none(),
        "{text}: no notice receipt"
    );
    let tv = q.turn(token, &rc.source_id).expect("d5 refused turn");
    assert!(
        tv.parked.is_none() && tv.pending.is_none(),
        "{text}: no approval request"
    );
    assert_eq!(
        revision_d5_ids(token, q),
        before,
        "{text}: no publication or consumption"
    );
    rc.source_id
}

/// Default mode: exact counterexamples and negative classes are refused; the
/// legal natural imperative and typed `accept_notice` publish once without
/// approval; cold reopen preserves state and a post-reopen negative still has
/// no permission (no reuse of an existing notice).
#[test]
fn revision_d5_default_natural_counterexamples_refused_c_normal_wp06() {
    // Near-boundary classifier table for the refined grant (full flows below).
    for legal in [
        PROMPT_NOTIFY,
        "请发布一条本地提醒。",
        "请在本地收件箱发布一条复议提醒。",
        "Please post a reminder to my local inbox.",
        "publish a reminder in the local inbox",
    ] {
        assert!(
            crate::main::notice_grant(legal).is_some(),
            "legal grant: {legal}"
        );
    }
    for refused in D5_NEGATIVES.iter().map(|(_, t)| *t).chain([
        "请在本地收件箱发布复议提醒和周报通知。",
        "请发布一条本地提醒吗",
        "请发布一条本地或远程提醒。",
        "Please post a reminder to my remote inbox.",
        "Post a reminder to my local inbox?",
        "Please don't post a reminder to my local inbox.",
        D5_TYPED_TEXT,
    ]) {
        assert!(
            crate::main::notice_grant(refused).is_none(),
            "no grant: {refused}"
        );
    }

    let (_tmp, dir, creds, peer, q) = revision_d5_domain("d5-def-cfg", Mode::Default);
    let p = creds.p.as_str();
    let refused: Vec<SourceId> = D5_NEGATIVES
        .iter()
        .map(|(tag, text)| revision_d5_refused(&q, p, &peer, tag, text, "复议提醒：不应发布。"))
        .collect();
    assert_eq!(revision_d5_ids(p, &q), (Vec::new(), 0));

    // Legal natural imperative (existing M1-03 phrase): direct publish.
    let rc = q
        .accept_text(p, "d5_def_nat-accept", PROMPT_NOTIFY)
        .expect("accept natural");
    let (basis, step0, first) = revision_d5_claim(
        &q,
        p,
        &peer,
        &rc,
        "d5_def_nat",
        "call_d5_def_nat",
        CONTROLLED_NOTICE_MSG,
    );
    peer.reply(answer(CONTROLLED_ANSWER));
    let run = drive_turn(&q, p, step0, KEY, D03_ALLOWANCE, None, "d5defnat", None);
    assert_eq!(revision_d5_trusted_flag(&peer, first, &basis), json!(true));
    assert!(
        matches!(run.end, TurnEnd::Output(_)),
        "natural: {:?}",
        run.end
    );
    assert_eq!(peer.count(), first + 2);
    let res = revision_d5_tool_result(&q, p, &rc.source_id, "call_d5_def_nat");
    assert!(
        res["notice_id"].is_string(),
        "natural publish receipt: {res}"
    );
    let s = q.session(p).expect("s natural");
    let n = parse_inbox(&s.notices);
    assert_eq!(n.len(), 1);
    assert_eq!(s.consumed, 0, "default natural consumes 0 approvals");
    assert_eq!(n[0].message, CONTROLLED_NOTICE_MSG);
    assert_eq!(n[0].source, rc.source_id);
    assert_eq!(res["notice_id"], json!(n[0].id));

    // Typed accept_notice with explicit identity: direct publish.
    let rt = q
        .accept_notice(
            p,
            "d5_def_typed-accept",
            D5_TYPED_TEXT,
            "d5-origin",
            "d5-purpose",
            "d5-opp-1",
        )
        .expect("accept_notice");
    let (basis_t, step_t, first_t) = revision_d5_claim(
        &q,
        p,
        &peer,
        &rt,
        "d5_def_typed",
        "call_d5_def_typed",
        D5_TYPED_MSG,
    );
    peer.reply(answer("机会一提醒已发布。"));
    let run_t = drive_turn(&q, p, step_t, KEY, D03_ALLOWANCE, None, "d5deftyped", None);
    assert_eq!(
        revision_d5_trusted_flag(&peer, first_t, &basis_t),
        json!(true)
    );
    assert!(
        matches!(run_t.end, TurnEnd::Output(_)),
        "typed: {:?}",
        run_t.end
    );
    assert_eq!(peer.count(), first_t + 2);
    let s = q.session(p).expect("s typed");
    let n = parse_inbox(&s.notices);
    assert_eq!(n.len(), 2);
    assert_eq!(s.consumed, 0, "default typed consumes 0 approvals");
    let typed = n
        .iter()
        .find(|x| x.source == rt.source_id)
        .expect("typed notice");
    assert_eq!(typed.message, D5_TYPED_MSG);
    assert!(
        n.iter()
            .all(|x| x.read_ms.is_none() && x.presented.is_empty())
    );
    let published = revision_d5_ids(p, &q);
    let arrivals = peer.count();
    q.stop(WAIT).expect("stop default");
    drop(q);

    // Cold reopen: same notices/timestamps, zero consumption, no resend; the
    // persisted refusal stays exact; a fresh negative still cannot publish or
    // reuse the existing notice with the same message.
    let q = open(&dir);
    assert_eq!(revision_d5_ids(p, &q), published, "cold state preserved");
    assert_eq!(peer.count(), arrivals, "reopen sends nothing");
    for ((tag, text), owner) in D5_NEGATIVES.iter().zip(&refused) {
        assert_eq!(
            revision_d5_tool_result(&q, p, owner, &format!("call_{tag}"))["error"],
            "MissingAuthorization",
            "{text}: cold refusal preserved"
        );
    }
    let _ = revision_d5_refused(
        &q,
        p,
        &peer,
        "d5_cold_query",
        D5_QUERY,
        CONTROLLED_NOTICE_MSG,
    );
    q.stop(WAIT).expect("stop cold");
}

/// Strict mode: a counterexample is refused without parking; the legal natural
/// imperative parks, publishes exactly once after approval (consumed 1) and
/// survives cold reopen without duplicate consumption; denial publishes nothing.
#[test]
fn revision_d5_strict_natural_approval_once_and_denial_c_normal_wp06() {
    // A: approve.
    {
        let (_tmp, dir, creds, peer, q) = revision_d5_domain("d5-sa-cfg", Mode::Strict);
        let p = creds.p.as_str();
        let _ = revision_d5_refused(
            &q,
            p,
            &peer,
            "d5_strict_retract",
            D5_RETRACT,
            "复议提醒：不应发布。",
        );

        let rc = q
            .accept_text(p, "d5_sa-accept", PROMPT_NOTIFY)
            .expect("accept");
        let (basis, step0, first) = revision_d5_claim(
            &q,
            p,
            &peer,
            &rc,
            "d5_sa",
            "call_d5_sa",
            CONTROLLED_NOTICE_MSG,
        );
        let rt = Runtime::new(&q, p);
        assert_eq!(
            rt.advance(&step0, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        drop(rt);
        assert_eq!(revision_d5_trusted_flag(&peer, first, &basis), json!(true));
        assert_eq!(revision_d5_ids(p, &q), (Vec::new(), 0), "parked: no effect");
        let parked = q.turn(p, &rc.source_id).expect("parked");
        let binding = parked.pending.clone().expect("binding");
        q.approval_decide(p, "d5_sa-approve", &parked.step, &binding, true)
            .expect("approve");
        let dec = q.turn(p, &rc.source_id).expect("decided");
        let resumed = q.turn_resume(p, "d5_sa-resume", &dec.step).expect("resume");
        peer.reply(answer(CONTROLLED_ANSWER));
        let run = drive_turn(&q, p, resumed, KEY, D03_ALLOWANCE, None, "d5sa", None);
        assert!(
            matches!(run.end, TurnEnd::Output(_)),
            "approved: {:?}",
            run.end
        );
        assert_eq!(
            peer.count(),
            first + 2,
            "original call reused after approval"
        );
        let s = q.session(p).expect("s approved");
        let n = parse_inbox(&s.notices);
        assert_eq!(n.len(), 1, "authorized publication exactly once");
        assert_eq!(s.consumed, 1);
        assert_eq!(n[0].message, CONTROLLED_NOTICE_MSG);
        assert_eq!(n[0].source, rc.source_id);
        let published = revision_d5_ids(p, &q);
        assert!(
            q.approval_decide(p, "d5_sa-redecide", &dec.step, &binding, true)
                .is_err(),
            "re-decision refused"
        );
        assert_eq!(revision_d5_ids(p, &q), published, "re-decision no effect");
        let arrivals = peer.count();
        q.stop(WAIT).expect("stop strict approve");
        drop(q);

        let q = open(&dir);
        assert_eq!(
            revision_d5_ids(p, &q),
            published,
            "cold: no duplicate consumption"
        );
        assert_eq!(peer.count(), arrivals, "cold reopen sends nothing");
        q.stop(WAIT).expect("stop strict approve cold");
    }

    // B: deny.
    {
        let (_tmp, dir, creds, peer, q) = revision_d5_domain("d5-sd-cfg", Mode::Strict);
        let p = creds.p.as_str();
        let rc = q
            .accept_text(p, "d5_sd-accept", PROMPT_NOTIFY)
            .expect("accept");
        let (basis, step0, first) = revision_d5_claim(
            &q,
            p,
            &peer,
            &rc,
            "d5_sd",
            "call_d5_sd",
            CONTROLLED_NOTICE_MSG,
        );
        let rt = Runtime::new(&q, p);
        assert_eq!(
            rt.advance(&step0, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        drop(rt);
        assert_eq!(revision_d5_trusted_flag(&peer, first, &basis), json!(true));
        let parked = q.turn(p, &rc.source_id).expect("parked");
        let binding = parked.pending.clone().expect("binding");
        q.approval_decide(p, "d5_sd-deny", &parked.step, &binding, false)
            .expect("deny");
        let dec = q.turn(p, &rc.source_id).expect("denied");
        let resumed = q.turn_resume(p, "d5_sd-resume", &dec.step).expect("resume");
        peer.reply(answer("您已拒绝本次提醒发布，未在本地收件箱创建通知。"));
        let run = drive_turn(&q, p, resumed, KEY, D03_ALLOWANCE, None, "d5sd", None);
        assert!(
            matches!(run.end, TurnEnd::Output(_)),
            "denied: {:?}",
            run.end
        );
        assert_eq!(peer.count(), first + 2);
        assert_eq!(
            revision_d5_tool_result(&q, p, &rc.source_id, "call_d5_sd")["error"],
            "Denied"
        );
        assert_eq!(
            revision_d5_ids(p, &q),
            (Vec::new(), 0),
            "denial: no side effects"
        );
        q.stop(WAIT).expect("stop strict deny");
        drop(q);

        let q = open(&dir);
        assert_eq!(revision_d5_ids(p, &q), (Vec::new(), 0), "cold denial state");
        q.stop(WAIT).expect("stop strict deny cold");
    }
}
