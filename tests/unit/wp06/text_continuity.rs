//! WP06 S5 · §5.8 continuity suite: d08 (T03-14), cross-turn same tool ID
//! (a35), a52 overlay/eviction both orders, and a16/a53 (WP05 a25) renewal with
//! a real prior committed local notification receipt at `ordinal >= 1`.
//!
//! Offline controlled loopback only (`Peer`). Business state is constructed
//! strictly through production APIs (`Store::create`, `Queue::accept_text`,
//! `Queue::accept_notice`, `Queue::claim_text`, `Queue::settings_stage`,
//! `Queue::settings_activate`, `Queue::turn_replan_at`, `Queue::turn_resume`,
//! `Queue::approval_decide`, `Queue::renew_turn`, `Queue::notice_page`, and
//! `Runtime::advance`). No direct SQL, no fake receipts/permits/steps, and no
//! `#[ignore]` tests.

use super::fixture::{Stages, answer, bounded, calls, close, set_read};
use super::text_fixture::{
    KEY, MAX_TOKENS, Peer, StepRecord, TurnEnd, accept_and_claim, drive_turn, eviction_settings,
    init_domain, limits, open, stage_and_activate, write_new,
};
use crate::call::{
    CallRole, CallSlot, CallState, CallStatus, Calls, Control, Disposition, Limit, Limits,
    ModelLimits, Snapshot, now_ms,
};
use crate::context::{CapabilityHealth, HealthGate, assemble_with};
use crate::main_turn::Op;
use crate::notification::{Inbox, Notice, NoticeFilter};
use crate::queue::{Config, Queue};
use crate::runtime::{Mode, ReadEvidence, Runtime, Settings, StepRef, TurnView, Yield};
use crate::settings;
use crate::tests::support::libtest_name;
use crate::types::{digest, random_id};
use crate::{Error, SourceId, probe};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const SMALL_WINDOW: u64 = 11_000;
const SMALL_INPUT: u64 = 8_400;
const LARGE_WINDOW: u64 = 32_768;
const SAFETY_MARGIN: u64 = 512;
const ALLOWANCE: u64 = 8;

const PROMPT_NOTIFY: &str = "仅在本地收件箱发布一次复议提醒";
const NOTICE_MSG: &str = "复议提醒：请跟进本次连续性复议事项。";
const CUT_AFTER_LOCAL_COMMIT: &str = "after_local_commit";
const CUT_RENEW_BEFORE_COMMIT: &str = "call_renew_before_commit";
const CUT_RENEW_AFTER_COMMIT: &str = "call_renew_after_commit";

const ENV_CHILD_TEST: &str = "WP06_CONT_CHILD_TEST";
const ENV_CHILD_DIR: &str = "WP06_CONT_CHILD_DIR";
const ENV_CHILD_TOKEN: &str = "WP06_CONT_CHILD_TOKEN";
const ENV_CHILD_KIND: &str = "WP06_CONT_CHILD_KIND";
const WITNESS_PREFIX: &[u8] = b"WP06-CONT-CUT-HIT ";
const SIGKILL: i32 = 9;
const PARENT_GONE_EXIT: i32 = 86;
const CHILD_CUTOFF: Duration = Duration::from_secs(60);

// ------------------------------------------------------------------ helpers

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

fn sized_settings(
    model_limits: ModelLimits,
    window: u64,
    input: Limit,
    retained: usize,
    mode: Mode,
) -> Settings {
    let mut cfg = eviction_settings(model_limits, window, retained);
    cfg.mode = mode;
    cfg.allowance = ALLOWANCE;
    cfg.budget.configured = Limits {
        window: Limit::Known(window),
        input,
        output: Limit::Known(MAX_TOKENS),
    };
    cfg.budget.output = MAX_TOKENS;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = SAFETY_MARGIN;
    settings::validate(&cfg).expect("settings validate");
    cfg
}

fn strict_large_settings(model_limits: ModelLimits, retained: usize) -> Settings {
    let native_in = model_limits.native.input;
    sized_settings(
        model_limits,
        LARGE_WINDOW,
        native_in,
        retained,
        Mode::Strict,
    )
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

fn unique_pending_command(view: &TurnView) -> &ReadEvidence {
    let pending: Vec<&ReadEvidence> = view
        .reads
        .iter()
        .filter(|r| r.result.is_none() && !r.paired)
        .collect();
    assert_eq!(pending.len(), 1, "expected exactly 1 pending ToolKey");
    pending[0]
}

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

// ------------------------------------------------------------ child kill

struct ContChildCtx {
    dir: PathBuf,
    test: String,
    token: String,
}

impl ContChildCtx {
    fn from_env(libtest: &str) -> Option<Self> {
        let test = std::env::var(ENV_CHILD_TEST).ok()?;
        assert_eq!(test, libtest, "SIGKILL child routed to wrong test");
        let get = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("missing {k}"));
        Some(Self {
            dir: PathBuf::from(get(ENV_CHILD_DIR)),
            test,
            token: get(ENV_CHILD_TOKEN),
        })
    }

    fn hit_and_park(&self, detail: Value) -> ! {
        let w = json!({
            "token": self.token,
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

fn seed_path(domain: &Path) -> PathBuf {
    domain.with_extension("wp06-cont-seed.json")
}

fn child_entry(ctx: ContChildCtx) {
    let raw = fs::read(seed_path(&ctx.dir)).expect("cont child seed");
    let sd: Value = serde_json::from_slice(&raw).expect("cont child seed json");
    let owner_tok = sd["token"].as_str().expect("token").to_owned();
    let owner = SourceId(sd["owner"].as_str().expect("owner").to_owned());
    let exp_cmd = sd["command_id"].as_str().expect("command_id").to_owned();
    let exp_call = sd["call_id"].as_str().expect("call_id").to_owned();
    let exp_resp = sd["response_id"].as_str().expect("response_id").to_owned();
    let prior_notices = sd["prior_notice_count"]
        .as_u64()
        .expect("prior_notice_count") as usize;

    let q = Arc::new(open(&ctx.dir));
    let view = q.turn(&owner_tok, &owner).expect("child turn view");
    let snap = q
        .call_snapshot(&owner_tok, &view.step.slot())
        .expect("child call_snapshot")
        .expect("prior Saved snapshot");
    assert_eq!(snap.state, CallState::Saved);

    let q_obs = Arc::clone(&q);
    let tok_obs = owner_tok.clone();
    let own_obs = owner.clone();
    let ctx_rc = std::rc::Rc::new(ctx);
    let at = std::rc::Rc::clone(&ctx_rc);
    let _stages = Stages::install_with(move |stage| {
        if stage == CUT_AFTER_LOCAL_COMMIT {
            let tv = q_obs.turn(&tok_obs, &own_obs).expect("cut turn view");
            let sess = q_obs.session(&tok_obs).expect("cut session view");
            let notices = parse_inbox(&sess.notices);
            let target = tv.reads.iter().find(|r| r.command_id == exp_cmd);
            let unsettled = tv
                .reads
                .iter()
                .filter(|r| r.result.is_none() && !r.paired)
                .count();
            let (notice_id, published_ms) = target
                .and_then(|r| r.result.as_ref())
                .and_then(|res| serde_json::from_str::<Value>(&res.content).ok())
                .map(|v| {
                    (
                        v["notice_id"].as_str().map(str::to_owned),
                        v["published_ms"].as_u64(),
                    )
                })
                .unwrap_or((None, None));
            at.hit_and_park(json!({
                "stage": stage,
                "command_id": target.map(|r| r.command_id.as_str()),
                "call_id": target.map(|r| r.call_id.as_str()),
                "response_id": target.map(|r| r.response_id.as_str()),
                "expected_command_id": exp_cmd,
                "expected_call_id": exp_call,
                "expected_response_id": exp_resp,
                "notice_count": notices.len(),
                "expected_notice_count": prior_notices + 1,
                "consumed": sess.consumed,
                "unsettled_count": unsettled,
                "notice_id": notice_id,
                "published_ms": published_ms,
                "prior_saved": true,
            }));
        }
    });
    let res = Runtime::new(&q, &owner_tok).advance(&view.step, String::new());
    probe::observe(|_| {});
    eprintln!("cut after_local_commit not reached; res={res:?}");
    let _ = q.stop(Duration::from_secs(10));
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

fn reap_child(
    ev: &Path,
    mut g: ChildGuard,
    (out_t, err_t): Pipes,
) -> io::Result<std::process::ExitStatus> {
    let _ = g.child.kill();
    let status = g.child.wait();
    g.reaped = true;
    drop(g);
    let _ = write_new(&ev.join("child.stdout"), &out_t.join().unwrap_or_default());
    let _ = write_new(&ev.join("child.stderr"), &err_t.join().unwrap_or_default());
    status
}

fn spawn_and_kill_after_local_commit(
    ev: &Path,
    libtest: &str,
    domain: &Path,
) -> (Value, Option<i32>) {
    let token = random_id();
    let exe = std::env::current_exe().expect("current_exe");
    let mut cmd = Command::new(exe);
    cmd.args([
        libtest,
        "--exact",
        "--include-ignored",
        "--nocapture",
        "--test-threads=1",
    ])
    .env(ENV_CHILD_TEST, libtest)
    .env(ENV_CHILD_DIR, domain)
    .env(ENV_CHILD_TOKEN, &token)
    .current_dir(domain)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd.spawn().expect("child spawn");
    let stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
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
        other => {
            let _ = reap_child(ev, guard, pipes);
            panic!("child did not hit cut after_local_commit: {other:?}");
        }
    };
    let witness: Value = serde_json::from_str(&line).expect("witness json");
    assert_eq!(witness["token"].as_str(), Some(token.as_str()));
    assert_eq!(witness["test"].as_str(), Some(libtest));
    assert_eq!(witness["pid"].as_u64(), Some(u64::from(guard.child.id())));
    assert!(guard.child.try_wait().expect("try_wait").is_none());
    guard.child.kill().expect("SIGKILL child");
    let status = reap_child(ev, guard, pipes).expect("reap child");
    (witness, status.signal())
}

fn renew_child_entry(ctx: ContChildCtx) {
    let dir = ctx.dir.clone();
    let raw = fs::read(seed_path(&dir)).expect("renew child seed");
    let sd: Value = serde_json::from_slice(&raw).expect("renew child seed json");
    let clock_ms = sd["clock_ms"].as_u64().expect("clock_ms");
    let owner_tok = sd["token"].as_str().expect("token").to_owned();
    let resumed: StepRef =
        serde_json::from_value(sd["resumed_step"].clone()).expect("resumed_step");
    let closed: CallStatus =
        serde_json::from_value(sd["closed_status"].clone()).expect("closed_status");
    let renew_key = sd["renew_key"].as_str().expect("renew_key").to_owned();
    let basis = sd["basis"].as_str().expect("basis").to_owned();
    let cut_stage = sd["cut_stage"].as_str().expect("cut_stage").to_owned();

    let clock = TestClock::new(clock_ms);
    let shared = clock.shared();
    let key_watch = renew_key.clone();
    let stage_watch = cut_stage.clone();
    let ctx_slot = Arc::new(Mutex::new(Some(ctx)));
    let cfg = Config {
        hook: Some(Arc::new(move |point| {
            if matches!(point, "writer_started" | "before_dispatch") {
                crate::call::set_test_time(Some(shared.load(Ordering::SeqCst)));
            }
            if point == "writer_started" {
                let kw = key_watch.clone();
                let sw = stage_watch.clone();
                let ctx_cell = Arc::clone(&ctx_slot);
                probe::on_boundary(move |stage, key| {
                    if stage == sw && key == kw {
                        let Some(ctx) = ctx_cell.lock().expect("ctx lock").take() else {
                            return;
                        };
                        ctx.hit_and_park(json!({
                            "stage": stage,
                            "key": key,
                            "clock_ms": clock_ms,
                        }));
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dir, cfg).expect("open renew child queue");
    let res = q.renew_turn(&owner_tok, &renew_key, &resumed, &closed, &basis);
    probe::on_boundary(|_, _| {});
    eprintln!("renew cut {cut_stage} not reached; res={res:?}");
    let _ = q.stop(Duration::from_secs(10));
}

fn spawn_and_kill_renew(
    ev: &Path,
    libtest: &str,
    domain: &Path,
    kind: &str,
) -> (Value, Option<i32>) {
    let token = random_id();
    let exe = std::env::current_exe().expect("current_exe");
    let mut cmd = Command::new(exe);
    cmd.args([
        libtest,
        "--exact",
        "--include-ignored",
        "--nocapture",
        "--test-threads=1",
    ])
    .env(ENV_CHILD_TEST, libtest)
    .env(ENV_CHILD_DIR, domain)
    .env(ENV_CHILD_TOKEN, &token)
    .env(ENV_CHILD_KIND, kind)
    .current_dir(domain)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd.spawn().expect("renew child spawn");
    let stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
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
        other => {
            let _ = reap_child(ev, guard, pipes);
            panic!("renew child did not hit cut {kind}: {other:?}");
        }
    };
    let witness: Value = serde_json::from_str(&line).expect("renew witness json");
    assert_eq!(witness["token"].as_str(), Some(token.as_str()));
    assert_eq!(witness["test"].as_str(), Some(libtest));
    assert_eq!(witness["pid"].as_u64(), Some(u64::from(guard.child.id())));
    assert!(guard.child.try_wait().expect("try_wait").is_none());
    guard.child.kill().expect("SIGKILL renew child");
    let status = reap_child(ev, guard, pipes).expect("reap renew child");
    (witness, status.signal())
}

// ------------------------------------------------------------------ d08

/// d08 (T03-14): A parked on Capacity -> B correction -> C publishes local
/// notice + SIGKILL at `after_local_commit` (lost receipt) + cold reopen +
/// C completes -> activate large window -> explicit replan A -> D follow-up.
/// Verifies B, C, A, D closure order, original source ordering, B correction
/// visible to A, C evicted and never resurrected, and C notice unique/unread.
#[test]
fn d08_series_a_park_b_correct_c_notify_sigkill_replan_a_d_followup_c_normal_wp06() {
    const NAME: &str =
        "d08_series_a_park_b_correct_c_notify_sigkill_replan_a_d_followup_c_normal_wp06";
    let test = libtest_name(module_path!(), NAME);
    if let Some(ctx) = ContChildCtx::from_env(&test) {
        child_entry(ctx);
        return;
    }

    bounded(NAME, move || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-d08-")
            .tempdir()
            .expect("tempdir");
        let ev = tmp.path().join("ev");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&ev)
            .expect("ev dir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();

        let q = open(&dir);
        let small = sized_settings(
            limits(peer.port()),
            SMALL_WINDOW,
            Limit::Known(SMALL_INPUT),
            1,
            Mode::Strict,
        );
        stage_and_activate(&q, tok, "d08-small", small).expect("activate small");

        // 1. A parked on Capacity (0 sends, 0 CallSnapshots).
        let (ra, step_a0) =
            accept_and_claim(&q, tok, "d08-a", &indivisible_prompt_a()).expect("claim A");
        assert_eq!(
            Runtime::new(&q, tok).advance(&step_a0, KEY.into()),
            Ok(Yield::Wait("Capacity".into()))
        );
        assert_eq!(peer.count(), 0);
        assert_eq!(q.call_snapshot(tok, &step_a0.slot()).expect("snap A"), None);
        let step_a_parked = q.turn(tok, &ra.source_id).expect("turn A").step;
        let seq_a = q
            .session(tok)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == ra.source_id)
            .expect("A input")
            .seq;

        // 2. B correction completes first.
        let (rb, step_b0) =
            accept_and_claim(&q, tok, "d08-b", "更正：最终方案代号改为 CODE-NEW-42。")
                .expect("claim B");
        peer.reply(answer("已记录更正：最终方案代号为 CODE-NEW-42。"));
        let b_run = drive_turn(&q, tok, step_b0, KEY, ALLOWANCE, None, "d08b", None);
        assert!(matches!(b_run.end, TurnEnd::Output(_)));
        let sess_after_b = q.session(tok).expect("sess after B");
        let close_b = *sess_after_b.close_seq.last().expect("close_b");
        let seq_b = sess_after_b
            .inputs
            .iter()
            .find(|i| i.owner == rb.source_id)
            .expect("B input")
            .seq;
        assert!(seq_a < seq_b, "original source order preserved: A before B");

        // 3. C requests local reminder -> strict approval -> SIGKILL after_local_commit.
        let (rc, step_c0) = accept_and_claim(&q, tok, "d08-c", PROMPT_NOTIFY).expect("claim C");
        let tv_c0 = q.turn(tok, &rc.source_id).expect("turn C");
        let basis_c = source_ref(&tv_c0.candidate, &rc.source_id);
        peer.reply(calls(&[(
            "call_d08_notify",
            "master_notify",
            &notify_args(&basis_c, NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, tok).advance(&step_c0, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        let parked_c = q.turn(tok, &rc.source_id).expect("parked C");
        let binding_c = parked_c.pending.clone().expect("binding C");
        q.approval_decide(tok, "d08-c-approve", &parked_c.step, &binding_c, true)
            .expect("approve C");
        let dec_c = q.turn(tok, &rc.source_id).expect("dec C");
        let cmd_c = unique_pending_command(&dec_c).clone();
        q.turn_resume(tok, "d08-c-resume", &dec_c.step)
            .expect("resume C");
        let sends_before_kill = peer.count();
        close(q);

        let seed = seed_path(&dir);
        fs::write(
            &seed,
            serde_json::to_vec(&json!({
                "token": tok,
                "owner": rc.source_id.0,
                "command_id": cmd_c.command_id,
                "call_id": cmd_c.call_id,
                "response_id": cmd_c.response_id,
                "prior_notice_count": 0usize,
            }))
            .expect("seed json"),
        )
        .expect("write seed");
        let (witness, signal) = spawn_and_kill_after_local_commit(&ev, &test, &dir);
        let _ = fs::remove_file(&seed);
        assert_eq!(signal, Some(SIGKILL));
        let d = &witness["detail"];
        assert_eq!(d["stage"].as_str(), Some(CUT_AFTER_LOCAL_COMMIT));
        assert_eq!(d["command_id"].as_str(), Some(cmd_c.command_id.as_str()));
        assert_eq!(d["call_id"].as_str(), Some(cmd_c.call_id.as_str()));
        assert_eq!(d["response_id"].as_str(), Some(cmd_c.response_id.as_str()));
        assert_eq!(d["notice_count"].as_u64(), Some(1));
        assert_eq!(d["consumed"].as_u64(), Some(1));
        assert_eq!(d["unsettled_count"].as_u64(), Some(0));
        assert_eq!(
            peer.count(),
            sends_before_kill,
            "child sent nothing to peer"
        );

        // Cold reopen C: once-only notice committed, unread, unpaired ToolKey recovered.
        let q = open(&dir);
        let sess_cold_c = q.session(tok).expect("cold session C");
        let cold_notices = parse_inbox(&sess_cold_c.notices);
        assert_eq!(cold_notices.len(), 1);
        assert_eq!(sess_cold_c.consumed, 1);
        let orig_notice = cold_notices[0].clone();
        assert!(orig_notice.read_ms.is_none());
        assert!(orig_notice.presented.is_empty());
        assert_eq!(d["notice_id"].as_str(), Some(orig_notice.id.as_str()));
        assert_eq!(d["published_ms"].as_u64(), Some(orig_notice.published_ms));

        let tv_cold_c = q.turn(tok, &rc.source_id).expect("cold turn C");
        let row_c = tv_cold_c
            .reads
            .iter()
            .find(|r| r.command_id == cmd_c.command_id)
            .expect("recovered ToolKey");
        assert!(!row_c.paired);
        assert!(row_c.result.is_some());

        peer.reply(answer("已在本地收件箱发布一次复议提醒，通知保持未读。"));
        let stages = Stages::install();
        let c_rec = drive_turn(
            &q,
            tok,
            tv_cold_c.step,
            KEY,
            ALLOWANCE,
            None,
            "d08crec",
            None,
        );
        let extra_c_commits = stages.count(CUT_AFTER_LOCAL_COMMIT);
        probe::observe(|_| {});
        assert!(matches!(c_rec.end, TurnEnd::Output(_)));
        assert_eq!(
            extra_c_commits, 0,
            "C recovery performs zero extra local commits"
        );

        let sess_after_c = q.session(tok).expect("sess after C");
        let close_c = *sess_after_c.close_seq.last().expect("close_c");
        let seq_c = sess_after_c
            .inputs
            .iter()
            .find(|i| i.owner == rc.source_id)
            .expect("C input")
            .seq;
        assert!(close_b < close_c, "closure order: B before C");
        assert!(seq_b < seq_c, "source order: B before C");

        // 4. Activate large window (retained_groups=1): A stays parked (no auto-successor).
        let large = strict_large_settings(limits(peer.port()), 1);
        stage_and_activate(&q, tok, "d08-large", large).expect("activate large");
        let large_rev = q.session(tok).expect("sess large").settings_rev;
        let sends_before_replan = peer.count();
        assert_eq!(
            q.turn(tok, &ra.source_id)
                .expect("A still parked")
                .parked
                .as_deref(),
            Some("Capacity")
        );
        assert_eq!(q.session(tok).expect("sess").active, None);

        // 5. Explicit replan A -> drive to completion -> B correction ref exposed in trusted context.
        let step_a_replanned = q
            .turn_replan_at(tok, "d08-a-replan", &step_a_parked, large_rev)
            .expect("replan A");
        peer.reply(answer("推荐方案甲，已核对后续更正记录。"));
        let a_run = drive_turn(
            &q,
            tok,
            step_a_replanned,
            KEY,
            ALLOWANCE,
            None,
            "d08a",
            None,
        );
        assert!(matches!(a_run.end, TurnEnd::Output(_)));
        assert_eq!(peer.count(), sends_before_replan + 1);

        let a_body = a_run.steps[0].body.as_ref().expect("A wire body");
        let a_candidate = q.turn(tok, &ra.source_id).expect("turn A done").candidate;
        let expected_b_ref = source_ref(&a_candidate, &rb.source_id);
        let a_trusted_str = a_body["messages"]
            .as_array()
            .expect("messages")
            .iter()
            .filter_map(|m| m["content"].as_str())
            .find(|c| c.contains("later_user_sources_to_check_for_corrections"))
            .expect("trusted dynamic block in A wire");
        let a_trusted: Value = serde_json::from_str(a_trusted_str).expect("trusted json");
        let later_has_b = a_trusted["later_user_sources_to_check_for_corrections"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|x| x["ref"] == expected_b_ref));
        assert!(later_has_b, "A wire must expose later correction B ref");

        let sess_after_a = q.session(tok).expect("sess after A");
        let close_a = *sess_after_a.close_seq.last().expect("close_a");
        assert!(
            close_b < close_c && close_c < close_a,
            "closure order: B, C, A"
        );

        // 6. D follow-up completes -> C evicted (retained_groups=1) and NOT resurrected.
        let (rd, step_d0) = accept_and_claim(&q, tok, "d08-d", "追问：请简要确认刚才的方案结论。")
            .expect("claim D");
        peer.reply(answer("已确认最终结论为方案甲。"));
        let d_run = drive_turn(&q, tok, step_d0, KEY, ALLOWANCE, None, "d08d", None);
        assert!(matches!(d_run.end, TurnEnd::Output(_)));

        let sess_after_d = q.session(tok).expect("sess after D");
        let close_d = *sess_after_d.close_seq.last().expect("close_d");
        assert!(close_a < close_d, "closure order: A before D");
        assert!(
            sess_after_d.evicted.contains(&rc.source_id),
            "C must be evicted once retained_groups=1 is exceeded"
        );
        assert!(
            !sess_after_d
                .history
                .iter()
                .any(|(u, _)| u.source == rc.source_id),
            "evicted C must not remain in history"
        );
        let d_wire = d_run.steps[0].body.as_ref().expect("D wire").to_string();
        assert!(
            !d_wire.contains(PROMPT_NOTIFY),
            "evicted C prompt must not be resurrected into D wire"
        );

        let final_notices = parse_inbox(&sess_after_d.notices);
        assert_eq!(
            final_notices,
            vec![orig_notice.clone()],
            "C notice once-only and unread"
        );
        assert_eq!(sess_after_d.consumed, 1);
        close(q);

        // Cold reopen confirms continuity state persists.
        let q2 = open(&dir);
        let s2 = q2.session(tok).expect("cold final session");
        assert!(s2.evicted.contains(&rc.source_id));
        assert_eq!(parse_inbox(&s2.notices), vec![orig_notice]);
        assert_eq!(s2.consumed, 1);
        for owner in [&ra.source_id, &rb.source_id, &rc.source_id, &rd.source_id] {
            assert!(
                s2.inputs
                    .iter()
                    .any(|i| &i.owner == owner && i.answered && i.closed),
                "owner {owner:?} must remain answered & closed after reopen"
            );
        }
        close(q2);
    });
}

// ------------------------------------------------ a35 & a52 both orders

/// Cross-turn same tool call ID isolation (a35) + a52 concurrent same-revision
/// claim serialization (`Queue::pause`) and both commit orders
/// (`other_turn_first` and `this_turn_first`) with lost-revision detection,
/// delta recomputation via `assemble_with`, monotone evictions, retained order,
/// and `evicted_replay` non-resurrection.
#[test]
fn d08_cross_turn_same_tool_id_and_a52_overlay_both_orders_c_normal_wp06() {
    bounded("d08_cross_turn_same_tool_id_and_a52_overlay", || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-a35-a52-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();

        let q = open(&dir);
        let cfg = strict_large_settings(limits(peer.port()), 2);
        stage_and_activate(&q, tok, "a35-cfg", cfg.clone()).expect("activate");

        let shared_call_id = "call_shared_1";

        // Turn 1: master_notify with `call_shared_1`.
        let r1 = q
            .accept_notice(
                tok,
                "a35-t1-acc",
                "发布机会一提醒",
                "org",
                "purpose",
                "opp-1",
            )
            .expect("accept t1");
        let step1 = q
            .claim_text(tok, "a35-t1-claim", &r1.source_id)
            .expect("claim t1");
        let tv1_init = q.turn(tok, &r1.source_id).expect("tv1 init");
        let basis1 = source_ref(&tv1_init.candidate, &r1.source_id);
        peer.reply(calls(&[(
            shared_call_id,
            "master_notify",
            &notify_args(&basis1, NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, tok).advance(&step1, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        let p1 = q.turn(tok, &r1.source_id).expect("p1");
        q.approval_decide(
            tok,
            "a35-t1-app",
            &p1.step,
            p1.pending.as_deref().expect("b1"),
            true,
        )
        .expect("approve t1");
        let res1 = q
            .turn_resume(
                tok,
                "a35-t1-res",
                &q.turn(tok, &r1.source_id).expect("t").step,
            )
            .expect("resume t1");
        peer.reply(answer("第一轮提醒发布完成。"));
        let run1 = drive_turn(&q, tok, res1, KEY, ALLOWANCE, None, "a35t1", None);
        assert!(matches!(run1.end, TurnEnd::Output(_)));
        let tv1_done = q.turn(tok, &r1.source_id).expect("tv1 done");
        let row1 = tv1_done
            .reads
            .iter()
            .find(|r| r.call_id == shared_call_id)
            .expect("t1 read row");
        assert!(row1.paired);

        // Turn 2: log_list with the EXACT SAME `call_shared_1`.
        let (r2, step2) =
            accept_and_claim(&q, tok, "a35-t2", "第二轮请列出可读来源。").expect("claim t2");
        peer.reply(calls(&[(shared_call_id, "log_list", "{}")]));
        peer.reply(answer("第二轮来源列表查询完成。"));
        let run2 = drive_turn(&q, tok, step2, KEY, ALLOWANCE, None, "a35t2", None);
        assert!(matches!(run2.end, TurnEnd::Output(_)));
        let tv2_done = q.turn(tok, &r2.source_id).expect("tv2 done");
        let row2 = tv2_done
            .reads
            .iter()
            .find(|r| r.call_id == shared_call_id)
            .expect("t2 read row");
        assert!(row2.paired);

        // Distinct response_id and command_id despite identical call_id.
        assert_ne!(
            row1.response_id, row2.response_id,
            "response_id must differ across turns"
        );
        assert_ne!(
            row1.command_id, row2.command_id,
            "command_id must differ across turns"
        );
        assert_ne!(
            row1.result.as_ref().expect("r1").content,
            row2.result.as_ref().expect("r2").content,
            "tool results must not bleed across turns"
        );
        let sess = q.session(tok).expect("sess");
        assert_eq!(
            parse_inbox(&sess.notices).len(),
            1,
            "no duplicate notice from turn 2"
        );
        assert_eq!(sess.consumed, 1);

        // a52 overlay: `for_step` never backdates later turn into earlier input's prefix.
        let s_for_1 = sess.for_step(&r1.source_id).expect("for_step r1");
        assert!(
            !s_for_1
                .history
                .iter()
                .any(|(u, _)| u.source == r2.source_id),
            "later turn r2 must never be backdated into r1 prefix"
        );

        // Internal `SessionView` state-transition proof ONLY (NOT a real concurrent
        // Queue commit-order proof): production `SessionView::require_slot`
        // (`src/session.rs:662`) enforces single-slot exclusion (`active.is_some()`
        // -> `Error::Busy`, non-head FIFO `fresh` -> `Error::Conflict`), so two
        // distinct turns cannot both be active and commit `Op::Output` against the
        // same `session.revision` via `Queue`. See the separate real-`Queue` tests
        // below for production exclusion, interleaved revision advancement, real
        // eviction, and cold replay.
        // a52 both orders: accept two distinct turns (r3 and r4) at the exact
        // same starting revision `rev0` with history = [r1, r2], retained = 2.
        let r3 = q
            .accept_text(tok, "a52-t3", "第三轮用于并发与叠加裁剪检查。")
            .expect("accept r3");
        let r4 = q
            .accept_text(tok, "a52-t4", "第四轮用于并发与叠加裁剪检查。")
            .expect("accept r4");
        let base_sess = q.session(tok).expect("base session at rev0");
        let rev0 = base_sess.revision;
        assert_eq!(base_sess.history.len(), 2, "r1 and r2 committed at rev0");
        assert!(base_sess.evicted.is_empty(), "no eviction yet at rev0");

        // 1. Live concurrent same-revision claim admission via Queue::pause:
        // single-slot `SessionView::require_slot` admits exactly one turn.
        q.pause(true);
        let (r3_id, r4_id) = (r3.source_id.clone(), r4.source_id.clone());
        let (res_r3, res_r4) = thread::scope(|s| {
            let h3 = s.spawn(|| q.claim_text(tok, "a52-claim-r3", &r3_id));
            let h4 = s.spawn(|| q.claim_text(tok, "a52-claim-r4", &r4_id));
            while q.control().depth < 2 {
                thread::yield_now();
            }
            q.pause(false);
            (h3.join().expect("join r3"), h4.join().expect("join r4"))
        });
        let claim_oks = usize::from(res_r3.is_ok()) + usize::from(res_r4.is_ok());
        assert_eq!(
            claim_oks, 1,
            "single-slot invariant admits exactly one concurrent claim: r3={res_r3:?}, r4={res_r4:?}"
        );
        let winner = if res_r3.is_ok() {
            r3.source_id.clone()
        } else {
            r4.source_id.clone()
        };
        let rejected = if res_r3.is_err() { &res_r3 } else { &res_r4 };
        assert!(
            matches!(rejected, Err(Error::Busy | Error::Conflict)),
            "losing concurrent claim must fail with Busy or Conflict: {rejected:?}"
        );

        // Capture a real RequestPlan on the active winner turn at rev0.
        let win_clone = winner.clone();
        let (base_plan, base_cand) = q
            .inspect_turn(tok, &winner, move |t, host| {
                let input = host.store.io.turn_input(&host.actor, &win_clone)?;
                let grant = host.store.status()?.grant_revision;
                let view = host.store.io.session_view(&host.actor)?;
                let plan = t.text_plan(input, grant, &view)?;
                Ok((plan, t.view.candidate.clone()))
            })
            .expect("inspect winner plan");
        let health = HealthGate {
            direct_read: CapabilityHealth::Healthy,
            ..Default::default()
        };
        let mut tight_cfg = cfg;
        tight_cfg.retained_groups = 1;

        let out_r3 = SourceId(random_id());
        let out_r4 = SourceId(random_id());
        let step_r3 = StepRef {
            owner: r3.source_id.clone(),
            role: "Main".into(),
            ordinal: 0,
            generation: 0,
            revision: 2,
        };
        let step_r4 = StepRef {
            owner: r4.source_id.clone(),
            role: "Main".into(),
            ordinal: 0,
            generation: 0,
            revision: 2,
        };

        // 2. Order A (`other_turn_first`): r3 commits Output first at rev0+1
        // (evicting r1), then r4 sees lost revision (rev0+1 != rev0), re-reads
        // current state, recomputes delta via assemble_with, and commits at rev0+2
        // (evicting r2).
        let mut s_other_first = base_sess.clone();
        let mut p_other = base_plan.clone();
        s_other_first
            .apply_turn(
                &r3.source_id,
                &Op::Output(step_r3.clone(), random_id(), "第三轮先提交答复。".into()),
                &out_r3,
                rev0 + 1,
            )
            .expect("other_turn_first: r3 output");
        assert_ne!(s_other_first.revision, rev0, "lost revision detected");
        assert_eq!(
            s_other_first.evicted,
            vec![r1.source_id.clone()],
            "other_turn_first: r3 append evicts r1"
        );
        p_other.context_rev = s_other_first.revision;
        let sources_other = s_other_first.sources(&base_cand);
        let asm_other = assemble_with(
            &mut p_other,
            &s_other_first,
            &sources_other,
            &tight_cfg,
            Some(&health),
        )
        .expect("other_turn_first delta assemble_with");
        assert_eq!(asm_other.status.revision, rev0 + 1);
        assert!(
            !p_other.history.iter().any(|sp| sp.source == r1.source_id),
            "other_turn_first: evicted r1 must not appear on wire"
        );
        s_other_first.retire(asm_other);
        let evicted_after_r3 = s_other_first.evicted.clone();
        s_other_first
            .apply_turn(
                &r4.source_id,
                &Op::Output(step_r4.clone(), random_id(), "第四轮后提交答复。".into()),
                &out_r4,
                rev0 + 2,
            )
            .expect("other_turn_first: r4 output");
        assert!(
            s_other_first.evicted.starts_with(&evicted_after_r3),
            "other_turn_first: evictions must be monotone"
        );
        assert_eq!(
            s_other_first.evicted,
            vec![r1.source_id.clone(), r2.source_id.clone()],
            "other_turn_first: r1 then r2 evicted without duplicates"
        );
        assert_eq!(
            s_other_first
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r3.source_id.clone(), r4.source_id.clone()],
            "other_turn_first: retained order must be [r3, r4]"
        );
        assert_eq!(s_other_first.close_seq, vec![rev0 + 1, rev0 + 2]);

        // 3. Order B (`this_turn_first`): r4 commits Output first at rev0+1
        // (evicting r1), then r3 sees lost revision (rev0+1 != rev0), re-reads
        // current state, recomputes delta via assemble_with, and commits at rev0+2
        // (evicting r2).
        let mut s_this_first = base_sess;
        let mut p_this = base_plan;
        s_this_first
            .apply_turn(
                &r4.source_id,
                &Op::Output(step_r4, random_id(), "第四轮先提交答复。".into()),
                &out_r4,
                rev0 + 1,
            )
            .expect("this_turn_first: r4 output");
        assert_ne!(s_this_first.revision, rev0, "lost revision detected");
        assert_eq!(
            s_this_first.evicted,
            vec![r1.source_id.clone()],
            "this_turn_first: r4 append evicts r1"
        );
        p_this.context_rev = s_this_first.revision;
        let sources_this = s_this_first.sources(&base_cand);
        let asm_this = assemble_with(
            &mut p_this,
            &s_this_first,
            &sources_this,
            &tight_cfg,
            Some(&health),
        )
        .expect("this_turn_first delta assemble_with");
        assert_eq!(asm_this.status.revision, rev0 + 1);
        assert!(
            !p_this.history.iter().any(|sp| sp.source == r1.source_id),
            "this_turn_first: evicted r1 must not appear on wire"
        );
        s_this_first.retire(asm_this);
        let evicted_after_r4 = s_this_first.evicted.clone();
        s_this_first
            .apply_turn(
                &r3.source_id,
                &Op::Output(step_r3, random_id(), "第三轮后提交答复。".into()),
                &out_r3,
                rev0 + 2,
            )
            .expect("this_turn_first: r3 output");
        assert!(
            s_this_first.evicted.starts_with(&evicted_after_r4),
            "this_turn_first: evictions must be monotone"
        );
        assert_eq!(
            s_this_first.evicted,
            vec![r1.source_id.clone(), r2.source_id.clone()],
            "this_turn_first: r1 then r2 evicted without duplicates"
        );
        assert_eq!(
            s_this_first
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r4.source_id.clone(), r3.source_id.clone()],
            "this_turn_first: retained order must be [r4, r3]"
        );
        assert_eq!(s_this_first.close_seq, vec![rev0 + 1, rev0 + 2]);
        assert_ne!(
            s_other_first.history, s_this_first.history,
            "both commit orders must produce genuinely distinct retained orders"
        );

        // 4. `evicted_replay`: re-assembling and retiring after r1/r2 are
        // already evicted never appends duplicate evictions or resurrects them.
        for (label, s_post, p_post) in [
            ("other_turn_first", &mut s_other_first, &mut p_other),
            ("this_turn_first", &mut s_this_first, &mut p_this),
        ] {
            let ev_before = s_post.evicted.clone();
            let hist_before = s_post.history.clone();
            p_post.context_rev = s_post.revision;
            let srcs = s_post.sources(&base_cand);
            let asm_replay = assemble_with(p_post, s_post, &srcs, &tight_cfg, Some(&health))
                .expect("evicted_replay assemble_with");
            assert!(
                !p_post
                    .history
                    .iter()
                    .any(|sp| sp.source == r1.source_id || sp.source == r2.source_id),
                "{label}: evicted_replay must never resurrect r1 or r2 on wire"
            );
            s_post.retire(asm_replay);
            let unique_ev: BTreeSet<_> = s_post.evicted.iter().map(|id| &id.0).collect();
            assert_eq!(
                unique_ev.len(),
                s_post.evicted.len(),
                "{label}: evicted list must remain duplicate-free"
            );
            assert!(
                s_post.evicted.starts_with(&ev_before),
                "{label}: evicted_replay must keep evictions monotone"
            );
            assert!(
                !s_post
                    .history
                    .iter()
                    .any(|(u, _)| u.source == r1.source_id || u.source == r2.source_id),
                "{label}: evicted_replay must never resurrect r1 or r2 in history"
            );
            assert!(
                s_post.history.len() <= hist_before.len(),
                "{label}: evicted_replay must never append retired groups"
            );
        }
        close(q);
    });
}

/// Real-`Queue` a52 test: concurrent same-revision claim exclusion enforced by
/// `SessionView::require_slot` (`src/session.rs:662`), real tool execution and
/// eviction across `r1` -> `r2` -> `r3`, zero resurrection on `r3`'s wire body,
/// unchanged original call/tool counts, and cold replay after eviction.
#[test]
fn a52_queue_concurrent_claim_exclusion_and_real_eviction_cold_replay_c_normal_wp06() {
    bounded("a52_queue_concurrent_claim_exclusion_and_eviction", || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-a52-qclaim-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();

        let q = open(&dir);
        let cfg = strict_large_settings(limits(peer.port()), 1);
        stage_and_activate(&q, tok, "a52q-cfg", cfg).expect("activate");

        let r1_prompt = "第一轮唯一标记-A52-EVICT-1：发布本地复议提醒。";
        let r1 = q
            .accept_notice(tok, "a52q-r1-acc", r1_prompt, "org", "purpose", "a52-opp-1")
            .expect("accept r1");
        let step1 = q
            .claim_text(tok, "a52q-r1-claim", &r1.source_id)
            .expect("claim r1");
        let tv1_init = q.turn(tok, &r1.source_id).expect("tv1 init");
        let basis1 = source_ref(&tv1_init.candidate, &r1.source_id);
        peer.reply(calls(&[(
            "call_a52q_notify",
            "master_notify",
            &notify_args(&basis1, NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, tok).advance(&step1, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        let p1 = q.turn(tok, &r1.source_id).expect("p1");
        q.approval_decide(
            tok,
            "a52q-r1-app",
            &p1.step,
            p1.pending.as_deref().expect("b1"),
            true,
        )
        .expect("approve r1");
        let res1 = q
            .turn_resume(
                tok,
                "a52q-r1-res",
                &q.turn(tok, &r1.source_id).expect("t").step,
            )
            .expect("resume r1");
        peer.reply(answer("第一轮提醒发布完成。"));
        let run1 = drive_turn(&q, tok, res1, KEY, ALLOWANCE, None, "a52qr1", None);
        assert!(matches!(run1.end, TurnEnd::Output(_)));
        let r1_snap = q
            .call_snapshot(tok, &step1.slot())
            .expect("r1 snap")
            .expect("r1 Saved");
        assert_eq!(r1_snap.state, CallState::Saved);
        let r1_used = q.turn(tok, &r1.source_id).expect("tv1 done").used;
        let orig_notice = parse_inbox(&q.session(tok).expect("sess after r1").notices)[0].clone();

        // Turn 2 completes with a real `log_list` call and atomically evicts r1.
        let (r2, step2) =
            accept_and_claim(&q, tok, "a52q-r2", "第二轮查询来源。").expect("claim r2");
        peer.reply(calls(&[("call_a52q_list", "log_list", "{}")]));
        peer.reply(answer("第二轮查询完成。"));
        let run2 = drive_turn(&q, tok, step2.clone(), KEY, ALLOWANCE, None, "a52qr2", None);
        assert!(matches!(run2.end, TurnEnd::Output(_)));
        let r2_snap = q
            .call_snapshot(tok, &step2.slot())
            .expect("r2 snap")
            .expect("r2 Saved");
        assert_eq!(r2_snap.state, CallState::Saved);
        let r2_used = q.turn(tok, &r2.source_id).expect("tv2 done").used;
        let sess_after_r2 = q.session(tok).expect("sess after r2");
        assert_eq!(sess_after_r2.evicted, vec![r1.source_id.clone()]);
        assert_eq!(
            sess_after_r2
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r2.source_id.clone()]
        );

        // Accept r3 and r4 at the exact same revision, then race concurrent claims
        // behind `Queue::pause`: `require_slot` admits strictly r3 and rejects r4.
        let r3 = q
            .accept_text(tok, "a52q-r3-acc", "第三轮确认当前状态。")
            .expect("accept r3");
        let r4 = q
            .accept_text(tok, "a52q-r4-acc", "第四轮竞态认领。")
            .expect("accept r4");
        q.pause(true);
        let (r3_id, r4_id) = (r3.source_id.clone(), r4.source_id.clone());
        let (res_r3, res_r4) = thread::scope(|s| {
            let h3 = s.spawn(|| q.claim_text(tok, "a52q-r3-claim", &r3_id));
            let h4 = s.spawn(|| q.claim_text(tok, "a52q-r4-claim", &r4_id));
            while q.control().depth < 2 {
                thread::yield_now();
            }
            q.pause(false);
            (h3.join().expect("join r3"), h4.join().expect("join r4"))
        });
        let step3 = res_r3.expect("FIFO head r3 must win concurrent claim");
        assert!(
            matches!(res_r4, Err(Error::Busy | Error::Conflict)),
            "concurrent r4 claim must be rejected by require_slot: {res_r4:?}"
        );

        // Drive r3 to real Output: evicts r2, never resurrects r1 on wire, and
        // leaves original r1/r2 call snapshots and notice counts untouched.
        peer.reply(answer("第三轮已完成。"));
        let run3 = drive_turn(&q, tok, step3, KEY, ALLOWANCE, None, "a52qr3", None);
        assert!(matches!(run3.end, TurnEnd::Output(_)));
        let r3_wire = run3.steps[0].body.as_ref().expect("r3 wire").to_string();
        assert!(
            !r3_wire.contains(r1_prompt),
            "evicted r1 prompt must never be resurrected on r3 wire"
        );
        let sess_after_r3 = q.session(tok).expect("sess after r3");
        assert_eq!(
            sess_after_r3.evicted,
            vec![r1.source_id.clone(), r2.source_id.clone()]
        );
        assert_eq!(
            sess_after_r3
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r3.source_id.clone()]
        );
        assert_eq!(
            q.call_snapshot(tok, &step1.slot()).expect("r1 snap"),
            Some(r1_snap.clone())
        );
        assert_eq!(
            q.call_snapshot(tok, &step2.slot()).expect("r2 snap"),
            Some(r2_snap.clone())
        );
        assert_eq!(q.turn(tok, &r1.source_id).expect("tv1").used, r1_used);
        assert_eq!(q.turn(tok, &r2.source_id).expect("tv2").used, r2_used);
        assert_eq!(
            parse_inbox(&sess_after_r3.notices),
            vec![orig_notice.clone()]
        );
        assert_eq!(sess_after_r3.consumed, 1);
        close(q);

        // Cold replay after eviction preserves every invariant.
        let q2 = open(&dir);
        let s2 = q2.session(tok).expect("cold sess");
        assert_eq!(s2.evicted, vec![r1.source_id.clone(), r2.source_id.clone()]);
        assert_eq!(
            s2.history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r3.source_id.clone()]
        );
        assert_eq!(
            q2.call_snapshot(tok, &step1.slot()).expect("cold r1"),
            Some(r1_snap)
        );
        assert_eq!(
            q2.call_snapshot(tok, &step2.slot()).expect("cold r2"),
            Some(r2_snap)
        );
        assert_eq!(q2.turn(tok, &r1.source_id).expect("cold tv1").used, r1_used);
        assert_eq!(q2.turn(tok, &r2.source_id).expect("cold tv2").used, r2_used);
        assert_eq!(parse_inbox(&s2.notices), vec![orig_notice]);
        assert_eq!(s2.consumed, 1);
        close(q2);
    });
}

/// Real-`Queue` a52 test: an accepted input advances `session.revision` while an
/// active turn is parked for approval; resuming and closing that turn reloads
/// the updated revision (exposing the new ref on wire), atomically closes the
/// group + evicts `r1` + clears `active`, and preserves the interleaved input
/// unclaimed across cold reopen.
#[test]
fn a52_queue_accept_advances_revision_during_active_turn_close_c_normal_wp06() {
    bounded("a52_queue_accept_advances_revision_during_close", || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-a52-qrev-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();

        let q = open(&dir);
        let cfg = strict_large_settings(limits(peer.port()), 1);
        stage_and_activate(&q, tok, "a52r-cfg", cfg).expect("activate");

        let (r1, step1) =
            accept_and_claim(&q, tok, "a52r-r1", "第一轮常规问答。").expect("claim r1");
        peer.reply(answer("第一轮答复。"));
        let run1 = drive_turn(&q, tok, step1, KEY, ALLOWANCE, None, "a52rr1", None);
        assert!(matches!(run1.end, TurnEnd::Output(_)));
        let sess_r1 = q.session(tok).expect("sess after r1");
        assert_eq!(sess_r1.history.len(), 1);
        assert!(sess_r1.evicted.is_empty());

        let r2 = q
            .accept_notice(
                tok,
                "a52r-r2-acc",
                PROMPT_NOTIFY,
                "org",
                "purpose",
                "a52r-opp",
            )
            .expect("accept r2");
        let step2 = q
            .claim_text(tok, "a52r-r2-claim", &r2.source_id)
            .expect("claim r2");
        let tv2_init = q.turn(tok, &r2.source_id).expect("tv2 init");
        let basis2 = source_ref(&tv2_init.candidate, &r2.source_id);
        peer.reply(calls(&[(
            "call_a52r_notify",
            "master_notify",
            &notify_args(&basis2, NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, tok).advance(&step2, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        let rev_park = q.session(tok).expect("sess at park").revision;
        // The original physical request for r2 is Saved before the interleave;
        // the approval continuation later reuses this Saved slot.
        let orig_r2_snap = q
            .call_snapshot(tok, &step2.slot())
            .expect("r2 original snap")
            .expect("r2 original Saved");
        assert_eq!(orig_r2_snap.state, CallState::Saved);
        let sends_after_park = peer.count();

        // Interleaved real accept_text advances session.revision before r2 closes.
        let r_later = q
            .accept_text(tok, "a52r-later", "插入的新输入：请核对最新修订。")
            .expect("accept interleaved");
        let sess_interleaved = q.session(tok).expect("sess after accept");
        assert!(sess_interleaved.revision > rev_park);

        let p2 = q.turn(tok, &r2.source_id).expect("p2");
        q.approval_decide(
            tok,
            "a52r-r2-app",
            &p2.step,
            p2.pending.as_deref().expect("b2"),
            true,
        )
        .expect("approve r2");
        // Order B guard: once r2's approval is decided it is `ready`; after two
        // consecutive fresh claims (r1, r2; fair_batch=2) `require_slot`
        // (src/session.rs:684-689) refuses a fresh claim of r_later, so r2
        // must close before r_later can advance.
        assert_eq!(
            q.claim_text(tok, "a52r-later-claim-early", &r_later.source_id),
            Err(Error::Busy),
            "decided r2 takes precedence over a fresh r_later claim"
        );
        assert_eq!(q.session(tok).expect("sess after busy").active, None);
        let res2 = q
            .turn_resume(
                tok,
                "a52r-r2-res",
                &q.turn(tok, &r2.source_id).expect("t").step,
            )
            .expect("resume r2");
        // Interleaved unreviewed later input intersects the pending `master_notify`
        // write, so `advance` MUST park on `PendingReview` with 0 notices published
        // and 0 extra provider sends.
        let peer_before_review = peer.count();
        let yield_review = Runtime::new(&q, tok).advance(&res2, KEY.into());
        assert_eq!(
            yield_review,
            Ok(Yield::Wait("PendingReview".into())),
            "unreviewed later input must gate pending write at PendingReview, got {yield_review:?}"
        );
        assert_eq!(
            peer.count(),
            peer_before_review,
            "PendingReview park must issue zero extra provider sends"
        );
        let sess_pr = q.session(tok).expect("sess pending review");
        assert_eq!(sess_pr.consumed, 0, "PendingReview must not publish notice");
        assert!(parse_inbox(&sess_pr.notices).is_empty());
        let parked_rev = q.turn(tok, &r2.source_id).expect("parked review").step;
        assert_eq!(
            q.turn_resume(tok, "a52r-res-blocked", &parked_rev),
            Err(Error::Conflict),
            "turn_resume must reject while later input remains unreviewed"
        );

        // Explicit host review clears the gate without claiming or closing `r_later`.
        q.input_review(tok, "a52r-review-later", &r_later.source_id)
            .expect("explicit input_review clears PendingReview gate");
        let res2_reviewed = q
            .turn_resume(tok, "a52r-r2-res-reviewed", &parked_rev)
            .expect("resume r2 after input_review");
        assert_eq!(
            peer.count(),
            sends_after_park,
            "interleave, PendingReview park, review and resume issue zero provider sends"
        );
        peer.reply(answer("第二轮已发布本地提醒并完成。"));
        let run2 = drive_turn(&q, tok, res2_reviewed, KEY, ALLOWANCE, None, "a52rr2", None);
        assert!(
            matches!(run2.end, TurnEnd::Output(_)),
            "expected Output after review+resume, got end={:?}, steps={}",
            run2.end,
            run2.steps.len()
        );

        // Exactly one new physical provider request after resume; the approval
        // continuation (if present) reuses the original Saved slot unchanged.
        assert_eq!(
            peer.count(),
            sends_after_park + 1,
            "resumed r2 issues exactly one new physical provider request"
        );
        assert_eq!(
            q.call_snapshot(tok, &step2.slot())
                .expect("r2 original snap after"),
            Some(orig_r2_snap.clone()),
            "original Saved request must be reused, never re-sent or rewritten"
        );
        // A step is a new physical request iff it carries its own Saved snapshot
        // distinct from the original; continuation steps carry none or the
        // original Saved snapshot.
        let fresh: Vec<&StepRecord> = run2
            .steps
            .iter()
            .filter(|s| s.snap.is_some() && s.snap.as_ref() != Some(&orig_r2_snap))
            .collect();
        assert_eq!(
            fresh.len(),
            1,
            "exactly one new physical request after resume, slots={:?}",
            run2.steps
                .iter()
                .map(|s| s.slot.clone())
                .collect::<Vec<_>>()
        );
        assert_ne!(fresh[0].slot, step2.slot());
        let fresh_step = fresh[0];
        assert_eq!(
            run2.steps.last().map(|s| &s.slot),
            Some(&fresh_step.slot),
            "fresh request is the terminal Output step"
        );
        assert!(fresh_step.slot.ordinal > step2.slot().ordinal);
        assert_eq!(
            fresh_step.snap.as_ref().map(|s| s.state),
            Some(CallState::Saved)
        );

        let r2_cand = q.turn(tok, &r2.source_id).expect("r2 done").candidate;
        let expected_r2_ref = source_ref(&r2_cand, &r2.source_id);
        let expected_later_ref = source_ref(&r2_cand, &r_later.source_id);
        let trusted_of = |body: &Value| -> Value {
            let s = body["messages"]
                .as_array()
                .expect("messages")
                .iter()
                .filter_map(|m| m["content"].as_str())
                .find(|c| c.contains("later_user_sources_to_check_for_corrections"))
                .expect("trusted dynamic block on wire");
            serde_json::from_str(s).expect("trusted json")
        };

        // Order proof 1: the pre-interleave original request cannot see r_later.
        let (orig_wire, _) = Runtime::new(&q, tok)
            .role
            .originals(&orig_r2_snap)
            .expect("original wire");
        let orig_body: Value = serde_json::from_slice(&orig_wire).expect("orig wire json");
        let orig_trusted = trusted_of(&orig_body);
        assert_eq!(
            orig_trusted["authorized_source"]["ref"],
            json!(expected_r2_ref)
        );
        assert!(
            !orig_body.to_string().contains(&expected_later_ref),
            "pre-interleave original request must not reference r_later"
        );

        // Order proof 2: the fresh post-interleave request observes r_later.
        let seq_r2 = sess_interleaved
            .inputs
            .iter()
            .find(|i| i.owner == r2.source_id)
            .expect("r2 input")
            .seq;
        let seq_later = sess_interleaved
            .inputs
            .iter()
            .find(|i| i.owner == r_later.source_id)
            .expect("later input")
            .seq;
        assert!(seq_r2 < seq_later, "source order: r2 before r_later");
        let fresh_body = fresh_step.body.as_ref().expect("fresh r2 wire");
        let fresh_trusted = trusted_of(fresh_body);
        assert_eq!(
            fresh_trusted["authorized_source"]["ref"],
            json!(expected_r2_ref),
            "fresh request stays bound to r2's authorized source"
        );
        assert_eq!(fresh_trusted["current_input_seq"], json!(seq_r2));
        assert_eq!(fresh_trusted["local_notification_authorized"], json!(true));
        assert_eq!(
            fresh_trusted["later_user_sources_to_check_for_corrections"],
            json!([{ "ref": expected_later_ref, "seq": seq_later }]),
            "resumed r2 must observe interleaved revision via later_user_sources"
        );

        let sess_done = q.session(tok).expect("sess done");
        // retained_groups=1: `close_seq` is trimmed in lockstep with `history`
        // (src/session.rs:840-849), so exactly one group close replaces r1's
        // single entry with r2's, never appending a second retained group.
        assert_eq!(sess_r1.close_seq.len(), 1);
        assert_eq!(
            sess_done.close_seq.len(),
            1,
            "r2 closes exactly once; r1 group is retired atomically"
        );
        assert_eq!(sess_done.close_seq.len(), sess_done.history.len());
        assert!(
            sess_r1.close_seq.last() < sess_done.close_seq.last(),
            "closure order: r1 before r2"
        );
        assert!(
            sess_done.close_seq[0] > sess_interleaved.revision,
            "r2 group close is ordered after the interleaved revision"
        );
        let closed_owners: Vec<SourceId> = sess_done
            .inputs
            .iter()
            .filter(|i| i.closed && i.answered)
            .map(|i| i.owner.clone())
            .collect();
        assert_eq!(
            closed_owners,
            vec![r1.source_id.clone(), r2.source_id.clone()],
            "exactly r1 and r2 answered+closed, in source order"
        );
        assert!(sess_done.revision > sess_interleaved.revision);
        assert_eq!(sess_done.active, None);
        assert_eq!(sess_done.evicted, vec![r1.source_id.clone()]);
        assert_eq!(
            sess_done
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r2.source_id.clone()]
        );
        let done_notices = parse_inbox(&sess_done.notices);
        assert_eq!(
            done_notices.len(),
            1,
            "approved master_notify executed exactly once"
        );
        let orig_notice = done_notices[0].clone();
        assert!(orig_notice.read_ms.is_none());
        assert_eq!(sess_done.consumed, 1);
        let later_entry = sess_done
            .inputs
            .iter()
            .find(|i| i.owner == r_later.source_id)
            .expect("later input retained");
        assert!(!later_entry.claimed && !later_entry.closed);
        let fresh_slot = fresh_step.slot.clone();
        let fresh_snap = fresh_step.snap.clone();
        close(q);

        // Cold reopen verifies atomicity and durability.
        let q2 = open(&dir);
        let s2 = q2.session(tok).expect("cold sess");
        assert_eq!(s2.evicted, vec![r1.source_id.clone()]);
        assert_eq!(s2.active, None);
        assert_eq!(parse_inbox(&s2.notices), vec![orig_notice.clone()]);
        assert_eq!(s2.consumed, 1);
        let later_cold = s2
            .inputs
            .iter()
            .find(|i| i.owner == r_later.source_id)
            .expect("cold later input");
        assert!(!later_cold.claimed && !later_cold.closed);

        // Order B continued: only after r2's group closed does r_later claim
        // the single slot, advance to Output and evict r2 (retained_groups=1).
        let step_later = q2
            .claim_text(tok, "a52r-later-claim", &r_later.source_id)
            .expect("claim r_later after r2 closed");
        peer.reply(answer("插入输入已核对完成。"));
        let run_later = drive_turn(
            &q2,
            tok,
            step_later,
            KEY,
            ALLOWANCE,
            None,
            "a52rlater",
            None,
        );
        assert!(matches!(run_later.end, TurnEnd::Output(_)));
        assert_eq!(
            peer.count(),
            sends_after_park + 2,
            "r_later issues exactly one request; nothing from r2 is re-sent"
        );
        let later_wire = run_later.steps[0]
            .body
            .as_ref()
            .expect("later wire")
            .to_string();
        assert!(
            !later_wire.contains(PROMPT_NOTIFY),
            "r2 (closed after r_later's admission, then evicted) must not be replayed"
        );
        let s_after_later = q2.session(tok).expect("sess after later");
        assert_eq!(
            s_after_later.evicted,
            vec![r1.source_id.clone(), r2.source_id.clone()]
        );
        assert_eq!(
            s_after_later
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r_later.source_id.clone()]
        );
        assert_eq!(s_after_later.close_seq.len(), 1);
        assert!(
            s_after_later.close_seq[0] > s2.close_seq[0],
            "closure order: r2 before r_later"
        );
        assert_eq!(s_after_later.active, None);
        assert_eq!(
            parse_inbox(&s_after_later.notices),
            vec![orig_notice.clone()]
        );
        assert_eq!(s_after_later.consumed, 1);
        assert_eq!(
            q2.call_snapshot(tok, &step2.slot())
                .expect("r2 orig after later"),
            Some(orig_r2_snap.clone())
        );
        assert_eq!(
            q2.call_snapshot(tok, &fresh_slot)
                .expect("r2 fresh after later"),
            fresh_snap.clone()
        );
        close(q2);

        // Cold replay after the eviction keeps r2 retired and its effects once-only.
        let q3 = open(&dir);
        let s3 = q3.session(tok).expect("cold sess 3");
        assert_eq!(s3.evicted, vec![r1.source_id, r2.source_id]);
        assert_eq!(
            s3.history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r_later.source_id]
        );
        assert_eq!(parse_inbox(&s3.notices), vec![orig_notice]);
        assert_eq!(s3.consumed, 1);
        assert_eq!(
            q3.call_snapshot(tok, &step2.slot()).expect("cold r2 orig"),
            Some(orig_r2_snap)
        );
        assert_eq!(
            q3.call_snapshot(tok, &fresh_slot).expect("cold r2 fresh"),
            fresh_snap
        );
        close(q3);
    });
}

/// Real-`Queue` a52 order A (other turn first): r2's TOOL GROUP is parked on
/// Approval with its original request Saved; `Op::Await` frees the single
/// active slot (`src/session.rs:757-761`), so a separate r3 legitimately
/// claims via `require_slot` (`src/session.rs:662`), completes and evicts r1
/// while r2 stays parked. r2 is then decided with its original binding,
/// gated at PendingReview by unreviewed r3, explicitly reviewed, resumed on
/// its original Saved request, and closes exactly one group that evicts r3.
#[test]
fn a52_queue_tool_group_close_after_other_turn_evicts_while_parked_c_normal_wp06() {
    bounded("a52_queue_tool_group_close_other_first", || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-a52-qord-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();

        let q = open(&dir);
        let cfg = strict_large_settings(limits(peer.port()), 1);
        stage_and_activate(&q, tok, "a52o-cfg", cfg).expect("activate");

        let (r1, step1) =
            accept_and_claim(&q, tok, "a52o-r1", "第一轮常规问答。").expect("claim r1");
        peer.reply(answer("第一轮答复。"));
        let run1 = drive_turn(&q, tok, step1, KEY, ALLOWANCE, None, "a52or1", None);
        assert!(matches!(run1.end, TurnEnd::Output(_)));
        let sess_r1 = q.session(tok).expect("sess r1");
        assert_eq!(sess_r1.close_seq.len(), 1);

        // r2 TOOL GROUP parks on Approval with its original request Saved.
        let r2 = q
            .accept_notice(
                tok,
                "a52o-r2-acc",
                PROMPT_NOTIFY,
                "org",
                "purpose",
                "a52o-opp",
            )
            .expect("accept r2");
        let step2 = q
            .claim_text(tok, "a52o-r2-claim", &r2.source_id)
            .expect("claim r2");
        let basis2 = source_ref(
            &q.turn(tok, &r2.source_id).expect("tv2").candidate,
            &r2.source_id,
        );
        peer.reply(calls(&[(
            "call_a52o_notify",
            "master_notify",
            &notify_args(&basis2, NOTICE_MSG),
        )]));
        assert_eq!(
            Runtime::new(&q, tok).advance(&step2, KEY.into()),
            Ok(Yield::Wait("Approval".into()))
        );
        let orig_r2_snap = q
            .call_snapshot(tok, &step2.slot())
            .expect("r2 snap")
            .expect("r2 Saved");
        assert_eq!(orig_r2_snap.state, CallState::Saved);
        let binding2 = q
            .turn(tok, &r2.source_id)
            .expect("p2")
            .pending
            .clone()
            .expect("r2 binding");
        let sends_after_park = peer.count();
        let sess_park = q.session(tok).expect("sess park");
        assert_eq!(
            sess_park.active, None,
            "Op::Await frees the single active slot"
        );

        // r3 claims the freed slot while r2 is parked (never two active turns).
        let (r3, step3) = accept_and_claim(&q, tok, "a52o-r3", "第三轮独立问答：请说明当前状态。")
            .expect("r3 claims freed slot while r2 parked");
        assert_eq!(
            q.session(tok).expect("sess r3 active").active,
            Some(r3.source_id.clone())
        );
        let r2_parked_step = q.turn(tok, &r2.source_id).expect("r2 parked").step;
        assert_eq!(
            q.turn_resume(tok, "a52o-r2-res-while-r3", &r2_parked_step),
            Err(Error::Busy),
            "require_slot: parked r2 cannot become a second active turn while r3 holds the slot"
        );
        assert_eq!(
            q.session(tok).expect("sess still r3").active,
            Some(r3.source_id.clone())
        );
        peer.reply(answer("第三轮已完成。"));
        let run3 = drive_turn(&q, tok, step3, KEY, ALLOWANCE, None, "a52or3", None);
        assert!(matches!(run3.end, TurnEnd::Output(_)));
        assert_eq!(peer.count(), sends_after_park + 1);
        let sess_r3 = q.session(tok).expect("sess r3 done");
        assert_eq!(sess_r3.active, None);
        assert_eq!(sess_r3.evicted, vec![r1.source_id.clone()]);
        assert_eq!(
            sess_r3
                .history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r3.source_id.clone()]
        );
        assert_eq!(sess_r3.close_seq.len(), 1);
        assert!(sess_r3.close_seq[0] > sess_r1.close_seq[0]);
        let r2_mid = sess_r3.input(&r2.source_id).expect("r2 mid").clone();
        assert!(r2_mid.claimed && !r2_mid.closed && r2_mid.output.is_none());
        assert_eq!(r2_mid.parked.as_deref(), Some("Approval"));
        let r3_mid = sess_r3.input(&r3.source_id).expect("r3 mid").clone();
        assert!(r3_mid.closed && r3_mid.answered && !r3_mid.reviewed);
        assert!(parse_inbox(&sess_r3.notices).is_empty());
        assert_eq!(sess_r3.consumed, 0);
        assert_eq!(
            q.call_snapshot(tok, &step2.slot()).expect("r2 snap mid"),
            Some(orig_r2_snap.clone())
        );

        // Decide r2 with its ORIGINAL binding, then resume.
        let p2 = q.turn(tok, &r2.source_id).expect("p2 after r3");
        assert_eq!(
            p2.pending.as_deref(),
            Some(binding2.as_str()),
            "original binding survives r3"
        );
        q.approval_decide(tok, "a52o-r2-app", &p2.step, &binding2, true)
            .expect("approve r2 original binding");
        let cmd2 = unique_pending_command(&q.turn(tok, &r2.source_id).expect("dec2")).clone();
        let res2 = q
            .turn_resume(
                tok,
                "a52o-r2-res",
                &q.turn(tok, &r2.source_id).expect("t").step,
            )
            .expect("resume r2");
        assert_eq!(
            Runtime::new(&q, tok).advance(&res2, KEY.into()),
            Ok(Yield::Wait("PendingReview".into())),
            "closed but unreviewed later r3 gates r2's pending write"
        );
        assert_eq!(peer.count(), sends_after_park + 1);
        assert_eq!(q.session(tok).expect("sess pr").consumed, 0);
        q.input_review(tok, "a52o-review-r3", &r3.source_id)
            .expect("explicit review of r3");
        let parked = q.turn(tok, &r2.source_id).expect("parked pr").step;
        let res2_rev = q
            .turn_resume(tok, "a52o-r2-res-reviewed", &parked)
            .expect("resume reviewed r2");
        peer.reply(answer("第二轮已发布本地提醒并完成。"));
        let run2 = drive_turn(&q, tok, res2_rev, KEY, ALLOWANCE, None, "a52or2", None);
        assert!(
            matches!(run2.end, TurnEnd::Output(_)),
            "expected r2 Output, got {:?}",
            run2.end
        );
        assert_eq!(
            peer.count(),
            sends_after_park + 2,
            "r3 + exactly one fresh r2 request"
        );
        assert_eq!(
            q.call_snapshot(tok, &step2.slot()).expect("r2 snap after"),
            Some(orig_r2_snap.clone()),
            "original Saved response reused unchanged"
        );
        let fresh: Vec<&StepRecord> = run2
            .steps
            .iter()
            .filter(|s| s.snap.is_some() && s.snap.as_ref() != Some(&orig_r2_snap))
            .collect();
        assert_eq!(fresh.len(), 1, "exactly one new physical r2 request");
        let fresh_step = fresh[0];
        assert!(fresh_step.slot.ordinal > step2.slot().ordinal);
        assert_eq!(fresh_step.slot.owner, r2.source_id);
        let tv2_done = q.turn(tok, &r2.source_id).expect("r2 done");
        let cmd_rows: Vec<&ReadEvidence> = tv2_done
            .reads
            .iter()
            .filter(|r| r.command_id == cmd2.command_id)
            .collect();
        assert_eq!(cmd_rows.len(), 1, "original ToolKey executed exactly once");
        assert!(cmd_rows[0].result.is_some());

        // Wire ordering: original request predates r3; fresh one sees r3 as a
        // later source but never backdates r3's closed group into r2's prefix.
        let seq_of = |s: &SourceId| sess_r3.input(s).expect("seq").seq;
        let (seq_r2, seq_r3) = (seq_of(&r2.source_id), seq_of(&r3.source_id));
        assert!(seq_r2 < seq_r3, "source order: r2 before r3");
        let r3_ref = source_ref(&tv2_done.candidate, &r3.source_id);
        let (orig_wire, _) = Runtime::new(&q, tok)
            .role
            .originals(&orig_r2_snap)
            .expect("orig wire");
        assert!(!String::from_utf8_lossy(&orig_wire).contains(&r3_ref));
        let fresh_body = fresh_step.body.as_ref().expect("fresh wire");
        let trusted: Value = serde_json::from_str(
            fresh_body["messages"]
                .as_array()
                .expect("messages")
                .iter()
                .filter_map(|m| m["content"].as_str())
                .find(|c| c.contains("later_user_sources_to_check_for_corrections"))
                .expect("trusted block"),
        )
        .expect("trusted json");
        assert_eq!(trusted["current_input_seq"], json!(seq_r2));
        assert_eq!(
            trusted["later_user_sources_to_check_for_corrections"],
            json!([{ "ref": r3_ref, "seq": seq_r3 }])
        );
        assert!(
            !fresh_body.to_string().contains("第三轮已完成"),
            "r3's group closed after r2's admission must not be backdated into r2's prefix"
        );

        // Exactly one r2 group close; it evicts r3 atomically; r1 stays retired.
        let done = q.session(tok).expect("sess done");
        assert_eq!(done.active, None);
        assert_eq!(
            done.evicted,
            vec![r1.source_id.clone(), r3.source_id.clone()]
        );
        assert_eq!(
            done.history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r2.source_id.clone()]
        );
        assert_eq!(done.close_seq.len(), 1);
        assert!(
            done.close_seq[0] > sess_r3.close_seq[0],
            "closure order: r3 before r2"
        );
        assert!(done.revision > sess_r3.revision);
        let closed: Vec<SourceId> = done
            .inputs
            .iter()
            .filter(|i| i.closed && i.answered)
            .map(|i| i.owner.clone())
            .collect();
        assert_eq!(
            closed,
            vec![
                r1.source_id.clone(),
                r2.source_id.clone(),
                r3.source_id.clone()
            ]
        );
        let notices = parse_inbox(&done.notices);
        assert_eq!(notices.len(), 1, "approved notify executed exactly once");
        assert_eq!(done.consumed, 1);
        let fresh_slot = fresh_step.slot.clone();
        let fresh_snap = fresh_step.snap.clone();
        close(q);

        let q2 = open(&dir);
        let s2 = q2.session(tok).expect("cold");
        assert_eq!(s2.active, None);
        assert_eq!(s2.evicted, vec![r1.source_id, r3.source_id.clone()]);
        assert_eq!(
            s2.history
                .iter()
                .map(|(u, _)| u.source.clone())
                .collect::<Vec<_>>(),
            vec![r2.source_id]
        );
        assert_eq!(s2.close_seq, done.close_seq);
        assert_eq!(parse_inbox(&s2.notices), notices);
        assert_eq!(s2.consumed, 1);
        assert!(s2.input(&r3.source_id).expect("cold r3").reviewed);
        assert_eq!(
            q2.call_snapshot(tok, &step2.slot()).expect("cold orig"),
            Some(orig_r2_snap)
        );
        assert_eq!(
            q2.call_snapshot(tok, &fresh_slot).expect("cold fresh"),
            fresh_snap
        );
        assert_eq!(
            peer.count(),
            sends_after_park + 2,
            "cold replay sends nothing"
        );
        close(q2);
    });
}

// ------------------------------------------------ a16 / a53

fn setup_expired_ordinal_ge_1(
    dir: &Path,
    tok: &str,
    peer: &Peer,
    clock: &TestClock,
    prefix: &str,
) -> (SourceId, StepRef, Snapshot, CallStatus, StepRef, Notice) {
    let q = open_clocked(dir, clock);
    stage_and_activate(
        &q,
        tok,
        &format!("{prefix}-cfg"),
        strict_large_settings(limits(peer.port()), 4),
    )
    .expect("activate strict");

    // 1. Ordinal 0: real committed master_notify receipt.
    let (rc, step0) =
        accept_and_claim(&q, tok, &format!("{prefix}-t"), PROMPT_NOTIFY).expect("claim");
    let tv0 = q.turn(tok, &rc.source_id).expect("tv0");
    let basis = source_ref(&tv0.candidate, &rc.source_id);
    peer.reply(calls(&[(
        "call_a53_notify",
        "master_notify",
        &notify_args(&basis, NOTICE_MSG),
    )]));
    assert_eq!(
        Runtime::new(&q, tok).advance(&step0, KEY.into()),
        Ok(Yield::Wait("Approval".into()))
    );
    let parked0 = q.turn(tok, &rc.source_id).expect("parked0");
    let bind0 = parked0.pending.clone().expect("bind0");
    q.approval_decide(
        tok,
        &format!("{prefix}-approve"),
        &parked0.step,
        &bind0,
        true,
    )
    .expect("approve");
    let res0 = q
        .turn_resume(
            tok,
            &format!("{prefix}-resume0"),
            &q.turn(tok, &rc.source_id).expect("t").step,
        )
        .expect("resume0");

    let step1 = match Runtime::new(&q, tok).advance(&res0, KEY.into()) {
        Ok(Yield::Next(next)) => next,
        other => panic!("expected Yield::Next at ordinal 1, got {other:?}"),
    };
    assert_eq!(step1.ordinal, 1, "must advance to ordinal >= 1");
    assert_eq!(step1.generation, 0);
    assert_eq!(peer.count(), 1, "ordinal 0 sent exactly once");

    let sess0 = q.session(tok).expect("sess0");
    let notices0 = parse_inbox(&sess0.notices);
    assert_eq!(notices0.len(), 1, "real committed notice receipt exists");
    assert_eq!(sess0.consumed, 1);
    let orig_notice = notices0[0].clone();

    // 2. Ordinal 1 reaches Prepared with 0 sends (wrong credential fails after prepare_step).
    assert_eq!(
        Runtime::new(&q, tok).advance(&step1, "wrong-credential".into()),
        Err(Error::Denied)
    );
    assert_eq!(peer.count(), 1, "ordinal 1 never sent");
    let prep1 = q
        .call_snapshot(tok, &step1.slot())
        .expect("snap1")
        .expect("Prepared snapshot at ordinal 1");
    assert_eq!(prep1.state, CallState::Prepared);
    assert_eq!(prep1.slot.ordinal, 1);
    assert_eq!(prep1.slot.generation, 0);
    close(q);

    // 3. Offline expiration past deadline -> Closed(ExpiredUnsent).
    clock.set(prep1.deadline_ms.saturating_add(1));
    let q = open_clocked(dir, clock);
    let closed1 = q.call_status(tok, &step1.slot()).expect("call_status");
    assert_eq!(closed1.snapshot.state, CallState::Closed);
    assert_eq!(closed1.disposition, Some(Disposition::ExpiredUnsent));

    assert_eq!(
        Runtime::new(&q, tok).advance(&step1, KEY.into()),
        Ok(Yield::Wait("ExpiredUnsent".into()))
    );
    let parked1 = q.turn(tok, &rc.source_id).expect("parked1").step;
    let resumed1 = q
        .turn_resume(tok, &format!("{prefix}-resume1"), &parked1)
        .expect("turn_resume recovers slot ownership");
    assert_eq!(
        q.call_snapshot(tok, &resumed1.slot())
            .expect("snap after resume")
            .expect("old closed snapshot")
            .state,
        CallState::Closed,
        "turn_resume must not create a new Call or renew deadline"
    );

    // 4. Legacy public Calls::renew_call still rejects plan.step.is_some().
    let owner_clone = rc.source_id.clone();
    let real_plan = q
        .inspect_turn(tok, &rc.source_id, move |t, host| {
            let input = host.store.io.turn_input(&host.actor, &owner_clone)?;
            let grant = host.store.status()?.grant_revision;
            let session = host.store.io.session_view(&host.actor)?;
            t.text_plan(input, grant, &session)
        })
        .expect("real plan at ordinal 1");
    assert!(real_plan.step.is_some());
    assert_eq!(
        q.renew_call(
            tok,
            &format!("{prefix}-legacy-renew-denied"),
            &closed1,
            "expired_unsent_legacy_guard",
            real_plan
        ),
        Err(Error::Denied),
        "public Calls::renew_call must reject plan.step.is_some()"
    );
    close(q);

    (rc.source_id, step1, prep1, closed1, resumed1, orig_notice)
}

/// a16 / a53 (WP05 a25): real committed `master_notify` receipt at `ordinal == 0`
/// -> next step `ordinal == 1` `Prepared` with 0 sends -> offline expiry
/// (`ExpiredUnsent`) -> actual child SIGKILL at `call_renew_before_commit`
/// (`before_commit`), `call_renew_after_commit` (`after_commit_before_receipt`),
/// and `after_receipt` -> cold reopen checking exact `same` / `changed` /
/// `fresh_equivalent` / `revoked` edges, new deadline, zero extra sends or
/// notice consumption, and clean final `Output` completion.
#[test]
fn a16_a53_prepared_ordinal_ge_1_offline_expiry_renew_and_sigkill_c_normal_wp06() {
    const NAME: &str =
        "a16_a53_prepared_ordinal_ge_1_offline_expiry_renew_and_sigkill_c_normal_wp06";
    let test = libtest_name(module_path!(), NAME);
    if let Some(ctx) = ContChildCtx::from_env(&test) {
        let kind = std::env::var(ENV_CHILD_KIND).unwrap_or_default();
        assert!(
            matches!(
                kind.as_str(),
                CUT_RENEW_BEFORE_COMMIT | CUT_RENEW_AFTER_COMMIT
            ),
            "unexpected renew child kind: {kind}"
        );
        renew_child_entry(ctx);
        return;
    }

    bounded(NAME, move || {
        let base_ms = now_ms().expect("clock");

        // --- Cut 1: SIGKILL at call_renew_before_commit (before SQLite commit) ---
        {
            let clock = TestClock::new(base_ms);
            let tmp = tempfile::Builder::new()
                .prefix("wp06-a53-before-")
                .tempdir()
                .expect("tempdir");
            let ev = tmp.path().join("ev");
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&ev)
                .expect("ev dir");
            let dir = tmp.path().join("d");
            let creds = init_domain(&dir);
            let tok = creds.p.as_str();
            let peer = Peer::new();
            let (owner, step1, prep1, closed1, resumed1, orig_notice) =
                setup_expired_ordinal_ge_1(&dir, tok, &peer, &clock, "a53b");

            let kill_ms = prep1.deadline_ms.saturating_add(1);
            let renew_key = "a53-before-renew";
            let basis = "expired_unsent_with_prior_notice";
            let seed = seed_path(&dir);
            fs::write(
                &seed,
                serde_json::to_vec(&json!({
                    "clock_ms": kill_ms,
                    "token": tok,
                    "resumed_step": resumed1,
                    "closed_status": closed1,
                    "renew_key": renew_key,
                    "basis": basis,
                    "cut_stage": CUT_RENEW_BEFORE_COMMIT,
                }))
                .expect("seed json"),
            )
            .expect("write seed");
            let (witness, signal) = spawn_and_kill_renew(&ev, &test, &dir, CUT_RENEW_BEFORE_COMMIT);
            let _ = fs::remove_file(&seed);
            assert_eq!(signal, Some(SIGKILL));
            assert_eq!(
                witness["detail"]["stage"].as_str(),
                Some(CUT_RENEW_BEFORE_COMMIT)
            );
            assert_eq!(witness["detail"]["key"].as_str(), Some(renew_key));

            // Cold reopen: before_commit left NO generation 1 and old slot Closed(ExpiredUnsent).
            let gen1_slot = CallSlot {
                role: CallRole::Main,
                owner: owner.clone(),
                ordinal: 1,
                generation: 1,
            };
            let q = open_clocked(&dir, &clock);
            let st0 = q.call_status(tok, &step1.slot()).expect("old status");
            assert_eq!(st0.snapshot.state, CallState::Closed);
            assert_eq!(st0.disposition, Some(Disposition::ExpiredUnsent));
            assert_eq!(
                q.call_snapshot(tok, &gen1_slot).expect("gen1 snap"),
                None,
                "before_commit SIGKILL must not commit generation 1"
            );
            assert_eq!(peer.count(), 1);
            let sess = q.session(tok).expect("sess");
            assert_eq!(parse_inbox(&sess.notices), vec![orig_notice]);
            assert_eq!(sess.consumed, 1);
            close(q);

            // Same key succeeds after reopen BEFORE any grant_revision changes.
            let retry_ms = kill_ms.saturating_add(500);
            clock.set(retry_ms);
            let q = open_clocked(&dir, &clock);
            let renewed = q
                .renew_turn(tok, renew_key, &resumed1, &closed1, basis)
                .expect("renew succeeds after before_commit SIGKILL");
            assert_eq!(renewed.slot, gen1_slot);
            assert_eq!(renewed.state, CallState::Prepared);
            assert_eq!(renewed.prepared_ms, retry_ms);
            assert!(
                renewed.deadline_ms > prep1.deadline_ms,
                "renewed deadline must advance from new prepared_ms"
            );
            assert_eq!(renewed.attempts, 0);
            assert_eq!(renewed.debits, 0);
            // `same` exact replay before grant changes returns identical receipt.
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Ok(renewed.clone()),
                "same-key replay before grant changes must return exact receipt"
            );
            // `changed` basis rejected with Conflict.
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, "different_basis"),
                Err(Error::Conflict)
            );
            // `fresh_equivalent` new key cannot create a second successor.
            assert_eq!(
                q.renew_turn(tok, "a53-before-fresh-key", &resumed1, &closed1, basis),
                Err(Error::Conflict)
            );
            assert_eq!(peer.count(), 1);
            close(q);

            // `revoked` owner cannot renew after reopen.
            set_read(&dir, &creds, &owner, false);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Denied)
            );
            close(q);

            // Restoring read grant increments `domain.grant_revision`; `renew_replay`
            // pins `grant_rev` inside `first.checkpoint`, so same-key replay after
            // revoke/restore returns Conflict while leaving the prepared snapshot unchanged.
            set_read(&dir, &creds, &owner, true);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Conflict),
                "grant_revision drift after revoke/restore must conflict on pinned checkpoint"
            );
            assert_eq!(
                q.call_snapshot(tok, &gen1_slot).expect("gen1 unchanged"),
                Some(renewed)
            );
            assert_eq!(peer.count(), 1);
            close(q);
        }

        // --- Cut 2: SIGKILL at call_renew_after_commit (after commit, before receipt) ---
        {
            let clock = TestClock::new(base_ms);
            let tmp = tempfile::Builder::new()
                .prefix("wp06-a53-after-")
                .tempdir()
                .expect("tempdir");
            let ev = tmp.path().join("ev");
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&ev)
                .expect("ev dir");
            let dir = tmp.path().join("d");
            let creds = init_domain(&dir);
            let tok = creds.p.as_str();
            let peer = Peer::new();
            let (owner, step1, prep1, closed1, resumed1, orig_notice) =
                setup_expired_ordinal_ge_1(&dir, tok, &peer, &clock, "a53a");

            let kill_ms = prep1.deadline_ms.saturating_add(1);
            let renew_key = "a53-after-renew";
            let basis = "expired_unsent_with_prior_notice";
            let seed = seed_path(&dir);
            fs::write(
                &seed,
                serde_json::to_vec(&json!({
                    "clock_ms": kill_ms,
                    "token": tok,
                    "resumed_step": resumed1,
                    "closed_status": closed1,
                    "renew_key": renew_key,
                    "basis": basis,
                    "cut_stage": CUT_RENEW_AFTER_COMMIT,
                }))
                .expect("seed json"),
            )
            .expect("write seed");
            let (witness, signal) = spawn_and_kill_renew(&ev, &test, &dir, CUT_RENEW_AFTER_COMMIT);
            let _ = fs::remove_file(&seed);
            assert_eq!(signal, Some(SIGKILL));
            assert_eq!(
                witness["detail"]["stage"].as_str(),
                Some(CUT_RENEW_AFTER_COMMIT)
            );
            assert_eq!(witness["detail"]["key"].as_str(), Some(renew_key));

            // Cold reopen at later clock: generation 1 IS committed with kill_ms deadline.
            let reopen_ms = kill_ms.saturating_add(700);
            clock.set(reopen_ms);
            let gen1_slot = CallSlot {
                role: CallRole::Main,
                owner: owner.clone(),
                ordinal: 1,
                generation: 1,
            };
            let q = open_clocked(&dir, &clock);
            let st0 = q.call_status(tok, &step1.slot()).expect("old status");
            assert_eq!(st0.snapshot.state, CallState::Closed);
            assert_eq!(st0.disposition, Some(Disposition::ExpiredUnsent));
            let committed_g1 = q
                .call_snapshot(tok, &gen1_slot)
                .expect("gen1 snap")
                .expect("after_commit SIGKILL must leave generation 1 committed");
            assert_eq!(committed_g1.state, CallState::Prepared);
            assert_eq!(committed_g1.prepared_ms, kill_ms);
            assert!(committed_g1.deadline_ms > prep1.deadline_ms);
            assert_eq!(committed_g1.attempts, 0);
            assert_eq!(committed_g1.debits, 0);
            assert_eq!(peer.count(), 1);
            let sess = q.session(tok).expect("sess");
            assert_eq!(parse_inbox(&sess.notices), vec![orig_notice]);
            assert_eq!(sess.consumed, 1);

            // `same` replay BEFORE any grant_revision changes returns exact committed
            // receipt WITHOUT extending deadline to reopen_ms.
            let replayed = q
                .renew_turn(tok, renew_key, &resumed1, &closed1, basis)
                .expect("idempotent replay after lost receipt");
            assert_eq!(replayed.request_id, committed_g1.request_id);
            assert_eq!(replayed.prepared_ms, kill_ms);
            assert_eq!(
                replayed.deadline_ms, committed_g1.deadline_ms,
                "replay must not extend deadline to reopen_ms"
            );
            // `changed` basis rejected with Conflict.
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, "different_basis"),
                Err(Error::Conflict)
            );
            // `fresh_equivalent` new key cannot create a second successor.
            assert_eq!(
                q.renew_turn(tok, "a53-after-fresh-key", &resumed1, &closed1, basis),
                Err(Error::Conflict)
            );
            assert_eq!(peer.count(), 1);
            close(q);

            // `revoked`: even original-key replay is denied when read grant is revoked.
            set_read(&dir, &creds, &owner, false);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Denied)
            );
            close(q);

            // Restoring read grant increments `domain.grant_revision`; `renew_replay`
            // pins `grant_rev` inside `first.checkpoint`, so same-key replay after
            // revoke/restore returns Conflict and leaves `committed_g1` unchanged.
            set_read(&dir, &creds, &owner, true);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Conflict),
                "grant_revision drift after revoke/restore must conflict on pinned checkpoint"
            );
            assert_eq!(
                q.call_snapshot(tok, &gen1_slot).expect("gen1 unchanged"),
                Some(committed_g1)
            );
            assert_eq!(peer.count(), 1);
            close(q);
        }

        // --- Cut 3: after_receipt (normal renew return -> cold reopen -> complete) ---
        {
            let clock = TestClock::new(base_ms);
            let tmp = tempfile::Builder::new()
                .prefix("wp06-a53-receipt-")
                .tempdir()
                .expect("tempdir");
            let dir = tmp.path().join("d");
            let creds = init_domain(&dir);
            let tok = creds.p.as_str();
            let peer = Peer::new();
            let (owner, step1, prep1, closed1, resumed1, orig_notice) =
                setup_expired_ordinal_ge_1(&dir, tok, &peer, &clock, "a53r");

            let renew_ms = prep1.deadline_ms.saturating_add(1);
            clock.set(renew_ms);
            let renew_key = "a53-receipt-renew";
            let basis = "expired_unsent_with_prior_notice";
            let q = open_clocked(&dir, &clock);
            let renewed = q
                .renew_turn(tok, renew_key, &resumed1, &closed1, basis)
                .expect("explicit renew_turn succeeds at ordinal >= 1");
            assert_eq!(renewed.slot.ordinal, 1);
            assert_eq!(renewed.slot.generation, 1);
            assert_eq!(renewed.state, CallState::Prepared);
            assert_eq!(renewed.prepared_ms, renew_ms);
            assert!(renewed.deadline_ms > prep1.deadline_ms);
            close(q);

            // Cold reopen at later clock BEFORE any grant_revision changes.
            clock.set(renew_ms.saturating_add(900));
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Ok(renewed.clone()),
                "same-key replay across cold reopen must return exact receipt"
            );
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, "different_basis"),
                Err(Error::Conflict)
            );
            assert_eq!(
                q.renew_turn(tok, "a53-receipt-fresh-key", &resumed1, &closed1, basis),
                Err(Error::Conflict)
            );
            let prior_after = q.call_status(tok, &step1.slot()).expect("prior status");
            assert_eq!(prior_after.snapshot.state, CallState::Closed);
            assert_eq!(prior_after.disposition, Some(Disposition::ExpiredUnsent));

            // Drive renewed step to Output: no lost debits, zero tool re-execution.
            let step1_g1 = q.turn(tok, &owner).expect("turn g1").step;
            peer.reply(answer("续办步骤完成，未重复执行本地通知。"));
            let stages = Stages::install();
            let out = Runtime::new(&q, tok)
                .advance(&step1_g1, KEY.into())
                .expect("advance renewed ordinal 1 generation 1");
            let extra_commits = stages.count(CUT_AFTER_LOCAL_COMMIT);
            probe::observe(|_| {});
            assert!(matches!(out, Yield::Output(_)));
            assert_eq!(extra_commits, 0, "no tool re-execution on renewed step");
            assert_eq!(peer.count(), 2, "1 send ordinal 0 + 1 send ordinal 1");

            let tv_done = q.turn(tok, &owner).expect("turn done");
            assert_eq!(tv_done.used, 2, "no lost debits across expiry and renewal");
            assert!(tv_done.output.is_some());
            let sess_done = q.session(tok).expect("sess done");
            assert_eq!(parse_inbox(&sess_done.notices), vec![orig_notice.clone()]);
            assert_eq!(sess_done.consumed, 1);

            let (page, cursor) = q
                .notice_page(tok, &NoticeFilter::default(), 10, None)
                .expect("notice_page");
            assert!(cursor.is_none());
            assert_eq!(page.total, 1);
            assert_eq!(page.notices[0].id, orig_notice.id);
            assert_eq!(page.notices[0].published_ms, orig_notice.published_ms);
            close(q);

            // Final cold reopen confirms persistence.
            let q2 = open_clocked(&dir, &clock);
            let tv_reopen = q2.turn(tok, &owner).expect("reopen turn");
            assert_eq!(tv_reopen.used, 2);
            assert!(tv_reopen.output.is_some());
            assert_eq!(
                parse_inbox(&q2.session(tok).expect("reopen sess").notices),
                vec![orig_notice.clone()]
            );
            close(q2);

            // `revoked` owner cannot replay after reopen.
            set_read(&dir, &creds, &owner, false);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Denied)
            );
            close(q);

            // Restoring read grant increments `domain.grant_revision`; pinned
            // `grant_rev` mismatch conflicts without mutating the completed turn.
            set_read(&dir, &creds, &owner, true);
            let q = open_clocked(&dir, &clock);
            assert_eq!(
                q.renew_turn(tok, renew_key, &resumed1, &closed1, basis),
                Err(Error::Conflict),
                "grant_revision drift after revoke/restore must conflict on pinned checkpoint"
            );
            let tv_post = q.turn(tok, &owner).expect("post-restore turn");
            assert_eq!(tv_post.used, 2);
            assert!(tv_post.output.is_some());
            assert_eq!(
                parse_inbox(&q.session(tok).expect("post-restore sess").notices),
                vec![orig_notice]
            );
            close(q);
        }
    });
}

// ------------------------------------------------ revision D1 (review.md §3)

const D1_H1_MARK: &str = "D1H1-ALPHA-7Q3";
const D1_H2_MARK: &str = "D1H2-BRAVO-8R4";

struct D1Prepared {
    h1: SourceId,
    h2: SourceId,
    owner: SourceId,
    step: StepRef,
    prep: Snapshot,
    wire: Vec<u8>,
}

fn d1_has(wire: &[u8], needle: &str) -> bool {
    wire.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn d1_history(q: &Queue, tok: &str) -> Vec<SourceId> {
    q.session(tok)
        .expect("session")
        .history
        .iter()
        .map(|(u, _)| u.source.clone())
        .collect()
}

/// History exits stay pending: H1 and H2 retained, nothing retired.
fn d1_assert_pending(q: &Queue, tok: &str, d: &D1Prepared, what: &str) {
    let s = q.session(tok).expect("session");
    assert_eq!(
        d1_history(q, tok),
        vec![d.h1.clone(), d.h2.clone()],
        "{what}: history exit must stay pending until a verified Saved settlement"
    );
    assert!(s.evicted.is_empty(), "{what}: evicted {:?}", s.evicted);
    assert!(
        s.forced_evicted.is_empty(),
        "{what}: forced_evicted {:?}",
        s.forced_evicted
    );
}

/// H1 retired by the settled exit, H2 kept, and nothing else retired.
fn d1_assert_retired(q: &Queue, tok: &str, d: &D1Prepared, what: &str) {
    let s = q.session(tok).expect("session");
    assert_eq!(d1_history(q, tok), vec![d.h2.clone()], "{what}: history");
    assert_eq!(s.evicted, vec![d.h1.clone()], "{what}: evicted");
    assert!(
        s.forced_evicted.iter().all(|x| x == &d.h1),
        "{what}: forced_evicted {:?}",
        s.forced_evicted
    );
}

fn d1_context_status(wire: &[u8]) -> Value {
    let body: Value = serde_json::from_slice(wire).expect("wire json");
    let sys = body["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .rev()
        .find(|m| m["role"] == "system")
        .expect("trusted system message");
    let trusted: Value =
        serde_json::from_str(sys["content"].as_str().expect("system content")).expect("trusted");
    trusted["context_status"].clone()
}

/// Seed H1 (large) and H2 under `retained_groups = 2`, then activate
/// `retained_groups = 1` with usable == H1's own frozen estimate BEFORE the
/// current turn is claimed. The current turn's very first `prepare_turn_step`
/// therefore carries a real history exit of H1 (the initial Prepared, not a
/// replanned successor), while the session still retains both pairs.
fn d1_prepared_with_exits(q: &Queue, tok: &str, peer: &Peer, tag: &str) -> D1Prepared {
    let wide = eviction_settings(limits(peer.port()), 16_384, 2);
    stage_and_activate(q, tok, &format!("{tag}-wide"), wide).expect("activate wide");
    let (r1, s1) = accept_and_claim(
        q,
        tok,
        &format!("{tag}-h1"),
        &format!("{D1_H1_MARK} {}", "x".repeat(1_500)),
    )
    .expect("claim h1");
    peer.reply(answer(&format!("ack-one {}", "y".repeat(1_500))));
    assert!(matches!(
        Runtime::new(q, tok).advance(&s1, KEY.into()),
        Ok(Yield::Output(_))
    ));
    let h1_estimate = q
        .call_evidence(tok, &s1.slot())
        .expect("h1 evidence")
        .inspection
        .budget
        .estimate;
    let (r2, s2) = accept_and_claim(q, tok, &format!("{tag}-h2"), D1_H2_MARK).expect("claim h2");
    peer.reply(answer("ack-two"));
    assert!(matches!(
        Runtime::new(q, tok).advance(&s2, KEY.into()),
        Ok(Yield::Output(_))
    ));
    assert_eq!(peer.count(), 2);

    let tight = eviction_settings(
        limits(peer.port()),
        h1_estimate + SAFETY_MARGIN + MAX_TOKENS,
        1,
    );
    stage_and_activate(q, tok, &format!("{tag}-tight"), tight).expect("activate tight");
    let (rc, step) =
        accept_and_claim(q, tok, &format!("{tag}-c"), "D1 当前轮：请确认。").expect("claim c");
    let prep = q
        .prepare_turn_step(tok, &format!("{tag}-prep"), &step)
        .expect("initial prepare_turn_step with history exit");
    assert_eq!(prep.slot, step.slot(), "initial Prepared, not a successor");
    assert_eq!(prep.state, CallState::Prepared);
    assert_eq!((prep.attempts, prep.debits), (0, 0));
    let wire = q
        .call_evidence(tok, &prep.slot)
        .expect("prep evidence")
        .wire;
    assert!(!d1_has(&wire, D1_H1_MARK), "H1 exits the initial wire");
    assert!(d1_has(&wire, D1_H2_MARK), "H2 stays on the initial wire");
    let status = d1_context_status(&wire);
    assert_ne!(status["crop_strategy"], json!("none"), "{status}");
    assert!(
        status["safe_evicted_groups"].as_u64().unwrap_or(0)
            + status["forced_evicted_groups"].as_u64().unwrap_or(0)
            >= 1,
        "initial Prepared must carry a safe or forced exit: {status}"
    );
    assert_eq!(peer.count(), 2, "prepare never sends");
    let d = D1Prepared {
        h1: r1.source_id,
        h2: r2.source_id,
        owner: rc.source_id,
        step,
        prep,
        wire,
    };
    d1_assert_pending(q, tok, &d, "after initial prepare");
    d
}

/// D1 (1): a Prepared step with a history exit expires at 0 attempts/debits.
/// Expire is not a settlement, so H1 stays pending through park, `turn_resume`
/// and `renew_turn`. The renewal reproduces the exact original wire, is the only
/// request ever sent, and H1 retires only once that request is Saved. Cold
/// reopen agrees.
#[test]
fn revision_d1_expire_renew_prepared_exits_retire_only_on_saved_c_normal_wp06() {
    bounded("revision_d1_expire_renew", || {
        let clock = TestClock::new(now_ms().expect("clock"));
        let tmp = tempfile::Builder::new()
            .prefix("wp06-d1-expire-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();
        let q = open_clocked(&dir, &clock);
        let d = d1_prepared_with_exits(&q, tok, &peer, "d1e");
        close(q);

        // Real expiry through the existing clock, then cold reopen.
        let renew_ms = d.prep.deadline_ms.saturating_add(1);
        clock.set(renew_ms);
        let q = open_clocked(&dir, &clock);
        let closed = q.call_status(tok, &d.prep.slot).expect("expired status");
        assert_eq!(closed.snapshot.state, CallState::Closed);
        assert_eq!(closed.disposition, Some(Disposition::ExpiredUnsent));
        assert_eq!((closed.snapshot.attempts, closed.snapshot.debits), (0, 0));
        assert_eq!(
            Runtime::new(&q, tok).advance(&d.step, KEY.into()),
            Ok(Yield::Wait("ExpiredUnsent".into()))
        );
        d1_assert_pending(&q, tok, &d, "after Expire");
        let parked = q.turn(tok, &d.owner).expect("parked").step;
        let resumed = q
            .turn_resume(tok, "d1e-resume", &parked)
            .expect("turn_resume after ExpiredUnsent");
        d1_assert_pending(&q, tok, &d, "after turn_resume");

        let renewed = q
            .renew_turn(tok, "d1e-renew", &resumed, &closed, "d1_expired_unsent")
            .expect("renew_turn with pending history exit");
        assert_eq!(renewed.slot.owner, d.owner);
        assert_eq!(renewed.slot.ordinal, d.prep.slot.ordinal);
        assert_eq!(renewed.slot.generation, d.prep.slot.generation + 1);
        assert_eq!(renewed.state, CallState::Prepared);
        assert_eq!((renewed.attempts, renewed.debits), (0, 0));
        assert_eq!(renewed.prepared_ms, renew_ms);
        assert_eq!(renewed.wire_digest, d.prep.wire_digest);
        let renewed_wire = q
            .call_evidence(tok, &renewed.slot)
            .expect("renewed evidence")
            .wire;
        assert_eq!(
            renewed_wire, d.wire,
            "renewal keeps the exact original wire"
        );
        d1_assert_pending(&q, tok, &d, "after renew_turn");
        assert_eq!(peer.count(), 2, "expiry and renewal never send");
        assert_eq!(q.turn(tok, &d.owner).expect("turn").used, 0);

        // Only the Saved settlement of the renewed request retires H1.
        let current = q.turn(tok, &d.owner).expect("renewed turn").step;
        assert_eq!(current.slot(), renewed.slot);
        peer.reply(calls(&[("d1e_list", "log_list", "{}")]));
        assert!(matches!(
            Runtime::new(&q, tok).advance(&current, KEY.into()),
            Ok(Yield::Next(_))
        ));
        assert_eq!(peer.count(), 3, "exactly one send, from the renewal");
        let sent: Value = serde_json::from_slice(&d.wire).expect("wire json");
        assert_eq!(peer.bodies().last(), Some(&sent));
        let saved = q
            .call_snapshot(tok, &renewed.slot)
            .expect("renewed snap")
            .expect("renewed present");
        assert_eq!(saved.state, CallState::Saved);
        assert_eq!((saved.attempts, saved.debits), (1, 1));
        let old = q.call_status(tok, &d.prep.slot).expect("old status");
        assert_eq!(old.disposition, Some(Disposition::ExpiredUnsent));
        assert_eq!((old.snapshot.attempts, old.snapshot.debits), (0, 0));
        assert_eq!(q.turn(tok, &d.owner).expect("turn").used, 1);
        d1_assert_retired(&q, tok, &d, "after Saved");
        close(q);

        let q = open_clocked(&dir, &clock);
        d1_assert_retired(&q, tok, &d, "cold reopen");
        assert_eq!(
            q.call_snapshot(tok, &renewed.slot).expect("cold snap"),
            Some(saved)
        );
        assert_eq!(q.turn(tok, &d.owner).expect("cold turn").used, 1);
        assert_eq!(peer.count(), 3, "cold reopen sends nothing");
        close(q);
    });
}

/// D1 (2): `Park(true)` then `Park(false)` on a Prepared step with a history
/// exit, through the authorized `Calls::control_call` review API. Park is not
/// a settlement: H1 stays pending, a parked begin is refused with zero sends,
/// and after unpark the same original slot begins, sends the exact original
/// wire once, and only its Saved settlement retires H1.
#[test]
fn revision_d1_park_unpark_prepared_exits_begin_retire_only_on_saved_c_normal_wp06() {
    bounded("revision_d1_park_unpark", || {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-d1-park-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let creds = init_domain(&dir);
        let tok = creds.p.as_str();
        let peer = Peer::new();
        let q = open(&dir);
        let d = d1_prepared_with_exits(&q, tok, &peer, "d1p");

        let st = q.call_status(tok, &d.prep.slot).expect("status");
        assert!(!st.parked);
        let parked = q
            .control_call(tok, "d1p-park-on", &st, Control::Park)
            .expect("Park(true) on Prepared");
        assert!(parked.parked);
        assert_eq!(parked.snapshot.state, CallState::Prepared);
        d1_assert_pending(&q, tok, &d, "after Park(true)");
        assert!(
            q.begin_turn_step(tok, "d1p-begin-parked", &d.step, KEY.to_owned())
                .is_err(),
            "parked step must not begin"
        );
        assert_eq!(peer.count(), 2, "parked begin never sends");

        let resumed = q
            .control_call(tok, "d1p-park-off", &parked, Control::Resume)
            .expect("Park(false) on Prepared");
        assert!(!resumed.parked);
        assert_eq!(resumed.snapshot.state, CallState::Prepared);
        assert_eq!(resumed.snapshot.request_id, d.prep.request_id);
        assert_eq!(resumed.snapshot.wire_digest, d.prep.wire_digest);
        assert_eq!((resumed.snapshot.attempts, resumed.snapshot.debits), (0, 0));
        d1_assert_pending(&q, tok, &d, "after Park(false)");
        assert_eq!(q.turn(tok, &d.owner).expect("turn").step, d.step);
        assert_eq!(q.turn(tok, &d.owner).expect("turn").used, 0);

        // begin_step through Runtime on the original slot; one send, one debit.
        peer.reply(calls(&[("d1p_list", "log_list", "{}")]));
        assert!(matches!(
            Runtime::new(&q, tok).advance(&d.step, KEY.into()),
            Ok(Yield::Next(_))
        ));
        assert_eq!(peer.count(), 3, "exactly one send after unpark");
        let sent: Value = serde_json::from_slice(&d.wire).expect("wire json");
        assert_eq!(peer.bodies().last(), Some(&sent), "original wire sent");
        let saved = q
            .call_snapshot(tok, &d.prep.slot)
            .expect("snap")
            .expect("present");
        assert_eq!(saved.state, CallState::Saved);
        assert_eq!(saved.request_id, d.prep.request_id);
        assert_eq!((saved.attempts, saved.debits), (1, 1));
        assert_eq!(q.turn(tok, &d.owner).expect("turn").used, 1);
        d1_assert_retired(&q, tok, &d, "after Saved");
        close(q);

        let q = open(&dir);
        d1_assert_retired(&q, tok, &d, "cold reopen");
        assert_eq!(
            q.call_snapshot(tok, &d.prep.slot).expect("cold snap"),
            Some(saved)
        );
        assert_eq!(peer.count(), 3, "cold reopen sends nothing");
        close(q);
    });
}
