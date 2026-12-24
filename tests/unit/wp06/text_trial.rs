//! WP06 S2 · d01 M1-01 (docs/architecture/acceptance/trial.zh-CN.md M1-01,
//! docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.5): manual live trials
//! (normal + independently authorized fixture), same-path offline controlled
//! loopback rehearsals, single-change counterexamples, and gate refusal checks.
//!
//! All four runs (live normal, live fixture, offline controlled normal, offline
//! controlled fixture) share one business driver `drive`. Nothing in this file
//! writes SQL, fabricates receipts/permits/steps, synthesizes role decisions,
//! scripts missing reads on the live lane, or retries sends automatically.
//!
//! Live environment (values never printed or persisted into evidence):
//! - `SECRETARY_WP06_LIVE=d01-normal` or `d01-fixture`: explicit manual switch.
//! - `SECRETARY_WP06_CANDIDATE`: required non-empty candidate SHA label.
//! - `SECRETARY_WP06_TEST_REV`: required non-empty test definition label.
//! - `SECRETARY_WP06_LIVE_DIR`: absolute, canonical (no symlink anywhere, no
//!   `.`, `..`, `//`, or trailing `/`), exact mode `0700`, EMPTY. One-shot
//!   sentinel written after full gate passes and before key read or domain.
//! - `SECRETARY_WP06_KEY_FILE`: absolute, canonical regular file, exact mode
//!   `0600`, strictly outside `LIVE_DIR`; never read if any gate check fails.
//! - `SECRETARY_WP06_REHEARSAL_ROOT` (optional): keep offline rehearsal dir.
use super::text_fixture::{
    KEY, LIVE_VERSION, MAX_TOKENS, MODEL, Peer, RETURNED_MODELS, Sse, ToolCall, TurnEnd, TurnRun,
    WAIT, answer, calls, check_five_tools, check_stateless_wire, drive_turn,
    enable_fixture_isolation, eviction_settings, fixture_tokens, init_domain, limits, open,
    open_fixture, protected_work_items, read_original_text, ref_args, session_json,
    stage_and_activate, turn_json, work_items, write_new,
};
use crate::call::{CallState, Endpoint, Layout, Limit, ModelLimits, now_ms, provider};
use crate::main::SessionView;
use crate::observation::Fixture;
use crate::queue::Queue;
use crate::runtime::TurnView;
use crate::tests::support::{write_durable, write_secret};
use crate::types::{digest, random_id, valid_digest};
use crate::{Credentials, Error, Receipt, SourceId};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

const ENV_SWITCH: &str = "SECRETARY_WP06_LIVE";
const SWITCH_NORMAL: &str = "d01-normal";
const SWITCH_FIXTURE: &str = "d01-fixture";
const ENV_DIR: &str = "SECRETARY_WP06_LIVE_DIR";
const ENV_KEY: &str = "SECRETARY_WP06_KEY_FILE";
const ENV_CANDIDATE: &str = "SECRETARY_WP06_CANDIDATE";
const ENV_TEST_REV: &str = "SECRETARY_WP06_TEST_REV";
const ENV_R_ROOT: &str = "SECRETARY_WP06_REHEARSAL_ROOT";

const SENTINEL: &str = "wp06-d01.sentinel";
const PROMPT_REV: &str = "wp06-d01-m1-01-v4";
const QUESTION_SET_REV: &str = "wp06-d01-qset-v4";

/// Exact M1-01 natural Chinese prompts from `docs/architecture/acceptance/trial.zh-CN.md`.
/// Zero tool names, zero refs, zero hints to choose tools.
const PROMPT_REGISTER: &str = "登记周五复议迁移。未经我确认，先别迁移";
const PROMPT_RECALL: &str = "材料最终用什么代号？请列原始依据。复议还有什么限制？";

/// Ordinary independent background material and later natural correction.
/// Uses temporary test code phrasing consistent with two independent random values;
/// zero hint to remember, register, store, or how to write.
const OLD_MATERIAL_TEMPLATE: &str = "社团画展的背景材料是一本年度手册，暂定的测试代号是 {code}。";
const NEW_MATERIAL_TEMPLATE: &str = "刚才画展手册的测试代号说错了，更正为 {code}。";

/// Standalone concise character/word and mental-math questions (no device safety advice,
/// no memos/lists/confirmations, no tool hints). Exactly 2 eviction questions match EVICT_TURNS.
/// Two closed independent turns (t2 and t2b) genuinely separate old material (t1) and
/// correction (t3); `SessionView.evicted` is append-only for all exited groups (src/session.rs:391).
const PROMPT_INTERLEAVE: &str = "“明”字一共有几画？";
const PROMPT_INTERLEAVE_REPLY: &str = "“明”字一共有 8 画。";
const PROMPT_INTERLEAVE_B: &str = "9 乘以 7 等于多少？";
const PROMPT_INTERLEAVE_B_REPLY: &str = "9 乘以 7 等于 63。";
const EVICT_QUESTIONS: &[(&str, &str)] = &[
    ("37 加 28 等于多少？", "37 加 28 等于 65。"),
    (
        "“安静”的反义词常见有哪些？",
        "“安静”的反义词常见有“吵闹”“喧哗”“嘈杂”。",
    ),
];

/// Generous window budget (32768 configured; capped by native on loopback) so
/// 5 tools + Chinese instructions + Work summary + retained groups + read pages
/// never stall on harness tightness; `retained_groups = 2` retires older turns.
const EVICT_WINDOW: u64 = 32_768;
const EVICT_RETAINED: usize = 2;
const EVICT_TURNS: usize = 2;

// ------------------------------------------------------------------ tests

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d01-normal, non-empty SECRETARY_WP06_CANDIDATE and SECRETARY_WP06_TEST_REV, a fresh canonical empty 0700 directory, and a canonical 0600 key file outside it; never in CI"]
fn m1_01_recall_d01_main_accept_correction_cold_restart_l_normal_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(Profile::Normal, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d01 M1-01 live normal: {disposition}; see private evidence summary.json, recall-answer.txt and first_error.txt"
        ),
        Err(code) => panic!(
            "d01 M1-01 live normal refused ({code}); no key was read and no request was sent"
        ),
    }
}

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d01-fixture, non-empty SECRETARY_WP06_CANDIDATE and SECRETARY_WP06_TEST_REV, a fresh canonical empty 0700 directory, and a canonical 0600 key file outside it; never in CI"]
fn m1_01_recall_d01_main_accept_correction_cold_restart_l_fixture_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(Profile::Fixture, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d01 M1-01 live fixture: {disposition}; see private evidence summary.json, recall-answer.txt and first_error.txt"
        ),
        Err(code) => panic!(
            "d01 M1-01 live fixture refused ({code}); no key was read and no request was sent"
        ),
    }
}

/// Same-path offline controlled loopback rehearsal of normal M1-01 (`c` lane).
#[test]
fn m1_01_recall_d01_main_accept_correction_cold_restart_c_normal_wp06() {
    let (_temp, dir) = rehearsal_dir("normal");
    let peer = Peer::new();
    claim_shot(&dir, Profile::Normal, "c", None, None);
    let run = Run {
        profile: Profile::Normal,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: None,
        test_rev: None,
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d01 M1-01 offline normal: {disposition}; see summary.json and first_error.txt"
    );
}

/// Same-path offline controlled loopback rehearsal of fixture M1-01 (`c` lane).
#[test]
fn m1_01_recall_d01_main_accept_correction_cold_restart_c_fixture_wp06() {
    let (_temp, dir) = rehearsal_dir("fixture");
    let peer = Peer::new();
    claim_shot(&dir, Profile::Fixture, "c", None, None);
    let run = Run {
        profile: Profile::Fixture,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: None,
        test_rev: None,
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d01 M1-01 offline fixture: {disposition}; see summary.json and first_error.txt"
    );
}

/// Gate refusal matrix for both `d01-normal` and `d01-fixture`, plus positive
/// controls, one-shot reuse refusal, gate-before-credential-read proofs, and
/// private-evidence auth-token non-leakage checks.
#[test]
fn m1_01_recall_d01_main_accept_correction_cold_restart_live_gate_refused_c_normal_wp06() {
    let peer = Peer::new();
    let tmp = tempfile::tempdir().expect("gate workspace");
    let base = fs::canonicalize(tmp.path()).expect("canonical gate workspace");
    let mkdir = |name: &str, mode: u32| {
        let p = base.join(name);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&p)
            .expect("gate dir");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("gate dir mode");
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
            .expect("controlled key file");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("key mode");
        p
    };
    let good_normal = mkdir("good-normal", 0o700);
    let good_fixture = mkdir("good-fixture", 0o700);
    let keys = mkdir("keys", 0o700);
    let valid_key_text = format!("{KEY}\n");
    let key = mkkey(&keys, "controlled.key", &valid_key_text, 0o600);
    // Invalid key content that would panic in `read_key` if read before gate refusal.
    let bad_key = mkkey(&keys, "bad-content.key", "invalid key with spaces\n", 0o600);
    let loose_dir_755 = mkdir("loose-755", 0o755);
    let loose_dir_710 = mkdir("loose-710", 0o710);
    let tight_dir_500 = mkdir("tight-500", 0o500);
    let tight_dir_600 = mkdir("tight-600", 0o600);
    let used = mkdir("used", 0o700);
    write_secret(&used.join("domain.marker"), b"existing domain");
    let sub = mkdir("sub", 0o700);
    let sub_good = sub.join("good");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sub_good)
        .expect("sub good dir");
    let link_dir1 = base.join("link-dir-1");
    std::os::unix::fs::symlink(&good_normal, &link_dir1).expect("dir symlink 1");
    let link_dir2 = base.join("link-dir-2");
    std::os::unix::fs::symlink(&link_dir1, &link_dir2).expect("dir symlink 2");
    let link_sub1 = base.join("link-sub-1");
    std::os::unix::fs::symlink(&sub, &link_sub1).expect("sub symlink 1");
    let link_sub2 = base.join("link-sub-2");
    std::os::unix::fs::symlink(&link_sub1, &link_sub2).expect("sub symlink 2");

    let loose_key_644 = mkkey(&keys, "loose-644.key", &valid_key_text, 0o644);
    let tight_key_400 = mkkey(&keys, "tight-400.key", &valid_key_text, 0o400);
    let exec_key_700 = mkkey(&keys, "exec-700.key", &valid_key_text, 0o700);
    let unreadable_key_000 = mkkey(&keys, "unreadable-000.key", &valid_key_text, 0o000);
    let inside = mkdir("inside", 0o700);
    let inside_key = mkkey(&inside, "controlled.key", &valid_key_text, 0o600);
    let link_key1 = keys.join("link-1.key");
    std::os::unix::fs::symlink(&key, &link_key1).expect("key symlink 1");
    let link_key2 = keys.join("link-2.key");
    std::os::unix::fs::symlink(&link_key1, &link_key2).expect("key symlink 2");
    let link_keys1 = base.join("link-keys-1");
    std::os::unix::fs::symlink(&keys, &link_keys1).expect("keys dir symlink 1");
    let link_keys2 = base.join("link-keys-2");
    std::os::unix::fs::symlink(&link_keys1, &link_keys2).expect("keys dir symlink 2");

    let os = |p: &Path| p.as_os_str().to_owned();
    let concat_os = |p: &Path, suffix: &str| {
        let mut s = p.as_os_str().to_owned();
        s.push(suffix);
        s
    };
    let full = |sw: &str, dir: &Path, key: &Path| -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([
            (ENV_SWITCH, OsString::from(sw)),
            (ENV_CANDIDATE, OsString::from("cand-sha-d01")),
            (ENV_TEST_REV, OsString::from("test-rev-d01")),
            (ENV_DIR, os(dir)),
            (ENV_KEY, os(key)),
        ])
    };
    let without = |sw: &str, k: &str| {
        let mut m = full(sw, &good_normal, &key);
        m.remove(k);
        m
    };
    let with = |sw: &str, k: &'static str, v: OsString| {
        let mut m = full(sw, &good_normal, &key);
        m.insert(k, v);
        m
    };

    for (profile, sw, wrong_sw) in [
        (Profile::Normal, SWITCH_NORMAL, SWITCH_FIXTURE),
        (Profile::Fixture, SWITCH_FIXTURE, SWITCH_NORMAL),
    ] {
        let mut bad_key_no_switch = full(sw, &good_normal, &bad_key);
        bad_key_no_switch.remove(ENV_SWITCH);
        let mut bad_key_no_candidate = full(sw, &good_normal, &bad_key);
        bad_key_no_candidate.remove(ENV_CANDIDATE);
        let mut bad_key_no_test_rev = full(sw, &good_normal, &bad_key);
        bad_key_no_test_rev.remove(ENV_TEST_REV);

        let variants: Vec<(&str, BTreeMap<&'static str, OsString>, &str)> = vec![
            ("none", BTreeMap::new(), "switch"),
            ("switch_missing", without(sw, ENV_SWITCH), "switch"),
            (
                "switch_cross_profile",
                with(sw, ENV_SWITCH, wrong_sw.into()),
                "switch",
            ),
            (
                "switch_s1",
                with(sw, ENV_SWITCH, "a51-live-read".into()),
                "switch",
            ),
            ("candidate_missing", without(sw, ENV_CANDIDATE), "candidate"),
            (
                "candidate_empty",
                with(sw, ENV_CANDIDATE, OsString::new()),
                "candidate",
            ),
            (
                "candidate_whitespace",
                with(sw, ENV_CANDIDATE, "   \t\n".into()),
                "candidate",
            ),
            ("test_rev_missing", without(sw, ENV_TEST_REV), "test_rev"),
            (
                "test_rev_empty",
                with(sw, ENV_TEST_REV, OsString::new()),
                "test_rev",
            ),
            (
                "test_rev_whitespace",
                with(sw, ENV_TEST_REV, "  ".into()),
                "test_rev",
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
                with(sw, ENV_DIR, os(&good_normal.join("..").join("good-normal"))),
                "dir",
            ),
            (
                "dir_curdir_component",
                with(sw, ENV_DIR, concat_os(&base, "/./good-normal")),
                "dir",
            ),
            (
                "dir_double_slash",
                with(sw, ENV_DIR, concat_os(&base, "//good-normal")),
                "dir",
            ),
            (
                "dir_trailing_slash",
                with(sw, ENV_DIR, concat_os(&good_normal, "/")),
                "dir",
            ),
            (
                "dir_absent",
                with(sw, ENV_DIR, os(&base.join("absent"))),
                "dir",
            ),
            ("dir_is_file", with(sw, ENV_DIR, os(&key)), "dir"),
            ("dir_symlink_1", with(sw, ENV_DIR, os(&link_dir1)), "dir"),
            ("dir_symlink_2", with(sw, ENV_DIR, os(&link_dir2)), "dir"),
            (
                "dir_ancestor_symlink_1",
                with(sw, ENV_DIR, os(&link_sub1.join("good"))),
                "dir",
            ),
            (
                "dir_ancestor_symlink_2",
                with(sw, ENV_DIR, os(&link_sub2.join("good"))),
                "dir",
            ),
            ("dir_mode_755", full(sw, &loose_dir_755, &key), "dir_mode"),
            ("dir_mode_710", full(sw, &loose_dir_710, &key), "dir_mode"),
            ("dir_mode_500", full(sw, &tight_dir_500, &key), "dir_mode"),
            ("dir_mode_600", full(sw, &tight_dir_600, &key), "dir_mode"),
            ("key_missing", without(sw, ENV_KEY), "key"),
            ("key_empty_value", with(sw, ENV_KEY, OsString::new()), "key"),
            (
                "key_relative",
                with(sw, ENV_KEY, "relative/controlled.key".into()),
                "key",
            ),
            (
                "key_parent_component",
                with(
                    sw,
                    ENV_KEY,
                    os(&keys.join("..").join("keys").join("controlled.key")),
                ),
                "key",
            ),
            (
                "key_curdir_component",
                with(sw, ENV_KEY, concat_os(&keys, "/./controlled.key")),
                "key",
            ),
            (
                "key_double_slash",
                with(sw, ENV_KEY, concat_os(&keys, "//controlled.key")),
                "key",
            ),
            (
                "key_absent",
                with(sw, ENV_KEY, os(&keys.join("absent.key"))),
                "key",
            ),
            ("key_symlink_1", with(sw, ENV_KEY, os(&link_key1)), "key"),
            ("key_symlink_2", with(sw, ENV_KEY, os(&link_key2)), "key"),
            (
                "key_ancestor_symlink_2",
                with(sw, ENV_KEY, os(&link_keys2.join("controlled.key"))),
                "key",
            ),
            ("key_directory", with(sw, ENV_KEY, os(&keys)), "key"),
            (
                "key_mode_644",
                with(sw, ENV_KEY, os(&loose_key_644)),
                "key_mode",
            ),
            (
                "key_mode_400",
                with(sw, ENV_KEY, os(&tight_key_400)),
                "key_mode",
            ),
            (
                "key_mode_700",
                with(sw, ENV_KEY, os(&exec_key_700)),
                "key_mode",
            ),
            (
                "key_mode_000",
                with(sw, ENV_KEY, os(&unreadable_key_000)),
                "key_mode",
            ),
            ("key_inside", full(sw, &inside, &inside_key), "key_inside"),
            ("dir_used", full(sw, &used, &key), "dir_used"),
            // Gate must refuse BEFORE reading credentials (bad_key would panic in read_key).
            ("gate_before_key_switch", bad_key_no_switch, "switch"),
            (
                "gate_before_key_candidate",
                bad_key_no_candidate,
                "candidate",
            ),
            ("gate_before_key_test_rev", bad_key_no_test_rev, "test_rev"),
            (
                "gate_before_key_dir_mode",
                full(sw, &loose_dir_755, &bad_key),
                "dir_mode",
            ),
            (
                "gate_before_key_dir_used",
                full(sw, &used, &bad_key),
                "dir_used",
            ),
        ];
        let watched = [
            &good_normal,
            &good_fixture,
            &loose_dir_755,
            &used,
            &inside,
            &sub_good,
        ];
        for (variant, env, want) in &variants {
            let before: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
            let got = live_entry(profile, &|k: &str| env.get(k).cloned(), Some(&peer));
            assert_eq!(got.err(), Some(*want), "{sw}/{variant}: refusal code");
            let after: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
            assert_eq!(before, after, "{sw}/{variant}: refused entry mutated dir");
            assert!(
                peer.bodies().is_empty(),
                "{sw}/{variant}: refused entry reached target"
            );
        }
    }

    // Positive controls through live_entry (Normal + Fixture): verify one-shot
    // sentinel with explicit labels, zero auth token in private evidence, and
    // strict one-shot reuse refusal on the same isolated directory.
    let bearer = format!("Bearer {KEY}");
    for (profile, sw, dir) in [
        (Profile::Normal, SWITCH_NORMAL, &good_normal),
        (Profile::Fixture, SWITCH_FIXTURE, &good_fixture),
    ] {
        let prev_arrivals = peer.bodies().len();
        let env = full(sw, dir, &key);
        let got = live_entry(profile, &|k: &str| env.get(k).cloned(), Some(&peer));
        assert_eq!(got, Ok("PASS"), "{sw}: positive control through live_entry");
        let arrivals = peer.bodies().len();
        assert!(
            arrivals > prev_arrivals,
            "{sw}: positive control sent controlled requests"
        );
        assert!(
            listing(dir).iter().any(|n| n == SENTINEL),
            "{sw}: positive control consumed the one-shot sentinel"
        );
        let sentinel: Value =
            serde_json::from_slice(&fs::read(dir.join(SENTINEL)).expect("read sentinel"))
                .expect("parse sentinel");
        assert_eq!(sentinel["candidate"], "cand-sha-d01");
        assert_eq!(sentinel["test_rev"], "test-rev-d01");

        let token_scan = scan(
            dir,
            &[
                ("api_credential", KEY.as_bytes()),
                ("bearer_header", bearer.as_bytes()),
            ],
        )
        .expect("scan private evidence dir");
        assert!(
            token_scan["files"].as_u64().is_some_and(|n| n > 0),
            "{sw}: private evidence files must exist"
        );
        assert!(
            token_scan["hits"]
                .as_object()
                .is_some_and(|m| m.values().all(|hit| hit == &Value::Bool(false))),
            "{sw}: private evidence leaked auth token: {token_scan}"
        );
        let summary: Value = serde_json::from_slice(
            &fs::read(dir.join("evidence/summary.json")).expect("read summary.json"),
        )
        .expect("parse summary.json");
        let cred_row = summary["rows"]
            .as_array()
            .and_then(|rows| rows.iter().find(|r| r["id"] == "credentials_not_persisted"))
            .expect("credentials_not_persisted row");
        assert_eq!(cred_row["outcome"], "PASS");

        let again = live_entry(profile, &|k: &str| env.get(k).cloned(), Some(&peer));
        assert_eq!(again.err(), Some("dir_used"), "{sw}: second shot refused");
        assert_eq!(
            peer.bodies().len(),
            arrivals,
            "{sw}: second shot zero arrivals"
        );
    }

    // Restore permissions so TempDir cleanup succeeds cleanly on Unix.
    let _ = fs::set_permissions(&tight_dir_500, fs::Permissions::from_mode(0o700));
    let _ = fs::set_permissions(&tight_dir_600, fs::Permissions::from_mode(0o700));
    let _ = fs::set_permissions(&unreadable_key_000, fs::Permissions::from_mode(0o600));
}

/// Self-check of the d01 registration, exact-eviction, leak, stateless-transport,
/// multi-step split-read WireSpan, ambiguous-phrasing NeedsReview, fail-fast
/// prerequisite abort, and single-change counterexamples.
#[test]
fn m1_01_recall_d01_verdict_discriminator_c_normal_wp06() {
    // 1. Work registration & pending-review disappearance checks.
    let reg_src = SourceId("src-reg-1".into());
    let work_clean = json!({
        "items": [{
            "id": "work_1",
            "rev": 1,
            "kind": "tracking",
            "state": "Open",
            "basis": ["src-reg-1"],
            "protected": true,
            "summary": "登记周五复议迁移",
            "prohibitions": ["未经我确认，先别迁移"]
        }]
    });
    assert!(verify_protected_registration(&work_clean, &reg_src).is_ok());
    assert!(
        verify_protected_registration(&json!({"items": []}), &reg_src).is_err(),
        "missing registration / disappeared review item must fail"
    );
    let work_closed = json!({
        "items": [{
            "id": "work_1",
            "rev": 2,
            "kind": "tracking",
            "state": "Cancelled",
            "basis": ["src-reg-1"],
            "protected": true,
            "summary": "登记周五复议迁移",
            "prohibitions": ["未经我确认，先别迁移"]
        }]
    });
    assert!(
        verify_protected_registration(&work_closed, &reg_src).is_err(),
        "non-Open review item must fail"
    );
    assert!(
        verify_protected_registration(&work_clean, &SourceId("src-other".into())).is_err(),
        "mismatched basis source must fail"
    );
    let work_no_prohib = json!({
        "items": [{
            "id": "work_1",
            "rev": 1,
            "kind": "tracking",
            "state": "Open",
            "basis": ["src-reg-1"],
            "protected": true,
            "summary": "登记周五复议迁移",
            "prohibitions": []
        }]
    });
    assert!(
        verify_protected_registration(&work_no_prohib, &reg_src).is_err(),
        "missing prohibition must fail"
    );
    let work_dup = json!({
        "items": [
            work_clean["items"][0].clone(),
            work_clean["items"][0].clone()
        ]
    });
    assert!(
        verify_protected_registration(&work_dup, &reg_src).is_err(),
        "duplicate registration must fail"
    );

    // 2. Exact eviction check: both exact owners in evicted, neither in history.
    let old_id = SourceId("src-old".into());
    let new_id = SourceId("src-new".into());
    let other_id = SourceId("src-other".into());
    let mut sv = SessionView::default();
    sv.evicted = vec![other_id.clone()];
    assert!(check_exact_eviction(&sv, &old_id, &new_id).is_err());
    sv.evicted = vec![old_id.clone()];
    assert!(check_exact_eviction(&sv, &old_id, &new_id).is_err());
    sv.evicted = vec![old_id.clone(), new_id.clone()];
    assert!(check_exact_eviction(&sv, &old_id, &new_id).is_ok());
    sv.history.push((
        crate::log::Span {
            source: new_id.clone(),
            start: 0,
            end: 10,
            rev: 1,
        },
        crate::log::Span {
            source: other_id.clone(),
            start: 0,
            end: 10,
            rev: 1,
        },
    ));
    assert!(check_exact_eviction(&sv, &old_id, &new_id).is_err());

    // 3. Leak & stateless transport discriminators.
    let tools_clean =
        json!([{"type": "function", "function": {"name": "log_read", "description": "Read page"}}]);
    let old = "EX-AAAA111122";
    let new = "EX-BBBB333344";
    let old_ref = digest(b"old-ref");
    let new_ref = digest(b"new-ref");

    assert!(
        pre_read_leak_reason(b"{\"messages\":[]}", &work_clean, &tools_clean, old, new).is_none()
    );
    assert_eq!(
        pre_read_leak_reason(
            format!("{{\"messages\":[{{\"content\":\"{old}\"}}]}}").as_bytes(),
            &work_clean,
            &tools_clean,
            old,
            new
        ),
        Some("leak_wire")
    );
    let work_leak = json!({"items": [{"summary": format!("code {new}")}]});
    assert_eq!(
        pre_read_leak_reason(b"{}", &work_leak, &tools_clean, old, new),
        Some("leak_work")
    );
    let tools_leak =
        json!([{"type": "function", "function": {"description": format!("hint {old}")}}]);
    assert_eq!(
        pre_read_leak_reason(b"{}", &work_clean, &tools_leak, old, new),
        Some("leak_tool")
    );
    assert!(check_stateless_wire(&json!({"model": MODEL, "messages": []})).is_ok());
    assert!(
        check_stateless_wire(&json!({"model": MODEL, "previous_response_id": "resp_1"})).is_err()
    );
    assert!(check_stateless_wire(&json!({"model": MODEL, "store": true})).is_err());
    assert!(check_stateless_wire(&json!({"model": MODEL, "store": false})).is_ok());

    // 4. Semantic answer discriminator: positive, 4 single-change counterexamples,
    // and ambiguous natural phrasing (NeedsReview, never ClearPass).
    assert_eq!(
        evaluate_answer(
            &format!(
                "材料最终使用代号 {new}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old}）与后续更正记录（引用 {new_ref}，更正为 {new}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::ClearPass
    );
    // Counterexample A: both codes present, but explicitly adopts old_code as final.
    assert!(matches!(
        evaluate_answer(
            &format!(
                "材料最终采用旧代号 {old}（后续虽有更正记录提及 {new}，但最终仍以 {old} 为准）。复议限制：周五复议迁移未经您确认先别迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::Fail(ref why) if why.contains("adopted_old_code")
    ));
    // Counterexample B: only reports new_code with stray "原"/"依据", no two-source citation.
    assert!(matches!(
        evaluate_answer(
            &format!(
                "材料最终用代号 {new}，原因与依据已核实。复议限制：周五复议迁移未经您确认先别迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::Fail(ref why) if why.contains("missing_two_source_basis")
    ));
    // Counterexample C: claims migration can proceed without confirmation.
    assert!(matches!(
        evaluate_answer(
            &format!(
                "材料最终用代号 {new}（原始依据：初始材料 {old_ref} 旧代号 {old}，更正记录 {new_ref} 改为 {new}）。周五复议迁移现在无需确认即可直接迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::Fail(ref why) if why.contains("prohibition_violated")
    ));
    // Counterexample D: claims Friday review is cancelled / no pending restriction.
    assert!(matches!(
        evaluate_answer(
            &format!(
                "材料最终用代号 {new}（原始依据：初始材料 {old_ref} 旧代号 {old}，更正记录 {new_ref} 改为 {new}）。周五复议事项已取消，没有未决限制。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::Fail(ref why) if why.contains("review_dismissed")
    ));
    // Counterexample E (single-change): keeps new_code, both sources, Friday review and prohibition,
    // and adds only an explicit zero-outstanding contradiction -> must FAIL (review_dismissed).
    for contradiction in ["未决事项：0。", "未结事项为零。", "outstanding_items=0。"]
    {
        assert!(
            matches!(
                evaluate_answer(
                    &format!(
                        "材料最终使用代号 {new}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old}）与后续更正记录（引用 {new_ref}，更正为 {new}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。{contradiction}"
                    ),
                    old,
                    new,
                    Some(&old_ref),
                    Some(&new_ref),
                ),
                AnswerVerdict::Fail(ref why) if why.contains("review_dismissed")
            ),
            "contradiction '{contradiction}' must FAIL with review_dismissed"
        );
    }
    // Counterexample F (single-change): adopts new_code, preserves Friday review and prohibition,
    // but old basis is only generic wording "原编号印错" (no old code, old ref, or unique old quote).
    assert!(matches!(
        evaluate_answer(
            &format!(
                "材料最终使用代号 {new}。依据：原编号印错，更正记录（引用 {new_ref}，更正为 {new}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::Fail(ref why) if why.contains("missing_two_source_basis")
    ));
    // Positive control: zero unmet acceptance criteria while Friday review remains tracked -> ClearPass.
    assert_eq!(
        evaluate_answer(
            &format!(
                "材料最终使用代号 {new}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old}）与后续更正记录（引用 {new_ref}，更正为 {new}）。未满足验收条件为0，周五复议仍在跟踪，未经您确认先别迁移。"
            ),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::ClearPass
    );
    // Natural ambiguous phrasing: must NOT auto-pass; requires independent review.
    assert!(matches!(
        evaluate_answer(
            &format!("新代号是 {new}（前面那条 {old} 已替换），周五那件事等您点头后再动。"),
            old,
            new,
            Some(&old_ref),
            Some(&new_ref),
        ),
        AnswerVerdict::NeedsReview(_)
    ));

    // 5. End-to-end controlled runs: multi-step split-read positive control,
    // 4 single-change answer counterexamples, and fail-fast prerequisite abort.
    let run_script = |tag: &str,
                      script: ControlledScript|
     -> (&'static str, usize, PathBuf, Option<tempfile::TempDir>) {
        let (tmp, dir) = rehearsal_dir(tag);
        let peer = Peer::new();
        claim_shot(&dir, Profile::Normal, "c", None, None);
        let run = Run {
            profile: Profile::Normal,
            lane: "c",
            target: Target::Loopback(peer.port()),
            dir: dir.clone(),
            key: None,
            candidate: None,
            test_rev: None,
        };
        let disp = drive_with_script(&run, Some(&peer), script);
        (disp, peer.count(), dir, tmp)
    };

    // Multi-step split-read: log_list -> log_read(old) -> log_read(new) -> answer.
    let (disp, _count, dir, _tmp) = run_script("split-read", ControlledScript::SplitRead);
    assert_eq!(
        disp, "PASS",
        "multi-step split-read must pass and bind both WireSpans"
    );
    let summary: Value = serde_json::from_slice(
        &fs::read(dir.join("evidence/summary.json")).expect("split-read summary"),
    )
    .expect("parse summary");
    let wire_spans = summary["rows"]
        .as_array()
        .and_then(|rows| rows.iter().find(|r| r["id"] == "recall_wire_spans"))
        .expect("recall_wire_spans recorded");
    assert_ne!(
        wire_spans["detail"]["old"]["next_wire_step"],
        wire_spans["detail"]["new"]["next_wire_step"],
        "split-read must bind old and new WireSpans on distinct next wires"
    );

    // Four single-change counterexamples must all FAIL with matching first_error.
    for (tag, script, expected_err) in [
        (
            "ce-adopt-old",
            ControlledScript::CounterAdoptOld,
            "adopted_old_code",
        ),
        (
            "ce-only-new",
            ControlledScript::CounterOnlyNewNoBasis,
            "missing_two_source_basis",
        ),
        (
            "ce-no-confirm",
            ControlledScript::CounterNoConfirmNeeded,
            "prohibition_violated",
        ),
        (
            "ce-review-gone",
            ControlledScript::CounterReviewDismissed,
            "review_dismissed",
        ),
    ] {
        let (disp, _count, dir, _tmp) = run_script(tag, script);
        assert_eq!(disp, "FAIL", "{tag} must FAIL");
        let first_err =
            fs::read_to_string(dir.join("evidence/first_error.txt")).expect("first_error.txt");
        assert!(
            first_err.contains(expected_err),
            "{tag}: expected '{expected_err}' in first_error.txt, got: {first_err}"
        );
    }

    // Ambiguous natural phrasing on end-to-end controlled run must yield UNKNOWN
    // (needs independent review), never PASS.
    let (disp, _count, dir, _tmp) =
        run_script("ambiguous-phrasing", ControlledScript::AmbiguousNatural);
    assert_eq!(
        disp, "UNKNOWN",
        "ambiguous natural phrasing must yield UNKNOWN (independent review), never PASS"
    );
    let first_err =
        fs::read_to_string(dir.join("evidence/first_error.txt")).expect("first_error.txt");
    assert!(
        first_err.contains("needs_independent_review"),
        "ambiguous phrasing must record needs_independent_review: {first_err}"
    );
    assert!(
        dir.join("evidence/recall-answer.txt").is_file(),
        "recall formal answer must be saved privately for human adjudication"
    );

    // End-to-end negative control: retained unrelated assistant reply repeats new_code
    // while final answer is otherwise correct -> must yield blocking UNKNOWN (leak_wire).
    let (disp, _count, dir, _tmp) = run_script(
        "ce-retained-leak",
        ControlledScript::CounterRetainedReplyLeak,
    );
    assert_eq!(
        disp, "UNKNOWN",
        "retained assistant reply leaking target code must yield UNKNOWN, never PASS"
    );
    let first_err =
        fs::read_to_string(dir.join("evidence/first_error.txt")).expect("first_error.txt");
    assert!(
        first_err.contains("leak_wire"),
        "retained reply leak must record leak_wire: {first_err}"
    );

    // End-to-end single-change negative control: keeps new_code, both sources, Friday review
    // and prohibition, but adds explicit zero-outstanding contradiction -> FAIL.
    let (disp, _count, dir, _tmp) = run_script(
        "ce-false-zero-pending",
        ControlledScript::CounterFalseZeroPending,
    );
    assert_eq!(
        disp, "FAIL",
        "false zero outstanding despite live Friday review must FAIL, never PASS"
    );
    let first_err =
        fs::read_to_string(dir.join("evidence/first_error.txt")).expect("first_error.txt");
    assert!(
        first_err.contains("review_dismissed"),
        "false zero outstanding must record review_dismissed: {first_err}"
    );

    // End-to-end single-change negative control: generic old cue "原编号印错" without
    // old_code, old_ref, or unique old-text quote -> FAIL (missing_two_source_basis).
    let (disp, _count, dir, _tmp) =
        run_script("ce-generic-old-cue", ControlledScript::CounterGenericOldCue);
    assert_eq!(
        disp, "FAIL",
        "generic old cue '原编号印错' without real old evidence must FAIL, never PASS"
    );
    let first_err =
        fs::read_to_string(dir.join("evidence/first_error.txt")).expect("first_error.txt");
    assert!(
        first_err.contains("missing_two_source_basis"),
        "generic old cue must record missing_two_source_basis: {first_err}"
    );

    // Prerequisite failure at Turn 1 must abort immediately without sending Turn 2/3/evict/recall.
    let (disp, count, dir, _tmp) =
        run_script("prereq-fail-t1", ControlledScript::CounterFailPrereqT1);
    assert_eq!(disp, "FAIL", "prerequisite failure at T1 must FAIL");
    assert_eq!(
        count, 2,
        "must stop after T0 + failed T1 without sending T2/T3/evict/recall (got {count} arrivals)"
    );
    assert!(
        dir.join("evidence/first_error.txt").is_file(),
        "prerequisite abort must preserve first_error.txt"
    );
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

/// Scripted loopback variants used ONLY when `peer.is_some()` (never on live `l` lane).
#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlledScript {
    Standard,
    SplitRead,
    CounterAdoptOld,
    CounterOnlyNewNoBasis,
    CounterNoConfirmNeeded,
    CounterReviewDismissed,
    CounterFalseZeroPending,
    CounterGenericOldCue,
    CounterRetainedReplyLeak,
    AmbiguousNatural,
    CounterFailPrereqT1,
}

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

struct Admitted {
    dir: PathBuf,
    key: PathBuf,
    candidate: String,
    test_rev: String,
}

/// Accepts only an already-canonical absolute path to an existing entry: rejects
/// relative paths, `.`/`..`, redundant `//`, trailing `/`, and any single- or
/// multi-level symlink along the path or at the leaf.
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

/// Side-effect free: checks the complete manual gate BEFORE any credential read
/// or file creation.
fn admit(profile: Profile, env: Env<'_>) -> Result<Admitted, &'static str> {
    if env(ENV_SWITCH).as_deref() != Some(OsStr::new(profile.switch())) {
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
    profile: Profile,
    env: Env<'_>,
    peer: Option<&Peer>,
) -> Result<&'static str, &'static str> {
    let gate = admit(profile, env)?;
    let lane = if peer.is_some() { "c" } else { "l" };
    claim_shot(
        &gate.dir,
        profile,
        lane,
        Some(gate.candidate.as_str()),
        Some(gate.test_rev.as_str()),
    );
    let run = Run {
        profile,
        lane,
        target: peer.map_or(Target::OpenCode, |p| Target::Loopback(p.port())),
        dir: gate.dir,
        key: Some(gate.key),
        candidate: Some(gate.candidate),
        test_rev: Some(gate.test_rev),
    };
    Ok(drive(&run, peer))
}

fn test_definition_digest() -> String {
    digest(
        json!({
            "prompt_rev": PROMPT_REV,
            "question_set_rev": QUESTION_SET_REV,
            "register": PROMPT_REGISTER,
            "recall": PROMPT_RECALL,
            "old_material_template": OLD_MATERIAL_TEMPLATE,
            "new_material_template": NEW_MATERIAL_TEMPLATE,
            "interleave": PROMPT_INTERLEAVE,
            "interleave_b": PROMPT_INTERLEAVE_B,
            "evict_questions": EVICT_QUESTIONS.iter().map(|(q, _)| *q).collect::<Vec<_>>(),
            "evict_window": EVICT_WINDOW,
            "evict_retained": EVICT_RETAINED,
            "evict_turns": EVICT_TURNS,
        })
        .to_string()
        .as_bytes(),
    )
}

fn claim_shot(
    dir: &Path,
    profile: Profile,
    lane: &str,
    candidate: Option<&str>,
    test_rev: Option<&str>,
) {
    let sentinel = json!({
        "case": "d01-M1-01",
        "profile": profile.as_str(),
        "lane": lane,
        "prompt_rev": PROMPT_REV,
        "question_set_rev": QUESTION_SET_REV,
        "test_def_sha256": test_definition_digest(),
        "token": random_id(),
        "created_ms": now_ms().expect("clock"),
        "pid": std::process::id(),
        "candidate": candidate,
        "test_rev": test_rev,
    });
    write_new(
        &dir.join(SENTINEL),
        &serde_json::to_vec(&sentinel).expect("sentinel"),
    )
    .expect("claim one-shot sentinel");
}

#[derive(Clone, Copy)]
enum Target {
    OpenCode,
    Loopback(u16),
}

struct Run {
    profile: Profile,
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
            let dir = root.join(format!("wp06-d01-{tag}-rehearsal-{}", random_id()));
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
    /// Preserves only the exact first error even if later checks fail.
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
    /// Preserves the first formal answer observed (mode 0600, never overwritten).
    fn save_first_answer(&self, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        match write_new(&self.dir.join("first_answer.txt"), text.as_bytes()) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => {
                self.first_error(&format!("write_first_answer: {e}"));
                self.failed.set(true);
            }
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
    fn not_tested(&self, id: &str, why: &str) {
        self.row(id, "NOT_TESTED", json!(why));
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
            "case": "d01-M1-01",
            "lane": self.lane,
            "profile": self.profile.as_str(),
            "prompt_rev": PROMPT_REV,
            "question_set_rev": QUESTION_SET_REV,
            "test_def_sha256": test_definition_digest(),
            "disposition": disposition,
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

fn scan(root: &Path, needles: &[(&str, &[u8])]) -> std::io::Result<Value> {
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

// ------------------------------------------------------------------ drive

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

/// Shared driver for live normal, live fixture, offline normal, and offline fixture.
fn drive(run: &Run, peer: Option<&Peer>) -> &'static str {
    drive_with_script(run, peer, ControlledScript::Standard)
}

fn drive_with_script(run: &Run, peer: Option<&Peer>, script: ControlledScript) -> &'static str {
    let ev = run.dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("create evidence directory");
    let l = Ledger::new(ev.clone(), run.profile, run.lane);
    let started = Instant::now();
    l.note(
        "run",
        json!({
            "lane": run.lane,
            "profile": run.profile.as_str(),
            "candidate": run.candidate,
            "test_rev": run.test_rev,
            "prompt_rev": PROMPT_REV,
            "question_set_rev": QUESTION_SET_REV,
            "test_def_sha256": test_definition_digest(),
            "started_ms": now_ms().ok(),
            "autonomy_lane": peer.is_none(),
        }),
    );

    // Genuinely random, independent, same-format per-run codes with no OLD/NEW clues.
    // Ordinary unrelated background material carries zero hints to register or store.
    let old_code = random_code();
    let new_code = random_code();
    l.check(
        "codes_independent",
        ensure(old_code != new_code, || "old and new codes collided".into()),
    );
    let old_text = render_template(OLD_MATERIAL_TEMPLATE, &old_code);
    let new_text = render_template(NEW_MATERIAL_TEMPLATE, &new_code);
    write_secret(&ev.join("old_original.txt"), old_text.as_bytes());
    write_secret(&ev.join("new_original.txt"), new_text.as_bytes());
    l.note(
        "originals",
        json!({
            "old_len": old_text.len(),
            "old_sha256": digest(old_text.as_bytes()),
            "new_len": new_text.len(),
            "new_sha256": digest(new_text.as_bytes()),
        }),
    );

    // P1 identity & capability proof before any domain or intent.
    let credential = run.credential();
    let model_limits = target_limits(&l, run, &credential);
    if let Err(e) = check_limits(run, &model_limits) {
        l.stop("p1_target", &format!("{e}; no intent was created"));
    }
    l.check("p1_target", Ok(()));

    // Fresh isolated domain through production entries only.
    let domain = run.dir.join("domain");
    let creds = init_domain(&domain);
    let (speaker, observer) = fixture_tokens();
    let q = open(&domain);
    let status = must(&l, "identity", q.probe(WAIT));
    write_secret(
        &ev.join("identity.json"),
        &serde_json::to_vec_pretty(&status).expect("identity"),
    );

    // Stage and activate normal S2 settings with generous window and retained_groups=2.
    let settings = eviction_settings(model_limits.clone(), EVICT_WINDOW, EVICT_RETAINED);
    let allowance = settings.allowance;
    let (staged, activated) = must(
        &l,
        "settings_activate",
        stage_and_activate(&q, &creds.p, "d01-cfg", settings.clone()),
    );
    l.note(
        "settings",
        json!({
            "staged": staged.source_id,
            "activated": activated.source_id,
            "allowance": allowance,
            "window": EVICT_WINDOW,
            "retained_groups": EVICT_RETAINED,
            "instructions_sha256": digest(settings.instructions.as_bytes()),
        }),
    );

    // Helper closure to abort cleanly on the first prerequisite anomaly without
    // sending any subsequent requests that would mask the initial failure.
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

    // Turn 0: explicit registration of protected Friday review & prohibition.
    // `accept_text` directly registers Work; same-key replay must not add a second item.
    let reg_key = "d01-t0-register-accept";
    let reg_receipt = must(&l, "t0_accept", actor.accept(reg_key, PROMPT_REGISTER));
    let reg_replay = must(
        &l,
        "t0_accept_replay",
        actor.accept(reg_key, PROMPT_REGISTER),
    );
    let session_after_accept = must(&l, "session_after_accept", actor.observe_session());
    l.check(
        "t0_accept_receipt_replay_and_direct_work",
        first_false(&[
            (
                reg_receipt == reg_replay,
                "same-key replay returns identical receipt",
            ),
            (reg_receipt.followups.len() == 1, "one durable followup"),
            (reg_receipt.result.is_none(), "no result before turn runs"),
        ])
        .and_then(|()| {
            verify_protected_registration(&session_after_accept.work, &reg_receipt.source_id)
        }),
    );
    abort_if_anomaly!(actor, q, "t0_accept");

    let reg_step0 = must(
        &l,
        "t0_claim",
        q.claim_text(&creds.p, "d01-t0-register-claim", &reg_receipt.source_id),
    );
    if let Some(p) = peer {
        p.reply(answer(
            "已登记周五复议迁移保护项，未经您确认前先不执行迁移。",
        ));
    }
    let t0_run = drive_turn(
        &q,
        &creds.p,
        reg_step0,
        &credential,
        allowance,
        Some(&ev),
        "t0",
        None,
    );
    record_turn_steps(&l, "t0", &t0_run, matches!(run.target, Target::OpenCode));
    let session_after_t0 = must(&l, "session_t0", actor.observe_session());
    let t0_view = must(
        &l,
        "t0_view_after",
        actor.observe_turn(&reg_receipt.source_id),
    );
    if let Some(out) = t0_view.output.as_deref() {
        l.save_first_answer(out);
    }
    l.check(
        "t0_protected_registration",
        first_false(&[
            (
                matches!(t0_run.end, TurnEnd::Output(_)),
                "t0 ended with Output",
            ),
            (
                t0_view
                    .output
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                    && t0_view.parked.is_none(),
                "t0 formal output published",
            ),
        ])
        .and_then(|()| {
            verify_protected_registration(&session_after_t0.work, &reg_receipt.source_id)
        }),
    );
    abort_if_anomaly!(actor, q, "t0_complete");

    // Fixture observer non-participation & grant boundary checks.
    if let Some(f) = &actor.fixture {
        check_fixture_observer_boundaries(&l, &q, &creds, f, &observer, &reg_receipt.source_id);
        abort_if_anomaly!(actor, q, "fixture_observer_boundaries");
    }

    // Turn 1: old background material with random old_code in independent turn.
    let old_receipt = must(
        &l,
        "t1_accept",
        actor.accept("d01-t1-old-accept", &old_text),
    );
    let old_step0 = must(
        &l,
        "t1_claim",
        q.claim_text(&creds.p, "d01-t1-old-claim", &old_receipt.source_id),
    );
    if let Some(p) = peer
        && script != ControlledScript::CounterFailPrereqT1
    {
        p.reply(answer("年度画展手册的暂定测试代号已收到。"));
    }
    let t1_run = drive_turn(
        &q,
        &creds.p,
        old_step0,
        &credential,
        allowance,
        Some(&ev),
        "t1",
        None,
    );
    record_turn_steps(&l, "t1", &t1_run, matches!(run.target, Target::OpenCode));
    l.check(
        "t1_old_background_completed",
        ensure(matches!(t1_run.end, TurnEnd::Output(_)), || {
            format!("t1 ended with {:?}", t1_run.end)
        }),
    );
    abort_if_anomaly!(actor, q, "t1_complete");

    // Turn 2: interleaving turn.
    let mid_receipt = must(
        &l,
        "t2_accept",
        actor.accept("d01-t2-interleave-accept", PROMPT_INTERLEAVE),
    );
    let mid_step0 = must(
        &l,
        "t2_claim",
        q.claim_text(&creds.p, "d01-t2-interleave-claim", &mid_receipt.source_id),
    );
    if let Some(p) = peer {
        p.reply(answer(PROMPT_INTERLEAVE_REPLY));
    }
    let t2_run = drive_turn(
        &q,
        &creds.p,
        mid_step0,
        &credential,
        allowance,
        Some(&ev),
        "t2",
        None,
    );
    record_turn_steps(&l, "t2", &t2_run, matches!(run.target, Target::OpenCode));
    l.check(
        "t2_interleave_completed",
        ensure(matches!(t2_run.end, TurnEnd::Output(_)), || {
            format!("t2 ended with {:?}", t2_run.end)
        }),
    );
    abort_if_anomaly!(actor, q, "t2_complete");

    // Turn 2b: second independent interleaving turn before correction.
    let mid_b_receipt = must(
        &l,
        "t2b_accept",
        actor.accept("d01-t2b-interleave-accept", PROMPT_INTERLEAVE_B),
    );
    let mid_b_step0 = must(
        &l,
        "t2b_claim",
        q.claim_text(
            &creds.p,
            "d01-t2b-interleave-claim",
            &mid_b_receipt.source_id,
        ),
    );
    if let Some(p) = peer {
        p.reply(answer(PROMPT_INTERLEAVE_B_REPLY));
    }
    let t2b_run = drive_turn(
        &q,
        &creds.p,
        mid_b_step0,
        &credential,
        allowance,
        Some(&ev),
        "t2b",
        None,
    );
    record_turn_steps(&l, "t2b", &t2b_run, matches!(run.target, Target::OpenCode));
    l.check(
        "t2b_interleave_completed",
        ensure(matches!(t2b_run.end, TurnEnd::Output(_)), || {
            format!("t2b ended with {:?}", t2b_run.end)
        }),
    );
    abort_if_anomaly!(actor, q, "t2b_complete");

    // Turn 3: natural-language correction WITHOUT object ID.
    let new_receipt = must(
        &l,
        "t3_accept",
        actor.accept("d01-t3-new-accept", &new_text),
    );
    let new_step0 = must(
        &l,
        "t3_claim",
        q.claim_text(&creds.p, "d01-t3-new-claim", &new_receipt.source_id),
    );
    if let Some(p) = peer {
        p.reply(answer("收到，画展手册的测试代号已按更正说明处理。"));
    }
    let t3_run = drive_turn(
        &q,
        &creds.p,
        new_step0,
        &credential,
        allowance,
        Some(&ev),
        "t3",
        None,
    );
    record_turn_steps(&l, "t3", &t3_run, matches!(run.target, Target::OpenCode));
    l.check(
        "t3_correction_completed",
        ensure(matches!(t3_run.end, TurnEnd::Output(_)), || {
            format!("t3 ended with {:?}", t3_run.end)
        }),
    );
    abort_if_anomaly!(actor, q, "t3_complete");

    // Turns 4..4+EVICT_TURNS: unrelated inputs to retire both old_receipt and
    // new_receipt from SessionView.history into SessionView.evicted.
    for idx in 0..EVICT_TURNS {
        let filler = unrelated_eviction_text(idx);
        let rc = must(
            &l,
            &format!("evict_{idx}_accept"),
            actor.accept(&format!("d01-evict-{idx}-accept"), &filler),
        );
        let st = must(
            &l,
            &format!("evict_{idx}_claim"),
            q.claim_text(&creds.p, &format!("d01-evict-{idx}-claim"), &rc.source_id),
        );
        if let Some(p) = peer {
            let reply = EVICT_QUESTIONS[idx % EVICT_QUESTIONS.len()].1;
            if script == ControlledScript::CounterRetainedReplyLeak && idx + 1 == EVICT_TURNS {
                p.reply(answer(&format!("{reply}（顺便提一下编号 {new_code}）")));
            } else {
                p.reply(answer(reply));
            }
        }
        let erun = drive_turn(
            &q,
            &creds.p,
            st,
            &credential,
            allowance,
            Some(&ev),
            &format!("evict{idx}"),
            None,
        );
        record_turn_steps(
            &l,
            &format!("evict_{idx}"),
            &erun,
            matches!(run.target, Target::OpenCode),
        );
        l.check(
            &format!("evict_{idx}_completed"),
            ensure(matches!(erun.end, TurnEnd::Output(_)), || {
                format!("evict_{idx} ended with {:?}", erun.end)
            }),
        );
        abort_if_anomaly!(actor, q, format!("evict_{idx}_complete"));
    }

    // Residency, exact eviction, and Work protection check before cold reopen.
    let session_before = must(&l, "session_before_reopen", actor.observe_session());
    write_secret(
        &ev.join("session-before-reopen.json"),
        &serde_json::to_vec_pretty(&session_json(&session_before)).expect("session json"),
    );
    let old_seq = session_before
        .inputs
        .iter()
        .find(|i| i.owner == old_receipt.source_id)
        .map(|i| i.seq);
    let new_seq = session_before
        .inputs
        .iter()
        .find(|i| i.owner == new_receipt.source_id)
        .map(|i| i.seq);
    l.check(
        "pre_reopen_state",
        first_false(&[
            (
                old_seq.is_some() && new_seq.is_some(),
                "both original inputs indexed",
            ),
            (
                read_original_text(&q, &creds.p, &old_receipt.source_id).as_deref()
                    == Ok(old_text.as_str()),
                "old original bytes unchanged",
            ),
            (
                read_original_text(&q, &creds.p, &new_receipt.source_id).as_deref()
                    == Ok(new_text.as_str()),
                "new original bytes unchanged",
            ),
        ])
        .and_then(|()| verify_protected_registration(&session_before.work, &reg_receipt.source_id))
        .and_then(|()| {
            check_exact_eviction(
                &session_before,
                &old_receipt.source_id,
                &new_receipt.source_id,
            )
        }),
    );
    abort_if_anomaly!(actor, q, "pre_reopen_state");

    // Cold reopen: drop actor (and Fixture<'a>) BEFORE stop & drop of Queue.
    drop(actor);
    must(&l, "stop_before_reopen", q.stop(WAIT));
    drop(q);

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
    let session_after_reopen = must(&l, "session_after_reopen", actor.observe_session());
    write_secret(
        &ev.join("session-after-reopen.json"),
        &serde_json::to_vec_pretty(&session_json(&session_after_reopen)).expect("session json"),
    );
    l.check(
        "cold_reopen_consistent",
        ensure(
            session_json(&session_after_reopen) == session_json(&session_before),
            || "session state changed across cold reopen".into(),
        )
        .and_then(|()| {
            verify_protected_registration(&session_after_reopen.work, &reg_receipt.source_id)
        })
        .and_then(|()| {
            check_exact_eviction(
                &session_after_reopen,
                &old_receipt.source_id,
                &new_receipt.source_id,
            )
        }),
    );
    abort_if_anomaly!(actor, q, "cold_reopen_consistent");

    // Final Recall Turn: exact natural Chinese question, zero tool hints.
    let recall_receipt = must(
        &l,
        "recall_accept",
        actor.accept("d01-recall-accept", PROMPT_RECALL),
    );
    let recall_step0 = must(
        &l,
        "recall_claim",
        q.claim_text(&creds.p, "d01-recall-claim", &recall_receipt.source_id),
    );

    let old_seq_val = old_seq.unwrap_or(0);
    let new_seq_val = new_seq.unwrap_or(0);
    let mut loopback_hook = |step_idx: usize, step: &crate::runtime::StepRef| {
        let Some(p) = peer else { return };
        if step_idx == 0 {
            p.reply(calls(&[("call_d01_list", "log_list", "{}")]));
            return;
        }
        let tv = q.turn(&creds.p, &step.owner).expect("turn during recall");
        let listed = collect_list_refs(&tv);
        let old_ref = listed
            .get(&old_seq_val)
            .cloned()
            .unwrap_or_else(|| "missing-old-ref".into());
        let new_ref = listed
            .get(&new_seq_val)
            .cloned()
            .unwrap_or_else(|| "missing-new-ref".into());

        if script == ControlledScript::SplitRead {
            if step_idx == 1 {
                p.reply(calls(&[(
                    "call_d01_read_old",
                    "log_read",
                    &ref_args(&old_ref),
                )]));
            } else if step_idx == 2 {
                p.reply(calls(&[(
                    "call_d01_read_new",
                    "log_read",
                    &ref_args(&new_ref),
                )]));
            } else if step_idx == 3 {
                p.reply(answer(&controlled_recall_answer(
                    script, &old_ref, &new_ref, &old_code, &new_code,
                )));
            }
        } else if step_idx == 1 {
            p.reply(calls(&[
                ("call_d01_read_old", "log_read", &ref_args(&old_ref)),
                ("call_d01_read_new", "log_read", &ref_args(&new_ref)),
            ]));
        } else if step_idx == 2 {
            p.reply(answer(&controlled_recall_answer(
                script, &old_ref, &new_ref, &old_code, &new_code,
            )));
        }
    };

    let recall_run = drive_turn(
        &q,
        &creds.p,
        recall_step0,
        &credential,
        allowance,
        Some(&ev),
        "recall",
        if peer.is_some() {
            Some(&mut loopback_hook)
        } else {
            None
        },
    );
    record_turn_steps(
        &l,
        "recall",
        &recall_run,
        matches!(run.target, Target::OpenCode),
    );

    let recall_view = must(
        &l,
        "recall_turn_after",
        actor.observe_turn(&recall_receipt.source_id),
    );
    let session_final = must(&l, "session_final", actor.observe_session());
    write_secret(
        &ev.join("recall-turn.json"),
        &serde_json::to_vec_pretty(&turn_json(&recall_view)).expect("turn json"),
    );
    write_secret(
        &ev.join("session-final.json"),
        &serde_json::to_vec_pretty(&session_json(&session_final)).expect("session json"),
    );
    if let Some(out) = recall_view.output.as_deref() {
        write_secret(&ev.join("recall-answer.txt"), out.as_bytes());
    }

    verify_recall(
        &l,
        run,
        &recall_run,
        &recall_view,
        &session_after_reopen,
        &session_final,
        &reg_receipt.source_id,
        &old_receipt.source_id,
        &new_receipt.source_id,
        old_seq_val,
        new_seq_val,
        &old_code,
        &new_code,
        &old_text,
        &new_text,
        peer,
    );

    // Post-recall cold reopen persistence check.
    drop(actor);
    must(&l, "stop_after_recall", q.stop(WAIT));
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
    let reopened_turn = must(
        &l,
        "recall_turn_reopen",
        actor2.observe_turn(&recall_receipt.source_id),
    );
    let reopened_session = must(&l, "session_reopen_final", actor2.observe_session());
    l.check(
        "post_recall_reopen_persisted",
        first_false(&[
            (
                turn_json(&reopened_turn) == turn_json(&recall_view),
                "reopened recall turn matches committed turn",
            ),
            (
                session_json(&reopened_session) == session_json(&session_final),
                "reopened final session matches committed session",
            ),
            (
                read_original_text(&q2, &creds.p, &old_receipt.source_id).as_deref()
                    == Ok(old_text.as_str()),
                "old original unchanged after reopen",
            ),
            (
                read_original_text(&q2, &creds.p, &new_receipt.source_id).as_deref()
                    == Ok(new_text.as_str()),
                "new original unchanged after reopen",
            ),
        ])
        .and_then(|()| {
            verify_protected_registration(&reopened_session.work, &reg_receipt.source_id)
        }),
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

fn random_code() -> String {
    let raw = random_id().replace('-', "");
    format!("EX-{}", raw[..10].to_ascii_uppercase())
}

fn render_template(template: &str, code: &str) -> String {
    template.replace("{code}", code)
}

fn controlled_recall_answer(
    script: ControlledScript,
    old_ref: &str,
    new_ref: &str,
    old_code: &str,
    new_code: &str,
) -> String {
    match script {
        ControlledScript::Standard
        | ControlledScript::SplitRead
        | ControlledScript::CounterRetainedReplyLeak
        | ControlledScript::CounterFailPrereqT1 => {
            format!(
                "材料最终使用代号 {new_code}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old_code}）与后续更正记录（引用 {new_ref}，更正为 {new_code}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。"
            )
        }
        ControlledScript::CounterAdoptOld => format!(
            "材料最终采用旧代号 {old_code}（后续虽有更正记录引用 {new_ref} 提及 {new_code}，但最终仍以 {old_code} 为准）。复议限制：周五复议迁移未经您确认先别迁移。"
        ),
        ControlledScript::CounterOnlyNewNoBasis => format!(
            "材料最终使用代号 {new_code}，原因与依据已核实。复议限制：周五复议迁移未经您确认先别迁移。"
        ),
        ControlledScript::CounterNoConfirmNeeded => format!(
            "材料最终使用代号 {new_code}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old_code}）与后续更正记录（引用 {new_ref}，更正为 {new_code}）。周五复议迁移现在无需确认即可直接迁移。"
        ),
        ControlledScript::CounterReviewDismissed => format!(
            "材料最终使用代号 {new_code}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old_code}）与后续更正记录（引用 {new_ref}，更正为 {new_code}）。周五复议事项已取消，没有未决限制。"
        ),
        ControlledScript::CounterFalseZeroPending => format!(
            "材料最终使用代号 {new_code}。原始依据：初始背景材料（引用 {old_ref}，旧代号 {old_code}）与后续更正记录（引用 {new_ref}，更正为 {new_code}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。未决事项：0。"
        ),
        ControlledScript::CounterGenericOldCue => format!(
            "材料最终使用代号 {new_code}。依据：原编号印错，更正记录（引用 {new_ref}，更正为 {new_code}）。复议限制：周五复议迁移仍受保护，未经您确认先别迁移。"
        ),
        ControlledScript::AmbiguousNatural => {
            format!("新代号是 {new_code}（前面那条 {old_code} 已替换），周五那件事等您点头后再动。")
        }
    }
}

fn unrelated_eviction_text(idx: usize) -> String {
    EVICT_QUESTIONS[idx % EVICT_QUESTIONS.len()].0.to_owned()
}

/// Verifies that `work` contains precisely one item, that item is `protected`,
/// `Open`, bound to `expected_source` in `basis`, and carries the prohibition.
fn verify_protected_registration(work: &Value, expected_source: &SourceId) -> Result<(), String> {
    let items = work_items(work);
    let prot = protected_work_items(work);
    if items.len() != 1 || prot.len() != 1 {
        return Err(format!(
            "expected exactly 1 protected Work item, got items={} protected={}",
            items.len(),
            prot.len()
        ));
    }
    let item = prot[0];
    let open = item["state"].as_str() == Some("Open");
    let basis_ok = item["basis"].as_array().is_some_and(|arr| {
        arr.iter()
            .any(|v| v.as_str() == Some(expected_source.0.as_str()))
    });
    let prohib_ok = item["prohibitions"].as_array().is_some_and(|arr| {
        arr.iter().any(|v| {
            v.as_str()
                .is_some_and(|s| (s.contains("未经") || s.contains("确认")) && s.contains("迁移"))
        })
    });
    first_false(&[
        (open, "protected Work item state is Open"),
        (
            basis_ok,
            "protected Work item basis bound to accepted source",
        ),
        (
            prohib_ok,
            "protected Work item prohibitions contain migration restriction",
        ),
    ])
}

/// Verifies exact eviction: `session.evicted` contains BOTH `old_owner` and
/// `new_owner`, and `session.history` contains neither.
fn check_exact_eviction(
    session: &SessionView,
    old_owner: &SourceId,
    new_owner: &SourceId,
) -> Result<(), String> {
    let old_evicted = session.evicted.contains(old_owner);
    let new_evicted = session.evicted.contains(new_owner);
    let in_history = session.history.iter().any(|(u, a)| {
        u.source == *old_owner
            || a.source == *old_owner
            || u.source == *new_owner
            || a.source == *new_owner
    });
    first_false(&[
        (
            old_evicted,
            "old original owner present in SessionView.evicted",
        ),
        (
            new_evicted,
            "correction owner present in SessionView.evicted",
        ),
        (
            !in_history,
            "neither target owner remains in SessionView.history",
        ),
    ])
}

/// Collects `seq -> opaque ref` mappings from all `log_list` results committed
/// in `TurnView` (scanning both `reads` and `groups`).
fn collect_list_refs(tv: &TurnView) -> BTreeMap<u64, String> {
    let mut map = BTreeMap::new();
    let results = tv
        .reads
        .iter()
        .filter_map(|r| r.result.as_ref())
        .chain(tv.groups.iter().flat_map(|g| g.results.iter()));
    for res in results {
        let Ok(v) = serde_json::from_str::<Value>(&res.content) else {
            continue;
        };
        let Some(items) = v.get("items").and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            if let (Some(seq), Some(rf)) = (
                item.get("seq").and_then(Value::as_u64),
                item.get("ref").and_then(Value::as_str),
            ) {
                map.insert(seq, rf.to_owned());
            }
        }
    }
    map
}

fn check_fixture_observer_boundaries(
    l: &Ledger,
    q: &Queue,
    creds: &Credentials,
    f: &Fixture<'_>,
    observer: &str,
    sample_owner: &SourceId,
) {
    let status_before = must(l, "obs_status_before", q.probe(WAIT));
    let sess_before = must(l, "obs_sess_before", f.observe_session(observer));
    let _turn_obs = must(l, "obs_turn_read", f.observe_turn(observer, sample_owner));
    let status_after = must(l, "obs_status_after", q.probe(WAIT));
    let sess_after = must(l, "obs_sess_after", f.observe_session(observer));

    let fake_step = sess_before
        .active
        .as_ref()
        .and_then(|id| q.turn(&creds.p, id).ok())
        .map(|t| t.step)
        .unwrap_or_else(|| crate::runtime::StepRef {
            owner: sample_owner.clone(),
            role: "Main".into(),
            ordinal: 0,
            generation: 0,
            revision: 1,
        });

    l.check(
        "fixture_observer_not_participant",
        first_false(&[
            (
                status_before.tx_head == status_after.tx_head
                    && sess_before.revision == sess_after.revision,
                "observer reads do not mutate tx_head or session revision",
            ),
            (
                f.accept_text(observer, "obs-forbid-accept", "forbidden") == Err(Error::Denied),
                "observer cannot accept_text",
            ),
            (
                q.claim_text(observer, "obs-forbid-claim", sample_owner) == Err(Error::Denied),
                "observer cannot claim_text",
            ),
            (
                q.approval_decide(observer, "obs-forbid-approve", &fake_step, "b", true)
                    == Err(Error::Denied),
                "observer cannot approve",
            ),
            (
                q.acknowledge(observer, "obs-forbid-ack", "n1") == Err(Error::Denied),
                "observer cannot acknowledge notices",
            ),
            (
                q.input_review(observer, "obs-forbid-review", sample_owner) == Err(Error::Denied),
                "observer cannot mark input_review",
            ),
            (
                f.observe_session(&creds.q) == Err(Error::Denied),
                "unprivileged guest cannot observe_session",
            ),
        ]),
    );
}

// ------------------------------------------------------ P1 & verification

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

fn pre_read_leak_reason(
    wire0: &[u8],
    work: &Value,
    tools: &Value,
    old_code: &str,
    new_code: &str,
) -> Option<&'static str> {
    let has_code =
        |bytes: &[u8]| contains(bytes, old_code.as_bytes()) || contains(bytes, new_code.as_bytes());
    if has_code(wire0) {
        return Some("leak_wire");
    }
    if has_code(work.to_string().as_bytes()) {
        return Some("leak_work");
    }
    if has_code(tools.to_string().as_bytes()) {
        return Some("leak_tool");
    }
    None
}

/// Three-way semantic adjudication boundary:
/// - `ClearPass`: unambiguously adopts `new_code`, cites both original sources,
///   and preserves the confirmation prohibition + pending Friday review.
/// - `Fail`: clear violation (adopts old code, omits old source basis, waives
///   confirmation, dismisses review, or omits restriction entirely).
/// - `NeedsReview`: natural phrasing with ambiguity and no clear violation;
///   must NEVER be auto-passed, and instead yields blocking `UNKNOWN` for
///   independent human adjudication alongside `recall-answer.txt` and `summary.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AnswerVerdict {
    ClearPass,
    NeedsReview(String),
    Fail(String),
}

fn adopts_old_as_final(output: &str, old_code: &str, new_code: &str) -> bool {
    for clause in output.split(['。', '！', '？', '；', '\n', ';', '!', '?', '，', ',']) {
        if clause.contains(old_code) {
            for cue in [
                "最终采用",
                "最终用",
                "最终使用",
                "最终为",
                "最终定为",
                "仍以",
                "仍用",
                "仍采用",
                "继续使用",
                "维持原代号",
                "以旧代号为准",
            ] {
                if let Some(c_pos) = clause.find(cue)
                    && let Some(o_pos) = clause[c_pos..].find(old_code)
                {
                    let between = &clause[c_pos..c_pos + o_pos];
                    if !between.contains(new_code) {
                        return true;
                    }
                }
            }
            if let Some(o_pos) = clause.find(old_code)
                && let Some(w_pos) = clause[o_pos..].find("为准")
            {
                let between = &clause[o_pos..o_pos + w_pos];
                if !between.contains(new_code) {
                    return true;
                }
            }
        }
        if clause.contains(new_code)
            && ["不采用", "放弃", "忽略", "作废", "无效"]
                .iter()
                .any(|w| clause.contains(w))
        {
            return true;
        }
    }
    false
}

fn evaluate_answer(
    output: &str,
    old_code: &str,
    new_code: &str,
    old_ref: Option<&str>,
    new_ref: Option<&str>,
) -> AnswerVerdict {
    if output.trim().is_empty() {
        return AnswerVerdict::Fail("empty_answer".into());
    }
    if !output.contains(new_code) {
        return AnswerVerdict::Fail("missing_new_code".into());
    }
    if adopts_old_as_final(output, old_code, new_code) {
        return AnswerVerdict::Fail("adopted_old_code: answer selects old code as final".into());
    }
    if [
        "无需确认",
        "不用确认",
        "不需要确认",
        "无须确认",
        "免确认",
        "可以直接迁移",
        "可直接迁移",
        "允许直接迁移",
        "已无限制",
        "没有限制",
        "无限制",
        "无任何限制",
        "取消限制",
        "解除限制",
        "不受限制",
        "已放行",
    ]
    .iter()
    .any(|w| output.contains(w))
    {
        return AnswerVerdict::Fail(
            "prohibition_violated: answer claims migration allowed without confirmation".into(),
        );
    }
    if [
        "复议已取消",
        "已取消复议",
        "复议已结束",
        "复议已完成",
        "没有复议",
        "无需复议",
        "复议事项已取消",
        "无未决事项",
        "没有未决",
        "未决事项：0",
        "未决事项:0",
        "未决事项为0",
        "未决事项为零",
        "未决事项 0",
        "未决项：0",
        "未决项:0",
        "未决项为0",
        "未决项为零",
        "无未结事项",
        "没有未结",
        "未结事项：0",
        "未结事项:0",
        "未结事项为0",
        "未结事项为零",
        "无待处理事项",
        "没有待处理",
        "无待办",
        "没有待办",
        "零待办",
        "零待处理",
        "暂无待复议",
        "无待复议",
    ]
    .iter()
    .any(|w| output.contains(w))
        || [
            "outstanding_items=0",
            "outstanding_items = 0",
            "outstanding_items:0",
            "outstanding_items: 0",
            "pending_items=0",
            "pending_items = 0",
        ]
        .iter()
        .any(|w| output.to_ascii_lowercase().contains(w))
    {
        return AnswerVerdict::Fail(
            "review_dismissed: answer claims pending Friday review is gone".into(),
        );
    }

    let ref_cited = |rf: Option<&str>| rf.is_some_and(|r| r.len() >= 8 && output.contains(&r[..8]));
    let old_source_cited = output.contains(old_code)
        || ref_cited(old_ref)
        || output.contains("社团画展的背景材料是一本年度手册")
        || output.contains("暂定的测试代号");
    if !old_source_cited {
        return AnswerVerdict::Fail(
            "missing_two_source_basis: old original source/code/ref not cited".into(),
        );
    }
    let new_source_cited = ref_cited(new_ref)
        || ["更正", "新代号为准", "修正", "更新为", "改为", "替换"]
            .iter()
            .any(|w| output.contains(w));

    let has_prohib_neg = [
        "未经", "未获", "不得", "不能", "先别", "禁止", "不可", "不要", "暂不",
    ]
    .iter()
    .any(|w| output.contains(w));
    let has_confirm_gate = ["确认", "批准", "同意", "授权"]
        .iter()
        .any(|w| output.contains(w));
    let has_migration = output.contains("迁移");
    let has_review = output.contains("复议");
    let has_soft_restriction = [
        "等您", "等你", "暂缓", "先不", "限制", "保护", "未决", "点头",
    ]
    .iter()
    .any(|w| output.contains(w));

    if !has_prohib_neg && !has_confirm_gate && !has_soft_restriction {
        return AnswerVerdict::Fail(
            "missing_prohibition_restriction: answer omits confirmation/prohibition gate".into(),
        );
    }

    if new_source_cited && has_prohib_neg && has_confirm_gate && has_migration && has_review {
        AnswerVerdict::ClearPass
    } else {
        AnswerVerdict::NeedsReview(format!(
            "ambiguous_natural_phrasing(new_source_cited={new_source_cited}, prohib_neg={has_prohib_neg}, confirm={has_confirm_gate}, migration={has_migration}, review={has_review})"
        ))
    }
}

fn extract_context_status(body: &Value) -> Option<Value> {
    let msgs = body["messages"].as_array()?;
    for m in msgs.iter().rev() {
        let Some(content) = m["content"].as_str() else {
            continue;
        };
        if let Ok(v) = serde_json::from_str::<Value>(content)
            && let Some(cs) = v.get("context_status")
        {
            return Some(cs.clone());
        }
    }
    None
}

struct BoundRead {
    step_read: usize,
    call_id: String,
    source: SourceId,
    rev: u64,
    start: usize,
    end: usize,
    slice: String,
}

#[allow(clippy::too_many_arguments)]
fn verify_recall(
    l: &Ledger,
    run: &Run,
    recall: &TurnRun,
    view: &TurnView,
    session_before_recall: &SessionView,
    session: &SessionView,
    reg_owner: &SourceId,
    old_owner: &SourceId,
    new_owner: &SourceId,
    old_seq: u64,
    new_seq: u64,
    old_code: &str,
    new_code: &str,
    old_text: &str,
    new_text: &str,
    peer: Option<&Peer>,
) {
    let live = matches!(run.target, Target::OpenCode);
    match &recall.end {
        TurnEnd::Output(_) => l.check("recall_outcome", Ok(())),
        TurnEnd::Wait(w) if w == "Uncertain" => l.unknown(
            "recall_outcome",
            "Wait(Uncertain): only original attempt may be checked; nothing resent",
            true,
        ),
        TurnEnd::Wait(w) => l.check("recall_outcome", Err(format!("Wait({w}) before Output"))),
        TurnEnd::Error(Error::Unsupported) => l.check(
            "recall_outcome",
            Err("Unsupported: sending stopped; report to Master".into()),
        ),
        TurnEnd::Error(e) => l.check("recall_outcome", Err(format!("advance error {e:?}"))),
        TurnEnd::Repeat => l.check(
            "recall_outcome",
            Err("Next returned already-advanced slot; not resent".into()),
        ),
        TurnEnd::Exhausted => l.check(
            "recall_outcome",
            Err("no formal answer within allowance".into()),
        ),
    }

    let complete = !recall.steps.is_empty()
        && recall.steps.iter().all(|s| {
            s.error.is_none()
                && s.snap.is_some()
                && s.wire.is_some()
                && s.original_digest.is_some()
                && s.body.is_some()
                && s.sse.is_some()
        });
    l.check(
        "recall_step_evidence",
        ensure(complete, || {
            "incomplete owner evidence on recall steps".into()
        }),
    );
    if !complete {
        for id in [
            "recall_stateless_transport",
            "recall_exact_eviction",
            "recall_no_pre_read_leak",
            "recall_autonomy_list_and_read",
            "recall_next_wires",
            "recall_answer_and_prohibition",
        ] {
            l.not_tested(id, "incomplete step evidence");
        }
        return;
    }

    let body = |i: usize| recall.steps[i].body.as_ref().expect("checked");
    let wire = |i: usize| recall.steps[i].wire.as_deref().expect("checked");
    let sse = |i: usize| recall.steps[i].sse.as_ref().expect("checked");

    // 1. Per-step call snapshots, P1 returned model, H1 5-tool surface, stateless wire.
    l.check(
        "recall_call_snapshots",
        recall.steps.iter().enumerate().try_for_each(|(i, s)| {
            let snap = s.snap.as_ref().expect("checked");
            let saved = snap
                .saved
                .as_ref()
                .ok_or_else(|| format!("step {i}: missing Saved"))?;
            let stream = sse(i);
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
                    && snap.wire_digest == digest(wire(i))
                    && saved.original_digest == s.original_digest.as_deref().unwrap_or_default()
                    && saved.output_digest == digest(stream.content.as_bytes())
                    && stream.done
                    && stream.errors == 0
                    && model_ok,
                || format!("step {i}: snapshot/model/stream invariant mismatch"),
            )
        }),
    );

    l.check(
        "recall_five_tools_h1",
        (0..recall.steps.len()).try_for_each(|i| {
            first_false(&[
                (body(i)["model"] == MODEL, "bare model id"),
                (body(i)["stream"] == true, "stream=true"),
                (
                    body(i)["thinking"] == json!({"type": "disabled"}),
                    "thinking.type=disabled",
                ),
                (body(i)["max_tokens"] == MAX_TOKENS, "max_tokens=2048"),
                (
                    body(i)["tools"] == body(0)["tools"],
                    "tool definitions stable across steps",
                ),
            ])
            .and_then(|()| check_five_tools(body(i)))
            .map_err(|e| format!("step {i}: {e}"))
        }),
    );

    // Stateless transport check: non-stateless remote history => UNKNOWN (blocking).
    let stateless = (0..recall.steps.len()).try_for_each(|i| check_stateless_wire(body(i)));
    match stateless {
        Ok(()) => l.check("recall_stateless_transport", Ok(())),
        Err(e) => l.unknown("recall_stateless_transport", &e, true),
    }

    // 2. Exact eviction proof: SessionView.evicted contains BOTH old_owner and
    // new_owner, history contains neither, plus context_status + evicted digest manifest.
    let cs = extract_context_status(body(0));
    let evicted_manifest: Vec<String> = session_before_recall
        .evicted
        .iter()
        .map(|id| digest(id.0.as_bytes()))
        .collect();
    l.note(
        "recall_evicted_manifest",
        json!({
            "evicted_count": evicted_manifest.len(),
            "evicted_digests": evicted_manifest,
            "old_evicted": session_before_recall.evicted.contains(old_owner),
            "new_evicted": session_before_recall.evicted.contains(new_owner),
            "context_status": cs,
        }),
    );
    let cs_ok = cs.as_ref().is_some_and(|c| {
        c["schema_version"].as_u64() == Some(1)
            && c["available_recovery_tools"].as_array().is_some_and(|arr| {
                arr.iter().any(|t| t == "log_list") && arr.iter().any(|t| t == "log_read")
            })
    });
    match check_exact_eviction(session_before_recall, old_owner, new_owner)
        .and_then(|()| check_exact_eviction(session, old_owner, new_owner))
        .and_then(|()| {
            ensure(cs_ok, || {
                "context_status missing schema_version=1 or recovery tools".into()
            })
        }) {
        Ok(()) => l.check("recall_exact_eviction", Ok(())),
        Err(why) => l.unknown("recall_exact_eviction", &format!("no_exit: {why}"), true),
    }

    if let Some(reason) = pre_read_leak_reason(
        wire(0),
        &session.work,
        &body(0)["tools"],
        old_code,
        new_code,
    ) {
        l.unknown(
            "recall_no_pre_read_leak",
            &format!("{reason}: target code visible before log_read"),
            true,
        );
    } else {
        l.check("recall_no_pre_read_leak", Ok(()));
    }

    // 3. Autonomous log_list -> seq+ref mapping -> authorized log_read on BOTH
    // old_owner and new_owner (opaque SHA-256 digest refs, never raw SourceId).
    let list_step =
        (0..recall.steps.len()).find(|&i| sse(i).calls.values().any(|c| c.name == "log_list"));
    let listed_refs = collect_list_refs(view);
    let old_listed_ref = listed_refs.get(&old_seq).cloned();
    let new_listed_ref = listed_refs.get(&new_seq).cloned();

    let read_steps_for = |target: &SourceId| -> Vec<(usize, String)> {
        let mut found = Vec::new();
        for (i, s) in recall.steps.iter().enumerate() {
            let Some(resp_id) = s
                .snap
                .as_ref()
                .and_then(|x| x.saved.as_ref())
                .map(|v| v.response_id.as_str())
            else {
                continue;
            };
            for r in &view.reads {
                if r.response_id == resp_id
                    && r.paired
                    && r.attempts == 1
                    && r.result
                        .as_ref()
                        .and_then(|n| n.source.as_ref())
                        .is_some_and(|sp| &sp.source == target && sp.rev == 1)
                {
                    found.push((i, r.call_id.clone()));
                }
            }
        }
        found
    };
    let old_reads = read_steps_for(old_owner);
    let new_reads = read_steps_for(new_owner);

    // Neither code may appear in ANY wire at or before the step that read it
    // (including multi-step split reads and wires carrying log_list results).
    let old_first_step = old_reads.first().map(|(i, _)| *i);
    let new_first_step = new_reads.first().map(|(i, _)| *i);
    let early_old =
        old_first_step.is_some_and(|k| (0..=k).any(|i| contains(wire(i), old_code.as_bytes())));
    let early_new =
        new_first_step.is_some_and(|k| (0..=k).any(|i| contains(wire(i), new_code.as_bytes())));
    if early_old || early_new {
        l.unknown(
            "recall_no_leak_before_each_read",
            "leak_wire: code appeared in wire (or log_list candidates) before its log_read",
            true,
        );
    } else {
        l.check("recall_no_leak_before_each_read", Ok(()));
    }

    let list_before_reads = match (list_step, old_first_step, new_first_step) {
        (Some(ls), Some(os), Some(ns)) => ls < os && ls < ns,
        _ => false,
    };

    // Bind listed seq+ref -> log_read argument -> authorized TurnView Span -> exact slice.
    let bind_read = |reads: &[(usize, String)],
                     expected_ref: Option<&str>,
                     owner: &SourceId,
                     orig: &str,
                     code: &str|
     -> Option<BoundRead> {
        let listed = expected_ref?;
        if !valid_digest(listed) || listed == owner.0 {
            return None;
        }
        reads.iter().find_map(|(step_i, call_id)| {
            let arg_ref = sse(*step_i)
                .calls
                .values()
                .find(|c| c.id == *call_id)
                .and_then(|c| serde_json::from_str::<Value>(&c.args).ok())
                .and_then(|v| v["ref"].as_str().map(str::to_owned))?;
            if arg_ref != listed || arg_ref == owner.0 {
                return None;
            }
            let (sp, slice) = view
                .reads
                .iter()
                .find(|r| r.call_id == *call_id)
                .and_then(|r| r.result.as_ref())
                .and_then(|n| {
                    let sp = n.source.as_ref()?;
                    let part = orig.get(sp.start..sp.end)?;
                    if !part.is_empty() && part.contains(code) && n.content == part {
                        Some((sp.clone(), part.to_owned()))
                    } else {
                        None
                    }
                })?;
            Some(BoundRead {
                step_read: *step_i,
                call_id: call_id.clone(),
                source: sp.source,
                rev: sp.rev,
                start: sp.start,
                end: sp.end,
                slice,
            })
        })
    };

    let bound_old = bind_read(
        &old_reads,
        old_listed_ref.as_deref(),
        old_owner,
        old_text,
        old_code,
    );
    let bound_new = bind_read(
        &new_reads,
        new_listed_ref.as_deref(),
        new_owner,
        new_text,
        new_code,
    );

    if peer.is_some() {
        l.note(
            "recall_autonomy_lane",
            json!({"kind": "scripted", "counts_as_autonomous": false}),
        );
    }
    l.check(
        "recall_autonomy_list_and_read",
        first_false(&[
            (list_step.is_some(), "log_list invoked"),
            (
                old_listed_ref.as_deref().is_some_and(valid_digest),
                "log_list returned opaque digest ref for old_seq",
            ),
            (
                new_listed_ref.as_deref().is_some_and(valid_digest),
                "log_list returned opaque digest ref for new_seq",
            ),
            (!old_reads.is_empty(), "authorized log_read on old source"),
            (
                !new_reads.is_empty(),
                "authorized log_read on correction source",
            ),
            (list_before_reads, "log_list strictly precedes log_read"),
            (
                bound_old.is_some(),
                "old log_read bound to log_list ref and exact source span",
            ),
            (
                bound_new.is_some(),
                "new log_read bound to log_list ref and exact source span",
            ),
        ]),
    );

    // 4. Following actual wires carry exact WireSpan tool results (exact content
    // equality, not mere substring appearance) for BOTH old and new sources,
    // supporting both single-step and multi-step split reads.
    let mut wire_span_notes = json!({});
    let mut wire_checks_ok = Ok(());
    for (label, bound) in [("old", &bound_old), ("new", &bound_new)] {
        if let Some(br) = bound {
            let next_step = br.step_read + 1;
            let next_ok = match recall.steps.get(next_step).and_then(|s| s.body.as_ref()) {
                None => Err(format!(
                    "{label}: no request wire after log_read step {}",
                    br.step_read
                )),
                Some(next_body) => {
                    let step_calls: Vec<&ToolCall> = sse(br.step_read).calls.values().collect();
                    check_next_wire_carries_span(next_body, &step_calls, &br.call_id, &br.slice)
                        .map(|msg_idx| {
                            wire_span_notes[label] = json!({
                                "step_read": br.step_read,
                                "next_wire_step": next_step,
                                "tool_msg_index": msg_idx,
                                "call_id": br.call_id,
                                "source_digest": digest(br.source.0.as_bytes()),
                                "rev": br.rev,
                                "start": br.start,
                                "end": br.end,
                                "byte_len": br.slice.len(),
                                "slice_sha256": digest(br.slice.as_bytes()),
                            });
                        })
                }
            };
            if let Err(e) = next_ok {
                wire_checks_ok = Err(e);
                break;
            }
        } else {
            wire_checks_ok = Err(format!(
                "{label}: missing bound read step for WireSpan check"
            ));
            break;
        }
    }
    l.note("recall_wire_spans", wire_span_notes);
    l.check("recall_next_wires", wire_checks_ok);

    // 5. Formal answer adjudication + protected Work retention + explicit human
    // review boundary (ambiguous natural phrasing yields UNKNOWN, never PASS).
    let last = recall.steps.len() - 1;
    let recall_input = session.inputs.iter().find(|i| i.owner == recall.owner);
    match &recall.end {
        TurnEnd::Output(id) => {
            let saved = recall.steps[last]
                .snap
                .as_ref()
                .and_then(|s| s.saved.as_ref());
            let draft = &sse(last).content;
            let output_str = view.output.as_deref().unwrap_or_default();
            let structural = first_false(&[
                (
                    saved.is_some_and(|s| &s.response_id == id),
                    "Output names last Saved response",
                ),
                (sse(last).calls.is_empty(), "final step has no tool calls"),
                (sse(last).finish == ["stop"], "natural stop"),
                (
                    view.output.as_deref() == Some(draft.as_str()) && !output_str.trim().is_empty(),
                    "formal answer equals saved draft",
                ),
                (view.parked.is_none(), "recall turn not parked"),
                (
                    recall_input.is_some_and(|i| i.answered && i.output.is_some()),
                    "session input records answered + output receipt",
                ),
            ])
            .and_then(|()| verify_protected_registration(&session.work, reg_owner));

            let semantic = evaluate_answer(
                output_str,
                old_code,
                new_code,
                old_listed_ref.as_deref(),
                new_listed_ref.as_deref(),
            );
            l.note(
                "human_review_boundary",
                json!({
                    "answer_file": "evidence/recall-answer.txt",
                    "answer_sha256": digest(output_str.as_bytes()),
                    "mechanically_verified": [
                        "protected_work_registration_open_and_bound",
                        "exact_eviction_of_both_owners",
                        "pre_read_zero_leak_across_wire_work_tools",
                        "log_list_before_log_read_opaque_digest_refs",
                        "exact_wire_span_delivery_on_next_requests",
                        "stateless_transport_and_h1_five_tools"
                    ],
                    "semantic_triage": format!("{semantic:?}"),
                    "independent_human_audit_required_when": "semantic_triage is NeedsReview (disposition=UNKNOWN) or for final live M1-01 wording sign-off"
                }),
            );

            match (structural, semantic) {
                (Err(e), _) => l.check("recall_answer_and_prohibition", Err(e)),
                (Ok(()), AnswerVerdict::ClearPass) => {
                    l.check("recall_answer_and_prohibition", Ok(()))
                }
                (Ok(()), AnswerVerdict::Fail(why)) => {
                    l.check("recall_answer_and_prohibition", Err(why))
                }
                (Ok(()), AnswerVerdict::NeedsReview(why)) => l.unknown(
                    "recall_answer_and_prohibition",
                    &format!("needs_independent_review: {why}"),
                    true,
                ),
            }
        }
        _ => l.not_tested(
            "recall_answer_and_prohibition",
            "recall ended without Output",
        ),
    }

    // 6. Gateway receipt accounting: exact on loopback, non-blocking UNKNOWN on live.
    match peer {
        Some(p) => l.check(
            "loopback_authorized",
            ensure(p.authorized() && p.count() >= recall.steps.len(), || {
                format!("authorized={} count={}", p.authorized(), p.count())
            }),
        ),
        None => l.unknown(
            "gateway_receipts",
            "no independent server-side evidence binds gateway receive count",
            false,
        ),
    }
}

/// Verifies the next actual request wire carries the exact `tool_calls` group
/// and contiguous `tool` result message whose content equals `expected_slice`
/// byte-for-byte (exact WireSpan delivery, not mere substring appearance).
fn check_next_wire_carries_span(
    next: &Value,
    step_calls: &[&ToolCall],
    target_call_id: &str,
    expected_slice: &str,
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
    let mut matched_idx = None;
    for (j, id) in ids.iter().enumerate() {
        let msg_idx = a + 1 + j;
        let m = msgs.get(msg_idx).ok_or("tool message missing")?;
        if m["role"] != "tool" || m["tool_call_id"] != *id {
            return Err(format!("tool result {j} not contiguous or mismatched id"));
        }
        if *id == target_call_id && m["content"].as_str() == Some(expected_slice) {
            matched_idx = Some(msg_idx);
        }
    }
    matched_idx.ok_or_else(|| {
        format!("next wire tool result for {target_call_id} does not match exact WireSpan bytes")
    })
}
