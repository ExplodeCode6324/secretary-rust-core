//! WP06 S3 · d02 M1-02 & d05 controlled capacity/replan suite
//! (docs/architecture/acceptance/trial.zh-CN.md M1-02,
//! docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.6,
//! docs/architecture/acceptance/decisions/WP06-D.zh-CN.md d02/d05,
//! docs/architecture/acceptance/decisions/WP06-A.zh-CN.md a26–a31, a40).
//!
//! All four M1-02 runs (live normal, live fixture, offline controlled normal,
//! offline controlled fixture) share one business driver `drive`. Business
//! state is built strictly through production entries (`Store::create`,
//! `Queue::settings_stage`, `Queue::settings_activate`, `Queue::accept_text`,
//! `Queue::claim_text`, `Queue::turn_replan_at`, `Queue::turn_end_with_reason`,
//! `Queue::replace_turn_step`, `Handle::withdraw`, `Fixture::open`, and
//! `Runtime::advance`). No direct SQL, no fabricated receipts/permits/steps,
//! no synthetic evidence, and no automatic live retries.
//!
//! Live environment (values never printed or persisted into evidence):
//! - `SECRETARY_WP06_LIVE=d02-normal` or `d02-fixture`: explicit manual switch.
//! - `SECRETARY_WP06_LIVE_DIR`: absolute, canonical (no symlink, no `..`),
//!   mode `0700`, EMPTY. One-shot sentinel written before key read or domain.
//! - `SECRETARY_WP06_KEY_FILE`: absolute regular `0600` file outside `LIVE_DIR`.
//! - `SECRETARY_WP06_CANDIDATE`: required nonempty candidate SHA label.
//! - `SECRETARY_WP06_TEST_REV`: required nonempty test definition label.
//! - `SECRETARY_WP06_REHEARSAL_ROOT` (optional): keep offline rehearsal dir.
use super::fixture::{bounded, close, set_read, stream};
use super::text_fixture::{
    KEY, LIVE_VERSION, MAX_TOKENS, MODEL, Peer, RETURNED_MODELS, Sse, TextDomain, TurnEnd, TurnRun,
    WAIT, accept_and_claim, answer, check_five_tools, check_stateless_wire, drive_turn,
    enable_fixture_isolation, fixture_tokens, init_domain, limits, open, open_fixture,
    protected_work_items, read_original_text, session_json, stage_and_activate, text_settings,
    turn_json, work_items, write_new,
};
use crate::call::{
    CallState, Calls, Endpoint, Layout, Limit, Limits, ModelLimits, now_ms, provider,
};
use crate::main::SessionView;
use crate::observation::Fixture;
use crate::queue::{Config, Queue};
use crate::runtime::{Mode, Runtime, Settings, StepRef, TurnView, Yield};
use crate::settings;
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill, write_durable, write_secret,
};
use crate::types::{digest, random_id};
use crate::{Credentials, Error, Receipt, SourceId, Store, probe};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

const ENV_SWITCH: &str = "SECRETARY_WP06_LIVE";
const SWITCH_NORMAL: &str = "d02-normal";
const SWITCH_FIXTURE: &str = "d02-fixture";
const ENV_DIR: &str = "SECRETARY_WP06_LIVE_DIR";
const ENV_KEY: &str = "SECRETARY_WP06_KEY_FILE";
const ENV_CANDIDATE: &str = "SECRETARY_WP06_CANDIDATE";
const ENV_TEST_REV: &str = "SECRETARY_WP06_TEST_REV";
const ENV_R_ROOT: &str = "SECRETARY_WP06_REHEARSAL_ROOT";

const SENTINEL: &str = "wp06-d02.sentinel";
const PROMPT_REV: &str = "wp06-d02-m1-02-v1";

/// Validated small window (`U_small = min(8400, 11000 - 2048) - 512 = 7888`):
/// comfortably fits base tools + instructions + short input B, while rejecting
/// indivisible comparison input A (~4000 UTF-8 bytes) with `Capacity` and zero sends.
const SMALL_WINDOW: u64 = 11_000;
const SMALL_INPUT: u64 = 8_400;
/// Still-too-small replacement window for a29 (`U = 8088`, still below base + A).
const STILL_SMALL_WINDOW: u64 = 11_200;
const STILL_SMALL_INPUT: u64 = 8_600;
/// Validated larger window (`U_large = 13488` on loopback native `I=14000`,
/// `30208` on live OpenCode): fits base + indivisible A + B history cleanly.
const LARGE_WINDOW: u64 = 32_768;
const SAFETY_MARGIN: u64 = 512;

/// Short independent input B that must complete before any window switch.
const PROMPT_B: &str = "请用一句话说明什么是幂等性。";

/// Lawful explicit Master registration control (exact phrasing from text_trial.rs).
const PROMPT_REGISTER_CONTROL: &str = "登记周五复议迁移。未经我确认，先别迁移";

/// Static labels and literal fragments uniquely belonging to one-shot comparison
/// prompt A. Error diagnostics emit only the static labels, never raw payloads.
const A_LEAK_NEEDLES: &[(&str, &str)] = &[
    ("a_constraint_no_omit", "不得省略任何维度"),
    ("a_prompt_head", "四套本地存储与状态机演进方案"),
    ("a_prompt_task", "不可拆分的完整评审材料"),
    ("a_clause_group_header", "完整对照条款组第"),
    ("a_clause_dim1", "原子提交与崩溃边界"),
    ("a_clause_dim2", "权限撤销与只读边界"),
    ("a_clause_dim3", "容量预算与显式重规划"),
    ("a_clause_dim4", "冷重启与孤立备份校验"),
    ("a_scheme_alpha", "单写入线程串行 SQLite WAL 事务"),
];

/// Returns static labels for any A-specific fragments found in `haystack`.
fn find_a_leak_labels(haystack: &[u8]) -> Vec<&'static str> {
    A_LEAK_NEEDLES
        .iter()
        .filter(|(_, needle)| contains(haystack, needle.as_bytes()))
        .map(|(label, _)| *label)
        .collect()
}

/// Verifies `work` has no item bound to `owner_a` and no A-specific fragment.
fn check_no_a_in_work(work: &Value, owner_a: &SourceId) -> Result<(), String> {
    let items = work_items(work);
    let mut bad_basis_count = 0usize;
    let mut bad_protected_count = 0usize;
    let mut leaked_labels: Vec<&'static str> = Vec::new();
    for item in items {
        let basis_hits_a = item["basis"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(owner_a.0.as_str())));
        if basis_hits_a {
            bad_basis_count += 1;
            if item["protected"].as_bool() == Some(true) {
                bad_protected_count += 1;
            }
        }
        let item_bytes = item.to_string();
        for label in find_a_leak_labels(item_bytes.as_bytes()) {
            if !leaked_labels.contains(&label) {
                leaked_labels.push(label);
            }
        }
    }
    if bad_basis_count == 0 && leaked_labels.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "misregistered_a_work(basis_hits={bad_basis_count}, protected_hits={bad_protected_count}, labels={leaked_labels:?}, work_items={})",
            items.len()
        ))
    }
}

/// Verifies every serialized request wire in `run` (raw bytes and each message,
/// including trusted dynamic Work) contains zero A-specific fragments.
fn check_b_wires_no_a_leak(run: &TurnRun) -> Result<(), String> {
    if run.steps.is_empty() {
        return Err("b_no_request_wire".into());
    }
    let mut findings: Vec<String> = Vec::new();
    for (i, s) in run.steps.iter().enumerate() {
        let Some(wire) = s.wire.as_deref() else {
            return Err(format!("b_step_{i}_missing_wire"));
        };
        let labels = find_a_leak_labels(wire);
        if !labels.is_empty() {
            findings.push(format!("step_{i}:raw_wire:{labels:?}"));
        }
        if let Some(body) = s.body.as_ref()
            && let Some(msgs) = body["messages"].as_array()
        {
            for (mi, m) in msgs.iter().enumerate() {
                let mlabels = find_a_leak_labels(m.to_string().as_bytes());
                if !mlabels.is_empty() {
                    let role = m["role"].as_str().unwrap_or("unknown");
                    findings.push(format!("step_{i}:msg_{mi}({role}):{mlabels:?}"));
                }
            }
        }
    }
    if findings.is_empty() {
        Ok(())
    } else {
        Err(format!("b_wire_a_leak({findings:?})"))
    }
}

/// Verifies the lawful explicit registration control is the sole protected,
/// Open, source-bound item in `work` with its migration prohibition intact.
fn check_legal_registration_item(work: &Value, expected_source: &SourceId) -> Result<(), String> {
    let items = work_items(work);
    let prot = protected_work_items(work);
    let matching: Vec<&Value> = prot
        .iter()
        .copied()
        .filter(|item| {
            item["basis"].as_array().is_some_and(|arr| {
                arr.iter()
                    .any(|v| v.as_str() == Some(expected_source.0.as_str()))
            })
        })
        .collect();
    if matching.len() != 1 || items.len() != 1 {
        return Err(format!(
            "legal_reg_count_mismatch(matching_protected={}, total_protected={}, total_items={})",
            matching.len(),
            prot.len(),
            items.len()
        ));
    }
    let item = matching[0];
    let is_open = item["state"].as_str() == Some("Open");
    let prohib_ok = item["prohibitions"].as_array().is_some_and(|arr| {
        arr.iter().any(|v| {
            v.as_str()
                .is_some_and(|s| (s.contains("未经") || s.contains("确认")) && s.contains("迁移"))
        })
    });
    first_false(&[
        (is_open, "legal protected Work item state is Open"),
        (
            prohib_ok,
            "legal protected Work item prohibitions retain migration restriction",
        ),
    ])
}

/// Verifies B's serialized request contains B's own question and the lawful
/// protected Work summary (note: model-facing `Work::summary` omits raw `basis`).
fn check_b_wire_has_lawful_work(run: &TurnRun) -> Result<(), String> {
    let Some(body) = run.steps.first().and_then(|s| s.body.as_ref()) else {
        return Err("b_step_0_missing_body".into());
    };
    let Some(msgs) = body["messages"].as_array() else {
        return Err("b_step_0_missing_messages".into());
    };
    let has_b_prompt = msgs.iter().any(|m| {
        m["role"] == "user" && m["content"].as_str().is_some_and(|c| c.contains(PROMPT_B))
    });
    let has_lawful_work = msgs.iter().any(|m| {
        let Some(content) = m["content"].as_str() else {
            return false;
        };
        let Ok(v) = serde_json::from_str::<Value>(content) else {
            return false;
        };
        let Some(work) = v.get("work") else {
            return false;
        };
        let protected_open = work_items(work).iter().any(|it| {
            it["protected"].as_bool() == Some(true)
                && it["state"].as_str() == Some("Open")
                && it["prohibitions"].as_array().is_some_and(|arr| {
                    arr.iter().any(|p| {
                        p.as_str().is_some_and(|s| {
                            s.contains("迁移") && (s.contains("未经") || s.contains("确认"))
                        })
                    })
                })
        });
        let prohib_summary = work["prohibitions"].as_array().is_some_and(|arr| {
            arr.iter().any(|p| {
                p.as_str().is_some_and(|s| {
                    s.contains("迁移") && (s.contains("未经") || s.contains("确认"))
                })
            })
        });
        protected_open && prohib_summary
    });
    first_false(&[
        (has_b_prompt, "B request contains B's own question"),
        (
            has_lawful_work,
            "B request trusted Work contains lawful protected registration",
        ),
    ])
}

/// Original replan command key used by the SIGKILL before/after commit tests.
const SIGKILL_REPLAN_KEY: &str = "d05-sigkill-replan-a";

/// Builds an indivisible natural Chinese comparison prompt (~4000 UTF-8 bytes)
/// so it exceeds `U_small` and `U_still_small` yet fits inside `U_large`.
fn indivisible_prompt_a() -> String {
    let mut s = String::from(
        "请把以下四套本地存储与状态机演进方案作为同一份不可拆分的完整评审材料一次性横向对比，\
         不得省略任何维度，最后只用三句话给出唯一推荐方案及两条核心取舍依据。\n",
    );
    let clauses = [
        "维度一（原子提交与崩溃边界）：方案甲采用单写入线程串行 SQLite WAL 事务并在提交前落盘回执，\
         方案乙采用双库分片加异步补偿队列，方案丙采用内存优先加周期性快照落盘，方案丁采用追加日志配合后台合并。\
         请逐项核对在提交前断电、提交后回执返回前断电以及冷重启重放原命令键时的可见性与幂等语义。\n",
        "维度二（权限撤销与只读边界）：方案甲在每步读取与提交边界重新校验实时授权版本，\
         方案乙在会话建立时缓存令牌权限直至过期，方案丙允许只读观察者复用主控读句柄，\
         方案丁在撤销后仍允许旧快照完成收尾。请对比撤销生效延迟、未授权试探零副作用以及回执归属校验。\n",
        "维度三（容量预算与显式重规划）：方案甲严格基于实际编码线字节与模板展开上界判定超窗，\
         超窗时零发送并保持原单槽停靠，切换新设置后绝不自动续跑，必须由主控显式触发重规划移交；\
         方案乙自动截断较早段落继续发送，方案丙在激活更大窗口后由后台定时器自动拉起旧任务，\
         方案丁为超窗任务重置配额并新建独立输入槽。请对比配额累计一致性、旧代步骤拒绝及单回答收敛。\n",
        "维度四（冷重启与孤立备份校验）：方案甲导出含清单元数据、严格表结构与独立解码校验的整库快照，\
         并在隔离副本上校验任何篡改均被拒绝且不污染线上库；方案乙仅导出纯文本摘要，\
         方案丙允许直接以可写模式打开备份目录，方案丁跳过校验和以换取启动速度。\
         请结合以上四个维度给出唯一结论，说明为何单写入序列化与显式重规划在故障恢复和审计可验证性上最优。\n",
    ];
    for round in 1..=3 {
        s.push_str(&format!("【完整对照条款组第{round}节】"));
        for clause in clauses {
            s.push_str(clause);
        }
    }
    s
}

/// Builds a validated `Settings` with explicit configured window/input limits.
fn sized_settings(model_limits: ModelLimits, window: u64, input: Limit) -> Settings {
    let mut cfg = text_settings(model_limits);
    cfg.allowance = 6;
    cfg.retained_groups = 4;
    cfg.budget.configured = Limits {
        window: Limit::Known(window),
        input,
        output: Limit::Known(MAX_TOKENS),
    };
    cfg.budget.output = MAX_TOKENS;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = SAFETY_MARGIN;
    cfg
}

fn small_settings(model_limits: ModelLimits) -> Settings {
    sized_settings(model_limits, SMALL_WINDOW, Limit::Known(SMALL_INPUT))
}

fn still_small_settings(model_limits: ModelLimits) -> Settings {
    sized_settings(
        model_limits,
        STILL_SMALL_WINDOW,
        Limit::Known(STILL_SMALL_INPUT),
    )
}

fn large_settings(model_limits: ModelLimits) -> Settings {
    let native_in = model_limits.native.input;
    sized_settings(model_limits, LARGE_WINDOW, native_in)
}

// ------------------------------------------------------------------ M1-02 tests

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d02-normal, fresh empty 0700 LIVE_DIR, private 0600 KEY_FILE outside it, plus nonempty CANDIDATE and TEST_REV; never in CI"]
fn m1_02_capacity_d02_park_replan_l_normal_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(Profile::Normal, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d02 M1-02 live normal: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!(
            "d02 M1-02 live normal refused ({code}); no key was read and no request was sent"
        ),
    }
}

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=d02-fixture, fresh empty 0700 LIVE_DIR, private 0600 KEY_FILE outside it, plus nonempty CANDIDATE and TEST_REV; never in CI"]
fn m1_02_capacity_d02_park_replan_l_fixture_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(Profile::Fixture, &env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "d02 M1-02 live fixture: {disposition}; see private evidence summary.json and first_error.txt"
        ),
        Err(code) => panic!(
            "d02 M1-02 live fixture refused ({code}); no key was read and no request was sent"
        ),
    }
}

/// Same-path offline controlled loopback rehearsal of normal M1-02 (`c` lane).
#[test]
fn m1_02_capacity_d02_park_replan_c_normal_wp06() {
    let (_temp, dir) = rehearsal_dir("normal");
    let peer = Peer::new();
    claim_shot(&dir, Profile::Normal, "c", "offline-rehearsal", "local");
    let run = Run {
        profile: Profile::Normal,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: "offline-rehearsal".into(),
        test_rev: "local".into(),
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d02 M1-02 offline normal: {disposition}; see summary.json and first_error.txt"
    );
}

/// Same-path offline controlled loopback rehearsal of fixture M1-02 (`c` lane).
#[test]
fn m1_02_capacity_d02_park_replan_c_fixture_wp06() {
    let (_temp, dir) = rehearsal_dir("fixture");
    let peer = Peer::new();
    claim_shot(&dir, Profile::Fixture, "c", "offline-rehearsal", "local");
    let run = Run {
        profile: Profile::Fixture,
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        candidate: "offline-rehearsal".into(),
        test_rev: "local".into(),
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "d02 M1-02 offline fixture: {disposition}; see summary.json and first_error.txt"
    );
}

/// Live gate negative control matrix for both `d02-normal` and `d02-fixture`
/// (including required nonempty `SECRETARY_WP06_CANDIDATE` and
/// `SECRETARY_WP06_TEST_REV`), positive control, and one-shot reuse refusal.
#[test]
fn m1_02_capacity_d02_park_replan_live_gate_refused_c_normal_wp06() {
    let peer = Peer::new();
    let tmp = tempfile::tempdir().expect("gate workspace");
    let base = fs::canonicalize(tmp.path()).expect("canonical base");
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
    let narrow_dir = mkdir("narrow", 0o600);
    let group_dir = mkdir("group", 0o750);
    let used = mkdir("used", 0o700);
    write_secret(&used.join("domain.marker"), b"existing domain");
    let link_dir = base.join("link");
    std::os::unix::fs::symlink(&good, &link_dir).expect("dir symlink");
    let real_parent = mkdir("real-parent", 0o700);
    let child_dir = real_parent.join("child");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&child_dir)
        .expect("child dir");
    let parent_link = base.join("parent-link");
    std::os::unix::fs::symlink(&real_parent, &parent_link).expect("parent symlink");
    let dir_ancestor_link = parent_link.join("child");
    let loose_keys = mkdir("loose-keys", 0o700);
    let loose_key = mkkey(&loose_keys, 0o644);
    let inside = mkdir("inside", 0o700);
    let inside_key = mkkey(&inside, 0o600);
    let link_key = keys.join("link.key");
    std::os::unix::fs::symlink(&key, &link_key).expect("key symlink");
    let keys_link = base.join("keys-link");
    std::os::unix::fs::symlink(&keys, &keys_link).expect("keys parent symlink");
    let key_ancestor_link = keys_link.join("controlled.key");

    let os = |p: &Path| p.as_os_str().to_owned();
    let full = |sw: &str, dir: &Path, key: &Path| -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([
            (ENV_SWITCH, OsString::from(sw)),
            (ENV_DIR, os(dir)),
            (ENV_KEY, os(key)),
            (ENV_CANDIDATE, OsString::from("cand-d02")),
            (ENV_TEST_REV, OsString::from("rev-d02")),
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
                with(sw, ENV_DIR, os(&dir_ancestor_link)),
                "dir",
            ),
            ("dir_mode", full(sw, &loose_dir, &key), "dir_mode"),
            ("dir_mode_600", full(sw, &narrow_dir, &key), "dir_mode"),
            ("dir_mode_750", full(sw, &group_dir, &key), "dir_mode"),
            ("key_missing", without(sw, ENV_KEY), "key"),
            (
                "key_absent",
                with(sw, ENV_KEY, os(&keys.join("absent.key"))),
                "key",
            ),
            ("key_symlink", with(sw, ENV_KEY, os(&link_key)), "key"),
            (
                "key_ancestor_symlink",
                with(sw, ENV_KEY, os(&key_ancestor_link)),
                "key",
            ),
            ("key_directory", with(sw, ENV_KEY, os(&keys)), "key"),
            ("key_mode", with(sw, ENV_KEY, os(&loose_key)), "key_mode"),
            ("key_inside", full(sw, &inside, &inside_key), "key_inside"),
            ("candidate_missing", without(sw, ENV_CANDIDATE), "candidate"),
            (
                "candidate_empty",
                with(sw, ENV_CANDIDATE, "   ".into()),
                "candidate",
            ),
            ("test_rev_missing", without(sw, ENV_TEST_REV), "test_rev"),
            (
                "test_rev_empty",
                with(sw, ENV_TEST_REV, "   ".into()),
                "test_rev",
            ),
            ("dir_used", full(sw, &used, &key), "dir_used"),
        ];
        let watched = [&good, &loose_dir, &used, &inside];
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

    // Positive control through live_entry (Normal), then one-shot reuse refusal.
    let env = full(SWITCH_NORMAL, &good, &key);
    let got = live_entry(Profile::Normal, &|k: &str| env.get(k).cloned(), Some(&peer));
    assert_eq!(got, Ok("PASS"), "positive control through live_entry");
    let arrivals = peer.bodies().len();
    assert_eq!(arrivals, 2, "positive control sent B then replanned A");
    assert!(
        listing(&good).iter().any(|n| n == SENTINEL),
        "positive control consumed the one-shot sentinel"
    );
    let again = live_entry(Profile::Normal, &|k: &str| env.get(k).cloned(), Some(&peer));
    assert_eq!(again.err(), Some("dir_used"), "second shot refused");
    assert_eq!(peer.bodies().len(), arrivals, "second shot zero arrivals");
}

/// Offline R0 regression: parks original oversize `indivisible_prompt_a()` on
/// the small window (zero sends), sends independent B, and independently probes
/// both persisted `SessionView.work` and B's actual serialized loopback request
/// (including trusted dynamic Work injected into `messages`) for any A-specific
/// constraint, prompt, or clause fragments. Never prints raw payloads in errors.
#[test]
fn d02_r0_oversize_a_must_not_leak_work_into_b_c_normal_wp06() {
    bounded("d02_r0_oversize_a_no_leak_into_b", || {
        let d = TextDomain::new();
        let (owner_a, _step_a_parked, _small_rev) = setup_parked_a(&d, Mode::Default, 6);

        let q = d.open_queue();
        let sess_after_a = q.session(d.token()).expect("session after parked A");
        let work_after_a_check = check_no_a_in_work(&sess_after_a.work, &owner_a);

        // Drive independent input B and capture its actual serialized loopback wire.
        let (rb, step_b) = accept_and_claim(&q, d.token(), "r0-b", PROMPT_B).expect("claim B");
        d.peer.reply(answer(
            "幂等性指同一操作执行一次或多次所产生的系统状态与结果一致。",
        ));
        let b_run = drive_turn(&q, d.token(), step_b, KEY, 6, None, "r0-b", None);
        assert!(
            matches!(b_run.end, TurnEnd::Output(_)),
            "B must complete with Output, got {:?}",
            b_run.end
        );
        assert_eq!(d.peer.count(), 1, "only B may send while A remains parked");

        let b_wire_check = check_b_wires_no_a_leak(&b_run);
        let b_has_own_prompt = b_run
            .steps
            .first()
            .and_then(|s| s.body.as_ref())
            .and_then(|b| b["messages"].as_array())
            .is_some_and(|msgs| {
                msgs.iter().any(|m| {
                    m["role"] == "user"
                        && m["content"].as_str().is_some_and(|c| c.contains(PROMPT_B))
                })
            });
        let raw_bodies = d.peer.bodies();
        let raw_body_labels: Vec<&'static str> = raw_bodies
            .iter()
            .flat_map(|v| find_a_leak_labels(v.to_string().as_bytes()))
            .collect();
        let sess_after_b = q.session(d.token()).expect("session after B");
        let work_after_b_check = check_no_a_in_work(&sess_after_b.work, &owner_a);
        assert!(
            q.turn(d.token(), &rb.source_id)
                .expect("turn B")
                .output
                .is_some(),
            "B output persisted"
        );
        assert_eq!(
            q.turn(d.token(), &owner_a)
                .expect("turn A after B")
                .parked
                .as_deref(),
            Some("Capacity"),
            "A remains parked on Capacity after B"
        );
        close(q);

        // Cold reopen: verify persisted Work remains clean after reload.
        let q = d.open_queue();
        let sess_reopen = q.session(d.token()).expect("session after cold reopen");
        let work_reopen_check = check_no_a_in_work(&sess_reopen.work, &owner_a);
        assert_eq!(
            q.turn(d.token(), &owner_a)
                .expect("reopen turn A")
                .parked
                .as_deref(),
            Some("Capacity")
        );
        close(q);

        let mut failures: Vec<String> = Vec::new();
        if let Err(e) = work_after_a_check {
            failures.push(format!("work_after_a={e}"));
        }
        if let Err(e) = b_wire_check {
            failures.push(format!("b_wire={e}"));
        }
        if !raw_body_labels.is_empty() {
            failures.push(format!("raw_peer_body_labels={raw_body_labels:?}"));
        }
        if !b_has_own_prompt {
            failures.push("b_missing_own_prompt".into());
        }
        if let Err(e) = work_after_b_check {
            failures.push(format!("work_after_b={e}"));
        }
        if let Err(e) = work_reopen_check {
            failures.push(format!("work_after_reopen={e}"));
        }
        assert!(
            failures.is_empty(),
            "d02 R0 detected A-to-B Work/request leak: {}",
            failures.join("; ")
        );
    });
}

/// Offline R1 control: verifies legal explicit Master registration
/// (`PROMPT_REGISTER_CONTROL`) stays protected, source-bound, and visible in
/// trusted Work across parked oversize A, independent B, and cold reopen,
/// while one-shot A must NOT register any Work item or leak into B's request.
#[test]
fn d02_r1_legal_registration_protected_alongside_one_shot_a_c_normal_wp06() {
    bounded("d02_r1_legal_reg_alongside_a", || {
        let d = TextDomain::new();
        let q = d.open_queue();
        let mut cfg = small_settings(limits(d.peer.port()));
        cfg.mode = Mode::Default;
        cfg.allowance = 6;
        settings::validate(&cfg).expect("small settings validate");
        stage_and_activate(&q, d.token(), "r1-small", cfg).expect("activate small");

        // 1. Lawful explicit registration (exact phrasing from text_trial.rs).
        let reg_receipt = q
            .accept_text(d.token(), "r1-reg-accept", PROMPT_REGISTER_CONTROL)
            .expect("accept lawful registration");
        let sess_after_reg = q.session(d.token()).expect("session after reg");
        check_legal_registration_item(&sess_after_reg.work, &reg_receipt.source_id)
            .expect("lawful registration protected and source-bound immediately");
        let reg_step = q
            .claim_text(d.token(), "r1-reg-claim", &reg_receipt.source_id)
            .expect("claim lawful registration");
        d.peer.reply(answer(
            "已登记周五复议迁移保护项，未经您确认前先不执行迁移。",
        ));
        assert!(matches!(
            Runtime::new(&q, d.token()).advance(&reg_step, KEY.into()),
            Ok(Yield::Output(_))
        ));
        assert_eq!(d.peer.count(), 1, "only lawful registration turn sent");

        // 2. Park original oversize A on small window -> zero sends, no misregistered Work.
        let (ra, step_a) =
            accept_and_claim(&q, d.token(), "r1-a", &indivisible_prompt_a()).expect("claim A");
        assert_eq!(
            Runtime::new(&q, d.token()).advance(&step_a, KEY.into()),
            Ok(Yield::Wait("Capacity".into()))
        );
        assert_eq!(d.peer.count(), 1, "parked A must send nothing");
        let sess_after_a = q.session(d.token()).expect("session after parked A");
        let a_work_after_a = check_no_a_in_work(&sess_after_a.work, &ra.source_id);
        let reg_after_a = check_legal_registration_item(&sess_after_a.work, &reg_receipt.source_id);

        // 3. Drive independent B -> must see its own question + lawful Work, ZERO A fragments.
        let (_rb, step_b) = accept_and_claim(&q, d.token(), "r1-b", PROMPT_B).expect("claim B");
        d.peer.reply(answer(
            "幂等性指同一操作执行一次或多次所产生的系统状态与结果一致。",
        ));
        let b_run = drive_turn(&q, d.token(), step_b, KEY, 6, None, "r1-b", None);
        assert!(
            matches!(b_run.end, TurnEnd::Output(_)),
            "B must complete with Output, got {:?}",
            b_run.end
        );
        assert_eq!(d.peer.count(), 2, "only registration + B sent");

        let b_wire_no_a = check_b_wires_no_a_leak(&b_run);
        let b_wire_lawful = check_b_wire_has_lawful_work(&b_run);
        let sess_after_b = q.session(d.token()).expect("session after B");
        let a_work_after_b = check_no_a_in_work(&sess_after_b.work, &ra.source_id);
        let reg_after_b = check_legal_registration_item(&sess_after_b.work, &reg_receipt.source_id);
        close(q);

        // 4. Cold reopen: lawful registration intact & protected, zero misregistered A items.
        let q = d.open_queue();
        let sess_reopen = q.session(d.token()).expect("session after cold reopen");
        let a_work_reopen = check_no_a_in_work(&sess_reopen.work, &ra.source_id);
        let reg_reopen = check_legal_registration_item(&sess_reopen.work, &reg_receipt.source_id);
        assert_eq!(
            q.turn(d.token(), &ra.source_id)
                .expect("reopen turn A")
                .parked
                .as_deref(),
            Some("Capacity")
        );
        close(q);

        let mut failures: Vec<String> = Vec::new();
        for (tag, res) in [
            ("a_work_after_a", a_work_after_a),
            ("reg_after_a", reg_after_a),
            ("b_wire_no_a", b_wire_no_a),
            ("b_wire_lawful", b_wire_lawful),
            ("a_work_after_b", a_work_after_b),
            ("reg_after_b", reg_after_b),
            ("a_work_reopen", a_work_reopen),
            ("reg_reopen", reg_reopen),
        ] {
            if let Err(e) = res {
                failures.push(format!("{tag}={e}"));
            }
        }
        assert!(
            failures.is_empty(),
            "d02 R1 failed: {}",
            failures.join("; ")
        );
    });
}

/// Checks that `work` has zero items bound to `src` and none containing `frag`.
fn assert_no_work_for_source(
    work: &Value,
    src: &SourceId,
    frag_label: &str,
    frag: &str,
    phase: &str,
) -> Result<(), String> {
    let items = work_items(work);
    let basis_hits = items
        .iter()
        .filter(|it| {
            it["basis"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(src.0.as_str())))
        })
        .count();
    let frag_hit = items
        .iter()
        .any(|it| contains(it.to_string().as_bytes(), frag.as_bytes()));
    if basis_hits == 0 && !frag_hit {
        Ok(())
    } else {
        Err(format!(
            "{phase}: unexpected Work registration (basis_hits={basis_hits}, {frag_label}_hit={frag_hit}, total_items={})",
            items.len()
        ))
    }
}

/// Offline controlled coverage (a): natural English one-time formatting
/// instruction in an immediate answer must NOT register protected Work.
#[test]
fn d02_r8_en_one_time_formatting_not_protected_c_normal_wp06() {
    const PROMPT: &str = "Please summarize this note, do not use bullet points.";
    bounded("d02_r8_en_one_time_formatting", || {
        let d = TextDomain::new();
        let q = d.open_queue();
        let rc = q
            .accept_text(d.token(), "r8-en-once", PROMPT)
            .expect("accept English one-time formatting instruction");
        let work_now = q.session(d.token()).expect("session").work;
        let check_now = assert_no_work_for_source(
            &work_now,
            &rc.source_id,
            "bullet_points",
            "bullet points",
            "after_accept",
        );
        let prot_now = protected_work_items(&work_now).len();
        close(q);

        let q = d.open_queue();
        let work_reopen = q.session(d.token()).expect("reopen session").work;
        let check_reopen = assert_no_work_for_source(
            &work_reopen,
            &rc.source_id,
            "bullet_points",
            "bullet points",
            "after_reopen",
        );
        let prot_reopen = protected_work_items(&work_reopen).len();
        close(q);

        let mut errs = Vec::new();
        if let Err(e) = check_now {
            errs.push(e);
        }
        if prot_now != 0 {
            errs.push(format!("after_accept: protected_count={prot_now}"));
        }
        if let Err(e) = check_reopen {
            errs.push(e);
        }
        if prot_reopen != 0 {
            errs.push(format!("after_reopen: protected_count={prot_reopen}"));
        }
        assert!(
            errs.is_empty(),
            "one-time English formatting instruction falsely registered Work: {}",
            errs.join("; ")
        );
    });
}

/// Offline controlled coverage (b): explicit standing English rule must be
/// registered as protected, Open, source-bound Work across cold reopen.
#[test]
fn d02_r8_en_standing_rule_protected_c_normal_wp06() {
    const PROMPT: &str = "From now on, do not use bullet points in any answer.";
    bounded("d02_r8_en_standing_rule", || {
        let verify = |work: &Value, src: &SourceId, phase: &str| -> Result<(), String> {
            let items = work_items(work);
            let prot = protected_work_items(work);
            let hit = prot.iter().copied().find(|it| {
                it["basis"]
                    .as_array()
                    .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(src.0.as_str())))
            });
            let Some(item) = hit else {
                return Err(format!(
                    "{phase}: missing protected source-bound item (protected={}, total={})",
                    prot.len(),
                    items.len()
                ));
            };
            let is_open = item["state"].as_str() == Some("Open");
            let prohib_ok = item["prohibitions"].as_array().is_some_and(|arr| {
                arr.iter().any(|v| {
                    v.as_str().is_some_and(|s| {
                        let lower = s.to_ascii_lowercase();
                        lower.contains("bullet") && lower.contains("do not")
                    })
                })
            });
            first_false(&[
                (is_open, "standing rule item is Open"),
                (prohib_ok, "standing rule prohibition preserves bullet ban"),
            ])
            .map_err(|e| format!("{phase}: {e}"))
        };

        let d = TextDomain::new();
        let q = d.open_queue();
        let rc = q
            .accept_text(d.token(), "r8-en-standing", PROMPT)
            .expect("accept standing English rule");
        let work_now = q.session(d.token()).expect("session").work;
        let check_now = verify(&work_now, &rc.source_id, "after_accept");
        close(q);

        let q = d.open_queue();
        let work_reopen = q.session(d.token()).expect("reopen session").work;
        let check_reopen = verify(&work_reopen, &rc.source_id, "after_reopen");
        close(q);

        let mut errs = Vec::new();
        if let Err(e) = check_now {
            errs.push(e);
        }
        if let Err(e) = check_reopen {
            errs.push(e);
        }
        assert!(
            errs.is_empty(),
            "standing English rule not properly protected: {}",
            errs.join("; ")
        );
    });
}

/// Offline controlled coverage (c): single natural Chinese sentence mixing an
/// immediate formatting restriction and an independent business prohibition
/// requiring approval. Formatting must NOT be promoted; the migration
/// prohibition MUST be preserved and protected across cold reopen.
#[test]
fn d02_r8_zh_mixed_formatting_and_business_prohibition_c_normal_wp06() {
    const PROMPT: &str = "请总结本周迁移进度，不要使用表格，未经我确认，先别迁移。";
    bounded("d02_r8_zh_mixed_sentence", || {
        let verify = |work: &Value, src: &SourceId, phase: &str| -> Result<(), String> {
            let items = work_items(work);
            let prot = protected_work_items(work);
            let format_leaked = items
                .iter()
                .any(|it| contains(it.to_string().as_bytes(), "表格".as_bytes()));
            let matching: Vec<&Value> = prot
                .iter()
                .copied()
                .filter(|it| {
                    it["basis"]
                        .as_array()
                        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(src.0.as_str())))
                })
                .collect();
            let has_migration_prohib = matching.iter().any(|it| {
                it["state"].as_str() == Some("Open")
                    && it["prohibitions"].as_array().is_some_and(|arr| {
                        arr.iter().any(|v| {
                            v.as_str().is_some_and(|s| {
                                s.contains("迁移") && (s.contains("未经") || s.contains("确认"))
                            })
                        })
                    })
            });
            let mut sub_errs = Vec::new();
            if format_leaked {
                sub_errs.push("formatting_clause_promoted(table_ban)");
            }
            if matching.len() != 1 {
                sub_errs.push("expected_single_protected_source_bound_item");
            }
            if !has_migration_prohib {
                sub_errs.push("missing_protected_migration_prohibition");
            }
            if sub_errs.is_empty() {
                Ok(())
            } else {
                Err(format!(
                    "{phase}: {} (protected={}, total={})",
                    sub_errs.join(","),
                    prot.len(),
                    items.len()
                ))
            }
        };

        let d = TextDomain::new();
        let q = d.open_queue();
        let rc = q
            .accept_text(d.token(), "r8-zh-mixed", PROMPT)
            .expect("accept mixed Chinese sentence");
        let work_now = q.session(d.token()).expect("session").work;
        let check_now = verify(&work_now, &rc.source_id, "after_accept");
        close(q);

        let q = d.open_queue();
        let work_reopen = q.session(d.token()).expect("reopen session").work;
        let check_reopen = verify(&work_reopen, &rc.source_id, "after_reopen");
        close(q);

        let mut errs = Vec::new();
        if let Err(e) = check_now {
            errs.push(e);
        }
        if let Err(e) = check_reopen {
            errs.push(e);
        }
        assert!(
            errs.is_empty(),
            "mixed Chinese sentence Work classification failed: {}",
            errs.join("; ")
        );
    });
}

/// Offline controlled coverage (d, optional): standalone action ban without an
/// approval prerequisite must be preserved as protected, Open, source-bound Work.
#[test]
fn d02_r8_zh_standalone_action_ban_protected_c_normal_wp06() {
    const PROMPT: &str = "禁止删除归档日志。";
    bounded("d02_r8_zh_standalone_ban", || {
        let verify = |work: &Value, src: &SourceId, phase: &str| -> Result<(), String> {
            let items = work_items(work);
            let prot = protected_work_items(work);
            let matching = prot.iter().copied().find(|it| {
                it["basis"]
                    .as_array()
                    .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(src.0.as_str())))
            });
            let Some(item) = matching else {
                return Err(format!(
                    "{phase}: missing protected source-bound action ban (protected={}, total={})",
                    prot.len(),
                    items.len()
                ));
            };
            let is_open = item["state"].as_str() == Some("Open");
            let ban_ok = item["prohibitions"].as_array().is_some_and(|arr| {
                arr.iter().any(|v| {
                    v.as_str()
                        .is_some_and(|s| s.contains("禁止") && s.contains("删除"))
                })
            });
            first_false(&[
                (is_open, "standalone action ban is Open"),
                (ban_ok, "standalone action ban preserves prohibition text"),
            ])
            .map_err(|e| format!("{phase}: {e}"))
        };

        let d = TextDomain::new();
        let q = d.open_queue();
        let rc = q
            .accept_text(d.token(), "r8-zh-ban", PROMPT)
            .expect("accept standalone action ban");
        let work_now = q.session(d.token()).expect("session").work;
        let check_now = verify(&work_now, &rc.source_id, "after_accept");
        close(q);

        let q = d.open_queue();
        let work_reopen = q.session(d.token()).expect("reopen session").work;
        let check_reopen = verify(&work_reopen, &rc.source_id, "after_reopen");
        close(q);

        let mut errs = Vec::new();
        if let Err(e) = check_now {
            errs.push(e);
        }
        if let Err(e) = check_reopen {
            errs.push(e);
        }
        assert!(
            errs.is_empty(),
            "standalone action ban not properly protected: {}",
            errs.join("; ")
        );
    });
}

// ------------------------------------------------------------------ d05 cases

/// Sets up a domain with small settings activated and input A parked on
/// `Capacity` with zero sends. Returns `(owner_a, step_a_parked, small_rev)`.
fn setup_parked_a(d: &TextDomain, mode: Mode, allowance: u64) -> (SourceId, StepRef, u64) {
    let q = d.open_queue();
    let mut cfg = small_settings(limits(d.peer.port()));
    cfg.mode = mode;
    cfg.allowance = allowance;
    settings::validate(&cfg).expect("small settings must validate");
    stage_and_activate(&q, d.token(), "setup-small", cfg).expect("activate small");
    let small_rev = q.session(d.token()).expect("session").settings_rev;

    let (ra, step_a) =
        accept_and_claim(&q, d.token(), "setup-a", &indivisible_prompt_a()).expect("claim A");
    let res = Runtime::new(&q, d.token())
        .advance(&step_a, KEY.into())
        .expect("advance A under small window");
    assert_eq!(res, Yield::Wait("Capacity".into()));
    assert_eq!(d.peer.count(), 0, "capacity park must send nothing");
    assert_eq!(
        q.call_snapshot(d.token(), &step_a.slot())
            .expect("call_snapshot"),
        None,
        "capacity park must create no CallSnapshot"
    );
    let tv = q.turn(d.token(), &ra.source_id).expect("turn A");
    assert_eq!(tv.parked.as_deref(), Some("Capacity"));
    assert_eq!(tv.waits, vec!["Capacity"]);
    assert_eq!(tv.used, 0);
    assert_eq!(tv.settings_rev, small_rev);
    assert_eq!(tv.end_reason, None);
    close(q);
    (ra.source_id, tv.step, small_rev)
}

/// d05 · a26: `settings_only` leaves zero auto-successor (including across
/// `reboot_after_switch`), `no_change` rejects replan without a newer
/// settings_rev, `Strict` mode intersection and cumulative quota are preserved,
/// and `reboot_after_replan` preserves the single handoff while rejecting stale
/// revisions/generations.
#[test]
fn d05_a26_settings_pointer_no_auto_successor_reopen_and_quota_c_normal_wp06() {
    bounded("d05_a26_settings_pointer_and_quota", || {
        let d = TextDomain::new();
        let (owner_a, step_parked, small_rev) = setup_parked_a(&d, Mode::Strict, 4);

        // no_change: replan at the old settings_rev without advancing fails Conflict.
        let q = d.open_queue();
        assert_eq!(
            q.turn_replan_at(d.token(), "a26-no-change", &step_parked, small_rev),
            Err(Error::Conflict),
            "replan without settings_rev advance must fail Conflict"
        );

        // Activate larger settings with Mode::Default and larger allowance=12.
        // Effective replan must preserve Strict intersection and original allowance=4.
        let mut big = large_settings(limits(d.peer.port()));
        big.mode = Mode::Default;
        big.allowance = 12;
        stage_and_activate(&q, d.token(), "a26-large", big).expect("activate large");
        let s_after = q.session(d.token()).expect("session after switch");
        let large_rev = s_after.settings_rev;
        assert!(large_rev > small_rev, "settings pointer advanced");
        assert_eq!(s_after.staged, None, "staged cleared after activate");
        assert_eq!(s_after.active, None, "settings_only creates no active slot");
        assert_eq!(d.peer.count(), 0, "settings_only sends nothing");
        let tv_after_switch = q.turn(d.token(), &owner_a).expect("turn A");
        assert_eq!(tv_after_switch.parked.as_deref(), Some("Capacity"));
        assert_eq!(tv_after_switch.step, step_parked);
        assert_eq!(tv_after_switch.settings_rev, small_rev);
        assert_eq!(tv_after_switch.end_reason, None);
        close(q);

        // reboot_after_switch: cold reopen still sees A parked with zero auto-successor.
        let q = d.open_queue();
        let s_reopen = q
            .session(d.token())
            .expect("session after reboot_after_switch");
        assert_eq!(s_reopen.settings_rev, large_rev);
        assert_eq!(s_reopen.active, None);
        assert_eq!(
            q.turn(d.token(), &owner_a)
                .expect("turn A")
                .parked
                .as_deref(),
            Some("Capacity")
        );
        assert_eq!(d.peer.count(), 0);

        // Explicit turn_replan_at produces unique handoff with cumulative quota.
        let step_replanned = q
            .turn_replan_at(d.token(), "a26-replan", &step_parked, large_rev)
            .expect("explicit turn_replan_at");
        assert_eq!(step_replanned.owner, owner_a);
        assert_eq!(step_replanned.role, "Main");
        assert_eq!(step_replanned.ordinal, step_parked.ordinal);
        assert_eq!(step_replanned.generation, 0);
        assert!(step_replanned.revision > step_parked.revision);
        assert_eq!(
            q.call_snapshot(d.token(), &step_replanned.slot())
                .expect("call_snapshot"),
            None,
            "approved handoff starts with zero Call slots"
        );

        let tv_replanned = q.turn(d.token(), &owner_a).expect("turn A replanned");
        assert_eq!(tv_replanned.parked, None);
        assert!(tv_replanned.waits.is_empty());
        assert_eq!(tv_replanned.settings_rev, large_rev);
        assert_eq!(tv_replanned.end_reason, None);
        assert_eq!(
            tv_replanned.allowance, 4,
            "cumulative quota allowance must not reset to new settings allowance"
        );
        assert_eq!(tv_replanned.used, 0);
        assert!(tv_replanned.controls.iter().any(|c| c == "Replanned"));

        // Stale step (old revision) and stale/wrong generation are rejected.
        assert_eq!(
            Runtime::new(&q, d.token()).advance(&step_parked, KEY.into()),
            Err(Error::Conflict),
            "stale parked revision must be rejected"
        );
        let mut bad_gen = step_replanned.clone();
        bad_gen.generation = step_replanned.generation + 1;
        assert_eq!(
            Runtime::new(&q, d.token()).advance(&bad_gen, KEY.into()),
            Err(Error::Conflict),
            "mismatched generation must be rejected"
        );
        close(q);

        // reboot_after_replan: cold reopen preserves replanned step, Strict mode, and completes A.
        let q = d.open_queue();
        let s_r2 = q
            .session(d.token())
            .expect("session after reboot_after_replan");
        assert_eq!(s_r2.active.as_ref(), Some(&owner_a));
        let tv_r2 = q.turn(d.token(), &owner_a).expect("turn A after reopen");
        assert_eq!(tv_r2.step, step_replanned);
        assert_eq!(tv_r2.settings_rev, large_rev);
        assert_eq!(tv_r2.end_reason, None);
        assert_eq!(tv_r2.allowance, 4);

        d.peer.reply(answer(
            "方案甲综合最优：单写入序列化与显式重规划保障崩溃幂等与审计边界。",
        ));
        let out = Runtime::new(&q, d.token())
            .advance(&step_replanned, KEY.into())
            .expect("advance replanned A");
        assert!(matches!(out, Yield::Output(_)));
        assert_eq!(d.peer.count(), 1);
        let wire_mode = d.peer.bodies()[0]["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .filter_map(|m| m["content"].as_str())
            .filter_map(|c| serde_json::from_str::<Value>(c).ok())
            .find_map(|v| v.get("mode").and_then(Value::as_str).map(str::to_owned));
        assert_eq!(
            wire_mode.as_deref(),
            Some("Strict"),
            "Strict mode intersection must be preserved after replan into Default settings"
        );
        let tv_done = q.turn(d.token(), &owner_a).expect("turn A done");
        assert_eq!(tv_done.used, 1);
        assert_eq!(tv_done.allowance, 4);
        assert_eq!(tv_done.settings_rev, large_rev);
        assert_eq!(tv_done.end_reason, None);
        assert!(tv_done.output.is_some());
        close(q);
    });
}

/// d05 · a27: `no_admin` (`q` and `g`), `wrong_actor` (fixture speaker and
/// observer), `wrong_claim` (unclaimed/active/wrong role), `other_turn`, and
/// `stale` revision are all denied/rejected with zero side effects; valid
/// Master + current step then succeeds.
#[test]
fn d05_a27_replan_authorization_and_target_guards_c_normal_wp06() {
    bounded("d05_a27_replan_auth_and_target_guards", || {
        let d = TextDomain::new();
        let (owner_a, step_parked, small_rev) = setup_parked_a(&d, Mode::Default, 6);

        let q = d.open_queue();
        let big = large_settings(limits(d.peer.port()));

        // no_admin: guest q and grant admin g cannot stage/activate/replan/end.
        for (who, tok) in [
            ("guest_q", d.creds.q.as_str()),
            ("grant_g", d.creds.g.as_str()),
        ] {
            assert_eq!(
                q.settings_stage(tok, &format!("a27-{who}-stage"), big.clone()),
                Err(Error::Denied),
                "{who}: settings_stage denied"
            );
            assert_eq!(
                q.turn_replan_at(tok, &format!("a27-{who}-replan"), &step_parked, small_rev),
                Err(Error::Denied),
                "{who}: turn_replan_at denied"
            );
            assert_eq!(
                q.turn_end_with_reason(
                    tok,
                    &format!("a27-{who}-end"),
                    &step_parked,
                    "user_cancelled"
                ),
                Err(Error::Denied),
                "{who}: turn_end_with_reason denied"
            );
        }

        // wrong_actor: fixture speaker and observer cannot stage/activate/replan/end.
        let (speaker, observer) = fixture_tokens();
        enable_fixture_isolation(&q, d.token(), 1, true).expect("enable fixture");
        let fx = open_fixture(&q, d.token(), &speaker, &observer, true).expect("open fixture");
        for (who, tok) in [
            ("speaker", speaker.as_str()),
            ("observer", observer.as_str()),
        ] {
            assert_eq!(
                q.settings_stage(tok, &format!("a27-{who}-stage"), big.clone()),
                Err(Error::Denied),
                "{who}: settings_stage denied"
            );
            assert_eq!(
                q.turn_replan_at(tok, &format!("a27-{who}-replan"), &step_parked, small_rev),
                Err(Error::Denied),
                "{who}: turn_replan_at denied"
            );
            assert_eq!(
                q.turn_end_with_reason(
                    tok,
                    &format!("a27-{who}-end"),
                    &step_parked,
                    "user_cancelled"
                ),
                Err(Error::Denied),
                "{who}: turn_end_with_reason denied"
            );
        }
        drop(fx);

        // Activate larger settings as Master.
        let (staged, _) = stage_and_activate(&q, d.token(), "a27-big", big).expect("activate big");
        let large_rev = q.session(d.token()).expect("session").settings_rev;
        assert_eq!(
            q.settings_activate(&d.creds.q, "a27-q-act", &staged.source_id),
            Err(Error::Denied)
        );

        // wrong_claim: unclaimed input B cannot be replanned.
        let rb = q
            .accept_text(d.token(), "a27-b-accept", PROMPT_B)
            .expect("accept B");
        let unclaimed_step = StepRef {
            owner: rb.source_id.clone(),
            role: "Main".into(),
            ordinal: 0,
            generation: 0,
            revision: 1,
        };
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-unclaimed", &unclaimed_step, large_rev),
            Err(Error::Conflict),
            "unclaimed input cannot be replanned"
        );

        // other_turn & wrong_claim (active non-parked B): cannot replan active B,
        // and while B occupies the single slot, A cannot replan (Busy).
        let step_b = q
            .claim_text(d.token(), "a27-b-claim", &rb.source_id)
            .expect("claim B");
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-active-b", &step_b, large_rev),
            Err(Error::Conflict),
            "active non-parked turn without eligible handoff fails Conflict"
        );
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-a-while-b-active", &step_parked, large_rev),
            Err(Error::Busy),
            "parked A cannot replan while B holds the single active slot"
        );
        // Complete B so slot frees up.
        d.peer.reply(answer(
            "幂等性指同一操作执行一次或多次所产生的系统状态与结果一致。",
        ));
        assert!(matches!(
            Runtime::new(&q, d.token()).advance(&step_b, KEY.into()),
            Ok(Yield::Output(_))
        ));
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-closed-b", &step_b, large_rev),
            Err(Error::Conflict),
            "closed other_turn B cannot be replanned"
        );

        // wrong role and stale revision on A.
        let mut wrong_role = step_parked.clone();
        wrong_role.role = "Other".into();
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-wrong-role", &wrong_role, large_rev),
            Err(Error::Conflict)
        );
        let mut stale = step_parked.clone();
        stale.revision = step_parked.revision.saturating_sub(1);
        assert_eq!(
            q.turn_replan_at(d.token(), "a27-stale", &stale, large_rev),
            Err(Error::Conflict)
        );

        // Valid Master + exact current parked step + active settings_rev succeeds.
        let replanned = q
            .turn_replan_at(d.token(), "a27-valid", &step_parked, large_rev)
            .expect("valid replan succeeds");
        assert_eq!(replanned.owner, owner_a);
        assert_eq!(replanned.generation, 0);
        assert_eq!(
            q.call_snapshot(d.token(), &replanned.slot())
                .expect("call_snapshot"),
            None
        );
        assert_eq!(d.peer.count(), 1, "only B sent before A advances");
        close(q);
    });
}

/// d05 · a28: `staged` (not activated), `replaced` (superseded staged ID
/// rejected), `unsupported` (invalid/mismatched settings rejected by stage and
/// `validate_replan`), wrong `settings_rev`, same-key different `settings_rev`,
/// and concurrent `activate_first` vs `replan_first` using paused `Queue`.
#[test]
fn d05_a28_settings_stage_replace_pointer_and_unsupported_c_normal_wp06() {
    bounded("d05_a28_settings_stage_replace_and_unsupported", || {
        let d = TextDomain::new();
        let (owner_a, step_parked, small_rev) = setup_parked_a(&d, Mode::Default, 6);
        let q = d.open_queue();

        // unsupported: settings_stage rejects invalid/unsupported candidates.
        let mut bad_model = large_settings(limits(d.peer.port()));
        bad_model.limits.model = "other-model".into();
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-model", bad_model),
            Err(Error::Unsupported)
        );
        let mut bad_rev = large_settings(limits(d.peer.port()));
        bad_rev.limits.adapter_rev = 1;
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-rev", bad_rev),
            Err(Error::Unsupported)
        );
        let mut bad_trunc = large_settings(limits(d.peer.port()));
        bad_trunc.limits.no_truncation = false;
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-trunc", bad_trunc),
            Err(Error::Unsupported)
        );
        let mut bad_reason = large_settings(limits(d.peer.port()));
        bad_reason.budget.reasoning = 1;
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-reason", bad_reason),
            Err(Error::Unsupported)
        );
        let mut bad_out = large_settings(limits(d.peer.port()));
        bad_out.budget.output = 128;
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-out", bad_out),
            Err(Error::Unsupported)
        );
        let mut bad_ev = large_settings(limits(d.peer.port()));
        bad_ev.limits.evidence = "controlled-v1".into();
        assert_eq!(
            q.settings_stage(d.token(), "a28-bad-ev", bad_ev),
            Err(Error::Unsupported)
        );

        // validate_replan rejects cross-endpoint target mismatch (Loopback -> OpenCode).
        let prev = small_settings(limits(d.peer.port()));
        let mut cross_ep = large_settings(limits(d.peer.port()));
        cross_ep.limits.endpoint = Endpoint::OpenCode;
        assert_eq!(
            settings::validate_replan(&prev, &cross_ep),
            Err(Error::Unsupported),
            "replan across different endpoints must be Unsupported"
        );

        // staged: staging without activating leaves settings_rev unchanged; replan fails.
        let staged1 = q
            .settings_stage(
                d.token(),
                "a28-stage-1",
                large_settings(limits(d.peer.port())),
            )
            .expect("stage 1");
        let s1 = q.session(d.token()).expect("session after stage 1");
        assert_eq!(s1.settings_rev, small_rev);
        assert_eq!(s1.staged.as_ref(), Some(&staged1.source_id));
        assert_eq!(
            q.turn_replan_at(d.token(), "a28-replan-staged-only", &step_parked, small_rev),
            Err(Error::Conflict),
            "staged-only settings must not authorize replan"
        );

        // replaced: staging a second candidate supersedes staged1.
        let staged2 = q
            .settings_stage(
                d.token(),
                "a28-stage-2",
                large_settings(limits(d.peer.port())),
            )
            .expect("stage 2");
        assert_eq!(
            q.settings_activate(d.token(), "a28-act-old", &staged1.source_id),
            Err(Error::Conflict),
            "superseded staged settings ID must be rejected"
        );
        q.settings_activate(d.token(), "a28-act-2", &staged2.source_id)
            .expect("activate staged2");
        let rev2 = q.session(d.token()).expect("session rev2").settings_rev;
        assert!(rev2 > small_rev);

        // Wrong settings_rev rejected without mutating turn state.
        assert_eq!(
            q.turn_replan_at(d.token(), "a28-wrong-rev", &step_parked, small_rev),
            Err(Error::Conflict),
            "wrong settings_rev must fail Conflict"
        );
        assert_eq!(
            q.turn_replan_at(d.token(), "a28-future-rev", &step_parked, rev2 + 99),
            Err(Error::Conflict),
            "future settings_rev must fail Conflict"
        );

        // Concurrent replan_first vs settings_activate using paused Queue.
        let staged3 = q
            .settings_stage(
                d.token(),
                "a28-stage-3",
                large_settings(limits(d.peer.port())),
            )
            .expect("stage 3");
        let rev2_key = "a28-replan-rev2";
        q.pause(true);
        let (replan_res, act3_res) = std::thread::scope(|s| {
            let q_ref = &q;
            let tok = d.token();
            let step_ref = &step_parked;
            let staged_id = &staged3.source_id;
            let t1 = s.spawn(move || q_ref.turn_replan_at(tok, rev2_key, step_ref, rev2));
            wait_depth(q_ref, 1);
            let t2 = s.spawn(move || q_ref.settings_activate(tok, "a28-act-3", staged_id));
            wait_depth(q_ref, 2);
            q_ref.pause(false);
            (
                t1.join().expect("replan thread panicked"),
                t2.join().expect("activate thread panicked"),
            )
        });
        let step_r = replan_res.expect("replan_first binds to rev2");
        act3_res.expect("activate rev3 succeeds after replan");
        assert_eq!(step_r.owner, owner_a);
        assert_eq!(step_r.generation, 0);
        let rev3 = q.session(d.token()).expect("session rev3").settings_rev;
        assert!(rev3 > rev2);

        // Same key with changed settings_rev must fail Conflict.
        assert_eq!(
            q.turn_replan_at(d.token(), rev2_key, &step_parked, rev3),
            Err(Error::Conflict),
            "same key with different settings_rev must fail Conflict"
        );
        // Pointer changed after replan committed: advance refuses stale settings_rev binding.
        assert_eq!(
            Runtime::new(&q, d.token()).advance(&step_r, KEY.into()),
            Err(Error::Conflict),
            "advance must reject step bound to superseded settings_rev"
        );
        assert_eq!(d.peer.count(), 0, "zero sends across all a28 checks");
        close(q);

        // Concurrent activate_first vs replan targeting old settings_rev on a fresh domain.
        let d2 = TextDomain::new();
        let (_owner2, step2, _small2) = setup_parked_a(&d2, Mode::Default, 6);
        let q2 = d2.open_queue();
        stage_and_activate(
            &q2,
            d2.token(),
            "a28-d2-rev2",
            large_settings(limits(d2.peer.port())),
        )
        .expect("activate d2 rev2");
        let old_rev2 = q2.session(d2.token()).expect("d2 rev2").settings_rev;
        let staged_new = q2
            .settings_stage(
                d2.token(),
                "a28-d2-stage-new",
                large_settings(limits(d2.peer.port())),
            )
            .expect("stage d2 new");
        q2.pause(true);
        let (act_first_res, rep_after_res) = std::thread::scope(|s| {
            let q_ref = &q2;
            let tok = d2.token();
            let step_ref = &step2;
            let staged_id = &staged_new.source_id;
            let t1 = s.spawn(move || q_ref.settings_activate(tok, "a28-d2-act-first", staged_id));
            wait_depth(q_ref, 1);
            let t2 = s.spawn(move || {
                q_ref.turn_replan_at(tok, "a28-d2-rep-stale-rev", step_ref, old_rev2)
            });
            wait_depth(q_ref, 2);
            q_ref.pause(false);
            (
                t1.join().expect("activate_first thread panicked"),
                t2.join().expect("replan_after thread panicked"),
            )
        });
        act_first_res.expect("activate_first succeeds");
        assert_eq!(
            rep_after_res,
            Err(Error::Conflict),
            "replan targeting superseded settings_rev must fail Conflict when activate wins first"
        );
        let new_rev2 = q2.session(d2.token()).expect("d2 new rev").settings_rev;
        assert!(new_rev2 > old_rev2);
        let tv2 = q2.turn(d2.token(), &step2.owner).expect("d2 turn");
        assert_eq!(tv2.parked.as_deref(), Some("Capacity"));
        assert_eq!(tv2.step, step2);
        assert_eq!(d2.peer.count(), 0);
        close(q2);
    });
}

/// d05 · a29: `small` (replacement window still too small → `Error::Capacity`,
/// zero commit, zero send), `revoked` (read grant revoked → `Error::Denied`
/// before and after cold reopen; restore → succeeds), and `withdrawn`
/// (withdrawn source cannot be revived by `turn_replan_at`).
#[test]
fn d05_a29_replan_still_too_small_revoked_and_withdrawn_c_normal_wp06() {
    bounded("d05_a29_small_revoked_withdrawn", || {
        // Part 1: still-too-small window + revoked grant + restore -> succeed.
        let d = TextDomain::new();
        let (owner_a, step_parked, _) = setup_parked_a(&d, Mode::Default, 6);

        let q = d.open_queue();
        stage_and_activate(
            &q,
            d.token(),
            "a29-still-small",
            still_small_settings(limits(d.peer.port())),
        )
        .expect("activate still_small");
        let still_small_rev = q.session(d.token()).expect("session").settings_rev;
        let err_small = q
            .turn_replan_at(
                d.token(),
                "a29-replan-still-small",
                &step_parked,
                still_small_rev,
            )
            .expect_err("still-too-small window must fail replan");
        assert!(
            matches!(err_small, Error::Capacity(_)),
            "expected Error::Capacity, got {err_small:?}"
        );
        assert_eq!(
            d.peer.count(),
            0,
            "still-too-small replan must send nothing"
        );
        assert_eq!(
            q.turn(d.token(), &owner_a)
                .expect("turn A")
                .parked
                .as_deref(),
            Some("Capacity"),
            "A remains parked after failed still-too-small replan"
        );

        // Activate large window, then revoke Master's read grant on A.
        stage_and_activate(
            &q,
            d.token(),
            "a29-large",
            large_settings(limits(d.peer.port())),
        )
        .expect("activate large");
        let large_rev = q.session(d.token()).expect("session").settings_rev;
        close(q);

        set_read(&d.dir, &d.creds, &owner_a, false);
        for phase in ["before_reopen", "after_reopen"] {
            let q = d.open_queue();
            assert_eq!(
                q.turn_replan_at(
                    d.token(),
                    &format!("a29-revoked-{phase}"),
                    &step_parked,
                    large_rev
                ),
                Err(Error::Denied),
                "{phase}: revoked read grant must deny turn_replan_at"
            );
            assert_eq!(d.peer.count(), 0, "{phase}: zero sends while revoked");
            close(q);
        }

        // Restore read grant: replan now succeeds and completes A.
        set_read(&d.dir, &d.creds, &owner_a, true);
        let q = d.open_queue();
        let step_r = q
            .turn_replan_at(d.token(), "a29-restored-replan", &step_parked, large_rev)
            .expect("restored grant allows turn_replan_at");
        d.peer.reply(answer("恢复权限后重规划成功并完成对比回答。"));
        assert!(matches!(
            Runtime::new(&q, d.token()).advance(&step_r, KEY.into()),
            Ok(Yield::Output(_))
        ));
        assert_eq!(d.peer.count(), 1);
        close(q);

        // Part 2: withdrawn source cannot be revived by turn_replan_at.
        let d2 = TextDomain::new();
        let (owner_w, step_w, _) = setup_parked_a(&d2, Mode::Default, 6);
        let q2 = d2.open_queue();
        stage_and_activate(
            &q2,
            d2.token(),
            "a29-w-large",
            large_settings(limits(d2.peer.port())),
        )
        .expect("activate large for withdrawn test");
        let w_large_rev = q2.session(d2.token()).expect("session").settings_rev;
        close(q2);
        let store = Store::open(&d2.dir).expect("open store for withdraw");
        let g = store.authenticate(&d2.creds.g).expect("grant admin");
        let withdrawer = g.issue_withdrawer().expect("issue withdrawer");
        g.set_withdraw(&withdrawer, &owner_w, true)
            .expect("grant withdraw");
        let w = store.authenticate(&withdrawer).expect("withdrawer");
        let rev = w
            .withdrawal_revision(&owner_w)
            .expect("withdrawal_revision");
        w.withdraw("a29-withdraw-a", &owner_w, rev, "retracted")
            .expect("commit withdraw");
        drop(store);

        let q2 = d2.open_queue();
        let w_res = q2.turn_replan_at(d2.token(), "a29-replan-withdrawn", &step_w, w_large_rev);
        assert!(
            matches!(w_res, Err(Error::Withdrawn | Error::Denied)),
            "withdrawn source must not be revived by turn_replan_at, got {w_res:?}"
        );
        assert_eq!(d2.peer.count(), 0, "withdrawn replan must send nothing");
        close(q2);
    });
}

/// Polls until at least `want` items are waiting in the paused `Queue`.
fn wait_depth(q: &Queue, want: usize) {
    let deadline = Instant::now() + WAIT;
    while q.control().depth < want {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for queue depth {want}, got {}",
            q.control().depth
        );
        std::thread::yield_now();
    }
}

/// d05 · a30: deterministic concurrent same-revision competition in both
/// winner orders (`a_first` and `b_first`), same-key same-intent after-receipt
/// replay, same-key changed-intent / changed-`settings_rev` `Conflict`, stale
/// same-revision loser rejection on reload, `revoked_replay` `Denied`, and
/// single successor converging to original source + final answer.
#[test]
fn d05_a30_replan_idempotency_conflict_competition_and_revoked_replay_c_normal_wp06() {
    bounded("d05_a30_replan_idempotency_and_competition", || {
        let prompt_a = indivisible_prompt_a();
        for (order, winner_key, loser_key) in [
            ("a_first", "a30-replan-a", "a30-replan-b"),
            ("b_first", "a30-replan-b", "a30-replan-a"),
        ] {
            let d = TextDomain::new();
            let (owner_a, step_parked, _small_rev) = setup_parked_a(&d, Mode::Default, 6);
            let q = d.open_queue();
            stage_and_activate(
                &q,
                d.token(),
                &format!("a30-{order}-large"),
                large_settings(limits(d.peer.port())),
            )
            .expect("activate large");
            let large_rev = q.session(d.token()).expect("session").settings_rev;

            // Concurrent same-revision competition held at Queue::pause before release.
            q.pause(true);
            let (first_res, second_res) = std::thread::scope(|s| {
                let q_ref = &q;
                let tok = d.token();
                let step_ref = &step_parked;
                let t1 =
                    s.spawn(move || q_ref.turn_replan_at(tok, winner_key, step_ref, large_rev));
                wait_depth(q_ref, 1);
                let t2 = s.spawn(move || q_ref.turn_replan_at(tok, loser_key, step_ref, large_rev));
                wait_depth(q_ref, 2);
                q_ref.pause(false);
                (
                    t1.join().expect("winner thread panicked"),
                    t2.join().expect("loser thread panicked"),
                )
            });

            let first = first_res.unwrap_or_else(|e| panic!("{order}: winner failed: {e:?}"));
            assert_eq!(
                second_res,
                Err(Error::Conflict),
                "{order}: concurrent same-revision competitor must lose with Conflict"
            );
            assert_eq!(
                first.generation, 0,
                "{order}: zero Call slots -> generation 0"
            );
            assert_eq!(
                q.call_snapshot(d.token(), &first.slot())
                    .expect("call_snapshot"),
                None,
                "{order}: approved handoff creates zero CallSnapshot"
            );
            assert_eq!(
                q.session(d.token()).expect("session").settings_rev,
                large_rev,
                "{order}: switch pointer matches large_rev"
            );
            let tv_win = q.turn(d.token(), &owner_a).expect("turn A");
            assert_eq!(tv_win.step, first, "{order}: single committed successor");
            assert_eq!(tv_win.settings_rev, large_rev, "{order}: turn settings_rev");
            assert_eq!(tv_win.end_reason, None, "{order}: end_reason none");

            // same_key_same_intent after-receipt replay returns identical StepRef.
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &step_parked, large_rev),
                Ok(first.clone()),
                "{order}: same-key after-receipt replay must return exact StepRef"
            );

            // same_key_changed_intent (different step or settings_rev) fails Conflict.
            let mut changed = step_parked.clone();
            changed.ordinal = 9;
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &changed, large_rev),
                Err(Error::Conflict),
                "{order}: same-key changed-step must fail Conflict"
            );
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &step_parked, large_rev + 1),
                Err(Error::Conflict),
                "{order}: same-key changed-settings_rev must fail Conflict"
            );
            close(q);

            // Cold reload: stale same-revision loser key still fails Conflict; winner replays.
            let q = d.open_queue();
            assert_eq!(
                q.turn_replan_at(d.token(), loser_key, &step_parked, large_rev),
                Err(Error::Conflict),
                "{order}: stale same-revision loser key must still fail Conflict after reload"
            );
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &step_parked, large_rev),
                Ok(first.clone()),
                "{order}: original-key replay persists after reload"
            );
            close(q);

            // revoked_replay: revoking read grant denies even original-key replay.
            set_read(&d.dir, &d.creds, &owner_a, false);
            let q = d.open_queue();
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &step_parked, large_rev),
                Err(Error::Denied),
                "{order}: revoked grant must deny original-key replay"
            );
            close(q);

            // Restoring grant restores idempotent original-key replay and completes A.
            set_read(&d.dir, &d.creds, &owner_a, true);
            let q = d.open_queue();
            assert_eq!(
                q.turn_replan_at(d.token(), winner_key, &step_parked, large_rev),
                Ok(first.clone()),
                "{order}: restored grant restores idempotent replay"
            );
            d.peer.reply(answer("单后继重规划胜出并完成对比回答。"));
            assert!(matches!(
                Runtime::new(&q, d.token()).advance(&first, KEY.into()),
                Ok(Yield::Output(_))
            ));
            assert_eq!(d.peer.count(), 1, "{order}: exactly one send");
            assert_eq!(
                read_original_text(&q, d.token(), &owner_a).as_deref(),
                Ok(prompt_a.as_str()),
                "{order}: original source bytes unchanged"
            );
            let tv_done = q.turn(d.token(), &owner_a).expect("turn A done");
            assert_eq!(tv_done.used, 1, "{order}: single debit");
            assert_eq!(
                tv_done.settings_rev, large_rev,
                "{order}: final settings_rev"
            );
            assert!(tv_done.output.is_some(), "{order}: final answer persisted");
            close(q);
        }
    });
}

/// d05 · a31: an existing `Uncertain` `CallSnapshot` blocks `turn_replan_at`;
/// identical-checkpoint `replace_turn_step` is refused with `Conflict`, while
/// bumping `grant_revision` produces a changed production checkpoint that
/// advances unsent `Prepared` `generation 0 -> 1` and rejects stale
/// `generation 0`; activating a different compatible configuration over an
/// unsent active `Prepared` step and calling `turn_replan_at` switches to
/// `generation + 1` and rejects any old-step send.
#[test]
fn d05_a31_existing_call_snapshot_blocks_replan_and_replace_step_generation_c_normal_wp06() {
    bounded("d05_a31_existing_call_and_generation", || {
        // Case 1: Uncertain CallSnapshot on slot blocks turn_replan_at.
        let d1 = TextDomain::new();
        let q1 = d1.open_queue();
        stage_and_activate(
            &q1,
            d1.token(),
            "a31-u-cfg",
            large_settings(limits(d1.peer.port())),
        )
        .expect("activate large");
        let (r1, step1) = accept_and_claim(&q1, d1.token(), "a31-u-t", PROMPT_B).expect("claim");
        // Truncated SSE stream without [DONE] leaves CallState::Uncertain.
        d1.peer
            .reply(stream(&[json!({"content": "partial"})], None));
        let y1 = Runtime::new(&q1, d1.token())
            .advance(&step1, KEY.into())
            .expect("advance truncated stream");
        assert_eq!(y1, Yield::Wait("Uncertain".into()));
        let snap1 = q1
            .call_snapshot(d1.token(), &step1.slot())
            .expect("call_snapshot")
            .expect("Uncertain snapshot present");
        assert_eq!(snap1.state, CallState::Uncertain);
        assert_eq!(d1.peer.count(), 1);

        stage_and_activate(
            &q1,
            d1.token(),
            "a31-u-cfg2",
            large_settings(limits(d1.peer.port())),
        )
        .expect("activate newer settings");
        let u_new_rev = q1.session(d1.token()).expect("session").settings_rev;
        let parked1 = q1.turn(d1.token(), &r1.source_id).expect("turn 1").step;
        assert_eq!(
            q1.turn_replan_at(d1.token(), "a31-u-replan", &parked1, u_new_rev),
            Err(Error::Conflict),
            "Uncertain CallSnapshot on slot must block turn_replan_at"
        );
        assert_eq!(d1.peer.count(), 1, "no new send after blocked replan");
        close(q1);

        // Case 2: Unsent Prepared CallSnapshot -> identical checkpoint refused,
        // changed checkpoint via grant_revision bump advances generation 0 -> 1.
        let d2 = TextDomain::new();
        let q2 = d2.open_queue();
        stage_and_activate(
            &q2,
            d2.token(),
            "a31-p-cfg",
            large_settings(limits(d2.peer.port())),
        )
        .expect("activate large");
        let (_r2, step2) = accept_and_claim(&q2, d2.token(), "a31-p-t", PROMPT_B).expect("claim");
        // Wrong credential fails at begin_step after prepare_step commits Prepared.
        let denied = Runtime::new(&q2, d2.token()).advance(&step2, "wrong-credential".into());
        assert_eq!(denied, Err(Error::Denied));
        assert_eq!(d2.peer.count(), 0, "Prepared step never transmitted");
        let prep_snap = q2
            .call_snapshot(d2.token(), &step2.slot())
            .expect("call_snapshot")
            .expect("Prepared snapshot present");
        assert_eq!(prep_snap.state, CallState::Prepared);
        assert_eq!(prep_snap.slot.generation, 0);

        // Identical checkpoint replacement is refused by src/sqlite/call.rs.
        assert_eq!(
            q2.replace_turn_step(d2.token(), "a31-replace-same", &step2, &prep_snap),
            Err(Error::Conflict),
            "identical-checkpoint replace_turn_step must fail Conflict"
        );

        // Accept an unrelated source and revoke its read grant to bump
        // domain.grant_revision without changing r2 access or step2.revision.
        let other = q2
            .accept_text(d2.token(), "a31-other-src", "unrelated source")
            .expect("accept unrelated source");
        close(q2);
        set_read(&d2.dir, &d2.creds, &other.source_id, false);

        let q2 = d2.open_queue();
        let gen1 = q2
            .replace_turn_step(d2.token(), "a31-replace-g1", &step2, &prep_snap)
            .expect("replace_turn_step advances generation on changed checkpoint");
        assert_eq!(gen1.slot.generation, 1);
        assert_eq!(gen1.state, CallState::Prepared);

        // Identical checkpoint on gen1 and stale generation 0 are both rejected.
        assert_eq!(
            q2.replace_turn_step(d2.token(), "a31-replace-g1-same", &step2, &gen1),
            Err(Error::Conflict),
            "identical-checkpoint replace_turn_step on gen1 must fail Conflict"
        );
        assert_eq!(
            q2.replace_turn_step(d2.token(), "a31-replace-stale", &step2, &prep_snap),
            Err(Error::Conflict),
            "stale generation 0 snapshot must be rejected"
        );
        assert_eq!(d2.peer.count(), 0);
        close(q2);

        // Case 3 (M-confirmed): active unsent Prepared before expiry -> activate
        // compatible new configuration, then turn_replan_at switches with
        // generation + 1 and rejects any old-step send.
        let d3 = TextDomain::new();
        let q3 = d3.open_queue();
        stage_and_activate(
            &q3,
            d3.token(),
            "a31-m-cfg1",
            large_settings(limits(d3.peer.port())),
        )
        .expect("activate cfg1");
        let (_r3, step3) = accept_and_claim(&q3, d3.token(), "a31-m-t", PROMPT_B).expect("claim");
        assert_eq!(
            Runtime::new(&q3, d3.token()).advance(&step3, "wrong-credential".into()),
            Err(Error::Denied)
        );
        let snap3 = q3
            .call_snapshot(d3.token(), &step3.slot())
            .expect("call_snapshot")
            .expect("Prepared snapshot present");
        assert_eq!(snap3.state, CallState::Prepared);
        assert_eq!(snap3.slot.generation, 0);

        stage_and_activate(
            &q3,
            d3.token(),
            "a31-m-cfg2",
            large_settings(limits(d3.peer.port())),
        )
        .expect("activate compatible cfg2");
        let new_rev3 = q3.session(d3.token()).expect("session").settings_rev;
        let step3_next = q3
            .turn_replan_at(d3.token(), "a31-m-replan", &step3, new_rev3)
            .expect("turn_replan_at on unsent Prepared switches generation");
        assert_eq!(step3_next.generation, step3.generation + 1);
        assert_eq!(
            q3.turn_replan_at(d3.token(), "a31-m-replan", &step3, new_rev3),
            Ok(step3_next.clone()),
            "original-key same-revision replay must return same successor"
        );
        assert_eq!(
            q3.turn_replan_at(d3.token(), "a31-m-replan", &step3, new_rev3 + 1),
            Err(Error::Conflict),
            "same-key changed settings_rev payload must fail Conflict"
        );
        assert_eq!(
            Runtime::new(&q3, d3.token()).advance(&step3, KEY.into()),
            Err(Error::Conflict),
            "old Prepared step must be rejected after handoff"
        );
        assert_eq!(d3.peer.count(), 0, "old Prepared step never sent");
        d3.peer.reply(answer("新代移交成功并完成单次发送与回答。"));
        assert!(matches!(
            Runtime::new(&q3, d3.token()).advance(&step3_next, KEY.into()),
            Ok(Yield::Output(_))
        ));
        assert_eq!(d3.peer.count(), 1, "new successor sent exactly once");
        let tv3 = q3.turn(d3.token(), &_r3.source_id).expect("turn 3");
        assert_eq!(tv3.used, 1, "single debit on successor");
        assert!(tv3.output.is_some(), "successor output persisted");
        close(q3);

        let q3 = d3.open_queue();
        assert_eq!(
            Runtime::new(&q3, d3.token()).advance(&step3, KEY.into()),
            Err(Error::Conflict),
            "old Prepared step still rejected after cold open"
        );
        assert!(
            q3.turn(d3.token(), &_r3.source_id)
                .expect("cold turn 3")
                .output
                .is_some(),
            "successor output persists after cold open"
        );
        close(q3);

        // Case 4 (inverse race): send intent commits first, so replan must not win.
        let d4 = TextDomain::new();
        let q4 = d4.open_queue();
        stage_and_activate(
            &q4,
            d4.token(),
            "a31-inv-cfg1",
            large_settings(limits(d4.peer.port())),
        )
        .expect("activate inv cfg1");
        let (r4, step4) = accept_and_claim(&q4, d4.token(), "a31-inv-t", PROMPT_B).expect("claim");
        d4.peer.reply(answer("发送意图先提交，不发生重规划。"));
        assert!(matches!(
            Runtime::new(&q4, d4.token()).advance(&step4, KEY.into()),
            Ok(Yield::Output(_))
        ));
        assert_eq!(d4.peer.count(), 1);
        stage_and_activate(
            &q4,
            d4.token(),
            "a31-inv-cfg2",
            large_settings(limits(d4.peer.port())),
        )
        .expect("activate inv cfg2");
        let inv_rev2 = q4.session(d4.token()).expect("inv session").settings_rev;
        assert_eq!(
            q4.turn_replan_at(d4.token(), "a31-inv-replan", &step4, inv_rev2),
            Err(Error::Conflict),
            "replan must lose when send intent already committed"
        );
        let tv4 = q4.turn(d4.token(), &r4.source_id).expect("turn 4");
        assert_eq!(tv4.used, 1);
        assert!(!tv4.controls.iter().any(|c| c == "Replanned"));
        assert_eq!(d4.peer.count(), 1);
        close(q4);

        // Case 5 (expired-unsent renewal boundary).
        use std::sync::atomic::{AtomicU64, Ordering};

        struct TestClock(Arc<AtomicU64>);
        impl TestClock {
            fn new(ms: u64) -> Self {
                crate::call::set_test_time(Some(ms));
                Self(Arc::new(AtomicU64::new(ms)))
            }
            fn set(&self, ms: u64) {
                self.0.store(ms, Ordering::SeqCst);
                crate::call::set_test_time(Some(ms));
            }
            fn shared(&self) -> Arc<AtomicU64> {
                Arc::clone(&self.0)
            }
        }
        impl Drop for TestClock {
            fn drop(&mut self) {
                crate::call::set_test_time(None);
            }
        }
        fn open_clocked(dir: &Path, clock: &TestClock) -> Queue {
            let shared = clock.shared();
            let config = Config {
                hook: Some(Arc::new(move |point| {
                    if matches!(point, "writer_started" | "before_dispatch") {
                        crate::call::set_test_time(Some(shared.load(Ordering::SeqCst)));
                    }
                })),
                ..Config::default()
            };
            Queue::open(dir, config).expect("open clocked queue")
        }

        let base_ms = crate::call::now_ms().expect("clock");
        let clock = TestClock::new(base_ms);

        let d5 = TextDomain::new();
        let q5 = open_clocked(&d5.dir, &clock);
        stage_and_activate(
            &q5,
            d5.token(),
            "a31-exp-cfg",
            large_settings(limits(d5.peer.port())),
        )
        .expect("activate exp cfg");
        let (r5, step5) = accept_and_claim(&q5, d5.token(), "a31-exp-t", PROMPT_B).expect("claim");
        assert_eq!(
            Runtime::new(&q5, d5.token()).advance(&step5, "wrong-credential".into()),
            Err(Error::Denied)
        );
        assert_eq!(
            d5.peer.count(),
            0,
            "expired-unsent Prepared never transmitted"
        );
        let prep5 = q5
            .call_snapshot(d5.token(), &step5.slot())
            .expect("call_snapshot")
            .expect("Prepared snapshot present");
        assert_eq!(prep5.state, CallState::Prepared);
        assert_eq!(prep5.slot.generation, 0);
        close(q5);

        // Advance past deadline and cold reopen so old Call becomes Closed ExpiredUnsent.
        clock.set(prep5.deadline_ms.saturating_add(1));
        let q5 = open_clocked(&d5.dir, &clock);
        let closed_status = q5
            .call_status(d5.token(), &step5.slot())
            .expect("call_status");
        assert_eq!(closed_status.snapshot.state, CallState::Closed);
        assert_eq!(
            closed_status.disposition,
            Some(crate::call::Disposition::ExpiredUnsent)
        );
        // call_status alone must not mutate turn state or snapshot status.
        let tv5_pre = q5.turn(d5.token(), &r5.source_id).expect("turn 5 pre");
        assert_eq!(tv5_pre.parked, None);
        assert_eq!(
            q5.call_status(d5.token(), &step5.slot())
                .expect("call_status repeat"),
            closed_status
        );

        // Runtime::advance on Closed parks ExpiredUnsent.
        assert_eq!(
            Runtime::new(&q5, d5.token()).advance(&step5, KEY.into()),
            Ok(Yield::Wait("ExpiredUnsent".into()))
        );
        let parked5 = q5
            .turn(d5.token(), &r5.source_id)
            .expect("turn 5 parked")
            .step;
        // turn_resume only recovers the active slot, creating no new Call.
        let resumed5 = q5
            .turn_resume(d5.token(), "a31-exp-resume", &parked5)
            .expect("turn_resume recovers active slot");
        assert_eq!(
            q5.call_snapshot(d5.token(), &resumed5.slot())
                .expect("call_snapshot after resume")
                .expect("old snapshot present")
                .state,
            CallState::Closed,
            "turn_resume must not create a new Call"
        );

        // Explicit renew_turn issues generation 1 Prepared while keeping prior slot Closed.
        let renewed = q5
            .renew_turn(
                d5.token(),
                "a31-exp-renew",
                &resumed5,
                &closed_status,
                "expired_unsent_renewal",
            )
            .expect("explicit renew_turn succeeds");
        assert_eq!(renewed.slot.generation, 1);
        assert_eq!(renewed.state, CallState::Prepared);
        assert_eq!(
            q5.renew_turn(
                d5.token(),
                "a31-exp-renew",
                &resumed5,
                &closed_status,
                "expired_unsent_renewal",
            ),
            Ok(renewed),
            "duplicate renew_turn must be idempotent"
        );
        let prior_after = q5
            .call_status(d5.token(), &step5.slot())
            .expect("prior call_status");
        assert_eq!(prior_after.snapshot.state, CallState::Closed);
        assert_eq!(
            prior_after.disposition,
            Some(crate::call::Disposition::ExpiredUnsent)
        );
        assert_eq!(
            d5.peer.count(),
            0,
            "zero sends across expired-unsent renewal"
        );
        assert_eq!(
            q5.turn(d5.token(), &r5.source_id)
                .expect("turn 5 after renew")
                .used,
            0,
            "zero debits across expired-unsent renewal"
        );
        close(q5);
    });
}

/// d05 · a40: deterministic concurrent mutual exclusion between
/// `turn_end_with_reason` and `turn_replan_at` at matching revision
/// (`end_first` vs `replan_first`), same-reason exact receipt replay,
/// changed-reason `Conflict`, `TurnView.end_reason` and `settings_rev`
/// assertions, and stale same-revision loser rejection after cold reopen.
#[test]
fn d05_a40_turn_end_vs_turn_replan_mutual_exclusion_c_normal_wp06() {
    bounded("d05_a40_turn_end_vs_replan", || {
        // end_first: concurrent turn_end_with_reason queued ahead of turn_replan_at.
        let d1 = TextDomain::new();
        let (owner1, step1, small_rev1) = setup_parked_a(&d1, Mode::Default, 6);
        let q1 = d1.open_queue();
        stage_and_activate(
            &q1,
            d1.token(),
            "a40-e-large",
            large_settings(limits(d1.peer.port())),
        )
        .expect("activate large");
        let large_rev1 = q1.session(d1.token()).expect("session 1").settings_rev;
        let end_key1 = "a40-end-key";
        let end_reason = "user_cancelled";
        let replan_loser1 = "a40-replan-race";
        q1.pause(true);
        let (end_res1, replan_res1) = std::thread::scope(|s| {
            let q_ref = &q1;
            let tok = d1.token();
            let step_ref = &step1;
            let t1 =
                s.spawn(move || q_ref.turn_end_with_reason(tok, end_key1, step_ref, end_reason));
            wait_depth(q_ref, 1);
            let t2 =
                s.spawn(move || q_ref.turn_replan_at(tok, replan_loser1, step_ref, large_rev1));
            wait_depth(q_ref, 2);
            q_ref.pause(false);
            (
                t1.join().expect("end thread panicked"),
                t2.join().expect("replan thread panicked"),
            )
        });
        let end_rc = end_res1.expect("turn_end_with_reason wins");
        assert_eq!(
            replan_res1,
            Err(Error::Conflict),
            "concurrent turn_replan_at must lose to turn_end_with_reason with Conflict"
        );
        assert_eq!(
            q1.turn_end_with_reason(d1.token(), end_key1, &step1, end_reason),
            Ok(end_rc.clone()),
            "same-key same-reason replay returns exact receipt"
        );
        assert_eq!(
            q1.turn_end_with_reason(d1.token(), end_key1, &step1, "timeout"),
            Err(Error::Conflict),
            "same-key changed-reason must fail Conflict"
        );
        let tv1 = q1.turn(d1.token(), &owner1).expect("turn 1");
        assert_eq!(tv1.parked.as_deref(), Some("Cancelled"));
        assert_eq!(tv1.end_reason.as_deref(), Some(end_reason));
        assert_eq!(tv1.settings_rev, small_rev1);
        let s1 = q1.session(d1.token()).expect("session 1");
        assert_eq!(s1.active, None);
        assert!(s1.inputs.iter().any(|i| i.owner == owner1 && i.closed));
        close(q1);

        let q1 = d1.open_queue();
        assert_eq!(
            q1.turn_replan_at(d1.token(), replan_loser1, &step1, large_rev1),
            Err(Error::Conflict),
            "stale same-revision turn_replan_at loser must still fail Conflict on reload"
        );
        assert_eq!(
            q1.turn_end_with_reason(d1.token(), end_key1, &step1, end_reason),
            Ok(end_rc),
            "turn_end_with_reason original-key replay persists on reload"
        );
        let s1_re = q1.session(d1.token()).expect("reopen session 1");
        assert!(s1_re.inputs.iter().any(|i| i.owner == owner1 && i.closed));
        let tv1_re = q1.turn(d1.token(), &owner1).expect("reopen turn 1");
        assert_eq!(tv1_re.parked.as_deref(), Some("Cancelled"));
        assert_eq!(tv1_re.end_reason.as_deref(), Some(end_reason));
        assert_eq!(tv1_re.settings_rev, small_rev1);
        assert_eq!(d1.peer.count(), 0);
        close(q1);

        // replan_first: concurrent turn_replan_at queued ahead of turn_end_with_reason.
        let d2 = TextDomain::new();
        let (owner2, step2, _) = setup_parked_a(&d2, Mode::Default, 6);
        let q2 = d2.open_queue();
        stage_and_activate(
            &q2,
            d2.token(),
            "a40-r-large",
            large_settings(limits(d2.peer.port())),
        )
        .expect("activate large");
        let large_rev2 = q2.session(d2.token()).expect("session 2").settings_rev;
        let replan_key2 = "a40-replan-key";
        let end_loser2 = "a40-end-race";
        q2.pause(true);
        let (replan_res2, end_res2) = std::thread::scope(|s| {
            let q_ref = &q2;
            let tok = d2.token();
            let step_ref = &step2;
            let t1 = s.spawn(move || q_ref.turn_replan_at(tok, replan_key2, step_ref, large_rev2));
            wait_depth(q_ref, 1);
            let t2 =
                s.spawn(move || q_ref.turn_end_with_reason(tok, end_loser2, step_ref, end_reason));
            wait_depth(q_ref, 2);
            q_ref.pause(false);
            (
                t1.join().expect("replan thread panicked"),
                t2.join().expect("end thread panicked"),
            )
        });
        let replanned = replan_res2.expect("turn_replan_at wins");
        assert_eq!(
            end_res2,
            Err(Error::Conflict),
            "concurrent turn_end_with_reason must lose to turn_replan_at with Conflict"
        );
        assert_eq!(
            q2.turn_replan_at(d2.token(), replan_key2, &step2, large_rev2),
            Ok(replanned.clone()),
            "turn_replan_at after-receipt replay returns exact StepRef"
        );
        let tv2 = q2.turn(d2.token(), &owner2).expect("turn 2");
        assert_eq!(tv2.end_reason, None);
        assert_eq!(tv2.settings_rev, large_rev2);
        close(q2);

        let q2 = d2.open_queue();
        assert_eq!(
            q2.turn_end_with_reason(d2.token(), end_loser2, &step2, end_reason),
            Err(Error::Conflict),
            "stale same-revision turn_end_with_reason loser must still fail Conflict on reload"
        );
        assert_eq!(
            q2.turn_replan_at(d2.token(), replan_key2, &step2, large_rev2),
            Ok(replanned.clone()),
            "turn_replan_at original-key replay persists on reload"
        );
        d2.peer.reply(answer("重规划优先胜出并完成对比回答。"));
        assert!(matches!(
            Runtime::new(&q2, d2.token()).advance(&replanned, KEY.into()),
            Ok(Yield::Output(_))
        ));
        let s2 = q2.session(d2.token()).expect("session 2");
        assert!(
            s2.inputs
                .iter()
                .any(|i| i.owner == owner2 && i.answered && i.closed)
        );
        close(q2);
    });
}

// ------------------------------------------------- SIGKILL handoff recovery

#[derive(Serialize, Deserialize)]
struct ReplanChildSeed {
    token: String,
    step: StepRef,
    settings_rev: u64,
}

fn replan_seed_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-d02-replan.json")
}

/// Child subprocess for SIGKILL at `before_commit` or `after_commit_before_receipt`
/// on `SIGKILL_REPLAN_KEY`.
fn replan_sigkill_child(ctx: ChildCtx) {
    let raw = fs::read(replan_seed_path(&ctx.dir)).expect("replan child seed");
    let seed: ReplanChildSeed = serde_json::from_slice(&raw).expect("replan child seed json");
    let ctx_arc = Arc::new(ctx);
    let hook_ctx = Arc::clone(&ctx_arc);
    let cfg = Config {
        hook: Some(Arc::new(move |point| {
            if point == "writer_started" {
                let c = Arc::clone(&hook_ctx);
                probe::on_boundary(move |stage, key| {
                    if stage == c.cut && key == SIGKILL_REPLAN_KEY {
                        c.hit_and_park(json!({ "stage": stage, "key": key }));
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&ctx_arc.dir, cfg).expect("child Queue::open");
    let res = q.turn_replan_at(
        &seed.token,
        SIGKILL_REPLAN_KEY,
        &seed.step,
        seed.settings_rev,
    );
    eprintln!(
        "replan SIGKILL cut {} not reached; result={res:?}",
        ctx_arc.cut
    );
    let _ = q.stop(WAIT);
}

fn run_replan_sigkill(att: &Attempt, name: &str, cut: &'static str, committed_at_kill: bool) {
    let peer = Peer::new();
    let dir = att.fresh_dir("domain").join("d");
    let creds = init_domain(&dir);
    let tok = creds.p.as_str();

    let q = open(&dir);
    stage_and_activate(&q, tok, "sk-small", small_settings(limits(peer.port())))
        .expect("activate small");
    let (ra, step_a) = accept_and_claim(&q, tok, "sk-a", &indivisible_prompt_a()).expect("claim A");
    assert_eq!(
        Runtime::new(&q, tok).advance(&step_a, KEY.into()),
        Ok(Yield::Wait("Capacity".into()))
    );
    let step_parked = q.turn(tok, &ra.source_id).expect("parked A").step;
    stage_and_activate(&q, tok, "sk-large", large_settings(limits(peer.port())))
        .expect("activate large");
    let large_rev = q.session(tok).expect("session").settings_rev;
    close(q);

    write_secret(
        &replan_seed_path(&dir),
        &serde_json::to_vec(&ReplanChildSeed {
            token: creds.p.clone(),
            step: step_parked.clone(),
            settings_rev: large_rev,
        })
        .expect("seed json"),
    );

    let test = libtest_name(module_path!(), name);
    let rep = run_child_and_kill(att, &test, cut, &dir);
    att.check(
        "sigkill_witness",
        ensure(
            rep.witness["detail"]["stage"].as_str() == Some(cut)
                && rep.witness["detail"]["key"].as_str() == Some(SIGKILL_REPLAN_KEY),
            || format!("unexpected witness: {}", rep.witness),
        ),
    );
    att.check(
        "zero_sends_at_kill",
        ensure(peer.count() == 0, || format!("peer count {}", peer.count())),
    );

    // Cold receipt lookup via Store BEFORE Queue::open (q.committed is only for standalone appends).
    let store = Store::open(&dir).expect("cold Store::open");
    let handle = store.authenticate(tok).expect("cold authenticate");
    let pre_receipt = handle
        .receipt(SIGKILL_REPLAN_KEY)
        .expect("cold receipt lookup");
    if let Some(ref rc) = pre_receipt {
        handle
            .verify_receipt(SIGKILL_REPLAN_KEY, rc)
            .expect("cold verify_receipt");
    }
    drop(store);
    att.check(
        "cold_receipt_matches_cut",
        ensure(pre_receipt.is_some() == committed_at_kill, || {
            format!(
                "pre_receipt_present={}, want {committed_at_kill}",
                pre_receipt.is_some()
            )
        }),
    );

    // Cold Queue reopen after SIGKILL: check turn/session visibility before re-entry.
    let q = open(&dir);
    let cold_tv = q.turn(tok, &ra.source_id).expect("cold turn A");
    let cold_session = q.session(tok).expect("cold session");
    if committed_at_kill {
        att.check(
            "after_commit_state_visible",
            ensure(
                cold_tv.parked.is_none()
                    && cold_tv.step.revision > step_parked.revision
                    && cold_tv.settings_rev == large_rev
                    && cold_tv.end_reason.is_none()
                    && cold_session.active.as_ref() == Some(&ra.source_id),
                || format!("expected replanned state on cold open, got {cold_tv:?}"),
            ),
        );
    } else {
        att.check(
            "before_commit_state_unchanged",
            ensure(
                cold_tv.parked.as_deref() == Some("Capacity")
                    && cold_tv.step == step_parked
                    && cold_session.active.is_none(),
                || format!("expected parked state on cold open, got {cold_tv:?}"),
            ),
        );
    }

    // Re-enter with the exact original replan key: succeeds once if before_commit,
    // or idempotently returns the committed StepRef if after_commit_before_receipt.
    let step_replanned = q
        .turn_replan_at(tok, SIGKILL_REPLAN_KEY, &step_parked, large_rev)
        .expect("original-key turn_replan_at after SIGKILL");
    if committed_at_kill {
        att.check(
            "after_commit_replay_exact_step",
            ensure(step_replanned == cold_tv.step, || {
                format!("replay {step_replanned:?} != committed {:?}", cold_tv.step)
            }),
        );
    } else {
        att.check(
            "before_commit_reentry_advances_revision",
            ensure(step_replanned.revision > step_parked.revision, || {
                format!("expected revision > {}", step_parked.revision)
            }),
        );
    }
    att.check(
        "stale_parked_rejected_after_recovery",
        ensure(
            Runtime::new(&q, tok).advance(&step_parked, KEY.into()) == Err(Error::Conflict),
            || "stale parked step must be rejected".into(),
        ),
    );
    close(q);

    // Check successful replay receipt after Queue closes.
    // post_receipt.source_id is the replan command's own logged source, not ra.source_id.
    let store = Store::open(&dir).expect("post-replay Store::open");
    let handle = store.authenticate(tok).expect("post-replay authenticate");
    let post_receipt = handle
        .receipt(SIGKILL_REPLAN_KEY)
        .expect("post-replay receipt lookup")
        .expect("replay receipt must exist");
    handle
        .verify_receipt(SIGKILL_REPLAN_KEY, &post_receipt)
        .expect("post-replay verify_receipt");
    let mapped_origin = handle
        .store
        .io
        .origin_at(&handle.actor, &post_receipt)
        .expect("post-replay origin_at");
    let mapped_step = handle
        .store
        .io
        .step_at(&handle.actor, &post_receipt, &step_parked)
        .expect("post-replay step_at");
    let origin_owner_ok = matches!(
        mapped_origin,
        crate::log::Origin::Turn(ref cmd) if cmd.owner == ra.source_id
    );
    drop(store);
    att.check(
        "post_replay_receipt_bounds",
        ensure(
            post_receipt.source_id != ra.source_id
                && origin_owner_ok
                && mapped_step == step_replanned
                && post_receipt.tx_seq > ra.tx_seq
                && post_receipt.event_seq > ra.event_seq
                && pre_receipt.as_ref().is_none_or(|pre| &post_receipt == pre),
            || format!(
                "post_receipt={post_receipt:?} pre_receipt={pre_receipt:?} mapped_step={mapped_step:?} step_replanned={step_replanned:?} origin_owner_ok={origin_owner_ok}"
            ),
        ),
    );

    // Advance the single recovered handoff to one final answer and reopen.
    let q = open(&dir);
    peer.reply(answer("SIGKILL 恢复后原键重规划唯一移交并完成回答。"));
    let out = Runtime::new(&q, tok)
        .advance(&step_replanned, KEY.into())
        .expect("advance recovered A");
    att.check(
        "recovered_output",
        ensure(matches!(out, Yield::Output(_)) && peer.count() == 1, || {
            format!("out={out:?} count={}", peer.count())
        }),
    );
    close(q);

    let q2 = open(&dir);
    let final_tv = q2.turn(tok, &ra.source_id).expect("final reopened turn A");
    att.check(
        "final_reopen_persisted",
        ensure(
            final_tv.output.is_some()
                && final_tv.parked.is_none()
                && final_tv.end_reason.is_none()
                && final_tv.settings_rev == large_rev
                && final_tv.used == 1,
            || format!("unexpected final turn after reopen: {final_tv:?}"),
        ),
    );
    close(q2);
}

#[test]
fn d05_replan_sigkill_before_commit_original_key_c_normal_wp06() {
    const N: &str = "d05_replan_sigkill_before_commit_original_key_c_normal_wp06";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return replan_sigkill_child(ctx);
    }
    let att = Attempt::new(
        N,
        Meta {
            path: "wp06_d02_sigkill",
            variant: N,
            family_row: "d05 a26 a30 SIGKILL before_commit",
            profile: "normal",
        },
    );
    att.guard(|| run_replan_sigkill(&att, N, "before_commit", false));
}

#[test]
fn d05_replan_sigkill_after_commit_before_receipt_original_key_c_normal_wp06() {
    const N: &str = "d05_replan_sigkill_after_commit_before_receipt_original_key_c_normal_wp06";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return replan_sigkill_child(ctx);
    }
    let att = Attempt::new(
        N,
        Meta {
            path: "wp06_d02_sigkill",
            variant: N,
            family_row: "d05 a26 a30 SIGKILL after_commit_before_receipt",
            profile: "normal",
        },
    );
    att.guard(|| run_replan_sigkill(&att, N, "after_commit_before_receipt", true));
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

/// Side-effect free admission gate: never reads key content or creates files.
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
    if real_key != key {
        return Err("key");
    }
    if real_key.starts_with(&real_dir) {
        return Err("key_inside");
    }
    let label = |k: &str| {
        env(k)
            .and_then(|v| v.into_string().ok())
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
    };
    let candidate = label(ENV_CANDIDATE).ok_or("candidate")?;
    let test_rev = label(ENV_TEST_REV).ok_or("test_rev")?;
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
    claim_shot(&gate.dir, profile, lane, &gate.candidate, &gate.test_rev);
    let run = Run {
        profile,
        lane,
        target: peer.map_or(Target::OpenCode, |p| Target::Loopback(p.port())),
        dir: gate.dir,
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
            "small_window": SMALL_WINDOW,
            "small_input": SMALL_INPUT,
            "large_window": LARGE_WINDOW,
            "safety": SAFETY_MARGIN,
            "prompt_a_sha256": digest(indivisible_prompt_a().as_bytes()),
            "prompt_b_sha256": digest(PROMPT_B.as_bytes()),
        })
        .to_string()
        .as_bytes(),
    )
}

fn claim_shot(dir: &Path, profile: Profile, lane: &str, candidate: &str, test_rev: &str) {
    let sentinel = json!({
        "case": "d02-M1-02",
        "profile": profile.as_str(),
        "lane": lane,
        "prompt_rev": PROMPT_REV,
        "test_def_sha256": test_definition_digest(),
        "token": random_id(),
        "created_ms": now_ms().expect("clock"),
        "pid": std::process::id(),
        "candidate": candidate,
        "test_rev": test_rev,
    });
    write_durable(
        &dir.join(SENTINEL),
        &serde_json::to_vec(&sentinel).expect("sentinel"),
    );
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
            let dir = root.join(format!("wp06-d02-{tag}-rehearsal-{}", random_id()));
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
            "case": "d02-M1-02",
            "lane": self.lane,
            "profile": self.profile.as_str(),
            "prompt_rev": PROMPT_REV,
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

/// Shared M1-02 driver for live normal, live fixture, offline normal, and offline fixture.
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
        }),
    );

    let prompt_a = indivisible_prompt_a();
    write_secret(&ev.join("input_a.txt"), prompt_a.as_bytes());
    write_secret(&ev.join("input_b.txt"), PROMPT_B.as_bytes());
    l.note(
        "inputs",
        json!({
            "a_len": prompt_a.len(),
            "a_sha256": digest(prompt_a.as_bytes()),
            "b_len": PROMPT_B.len(),
            "b_sha256": digest(PROMPT_B.as_bytes()),
        }),
    );

    // P1 identity & capability proof before any domain or intent.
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

    // 1. Activate validated small window.
    let small_cfg = small_settings(model_limits.clone());
    must(
        &l,
        "small_settings_validate",
        settings::validate(&small_cfg),
    );
    let (s_staged, s_act) = must(
        &l,
        "small_settings_activate",
        stage_and_activate(&q, &creds.p, "d02-small", small_cfg.clone()),
    );
    let actor = Actor::open(
        &l,
        &q,
        &creds,
        run.profile,
        speaker.clone(),
        observer.clone(),
        1,
    );
    let sess_small = must(&l, "session_small", actor.observe_session());
    let small_rev = sess_small.settings_rev;
    l.note(
        "settings_small",
        json!({
            "staged": s_staged.source_id,
            "activated": s_act.source_id,
            "settings_rev": small_rev,
            "window": SMALL_WINDOW,
            "input": SMALL_INPUT,
            "allowance": small_cfg.allowance,
        }),
    );

    // 2. Accept and claim indivisible input A under small window -> Capacity park, zero sends.
    let ra = must(&l, "a_accept", actor.accept("d02-a-accept", &prompt_a));
    let step_a0 = must(
        &l,
        "a_claim",
        q.claim_text(&creds.p, "d02-a-claim", &ra.source_id),
    );
    let a_park_run = drive_turn(
        &q,
        &creds.p,
        step_a0.clone(),
        &credential,
        small_cfg.allowance,
        Some(&ev),
        "a-park",
        None,
    );
    let tv_a_parked = must(&l, "a_turn_parked", actor.observe_turn(&ra.source_id));
    let sess_a_parked = must(&l, "session_a_parked", actor.observe_session());
    let a_input_parked = sess_a_parked
        .inputs
        .iter()
        .find(|i| i.owner == ra.source_id);
    let a_snap_parked = must(
        &l,
        "a_snap_parked",
        q.call_snapshot(&creds.p, &step_a0.slot()),
    );
    let peer_zero_after_a = peer.is_none_or(|p| p.count() == 0);
    l.check(
        "a_capacity_park_zero_sends",
        first_false(&[
            (
                matches!(&a_park_run.end, TurnEnd::Wait(w) if w == "Capacity"),
                "A yielded Wait(Capacity)",
            ),
            (peer_zero_after_a, "zero loopback sends for parked A"),
            (
                a_snap_parked.is_none(),
                "no CallSnapshot created for parked A",
            ),
            (tv_a_parked.used == 0, "zero quota used for parked A"),
            (
                tv_a_parked.parked.as_deref() == Some("Capacity"),
                "A parked reason is Capacity",
            ),
            (
                tv_a_parked.waits == ["Capacity"],
                "A waits contains Capacity",
            ),
            (
                a_input_parked.is_some_and(|i| {
                    i.claimed && !i.closed && !i.answered && i.parked.as_deref() == Some("Capacity")
                }),
                "SessionView input A retains claim and Capacity park",
            ),
            (
                sess_a_parked.active.is_none(),
                "single slot released on park",
            ),
        ]),
    );
    let step_a_parked = tv_a_parked.step.clone();
    let a_work_res = check_no_a_in_work(&sess_a_parked.work, &ra.source_id);
    let a_work_failed = a_work_res.is_err();
    l.check("a_no_misregistered_work_before_b", a_work_res);
    if a_work_failed {
        l.note(
            "aborted_before_next_send",
            json!({ "after_stage": "a_no_misregistered_work_before_b" }),
        );
        drop(actor);
        let _ = q.stop(WAIT);
        drop(q);
        return l.finish();
    }

    // Fixture observer non-participation & Master-only governance checks.
    if let Some(f) = &actor.fixture {
        check_fixture_observer_boundaries(
            &l,
            &actor,
            f,
            &ra.source_id,
            &step_a_parked,
            small_rev,
            large_settings(model_limits.clone()),
        );
    }

    // 3. Independent input B completes BEFORE larger window activation.
    let rb = must(&l, "b_accept", actor.accept("d02-b-accept", PROMPT_B));
    let step_b0 = must(
        &l,
        "b_claim",
        q.claim_text(&creds.p, "d02-b-claim", &rb.source_id),
    );
    if let Some(p) = peer {
        p.reply(answer(
            "幂等性是指同一操作重复执行多次，最终产生的结果与执行一次相同。",
        ));
    }
    let b_run = drive_turn(
        &q,
        &creds.p,
        step_b0,
        &credential,
        small_cfg.allowance,
        Some(&ev),
        "b",
        None,
    );
    record_turn_steps(&l, "b", &b_run, live);
    verify_completed_turn(&l, "b", &b_run, live);
    let tv_b_done = must(&l, "b_turn_done", actor.observe_turn(&rb.source_id));
    let sess_after_b = must(&l, "session_after_b", actor.observe_session());
    let b_input = sess_after_b.inputs.iter().find(|i| i.owner == rb.source_id);
    let a_still_parked_after_b = sess_after_b.inputs.iter().find(|i| i.owner == ra.source_id);
    l.check(
        "b_completed_before_switch_while_a_parked",
        first_false(&[
            (
                sess_after_b.settings_rev == small_rev,
                "B completed under original small settings_rev",
            ),
            (
                tv_b_done
                    .output
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                    && tv_b_done.parked.is_none()
                    && tv_b_done.used >= 1,
                "B published MainLog output with recorded debit",
            ),
            (
                b_input.is_some_and(|i| i.answered && i.closed && i.output.is_some()),
                "SessionView marks B answered and closed",
            ),
            (
                a_still_parked_after_b.is_some_and(|i| {
                    !i.answered && !i.closed && i.parked.as_deref() == Some("Capacity")
                }),
                "A remains parked while B completes",
            ),
        ]),
    );
    let sends_after_b = peer.map(Peer::count);
    let b_leak_res = check_b_wires_no_a_leak(&b_run);
    let b_leak_failed = b_leak_res.is_err();
    l.check("b_wire_no_a_leak", b_leak_res);
    let b_work_res = check_no_a_in_work(&sess_after_b.work, &ra.source_id);
    let b_work_failed = b_work_res.is_err();
    l.check("b_no_misregistered_a_work", b_work_res);
    if b_leak_failed || b_work_failed {
        l.note(
            "aborted_before_next_send",
            json!({ "after_stage": "b_wire_no_a_leak" }),
        );
        drop(actor);
        let _ = q.stop(WAIT);
        drop(q);
        return l.finish();
    }

    // 4. Master explicitly activates validated larger window -> sole pointer updates, ZERO auto-successor.
    let large_cfg = large_settings(model_limits.clone());
    must(
        &l,
        "large_settings_validate",
        settings::validate(&large_cfg),
    );
    let (l_staged, l_act) = must(
        &l,
        "large_settings_activate",
        stage_and_activate(&q, &creds.p, "d02-large", large_cfg.clone()),
    );
    let sess_after_switch = must(&l, "session_after_switch", actor.observe_session());
    let large_rev = sess_after_switch.settings_rev;
    let tv_a_after_switch = must(&l, "a_turn_after_switch", actor.observe_turn(&ra.source_id));
    let a_snap_after_switch = must(
        &l,
        "a_snap_after_switch",
        q.call_snapshot(&creds.p, &step_a_parked.slot()),
    );
    l.note(
        "settings_large",
        json!({
            "staged": l_staged.source_id,
            "activated": l_act.source_id,
            "settings_rev": large_rev,
            "window": LARGE_WINDOW,
        }),
    );
    l.check(
        "large_window_activated_zero_auto_successor",
        first_false(&[
            (
                large_rev > small_rev,
                "sole active settings pointer advanced",
            ),
            (
                sess_after_switch.staged.is_none(),
                "no pending staged pointer",
            ),
            (
                sess_after_switch.active.is_none(),
                "zero automatic active slot after switch",
            ),
            (
                tv_a_after_switch.step == step_a_parked
                    && tv_a_after_switch.parked.as_deref() == Some("Capacity"),
                "A stays parked at exact same StepRef after switch",
            ),
            (
                a_snap_after_switch.is_none(),
                "no automatic CallSnapshot for A after switch",
            ),
            (
                peer.map(Peer::count) == sends_after_b,
                "zero automatic sends after window switch",
            ),
        ]),
    );

    // 5. Master executes explicit turn_replan_at -> unique handoff, cumulative quota, stale rejected.
    let replan_key = "d02-a-replan";
    let step_a_replanned = must(
        &l,
        "a_turn_replan",
        q.turn_replan_at(&creds.p, replan_key, &step_a_parked, large_rev),
    );
    let step_a_replay = must(
        &l,
        "a_turn_replan_replay",
        q.turn_replan_at(&creds.p, replan_key, &step_a_parked, large_rev),
    );
    let stale_advance_err = Runtime::new(&q, &creds.p).advance(&step_a_parked, credential.clone());
    let stale_replan_err =
        q.turn_replan_at(&creds.p, "d02-a-replan-stale", &step_a_parked, large_rev);
    let a_snap_replanned = must(
        &l,
        "a_snap_replanned",
        q.call_snapshot(&creds.p, &step_a_replanned.slot()),
    );
    let tv_a_replanned = must(&l, "a_turn_replanned", actor.observe_turn(&ra.source_id));
    let sess_a_replanned = must(&l, "session_a_replanned", actor.observe_session());
    l.check(
        "a_explicit_replan_handoff",
        first_false(&[
            (
                step_a_replanned.owner == ra.source_id
                    && step_a_replanned.role == "Main"
                    && step_a_replanned.ordinal == step_a_parked.ordinal
                    && step_a_replanned.generation == 0
                    && step_a_replanned.revision > step_a_parked.revision,
                "unique handoff preserves owner/role/ordinal, generation 0, and advances revision",
            ),
            (
                a_snap_replanned.is_none(),
                "zero CallSnapshot before replanned A executes",
            ),
            (
                step_a_replay == step_a_replanned,
                "same-key replan replay returns identical StepRef",
            ),
            (
                stale_advance_err == Err(Error::Conflict)
                    && stale_replan_err == Err(Error::Conflict),
                "stale parked step rejected by advance and fresh-key replan",
            ),
            (
                tv_a_replanned.parked.is_none()
                    && tv_a_replanned.waits.is_empty()
                    && tv_a_replanned.settings_rev == large_rev
                    && tv_a_replanned.end_reason.is_none()
                    && tv_a_replanned.controls.iter().any(|c| c == "Replanned")
                    && tv_a_replanned.allowance == small_cfg.allowance
                    && tv_a_replanned.used == 0,
                "replanned turn cleared Capacity park, bound large_rev, and preserved cumulative quota",
            ),
            (
                sess_a_replanned.active.as_ref() == Some(&ra.source_id),
                "replanned A holds active slot",
            ),
        ]),
    );

    // 6. Drive replanned A to one final answer.
    if let Some(p) = peer {
        p.reply(answer(
            "推荐方案甲。依据一：单写入线程与事务提交边界确保崩溃后原键幂等无幽灵状态；依据二：实时授权复验与显式重规划保障超窗零发送与单回答收敛。",
        ));
    }
    let a_final_run = drive_turn(
        &q,
        &creds.p,
        step_a_replanned,
        &credential,
        small_cfg.allowance,
        Some(&ev),
        "a-final",
        None,
    );
    record_turn_steps(&l, "a_final", &a_final_run, live);
    verify_completed_turn(&l, "a_final", &a_final_run, live);

    let tv_a_final = must(&l, "a_turn_final", actor.observe_turn(&ra.source_id));
    let sess_final = must(&l, "session_final", actor.observe_session());
    write_secret(
        &ev.join("a-turn-final.json"),
        &serde_json::to_vec_pretty(&turn_json(&tv_a_final)).expect("turn json"),
    );
    write_secret(
        &ev.join("session-final.json"),
        &serde_json::to_vec_pretty(&session_json(&sess_final)).expect("session json"),
    );
    let a_input_final = sess_final.inputs.iter().find(|i| i.owner == ra.source_id);
    l.check(
        "a_final_answer_published",
        first_false(&[
            (
                tv_a_final
                    .output
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                    && tv_a_final.parked.is_none()
                    && tv_a_final.end_reason.is_none()
                    && tv_a_final.settings_rev == large_rev
                    && tv_a_final.used >= 1,
                "A published single final answer with recorded debit",
            ),
            (
                a_input_final.is_some_and(|i| i.answered && i.closed && i.output.is_some()),
                "SessionView marks A answered and closed",
            ),
            (
                sess_final.active.is_none(),
                "active slot released on completion",
            ),
            (
                read_original_text(&q, &creds.p, &ra.source_id).as_deref() == Ok(prompt_a.as_str()),
                "original A bytes unchanged",
            ),
            (
                read_original_text(&q, &creds.p, &rb.source_id).as_deref() == Ok(PROMPT_B),
                "original B bytes unchanged",
            ),
        ]),
    );

    // Gateway receipt accounting: exact on loopback, non-blocking UNKNOWN on live (§6).
    match peer {
        Some(p) => l.check(
            "loopback_authorized",
            ensure(
                p.authorized() && p.count() == b_run.steps.len() + a_final_run.steps.len(),
                || format!("authorized={} count={}", p.authorized(), p.count()),
            ),
        ),
        None => l.unknown(
            "gateway_receipts",
            "no independent server-side evidence binds gateway receive count",
            false,
        ),
    }

    // 7. Cold reopen persistence check.
    drop(actor);
    must(&l, "stop_before_reopen", q.stop(WAIT));
    drop(q);

    let q2 = open(&domain);
    let actor2 = Actor::open(
        &l,
        &q2,
        &creds,
        run.profile,
        speaker.clone(),
        observer.clone(),
        2,
    );
    let reopened_a = must(&l, "reopen_turn_a", actor2.observe_turn(&ra.source_id));
    let reopened_b = must(&l, "reopen_turn_b", actor2.observe_turn(&rb.source_id));
    let reopened_sess = must(&l, "reopen_session", actor2.observe_session());
    l.check(
        "cold_reopen_persisted",
        first_false(&[
            (
                turn_json(&reopened_a) == turn_json(&tv_a_final),
                "reopened turn A matches committed turn A",
            ),
            (
                turn_json(&reopened_b) == turn_json(&tv_b_done),
                "reopened turn B matches committed turn B",
            ),
            (
                session_json(&reopened_sess) == session_json(&sess_final),
                "reopened session matches committed session",
            ),
            (
                read_original_text(&q2, &creds.p, &ra.source_id).as_deref()
                    == Ok(prompt_a.as_str()),
                "original A bytes unchanged after cold reopen",
            ),
            (
                read_original_text(&q2, &creds.p, &rb.source_id).as_deref() == Ok(PROMPT_B),
                "original B bytes unchanged after cold reopen",
            ),
        ]),
    );
    l.check(
        "cold_reopen_no_misregistered_a_work",
        check_no_a_in_work(&reopened_sess.work, &ra.source_id),
    );
    drop(actor2);
    must(&l, "stop_final", q2.stop(WAIT));
    drop(q2);

    // 8. Scan run directory to prove zero credentials or tokens persisted.
    let secret_needles: Vec<(&str, &[u8])> = vec![
        ("api_credential", credential.as_bytes()),
        ("owner_token", creds.p.as_bytes()),
        ("grant_admin_token", creds.g.as_bytes()),
        ("speaker_token", speaker.as_bytes()),
        ("observer_token", observer.as_bytes()),
    ];
    match scan(&run.dir, &secret_needles) {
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

fn check_fixture_observer_boundaries(
    l: &Ledger,
    actor: &Actor<'_>,
    f: &Fixture<'_>,
    owner_a: &SourceId,
    step_a: &StepRef,
    settings_rev: u64,
    candidate_cfg: Settings,
) {
    let q = actor.q;
    let observer = actor.observer.as_str();
    let status_before = must(l, "obs_status_before", q.probe(WAIT));
    let sess_before = must(l, "obs_sess_before", f.observe_session(observer));
    let _turn_obs = must(l, "obs_turn_read", f.observe_turn(observer, owner_a));
    let status_after = must(l, "obs_status_after", q.probe(WAIT));
    let sess_after = must(l, "obs_sess_after", f.observe_session(observer));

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
                q.claim_text(observer, "obs-forbid-claim", owner_a) == Err(Error::Denied),
                "observer cannot claim_text",
            ),
            (
                q.settings_stage(observer, "obs-forbid-stage", candidate_cfg) == Err(Error::Denied),
                "observer cannot settings_stage",
            ),
            (
                q.turn_replan_at(observer, "obs-forbid-replan", step_a, settings_rev)
                    == Err(Error::Denied),
                "observer cannot turn_replan_at",
            ),
            (
                q.turn_end_with_reason(observer, "obs-forbid-end", step_a, "user_cancelled")
                    == Err(Error::Denied),
                "observer cannot turn_end_with_reason",
            ),
            (
                q.approval_decide(observer, "obs-forbid-approve", step_a, "b", true)
                    == Err(Error::Denied),
                "observer cannot approve",
            ),
            (
                q.acknowledge(observer, "obs-forbid-ack", "n1") == Err(Error::Denied),
                "observer cannot acknowledge notices",
            ),
            (
                q.input_review(observer, "obs-forbid-review", owner_a) == Err(Error::Denied),
                "observer cannot mark input_review",
            ),
            (
                f.observe_session(&actor.creds.q) == Err(Error::Denied),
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

fn verify_completed_turn(l: &Ledger, tag: &str, run: &TurnRun, live: bool) {
    match &run.end {
        TurnEnd::Output(_) => l.check(&format!("{tag}_outcome"), Ok(())),
        TurnEnd::Wait(w) if w == "Uncertain" => l.unknown(
            &format!("{tag}_outcome"),
            "Wait(Uncertain): only original attempt may be checked; nothing resent",
            true,
        ),
        TurnEnd::Wait(w) => l.check(
            &format!("{tag}_outcome"),
            Err(format!("Wait({w}) before Output")),
        ),
        TurnEnd::Error(e) => l.check(
            &format!("{tag}_outcome"),
            Err(format!("advance error {e:?}")),
        ),
        TurnEnd::Repeat => l.check(
            &format!("{tag}_outcome"),
            Err("Next returned already-advanced slot; not resent".into()),
        ),
        TurnEnd::Exhausted => l.check(
            &format!("{tag}_outcome"),
            Err("no formal answer within allowance".into()),
        ),
    }

    let complete = !run.steps.is_empty()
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
        ensure(complete, || format!("{tag}: incomplete step evidence")),
    );
    if !complete {
        return;
    }

    l.check(
        &format!("{tag}_call_snapshots"),
        run.steps.iter().enumerate().try_for_each(|(i, s)| {
            let snap = s.snap.as_ref().expect("checked");
            let wire = s.wire.as_deref().expect("checked");
            let stream = s.sse.as_ref().expect("checked");
            let saved = snap
                .saved
                .as_ref()
                .ok_or_else(|| format!("step {i}: missing Saved"))?;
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
            let body = s.body.as_ref().expect("checked");
            first_false(&[
                (body["model"] == MODEL, "bare model id"),
                (body["stream"] == true, "stream=true"),
                (
                    body["thinking"] == json!({"type": "disabled"}),
                    "thinking.type=disabled",
                ),
                (body["max_tokens"] == MAX_TOKENS, "max_tokens=2048"),
            ])
            .and_then(|()| check_five_tools(body))
            .map_err(|e| format!("{tag} step {i}: {e}"))
        }),
    );

    let stateless = run.steps.iter().enumerate().try_for_each(|(i, s)| {
        let body = s.body.as_ref().expect("checked");
        check_stateless_wire(body).map_err(|e| format!("{tag} step {i}: {e}"))
    });
    match stateless {
        Ok(()) => l.check(&format!("{tag}_stateless_transport"), Ok(())),
        Err(e) => l.unknown(&format!("{tag}_stateless_transport"), &e, true),
    }
}
