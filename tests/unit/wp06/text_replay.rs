//! WP06-D §5.10 d18–30 full 3×4 replay transactional table tests.
//!
//! For each of the 13 persistent owner commands (d18–d30), runs a concise
//! parameterized 3×4 matrix in BOTH `normal` and authorized `fixture` modes
//! (12 cells per mode):
//! - Cuts: `before_commit` / `after_commit_before_receipt` / `after_receipt`
//!   (actual `SIGKILL` on a private child process via `cfg(test)` probes for
//!   the two interruption cuts, followed by cold reopen).
//! - Variants: `same` (same key, same intent) / `changed` (same key, changed
//!   intent) / `fresh_equivalent` (fresh key, equivalent semantic intent) /
//!   `revoked` (replayed after read grant revoked).
//!
//! Strictly offline controlled loopback only. No direct SQL writes, no fake
//! receipts/permits/steps, no ignored/disabled tests.

use super::fixture::{KEY, Peer, WAIT, answer, bounded, calls, close, limits, open, set_read};
use super::text_fixture::{
    TurnEnd, accept_and_claim, drive_turn, enable_fixture_isolation, eviction_settings,
    fixture_tokens, init_domain, open_fixture, stage_and_activate, text_settings,
};
use crate::call::{
    CallState, CallStatus, Calls, Disposition, Limit, Limits, ModelLimits, Snapshot, now_ms,
};
use crate::notification::{Inbox, Notice, NoticeFilter};
use crate::observation::Fixture;
use crate::queue::{Config, Queue};
use crate::runtime::{Mode, Runtime, Settings, StepRef, Yield};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill, write_secret,
};
use crate::types::digest;
use crate::{Credentials, Error, Receipt, SourceId, Store, probe};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const REPLAY_WINDOW: u64 = 32_768;
const SMALL_WINDOW: u64 = 11_000;
const SMALL_INPUT: u64 = 8_400;
const MAX_TOKENS: u64 = 2_048;
const SAFETY_MARGIN: u64 = 512;

const PROMPT_B: &str = "请用一句话说明什么是幂等性。";
const PROMPT_NOTIFY: &str = "仅在本地收件箱发布一次复议提醒";
const PROMPT_COMMIT: &str = "请正式承诺交付迁移方案，验收条件为通过评审。";
const NOTICE_MSG: &str = "复议提醒：请按期跟进本次复议事项。";
const COMMIT_DELTA: &str = "交付迁移方案";
const COMMIT_CRITERION: &str = "通过评审";
const QUESTION_REPLY: &str = "请确认本次方案的最终截止日期。";
const ANSWER_REPLY: &str = "最终截止日期为周五下午五点。";

// ------------------------------------------------------------------ enums

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum RunMode {
    Normal,
    Fixture,
}

impl RunMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Fixture => "fixture",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    BeforeCommit,
    AfterCommitBeforeReceipt,
    AfterReceipt,
}

impl Cut {
    const ALL: [Self; 3] = [
        Self::BeforeCommit,
        Self::AfterCommitBeforeReceipt,
        Self::AfterReceipt,
    ];

    fn as_str(self) -> &'static str {
        match self {
            Self::BeforeCommit => "before_commit",
            Self::AfterCommitBeforeReceipt => "after_commit_before_receipt",
            Self::AfterReceipt => "after_receipt",
        }
    }

    fn log_probe(self) -> Option<&'static str> {
        match self {
            Self::BeforeCommit => Some("before_commit"),
            Self::AfterCommitBeforeReceipt => Some("after_commit_before_receipt"),
            Self::AfterReceipt => None,
        }
    }

    fn renew_probe(self) -> Option<&'static str> {
        match self {
            Self::BeforeCommit => Some("call_renew_before_commit"),
            Self::AfterCommitBeforeReceipt => Some("call_renew_after_commit"),
            Self::AfterReceipt => None,
        }
    }

    fn local_probe(self) -> Option<&'static str> {
        match self {
            Self::BeforeCommit => Some("before_local_commit"),
            Self::AfterCommitBeforeReceipt => Some("after_local_commit"),
            Self::AfterReceipt => None,
        }
    }

    fn committed_at_reopen(self) -> bool {
        !matches!(self, Self::BeforeCommit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum CmdKind {
    AcceptText,
    SettingsStage,
    SettingsActivate,
    GrantQuota,
    RenewTurn,
    InputReview,
    TurnReplanAt,
    TurnEndWithReason,
    ApprovalDecide,
    Acknowledge,
    ReplyTurn,
}

impl CmdKind {
    fn key_name(self) -> &'static str {
        match self {
            Self::AcceptText => "d18-accept-key",
            Self::SettingsStage => "d19-stage-key",
            Self::SettingsActivate => "d20-activate-key",
            Self::GrantQuota => "d21-grant-key",
            Self::RenewTurn => "d22-renew-key",
            Self::InputReview => "d23-review-key",
            Self::TurnReplanAt => "d24-replan-key",
            Self::TurnEndWithReason => "d25-end-key",
            Self::ApprovalDecide => "d28-approve-key",
            Self::Acknowledge => "d29-ack-key",
            Self::ReplyTurn => "d30-reply-key",
        }
    }

    fn row_label(self) -> &'static str {
        match self {
            Self::AcceptText => "d18 §5.10 accept_text 3x4",
            Self::SettingsStage => "d19 §5.10 settings_stage 3x4",
            Self::SettingsActivate => "d20 §5.10 settings_activate 3x4",
            Self::GrantQuota => "d21 §5.10 grant_quota 3x4",
            Self::RenewTurn => "d22 §5.10 renew_turn 3x4",
            Self::InputReview => "d23 §5.10 input_review 3x4",
            Self::TurnReplanAt => "d24 §5.10 turn_replan_at 3x4",
            Self::TurnEndWithReason => "d25 §5.10 turn_end_with_reason 3x4",
            Self::ApprovalDecide => "d28 §5.10 approval_decide 3x4",
            Self::Acknowledge => "d29 §5.10 acknowledge 3x4",
            Self::ReplyTurn => "d30 §5.10 reply_turn 3x4",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum EffectKind {
    FirstCommitment,
    LocalNotice,
}

impl EffectKind {
    fn row_label(self) -> &'static str {
        match self {
            Self::FirstCommitment => "d26 §5.10 first_commitment 3x4",
            Self::LocalNotice => "d27 §5.10 local_notice 3x4",
        }
    }
}

// ---------------------------------------------------------------- helpers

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

fn open_clocked(dir: &Path, clock_ms: Option<Arc<AtomicU64>>) -> Queue {
    let config = Config {
        hook: clock_ms.map(|shared| {
            Arc::new(move |point: &str| {
                if matches!(point, "writer_started" | "before_dispatch") {
                    crate::call::set_test_time(Some(shared.load(Ordering::SeqCst)));
                }
            }) as Arc<dyn Fn(&str) + Send + Sync>
        }),
        ..Config::default()
    };
    Queue::open(dir, config).expect("open queue")
}

fn replay_settings(model_limits: ModelLimits, allowance: u64, mode: Mode) -> Settings {
    let mut cfg = eviction_settings(model_limits, REPLAY_WINDOW, 4);
    cfg.mode = mode;
    cfg.allowance = allowance;
    cfg.budget.output = MAX_TOKENS;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = SAFETY_MARGIN;
    cfg
}

fn small_settings(model_limits: ModelLimits) -> Settings {
    let mut cfg = text_settings(model_limits);
    cfg.allowance = 6;
    cfg.retained_groups = 4;
    cfg.budget.configured = Limits {
        window: Limit::Known(SMALL_WINDOW),
        input: Limit::Known(SMALL_INPUT),
        output: Limit::Known(MAX_TOKENS),
    };
    cfg.budget.output = MAX_TOKENS;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = SAFETY_MARGIN;
    cfg
}

fn indivisible_prompt_a() -> String {
    let mut s = String::from(
        "请把以下四套本地存储与状态机演进方案作为同一份不可拆分的完整评审材料一次性横向对比，\
         不得省略任何维度，最后只用三句话给出唯一推荐方案及两条核心取舍依据。\n",
    );
    let clause = "维度说明：方案甲采用单写入线程串行 SQLite WAL 事务并在提交前落盘回执，\
         方案乙采用双库分片加异步补偿队列，方案丙采用内存优先加周期性快照落盘，\
         方案丁采用追加日志配合后台合并。请逐项核对提交前断电、提交后回执返回前断电、\
         冷重启原键重放、权限撤销与只读边界、容量预算与显式重规划、冷重启与孤立备份校验。\n";
    for round in 1..=6 {
        s.push_str(&format!("【对照节{round}】"));
        s.push_str(clause);
    }
    s
}

fn source_ref(candidate: &str, owner: &SourceId) -> String {
    digest(json!([candidate, owner]).to_string().as_bytes())
}

fn notify_args(basis: &str, message: &str) -> String {
    json!({ "basis": basis, "message": message }).to_string()
}

fn commit_args(basis: &str, delta: &str, criterion: &str) -> String {
    json!({
        "op": "create",
        "kind": "commitment",
        "basis": basis,
        "delta": delta,
        "criteria": [criterion],
    })
    .to_string()
}

fn parse_inbox(value: &Value) -> Vec<Notice> {
    if value.is_null() {
        return Vec::new();
    }
    let inbox: Inbox = serde_json::from_value(value.clone()).expect("valid Inbox JSON");
    inbox.validate().expect("Inbox invariants");
    inbox.notices
}

fn work_items(work: &Value) -> &[Value] {
    work.get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn seed_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-replay-seed.json")
}

fn ensure(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why()) }
}

fn note_matrix_cell(
    att: &Attempt,
    command: &str,
    mode: RunMode,
    cut: Cut,
    variant: &str,
    disposable_copy: bool,
) {
    att.note(
        "matrix_cell",
        json!({
            "command": command,
            "mode": mode.as_str(),
            "cut": cut.as_str(),
            "variant": variant,
            "disposable_copy": disposable_copy,
        }),
    );
}

fn copy_dir_all(src: &Path, dst: &Path) {
    // Private at creation (0700 for dst and any missing parents), independent of
    // the process umask: `Directory::acquire` rejects a domain root or `objects`
    // directory with any group/other mode bit as `Error::Domain`.
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dst)
        .expect("create copy dst");
    for entry in fs::read_dir(src).expect("read copy src") {
        let entry = entry.expect("dir entry");
        let ty = entry.file_type().expect("file type");
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

fn first_commitment_receipt(sess: &crate::main::SessionView) -> Option<String> {
    work_items(&sess.work)
        .iter()
        .find(|it| it.get("kind").and_then(Value::as_str) == Some("commitment"))
        .and_then(|it| it.get("acceptance_receipt").and_then(Value::as_str))
        .map(str::to_owned)
}

fn complete_effect_turn(
    q: &Queue,
    token: &str,
    peer: &Peer,
    step: StepRef,
    kind: EffectKind,
    answer_text: &str,
    tag: &str,
) -> TurnEnd {
    assert_eq!(peer.pending(), 0, "stale queued peer replies before {tag}");
    match kind {
        EffectKind::LocalNotice => {
            peer.reply(answer(answer_text));
            drive_turn(q, token, step, KEY, 8, None, tag, None).end
        }
        EffectKind::FirstCommitment => {
            let existing_wacc = first_commitment_receipt(&q.session(token).expect("session"));
            let next_step = if existing_wacc.is_some() {
                step
            } else {
                match Runtime::new(q, token)
                    .advance(&step, KEY.into())
                    .expect("commit first commitment step")
                {
                    Yield::Next(next) => next,
                    other => panic!(
                        "expected Yield::Next after committing first commitment, got {other:?}"
                    ),
                }
            };
            let wacc = first_commitment_receipt(&q.session(token).expect("session after commit"))
                .expect("commitment acceptance_receipt wacc_...");
            assert!(
                wacc.starts_with("wacc_"),
                "unexpected commitment receipt: {wacc}"
            );
            assert_eq!(
                peer.pending(),
                0,
                "stale queued peer replies before {tag} final answer"
            );
            peer.reply(answer(&format!("{answer_text} 回执：{wacc}")));
            drive_turn(q, token, next_step, KEY, 8, None, tag, None).end
        }
    }
}

fn with_fixture<'a>(
    q: &'a Queue,
    owner_token: &'a str,
    mode: RunMode,
    speaker: &str,
    observer: &str,
    boot_rev: u64,
) -> Option<Fixture<'a>> {
    match mode {
        RunMode::Normal => None,
        RunMode::Fixture => {
            enable_fixture_isolation(q, owner_token, boot_rev, true)
                .expect("enable fixture isolation");
            Some(open_fixture(q, owner_token, speaker, observer, true).expect("open fixture"))
        }
    }
}

fn accept_for_mode(
    q: &Queue,
    fx: Option<&Fixture<'_>>,
    owner_token: &str,
    speaker: &str,
    key: &str,
    text: &str,
) -> Result<Receipt, Error> {
    match fx {
        Some(f) => f.accept_text(speaker, key, text),
        None => q.accept_text(owner_token, key, text),
    }
}

// ---------------------------------------------------------------- seed DTO

#[derive(Clone, Serialize, Deserialize)]
struct CmdSeed {
    kind: CmdKind,
    mode: RunMode,
    token: String,
    speaker: String,
    observer: String,
    key: String,
    port: u16,
    target_source: Option<SourceId>,
    alt_source: Option<SourceId>,
    step: Option<StepRef>,
    settings_rev: Option<u64>,
    binding: Option<String>,
    notice_id: Option<String>,
    question: Option<String>,
    answer_source: Option<SourceId>,
    call_status: Option<CallStatus>,
    clock_ms: Option<u64>,
    valid_until_ms: Option<u64>,
    boot_rev: u64,
}

impl CmdSeed {
    fn stage_limits(&self) -> ModelLimits {
        let mut lim = limits(self.port);
        if let Some(valid_until_ms) = self.valid_until_ms {
            lim.valid_until_ms = valid_until_ms;
        }
        lim
    }

    fn execute(&self, q: &Queue, fx: Option<&Fixture<'_>>) -> Result<CmdOutcome, Error> {
        let tok = self.token.as_str();
        let key = self.key.as_str();
        match self.kind {
            CmdKind::AcceptText => {
                accept_for_mode(q, fx, tok, &self.speaker, key, PROMPT_B).map(CmdOutcome::Receipt)
            }
            CmdKind::SettingsStage => {
                let cfg = replay_settings(self.stage_limits(), 6, Mode::Default);
                q.settings_stage(tok, key, cfg).map(CmdOutcome::Receipt)
            }
            CmdKind::SettingsActivate => {
                let staged = self.target_source.as_ref().expect("staged source");
                q.settings_activate(tok, key, staged)
                    .map(CmdOutcome::Receipt)
            }
            CmdKind::GrantQuota => {
                let step = self.step.as_ref().expect("parked step");
                q.grant_quota(tok, key, step, 2).map(CmdOutcome::Receipt)
            }
            CmdKind::RenewTurn => {
                let step = self.step.as_ref().expect("resumed step");
                let status = self.call_status.as_ref().expect("closed status");
                q.renew_turn(tok, key, step, status, "expired_unsent_renewal")
                    .map(CmdOutcome::Snapshot)
            }
            CmdKind::InputReview => {
                let src = self.target_source.as_ref().expect("owner source");
                q.input_review(tok, key, src).map(CmdOutcome::Receipt)
            }
            CmdKind::TurnReplanAt => {
                let step = self.step.as_ref().expect("parked step");
                let rev = self.settings_rev.expect("large settings rev");
                q.turn_replan_at(tok, key, step, rev).map(CmdOutcome::Step)
            }
            CmdKind::TurnEndWithReason => {
                let step = self.step.as_ref().expect("parked step");
                q.turn_end_with_reason(tok, key, step, "user_cancelled")
                    .map(CmdOutcome::Receipt)
            }
            CmdKind::ApprovalDecide => {
                let step = self.step.as_ref().expect("parked step");
                let binding = self.binding.as_deref().expect("approval binding");
                q.approval_decide(tok, key, step, binding, true)
                    .map(CmdOutcome::Receipt)
            }
            CmdKind::Acknowledge => {
                let nid = self.notice_id.as_deref().expect("notice id");
                q.acknowledge(tok, key, nid).map(CmdOutcome::Receipt)
            }
            CmdKind::ReplyTurn => {
                let step = self.step.as_ref().expect("parked step");
                let question = self.question.as_deref().expect("question");
                let ans = self.answer_source.as_ref().expect("answer source");
                q.reply_turn(tok, key, step, question, ans)
                    .map(CmdOutcome::Receipt)
            }
        }
    }

    fn execute_changed(&self, q: &Queue, fx: Option<&Fixture<'_>>) -> Result<(), Error> {
        let tok = self.token.as_str();
        let key = self.key.as_str();
        match self.kind {
            CmdKind::AcceptText => {
                accept_for_mode(q, fx, tok, &self.speaker, key, "改写后的不同输入").map(|_| ())
            }
            CmdKind::SettingsStage => {
                let cfg = replay_settings(self.stage_limits(), 9, Mode::Default);
                q.settings_stage(tok, key, cfg).map(|_| ())
            }
            CmdKind::SettingsActivate => {
                let alt = self.alt_source.as_ref().expect("alt source");
                q.settings_activate(tok, key, alt).map(|_| ())
            }
            CmdKind::GrantQuota => {
                let step = self.step.as_ref().expect("parked step");
                q.grant_quota(tok, key, step, 5).map(|_| ())
            }
            CmdKind::RenewTurn => {
                let step = self.step.as_ref().expect("resumed step");
                let status = self.call_status.as_ref().expect("closed status");
                q.renew_turn(tok, key, step, status, "changed_basis")
                    .map(|_| ())
            }
            CmdKind::InputReview => {
                let alt = self.alt_source.as_ref().expect("alt source");
                q.input_review(tok, key, alt).map(|_| ())
            }
            CmdKind::TurnReplanAt => {
                let step = self.step.as_ref().expect("parked step");
                let rev = self.settings_rev.expect("large settings rev");
                q.turn_replan_at(tok, key, step, rev + 1).map(|_| ())
            }
            CmdKind::TurnEndWithReason => {
                let step = self.step.as_ref().expect("parked step");
                q.turn_end_with_reason(tok, key, step, "timeout")
                    .map(|_| ())
            }
            CmdKind::ApprovalDecide => {
                let step = self.step.as_ref().expect("parked step");
                let binding = self.binding.as_deref().expect("approval binding");
                q.approval_decide(tok, key, step, binding, false)
                    .map(|_| ())
            }
            CmdKind::Acknowledge => q.acknowledge(tok, key, "nonexistent-notice-id").map(|_| ()),
            CmdKind::ReplyTurn => {
                let step = self.step.as_ref().expect("parked step");
                let ans = self.answer_source.as_ref().expect("answer source");
                q.reply_turn(tok, key, step, "不同的问题", ans).map(|_| ())
            }
        }
    }

    fn execute_fresh_equivalent(
        &self,
        q: &Queue,
        fx: Option<&Fixture<'_>>,
        fresh_key: &str,
    ) -> Result<CmdOutcome, Error> {
        let mut copy = self.clone();
        copy.key = fresh_key.to_owned();
        copy.execute(q, fx)
    }

    fn probe_cut(&self, cut: Cut) -> Option<&'static str> {
        match self.kind {
            CmdKind::RenewTurn => cut.renew_probe(),
            _ => cut.log_probe(),
        }
    }

    fn revocation_target(&self, outcome: &CmdOutcome) -> SourceId {
        match self.kind {
            CmdKind::AcceptText | CmdKind::SettingsStage => match outcome {
                CmdOutcome::Receipt(r) => r.source_id.clone(),
                _ => panic!("expected Receipt for {:?}", self.kind),
            },
            CmdKind::SettingsActivate => self.target_source.clone().expect("staged source"),
            CmdKind::InputReview
            | CmdKind::GrantQuota
            | CmdKind::RenewTurn
            | CmdKind::TurnReplanAt
            | CmdKind::TurnEndWithReason
            | CmdKind::ApprovalDecide
            | CmdKind::Acknowledge
            | CmdKind::ReplyTurn => self.target_source.clone().expect("owner source"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CmdOutcome {
    Receipt(Receipt),
    Step(StepRef),
    Snapshot(Snapshot),
}

// ------------------------------------------------------------ child entry

fn cmd_sigkill_child(ctx: ChildCtx) {
    let raw = fs::read(seed_path(&ctx.dir)).expect("replay seed file");
    let seed: CmdSeed = serde_json::from_slice(&raw).expect("replay seed json");
    let clock = seed.clock_ms.map(TestClock::new);
    let shared_clock = clock.as_ref().map(TestClock::shared);

    let ctx_arc = Arc::new(ctx);
    let hook_ctx = Arc::clone(&ctx_arc);
    let expected_key = seed.key.clone();
    let cfg = Config {
        hook: Some(Arc::new(move |point| {
            if let Some(ref c) = shared_clock
                && matches!(point, "writer_started" | "before_dispatch")
            {
                crate::call::set_test_time(Some(c.load(Ordering::SeqCst)));
            }
            if point == "writer_started" {
                let c = Arc::clone(&hook_ctx);
                let k = expected_key.clone();
                probe::on_boundary(move |stage, key| {
                    let key_matches = key == k || key.ends_with(&format!("/{k}"));
                    if stage == c.cut && key_matches {
                        c.hit_and_park(json!({ "stage": stage, "key": key }));
                    }
                });
            }
        })),
        ..Config::default()
    };

    let q = Queue::open(&ctx_arc.dir, cfg).expect("child Queue::open");
    let fx = with_fixture(
        &q,
        &seed.token,
        seed.mode,
        &seed.speaker,
        &seed.observer,
        seed.boot_rev,
    );
    let res = seed.execute(&q, fx.as_ref());
    eprintln!(
        "replay SIGKILL cut {} for {:?} not reached; result={res:?}",
        ctx_arc.cut, seed.kind
    );
    drop(fx);
    let _ = q.stop(WAIT);
}

// ---------------------------------------------------------- setup builder

struct PreparedCmd {
    dir: PathBuf,
    creds: Credentials,
    peer: Peer,
    seed: CmdSeed,
    _clock: Option<TestClock>,
}

fn prepare_command(att: &Attempt, label: &str, kind: CmdKind, mode: RunMode) -> PreparedCmd {
    let dir = att.fresh_dir(label).join("d");
    let creds = init_domain(&dir);
    let peer = Peer::new();
    let (speaker, observer) = fixture_tokens();
    let mut clock: Option<TestClock> = None;

    let mut seed = CmdSeed {
        kind,
        mode,
        token: creds.p.clone(),
        speaker,
        observer,
        key: kind.key_name().into(),
        port: peer.port(),
        target_source: None,
        alt_source: None,
        step: None,
        settings_rev: None,
        binding: None,
        notice_id: None,
        question: None,
        answer_source: None,
        call_status: None,
        clock_ms: None,
        valid_until_ms: None,
        boot_rev: 1,
    };

    match kind {
        CmdKind::AcceptText => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-cfg",
                replay_settings(limits(peer.port()), 6, Mode::Default),
            )
            .expect("activate");
            close(q);
        }
        CmdKind::SettingsStage => {
            let stable_limits = limits(peer.port());
            seed.valid_until_ms = Some(stable_limits.valid_until_ms);
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-cfg",
                replay_settings(stable_limits, 6, Mode::Default),
            )
            .expect("activate");
            close(q);
        }
        CmdKind::SettingsActivate => {
            let q = open(&dir);
            let s1 = q
                .settings_stage(
                    &creds.p,
                    "prep-stage-1",
                    replay_settings(limits(peer.port()), 6, Mode::Default),
                )
                .expect("stage 1");
            let s2 = q
                .settings_stage(
                    &creds.p,
                    "prep-stage-2",
                    replay_settings(limits(peer.port()), 7, Mode::Default),
                )
                .expect("stage 2");
            seed.target_source = Some(s2.source_id);
            seed.alt_source = Some(s1.source_id);
            close(q);
        }
        CmdKind::GrantQuota => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-cfg",
                replay_settings(limits(peer.port()), 1, Mode::Default),
            )
            .expect("activate allowance=1");
            let (rc, step0) =
                accept_and_claim(&q, &creds.p, "prep-q", PROMPT_B).expect("claim quota");
            peer.reply(calls(&[("call_q_1", "log_list", "{}")]));
            let rt = Runtime::new(&q, &creds.p);
            let step1 = match rt.advance(&step0, KEY.into()).expect("step 0") {
                Yield::Next(next) => next,
                other => panic!("expected Yield::Next, got {other:?}"),
            };
            let parked = rt.advance(&step1, KEY.into()).expect("step 1 quota park");
            assert_eq!(parked, Yield::Wait("Quota".into()));
            drop(rt);
            let tv = q.turn(&creds.p, &rc.source_id).expect("turn quota");
            seed.target_source = Some(rc.source_id);
            seed.step = Some(tv.step);
            close(q);
        }
        CmdKind::RenewTurn => {
            let base_ms = now_ms().expect("now_ms");
            let clk = TestClock::new(base_ms);
            let q = open_clocked(&dir, Some(clk.shared()));
            stage_and_activate(
                &q,
                &creds.p,
                "prep-cfg",
                replay_settings(limits(peer.port()), 6, Mode::Default),
            )
            .expect("activate");
            let (rc, step0) =
                accept_and_claim(&q, &creds.p, "prep-rn", PROMPT_B).expect("claim renew");
            assert_eq!(
                Runtime::new(&q, &creds.p).advance(&step0, "wrong-credential".into()),
                Err(Error::Denied)
            );
            let prep = q
                .call_snapshot(&creds.p, &step0.slot())
                .expect("call_snapshot")
                .expect("Prepared snapshot");
            assert_eq!(prep.state, CallState::Prepared);
            close(q);

            let expired_ms = prep.deadline_ms.saturating_add(1);
            clk.set(expired_ms);
            let q = open_clocked(&dir, Some(clk.shared()));
            let closed_status = q.call_status(&creds.p, &step0.slot()).expect("call_status");
            assert_eq!(closed_status.snapshot.state, CallState::Closed);
            assert_eq!(closed_status.disposition, Some(Disposition::ExpiredUnsent));
            assert_eq!(
                Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
                Ok(Yield::Wait("ExpiredUnsent".into()))
            );
            let parked = q.turn(&creds.p, &rc.source_id).expect("parked").step;
            let resumed = q
                .turn_resume(&creds.p, "prep-rn-resume", &parked)
                .expect("turn_resume");
            seed.target_source = Some(rc.source_id);
            seed.step = Some(resumed);
            seed.call_status = Some(closed_status);
            seed.clock_ms = Some(expired_ms);
            clock = Some(clk);
            close(q);
        }
        CmdKind::InputReview => {
            let q = open(&dir);
            let fx = with_fixture(&q, &creds.p, mode, &seed.speaker, &seed.observer, 1);
            let r1 = accept_for_mode(
                &q,
                fx.as_ref(),
                &creds.p,
                &seed.speaker,
                "prep-r1",
                PROMPT_B,
            )
            .expect("accept 1");
            let r2 = accept_for_mode(
                &q,
                fx.as_ref(),
                &creds.p,
                &seed.speaker,
                "prep-r2",
                "第二条输入",
            )
            .expect("accept 2");
            seed.target_source = Some(r1.source_id);
            seed.alt_source = Some(r2.source_id);
            drop(fx);
            close(q);
        }
        CmdKind::TurnReplanAt => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-small",
                small_settings(limits(peer.port())),
            )
            .expect("activate small");
            let (ra, step_a) =
                accept_and_claim(&q, &creds.p, "prep-a", &indivisible_prompt_a()).expect("claim A");
            assert_eq!(
                Runtime::new(&q, &creds.p).advance(&step_a, KEY.into()),
                Ok(Yield::Wait("Capacity".into()))
            );
            let step_parked = q.turn(&creds.p, &ra.source_id).expect("parked A").step;
            stage_and_activate(
                &q,
                &creds.p,
                "prep-large",
                replay_settings(limits(peer.port()), 6, Mode::Default),
            )
            .expect("activate large");
            let large_rev = q.session(&creds.p).expect("session").settings_rev;
            seed.target_source = Some(ra.source_id);
            seed.step = Some(step_parked);
            seed.settings_rev = Some(large_rev);
            close(q);
        }
        CmdKind::TurnEndWithReason => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-small",
                small_settings(limits(peer.port())),
            )
            .expect("activate small");
            let (ra, step_a) =
                accept_and_claim(&q, &creds.p, "prep-a", &indivisible_prompt_a()).expect("claim A");
            assert_eq!(
                Runtime::new(&q, &creds.p).advance(&step_a, KEY.into()),
                Ok(Yield::Wait("Capacity".into()))
            );
            let step_parked = q.turn(&creds.p, &ra.source_id).expect("parked A").step;
            seed.target_source = Some(ra.source_id);
            seed.step = Some(step_parked);
            close(q);
        }
        CmdKind::ApprovalDecide => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-strict",
                replay_settings(limits(peer.port()), 6, Mode::Strict),
            )
            .expect("activate strict");
            let (rc, step0) =
                accept_and_claim(&q, &creds.p, "prep-ap", PROMPT_NOTIFY).expect("claim notify");
            let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
            let basis = source_ref(&tv0.candidate, &rc.source_id);
            peer.reply(calls(&[(
                "call_ap_notify",
                "master_notify",
                &notify_args(&basis, NOTICE_MSG),
            )]));
            assert_eq!(
                Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
                Ok(Yield::Wait("Approval".into()))
            );
            let parked = q.turn(&creds.p, &rc.source_id).expect("parked approval");
            seed.target_source = Some(rc.source_id);
            seed.step = Some(parked.step);
            seed.binding = parked.pending;
            close(q);
        }
        CmdKind::Acknowledge => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-def",
                replay_settings(limits(peer.port()), 6, Mode::Default),
            )
            .expect("activate default");
            let (rc, step0) =
                accept_and_claim(&q, &creds.p, "prep-ack", PROMPT_NOTIFY).expect("claim notify");
            let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
            let basis = source_ref(&tv0.candidate, &rc.source_id);
            peer.reply(calls(&[(
                "call_ack_notify",
                "master_notify",
                &notify_args(&basis, NOTICE_MSG),
            )]));
            peer.reply(answer("已在本地收件箱发布提醒。"));
            let run = drive_turn(&q, &creds.p, step0, KEY, 6, None, "prep-ack", None);
            assert!(matches!(run.end, TurnEnd::Output(_)));
            let notices = parse_inbox(&q.session(&creds.p).expect("session").notices);
            assert_eq!(notices.len(), 1);
            seed.target_source = Some(rc.source_id);
            seed.notice_id = Some(notices[0].id.clone());
            close(q);
        }
        CmdKind::ReplyTurn => {
            let q = open(&dir);
            stage_and_activate(
                &q,
                &creds.p,
                "prep-def",
                replay_settings(limits(peer.port()), 6, Mode::Default),
            )
            .expect("activate default");
            let (rc, step0) =
                accept_and_claim(&q, &creds.p, "prep-rep", PROMPT_B).expect("claim reply");
            q.wait_reply(&creds.p, "prep-wait", &step0, QUESTION_REPLY)
                .expect("wait_reply");
            let parked = q.turn(&creds.p, &rc.source_id).expect("parked reply").step;
            let ans = q
                .accept_text(&creds.p, "prep-ans", ANSWER_REPLY)
                .expect("accept answer");
            seed.target_source = Some(rc.source_id);
            seed.step = Some(parked);
            seed.question = Some(QUESTION_REPLY.into());
            seed.answer_source = Some(ans.source_id);
            close(q);
        }
    }

    PreparedCmd {
        dir,
        creds,
        peer,
        seed,
        _clock: clock,
    }
}

// ------------------------------------------------------ 3×4 cmd runner

fn run_cmd_matrix(att: &Attempt, test_name: &str, kind: CmdKind, mode: RunMode) {
    let libtest = libtest_name(module_path!(), test_name);
    for cut in Cut::ALL {
        let label = format!("{}_{}_{}", kind.key_name(), mode.as_str(), cut.as_str());
        let mut p = prepare_command(att, &label, kind, mode);
        let peer_before = p.peer.count();

        if let Some(probe_stage) = p.seed.probe_cut(cut) {
            write_secret(
                &seed_path(&p.dir),
                &serde_json::to_vec(&p.seed).expect("seed json"),
            );
            let rep = run_child_and_kill(att, &libtest, probe_stage, &p.dir);
            let _ = fs::remove_file(seed_path(&p.dir));
            att.check(
                &format!("{label}_sigkill"),
                ensure(
                    rep.signal == Some(9)
                        && rep.witness["detail"]["stage"].as_str() == Some(probe_stage),
                    || format!("unexpected witness: {}", rep.witness),
                ),
            );
        } else {
            let q = open_clocked(&p.dir, p._clock.as_ref().map(TestClock::shared));
            let fx = with_fixture(
                &q,
                &p.creds.p,
                mode,
                &p.seed.speaker,
                &p.seed.observer,
                p.seed.boot_rev,
            );
            p.seed
                .execute(&q, fx.as_ref())
                .expect("after_receipt initial execute");
            drop(fx);
            close(q);
        }

        att.check(
            &format!("{label}_no_extra_peer_calls_at_cut"),
            ensure(p.peer.count() == peer_before, || {
                format!("peer calls grew {} -> {}", peer_before, p.peer.count())
            }),
        );

        // Cold receipt check before re-entry (for all Log-backed commands, including Fixture AcceptText).
        if !matches!(kind, CmdKind::RenewTurn) {
            let pre_present = if mode == RunMode::Fixture && kind == CmdKind::AcceptText {
                p.seed.boot_rev += 1;
                let q_pre = open_clocked(&p.dir, p._clock.as_ref().map(TestClock::shared));
                let fx_pre = with_fixture(
                    &q_pre,
                    &p.creds.p,
                    mode,
                    &p.seed.speaker,
                    &p.seed.observer,
                    p.seed.boot_rev,
                );
                let present = fx_pre
                    .as_ref()
                    .expect("fixture enabled")
                    .receipt(&p.seed.speaker, &p.seed.key)
                    .expect("cold fixture receipt")
                    .is_some();
                drop(fx_pre);
                close(q_pre);
                present
            } else {
                let store = Store::open(&p.dir).expect("cold Store::open");
                let h = store.authenticate(&p.creds.p).expect("cold auth");
                let present = h.receipt(&p.seed.key).expect("cold receipt").is_some();
                drop(store);
                present
            };
            att.check(
                &format!("{label}_pre_receipt_matches_cut"),
                ensure(pre_present == cut.committed_at_reopen(), || {
                    format!(
                        "pre_receipt={pre_present}, want {}",
                        cut.committed_at_reopen()
                    )
                }),
            );
        }

        // Cold pre-replay snapshot is now closed at `p.dir`.
        // Clone independent disposable copies for all 4 variants so no variant
        // mutates the state seen by another (distinguishing `before_commit`
        // unbound keys from committed cuts).
        let base_boot = p.seed.boot_rev;

        // Variant 1: `same` (isolated cold copy, original key, original intent).
        note_matrix_cell(att, kind.key_name(), mode, cut, "same", true);
        let same_dir = att.fresh_dir(&format!("{label}_same_copy")).join("d");
        copy_dir_all(&p.dir, &same_dir);
        let mut same_seed = p.seed.clone();
        same_seed.boot_rev = base_boot + 1;
        let q_s = open_clocked(&same_dir, p._clock.as_ref().map(TestClock::shared));
        let fx_s = with_fixture(
            &q_s,
            &p.creds.p,
            mode,
            &same_seed.speaker,
            &same_seed.observer,
            same_seed.boot_rev,
        );
        let first = same_seed
            .execute(&q_s, fx_s.as_ref())
            .expect("same-key execution / replay");
        let second = same_seed
            .execute(&q_s, fx_s.as_ref())
            .expect("same-key idempotent replay");
        att.check(
            &format!("{label}_same_idempotent"),
            ensure(first == second, || format!("{first:?} != {second:?}")),
        );

        // Fixture-specific masking / receipt checks.
        if let Some(f) = fx_s.as_ref() {
            if kind == CmdKind::AcceptText {
                let fx_rc = f
                    .receipt(&same_seed.speaker, &same_seed.key)
                    .expect("fixture receipt")
                    .expect("fixture receipt present");
                match &first {
                    CmdOutcome::Receipt(rc) => {
                        att.check(
                            &format!("{label}_fixture_receipt_match"),
                            ensure(&fx_rc == rc, || format!("{fx_rc:?} != {rc:?}")),
                        );
                    }
                    other => {
                        att.check(
                            &format!("{label}_fixture_receipt_match"),
                            Err(format!("expected Receipt for AcceptText, got {other:?}")),
                        );
                    }
                }
            }
            if kind == CmdKind::TurnEndWithReason {
                let owner = same_seed.target_source.as_ref().expect("owner");
                let obs_tv = f
                    .observe_turn(&same_seed.observer, owner)
                    .expect("observe turn");
                att.check(
                    &format!("{label}_fixture_masks_end_reason"),
                    ensure(obs_tv.end_reason.is_none(), || {
                        format!("fixture leaked end_reason: {:?}", obs_tv.end_reason)
                    }),
                );
            }
        }
        att.check(
            &format!("{label}_same_no_extra_peer_calls"),
            ensure(p.peer.count() == peer_before, || {
                format!("peer calls grew {} -> {}", peer_before, p.peer.count())
            }),
        );
        drop(fx_s);
        close(q_s);

        // Variant 2: `changed` (isolated cold copy, same key, changed intent).
        // On `before_commit`, the key is unbound (never committed), so valid
        // changed payloads commit cleanly while domain-invalid payloads fail
        // their own precondition. On committed cuts, the key IS bound so every
        // changed payload MUST return `Error::Conflict`.
        note_matrix_cell(att, kind.key_name(), mode, cut, "changed", true);
        let changed_dir = att.fresh_dir(&format!("{label}_changed_copy")).join("d");
        copy_dir_all(&p.dir, &changed_dir);
        let mut changed_seed = p.seed.clone();
        changed_seed.boot_rev = base_boot + 1;
        let q_c = open_clocked(&changed_dir, p._clock.as_ref().map(TestClock::shared));
        let fx_c = with_fixture(
            &q_c,
            &p.creds.p,
            mode,
            &changed_seed.speaker,
            &changed_seed.observer,
            changed_seed.boot_rev,
        );
        let changed = changed_seed.execute_changed(&q_c, fx_c.as_ref());
        if cut.committed_at_reopen() {
            att.check(
                &format!("{label}_changed_conflict"),
                ensure(changed == Err(Error::Conflict), || {
                    format!("got {changed:?}")
                }),
            );
        } else {
            let expected_unbound_ok = matches!(
                kind,
                CmdKind::AcceptText
                    | CmdKind::SettingsStage
                    | CmdKind::GrantQuota
                    | CmdKind::RenewTurn
                    | CmdKind::InputReview
                    | CmdKind::TurnEndWithReason
                    | CmdKind::ApprovalDecide
            );
            if expected_unbound_ok {
                att.check(
                    &format!("{label}_changed_before_commit_unbound_ok"),
                    ensure(changed.is_ok(), || {
                        format!("unbound before_commit changed intent should succeed: {changed:?}")
                    }),
                );
            } else {
                // SettingsActivate (alt staged id mismatch), TurnReplanAt (rev+1 mismatch),
                // Acknowledge (nonexistent notice id), ReplyTurn (question mismatch).
                att.check(
                    &format!("{label}_changed_before_commit_precondition"),
                    ensure(changed.is_err(), || {
                        format!(
                            "expected precondition error on unbound changed intent, got {changed:?}"
                        )
                    }),
                );
            }
        }
        att.check(
            &format!("{label}_changed_no_extra_peer_calls"),
            ensure(p.peer.count() == peer_before, || {
                format!("peer calls grew {} -> {}", peer_before, p.peer.count())
            }),
        );
        drop(fx_c);
        close(q_c);

        // Variant 3: `fresh_equivalent` (isolated cold copy, fresh key, equivalent intent).
        note_matrix_cell(att, kind.key_name(), mode, cut, "fresh_equivalent", true);
        let fresh_dir = att.fresh_dir(&format!("{label}_fresh_copy")).join("d");
        copy_dir_all(&p.dir, &fresh_dir);
        let mut fresh_seed = p.seed.clone();
        fresh_seed.boot_rev = base_boot + 1;
        let q_f = open_clocked(&fresh_dir, p._clock.as_ref().map(TestClock::shared));
        let fx_f = with_fixture(
            &q_f,
            &p.creds.p,
            mode,
            &fresh_seed.speaker,
            &fresh_seed.observer,
            fresh_seed.boot_rev,
        );
        let first_f = fresh_seed
            .execute(&q_f, fx_f.as_ref())
            .expect("fresh disposable baseline execute");
        let ack_read_ms_f = if kind == CmdKind::Acknowledge {
            let nid = fresh_seed.notice_id.as_deref().expect("nid");
            parse_inbox(&q_f.session(&p.creds.p).expect("session").notices)
                .into_iter()
                .find(|n| n.id == nid)
                .and_then(|n| n.read_ms)
        } else {
            None
        };
        let fresh_key = format!("{}-fresh", fresh_seed.key);
        let fresh = fresh_seed.execute_fresh_equivalent(&q_f, fx_f.as_ref(), &fresh_key);
        match kind {
            CmdKind::AcceptText | CmdKind::SettingsStage => {
                let ok = matches!(
                    (&first_f, &fresh),
                    (CmdOutcome::Receipt(a), Ok(CmdOutcome::Receipt(b)))
                        if a.source_id != b.source_id
                );
                att.check(
                    &format!("{label}_fresh_equivalent_independent"),
                    ensure(ok, || format!("first={first_f:?} fresh={fresh:?}")),
                );
            }
            CmdKind::Acknowledge => {
                let after_ms = parse_inbox(&q_f.session(&p.creds.p).expect("session").notices)
                    .into_iter()
                    .find(|n| Some(n.id.as_str()) == fresh_seed.notice_id.as_deref())
                    .and_then(|n| n.read_ms);
                att.check(
                    &format!("{label}_fresh_equivalent_preserves_first_read"),
                    ensure(
                        fresh.is_ok() && after_ms == ack_read_ms_f && ack_read_ms_f.is_some(),
                        || format!("fresh={fresh:?} before={ack_read_ms_f:?} after={after_ms:?}"),
                    ),
                );
            }
            _ => {
                att.check(
                    &format!("{label}_fresh_equivalent_unique"),
                    ensure(fresh == Err(Error::Conflict), || {
                        format!("expected Conflict for duplicate fresh_equivalent, got {fresh:?}")
                    }),
                );
            }
        }
        att.check(
            &format!("{label}_fresh_copy_no_extra_peer_calls"),
            ensure(p.peer.count() == peer_before, || {
                format!(
                    "fresh peer calls grew {} -> {}",
                    peer_before,
                    p.peer.count()
                )
            }),
        );
        drop(fx_f);
        close(q_f);

        // Variant 4: `revoked` (isolated cold copy, replay after read grant revoked).
        note_matrix_cell(att, kind.key_name(), mode, cut, "revoked", true);
        let revoked_dir = att.fresh_dir(&format!("{label}_revoked_copy")).join("d");
        copy_dir_all(&p.dir, &revoked_dir);
        let mut rev_seed = p.seed.clone();
        rev_seed.boot_rev = base_boot + 1;
        let q_r0 = open_clocked(&revoked_dir, p._clock.as_ref().map(TestClock::shared));
        let fx_r0 = with_fixture(
            &q_r0,
            &p.creds.p,
            mode,
            &rev_seed.speaker,
            &rev_seed.observer,
            rev_seed.boot_rev,
        );
        let rev_first = rev_seed
            .execute(&q_r0, fx_r0.as_ref())
            .expect("revoked copy baseline execute");
        drop(fx_r0);
        close(q_r0);

        let revoke_src = rev_seed.revocation_target(&rev_first);
        set_read(&revoked_dir, &p.creds, &revoke_src, false);
        rev_seed.boot_rev += 1;
        let q_r = open_clocked(&revoked_dir, p._clock.as_ref().map(TestClock::shared));
        let fx_r = with_fixture(
            &q_r,
            &p.creds.p,
            mode,
            &rev_seed.speaker,
            &rev_seed.observer,
            rev_seed.boot_rev,
        );
        let rev_res = rev_seed.execute(&q_r, fx_r.as_ref());
        drop(fx_r);
        close(q_r);

        if kind == CmdKind::Acknowledge {
            // Known product defect (src/session.rs:849-855): change_session returns cached
            // Ok(receipt) without checking read permission on the original notice source or
            // the ack receipt source. Record both outcomes here so all 312 matrix cells run;
            // the dedicated `d29_acknowledge_revoked_source_denied_wp06` test enforces Denied.
            let rev_rc_dir = att.fresh_dir(&format!("{label}_revoked_rc_copy")).join("d");
            copy_dir_all(&p.dir, &rev_rc_dir);
            let mut rev_rc_seed = p.seed.clone();
            rev_rc_seed.boot_rev = base_boot + 1;
            let q_rc0 = open_clocked(&rev_rc_dir, p._clock.as_ref().map(TestClock::shared));
            let ack_rc = match rev_rc_seed
                .execute(&q_rc0, None)
                .expect("ack receipt baseline")
            {
                CmdOutcome::Receipt(rc) => rc,
                other => panic!("expected Receipt for Acknowledge, got {other:?}"),
            };
            close(q_rc0);
            set_read(&rev_rc_dir, &p.creds, &ack_rc.source_id, false);
            rev_rc_seed.boot_rev += 1;
            let q_rc = open_clocked(&rev_rc_dir, p._clock.as_ref().map(TestClock::shared));
            let rev_rc_res = rev_rc_seed.execute(&q_rc, None);
            close(q_rc);
            att.note(
                "known_product_defect",
                json!({
                    "command": kind.key_name(),
                    "mode": mode.as_str(),
                    "cut": cut.as_str(),
                    "notice_source_revoked_result": format!("{rev_res:?}"),
                    "ack_receipt_source_revoked_result": format!("{rev_rc_res:?}"),
                    "expected": "Err(Error::Denied)",
                }),
            );
        } else {
            att.check(
                &format!("{label}_revoked_denied"),
                ensure(rev_res == Err(Error::Denied), || format!("got {rev_res:?}")),
            );
        }
    }
}

// ------------------------------------------------------ 3×4 effect runner

#[derive(Clone, Serialize, Deserialize)]
struct EffectSeed {
    kind: EffectKind,
    mode: RunMode,
    token: String,
    speaker: String,
    observer: String,
    owner: SourceId,
    boot_rev: u64,
}

fn effect_sigkill_child(ctx: ChildCtx) {
    let raw = fs::read(seed_path(&ctx.dir)).expect("effect seed");
    let seed: EffectSeed = serde_json::from_slice(&raw).expect("effect seed json");
    let q = open(&ctx.dir);
    let _fx = with_fixture(
        &q,
        &seed.token,
        seed.mode,
        &seed.speaker,
        &seed.observer,
        seed.boot_rev,
    );
    let tv = q.turn(&seed.token, &seed.owner).expect("child turn view");
    let cut = ctx.cut.clone();
    let ctx_cell = std::rc::Rc::new(ctx);
    let at = std::rc::Rc::clone(&ctx_cell);
    probe::observe(move |stage| {
        if stage == cut {
            at.hit_and_park(json!({ "stage": stage }));
        }
    });
    let res = Runtime::new(&q, &seed.token).advance(&tv.step, String::new());
    probe::observe(|_| {});
    eprintln!(
        "effect SIGKILL cut {} for {:?} not reached; result={res:?}",
        ctx_cell.cut, seed.kind
    );
    let _ = q.stop(WAIT);
}

fn count_effect_objects(kind: EffectKind, sess: &crate::main::SessionView) -> usize {
    match kind {
        EffectKind::FirstCommitment => work_items(&sess.work)
            .iter()
            .filter(|it| it.get("kind").and_then(Value::as_str) == Some("commitment"))
            .count(),
        EffectKind::LocalNotice => parse_inbox(&sess.notices).len(),
    }
}

fn prepare_effect(
    att: &Attempt,
    label: &str,
    kind: EffectKind,
    mode: RunMode,
) -> (PathBuf, Credentials, Peer, EffectSeed) {
    let dir = att.fresh_dir(label).join("d");
    let creds = init_domain(&dir);
    let peer = Peer::new();
    let (speaker, observer) = fixture_tokens();
    let q = open(&dir);
    stage_and_activate(
        &q,
        &creds.p,
        "eff-cfg",
        replay_settings(limits(peer.port()), 8, Mode::Strict),
    )
    .expect("activate strict");
    let fx = with_fixture(&q, &creds.p, mode, &speaker, &observer, 1);
    let prompt = match kind {
        EffectKind::FirstCommitment => PROMPT_COMMIT,
        EffectKind::LocalNotice => PROMPT_NOTIFY,
    };
    let rc = accept_for_mode(&q, fx.as_ref(), &creds.p, &speaker, "eff-accept", prompt)
        .expect("accept effect prompt");
    let step0 = q
        .claim_text(&creds.p, "eff-claim", &rc.source_id)
        .expect("claim effect");
    let tv0 = q.turn(&creds.p, &rc.source_id).expect("tv0");
    let basis = source_ref(&tv0.candidate, &rc.source_id);
    let (call_id, tool_name, tool_args) = match kind {
        EffectKind::FirstCommitment => (
            "call_eff_commit",
            "conscious_update",
            commit_args(&basis, COMMIT_DELTA, COMMIT_CRITERION),
        ),
        EffectKind::LocalNotice => (
            "call_eff_notify",
            "master_notify",
            notify_args(&basis, NOTICE_MSG),
        ),
    };
    peer.reply(calls(&[(call_id, tool_name, &tool_args)]));
    assert_eq!(
        Runtime::new(&q, &creds.p).advance(&step0, KEY.into()),
        Ok(Yield::Wait("Approval".into()))
    );
    let parked = q.turn(&creds.p, &rc.source_id).expect("parked effect");
    let binding = parked.pending.clone().expect("binding");
    q.approval_decide(&creds.p, "eff-approve", &parked.step, &binding, true)
        .expect("approve effect");
    let after_dec = q.turn(&creds.p, &rc.source_id).expect("after decide");
    q.turn_resume(&creds.p, "eff-resume", &after_dec.step)
        .expect("resume effect");
    drop(fx);
    close(q);

    let seed = EffectSeed {
        kind,
        mode,
        token: creds.p.clone(),
        speaker,
        observer,
        owner: rc.source_id,
        boot_rev: 2,
    };
    (dir, creds, peer, seed)
}

fn run_effect_matrix(att: &Attempt, test_name: &str, kind: EffectKind, mode: RunMode) {
    let libtest = libtest_name(module_path!(), test_name);
    for cut in Cut::ALL {
        let label = format!("{:?}_{}_{}", kind, mode.as_str(), cut.as_str());
        let (dir, creds, peer, mut seed) = prepare_effect(att, &label, kind, mode);
        let calls_before_cut = peer.count();

        if let Some(local_stage) = cut.local_probe() {
            write_secret(&seed_path(&dir), &serde_json::to_vec(&seed).expect("seed"));
            let rep = run_child_and_kill(att, &libtest, local_stage, &dir);
            let _ = fs::remove_file(seed_path(&dir));
            att.check(
                &format!("{label}_sigkill"),
                ensure(
                    rep.signal == Some(9)
                        && rep.witness["detail"]["stage"].as_str() == Some(local_stage),
                    || format!("unexpected witness: {}", rep.witness),
                ),
            );
        } else {
            let q = open(&dir);
            let tv = q.turn(&creds.p, &seed.owner).expect("turn");
            let end = complete_effect_turn(
                &q,
                &creds.p,
                &peer,
                tv.step,
                kind,
                "本地效果已提交。",
                "eff-after",
            );
            assert!(matches!(end, TurnEnd::Output(_)), "got {end:?}");
            close(q);
        }

        // Cold pre-replay snapshot is now closed at `dir`.
        let effect_cmd = match kind {
            EffectKind::FirstCommitment => "d26-first-commitment",
            EffectKind::LocalNotice => "d27-local-notice",
        };
        let expected_call_id = match kind {
            EffectKind::FirstCommitment => "call_eff_commit",
            EffectKind::LocalNotice => "call_eff_notify",
        };
        let base_boot = seed.boot_rev;

        // Cold reopen check on an isolated copy (verify pre-recovery state & real host effect key).
        let same_dir = att.fresh_dir(&format!("{label}_same_copy")).join("d");
        copy_dir_all(&dir, &same_dir);
        let q = open(&same_dir);
        let fx = with_fixture(
            &q,
            &creds.p,
            mode,
            &seed.speaker,
            &seed.observer,
            base_boot + 1,
        );
        let tv_pre = q.turn(&creds.p, &seed.owner).expect("cold turn view");
        let effect_key = tv_pre
            .reads
            .iter()
            .find(|r| r.call_id == expected_call_id)
            .expect("host effect ReadEvidence")
            .command_id
            .clone();
        att.check(
            &format!("{label}_effect_key_format"),
            ensure(effect_key.starts_with("tool/"), || {
                format!("unexpected effect_key: {effect_key}")
            }),
        );
        att.note(
            "effect_command_key",
            json!({
                "command": effect_cmd,
                "mode": mode.as_str(),
                "cut": cut.as_str(),
                "call_id": expected_call_id,
                "effect_key": effect_key,
            }),
        );
        let sess_cold = q.session(&creds.p).expect("cold session");
        let cold_count = count_effect_objects(kind, &sess_cold);
        let want_cold = usize::from(cut.committed_at_reopen());
        att.check(
            &format!("{label}_cold_effect_count"),
            ensure(
                cold_count == want_cold && sess_cold.consumed == want_cold as u64,
                || {
                    format!(
                        "cold_count={cold_count} consumed={} want={want_cold}",
                        sess_cold.consumed
                    )
                },
            ),
        );
        drop(fx);
        close(q);

        // Pre-replay authorized receipt check on the closed cold snapshot.
        let store_pre = Store::open(&dir).expect("cold pre Store::open");
        let h_pre = store_pre.authenticate(&creds.p).expect("cold pre auth");
        let pre_rc = h_pre.receipt(&effect_key).expect("cold pre effect receipt");
        drop(store_pre);
        att.check(
            &format!("{label}_pre_effect_receipt_matches_cut"),
            ensure(pre_rc.is_some() == cut.committed_at_reopen(), || {
                format!(
                    "pre_rc={}, want {}",
                    pre_rc.is_some(),
                    cut.committed_at_reopen()
                )
            }),
        );

        // Variant 1: `same` recovery completes with exact committed receipt and 1 debit.
        note_matrix_cell(att, effect_cmd, mode, cut, "same", true);
        let q = open(&same_dir);
        let fx = with_fixture(
            &q,
            &creds.p,
            mode,
            &seed.speaker,
            &seed.observer,
            base_boot + 1,
        );
        if !matches!(cut, Cut::AfterReceipt) {
            let tv_cold = q.turn(&creds.p, &seed.owner).expect("cold turn");
            let end = complete_effect_turn(
                &q,
                &creds.p,
                &peer,
                tv_cold.step,
                kind,
                "恢复完成，仅提交一次。",
                "eff-rec",
            );
            att.check(
                &format!("{label}_same_recovery_output"),
                ensure(matches!(end, TurnEnd::Output(_)), || format!("{end:?}")),
            );
            att.check(
                &format!("{label}_same_no_extra_resend"),
                ensure(peer.count() == calls_before_cut + 1, || {
                    format!("peer count {} != {}", peer.count(), calls_before_cut + 1)
                }),
            );
        }
        let sess_done = q.session(&creds.p).expect("done session");
        att.check(
            &format!("{label}_single_committed_effect"),
            ensure(
                count_effect_objects(kind, &sess_done) == 1 && sess_done.consumed == 1,
                || {
                    format!(
                        "count={} consumed={}",
                        count_effect_objects(kind, &sess_done),
                        sess_done.consumed
                    )
                },
            ),
        );
        let calls_after_same = peer.count();
        att.check(
            &format!("{label}_same_peer_count"),
            ensure(calls_after_same == calls_before_cut + 1, || {
                format!(
                    "calls_after_same={calls_after_same} != {}",
                    calls_before_cut + 1
                )
            }),
        );
        drop(fx);
        close(q);

        // Authorized receipt check on `same_dir` after recovery / AfterReceipt.
        let store_same = Store::open(&same_dir).expect("cold same Store::open");
        let h_same = store_same.authenticate(&creds.p).expect("cold same auth");
        let same_rc = h_same
            .receipt(&effect_key)
            .expect("same effect receipt")
            .expect("same effect receipt present");
        drop(store_same);
        att.check(
            &format!("{label}_same_effect_receipt_key"),
            ensure(same_rc.command_id == effect_key, || {
                format!("same_rc.command_id={} != {effect_key}", same_rc.command_id)
            }),
        );
        if cut.committed_at_reopen() {
            att.check(
                &format!("{label}_same_effect_receipt_preserved"),
                ensure(pre_rc.as_ref() == Some(&same_rc), || {
                    format!("pre_rc={pre_rc:?} != same_rc={same_rc:?}")
                }),
            );
        }

        // Variant 2: `changed` — first test same committed host `effect_key` with changed intent
        // at the reachable public `record_batch` boundary (`accept_text`), on its own copy.
        note_matrix_cell(att, effect_cmd, mode, cut, "changed", true);
        let changed_key_dir = att
            .fresh_dir(&format!("{label}_changed_key_copy"))
            .join("d");
        copy_dir_all(&dir, &changed_key_dir);
        let q_ck = open(&changed_key_dir);
        let same_key_changed = q_ck.accept_text(&creds.p, &effect_key, "改写后的不同输入");
        close(q_ck);
        if cut.committed_at_reopen() {
            att.check(
                &format!("{label}_same_effect_key_changed_conflict"),
                ensure(same_key_changed == Err(Error::Conflict), || {
                    format!("expected Conflict on bound effect_key, got {same_key_changed:?}")
                }),
            );
        } else {
            att.check(
                &format!("{label}_same_effect_key_before_commit_unbound_ok"),
                ensure(same_key_changed.is_ok(), || {
                    format!(
                        "expected Ok on unbound before_commit effect_key, got {same_key_changed:?}"
                    )
                }),
            );
        }
        att.note(
            "same_key_changed_intent_boundary",
            json!({
                "command": effect_cmd,
                "effect_key": effect_key,
                "reason": "Op::Effect and Queue::write_turn are pub(crate) and bound to the immutable Saved wire response; altered tool args cannot be re-submitted via a public API under effect_key. Same-key-different-intent conflict is verified via public Queue::accept_text(&effect_key, ...).",
            }),
        );

        // Separately verify semantic changed-intent turn (distinct turn / call_id) on `changed_dir`.
        let changed_dir = att.fresh_dir(&format!("{label}_changed_copy")).join("d");
        copy_dir_all(&dir, &changed_dir);
        let q_c = open(&changed_dir);
        let fx_c = with_fixture(
            &q_c,
            &creds.p,
            mode,
            &seed.speaker,
            &seed.observer,
            base_boot + 1,
        );
        if !matches!(cut, Cut::AfterReceipt) {
            let tv_cc = q_c.turn(&creds.p, &seed.owner).expect("changed cold turn");
            let end_cc = complete_effect_turn(
                &q_c,
                &creds.p,
                &peer,
                tv_cc.step,
                kind,
                "恢复完成，仅提交一次。",
                "eff-c-rec",
            );
            assert!(matches!(end_cc, TurnEnd::Output(_)), "got {end_cc:?}");
        }
        let rc_c = accept_for_mode(
            &q_c,
            fx_c.as_ref(),
            &creds.p,
            &seed.speaker,
            "eff-changed-accept",
            match kind {
                EffectKind::FirstCommitment => PROMPT_COMMIT,
                EffectKind::LocalNotice => PROMPT_NOTIFY,
            },
        )
        .expect("accept changed");
        let step_c = q_c
            .claim_text(&creds.p, "eff-changed-claim", &rc_c.source_id)
            .expect("claim changed");
        let tv_c = q_c.turn(&creds.p, &rc_c.source_id).expect("tv changed");
        let basis_c = source_ref(&tv_c.candidate, &rc_c.source_id);
        let (c_id, c_tool, c_args) = match kind {
            EffectKind::FirstCommitment => (
                "call_eff_commit_c",
                "conscious_update",
                commit_args(&basis_c, "修改后的不同承诺", COMMIT_CRITERION),
            ),
            EffectKind::LocalNotice => (
                "call_eff_notify_c",
                "master_notify",
                notify_args(&basis_c, "修改后的不同提醒"),
            ),
        };
        peer.reply(calls(&[(c_id, c_tool, &c_args)]));
        let y_c = Runtime::new(&q_c, &creds.p)
            .advance(&step_c, KEY.into())
            .expect("advance changed");
        match kind {
            EffectKind::LocalNotice => {
                let tv_c_end = q_c.turn(&creds.p, &rc_c.source_id).expect("tv c end");
                let err_json = tv_c_end
                    .reads
                    .iter()
                    .find(|r| r.call_id == c_id)
                    .and_then(|r| r.result.as_ref())
                    .and_then(|r| serde_json::from_str::<Value>(&r.content).ok())
                    .and_then(|v| v["error"].as_str().map(str::to_owned));
                att.check(
                    &format!("{label}_semantic_changed_conflict"),
                    ensure(err_json.as_deref() == Some("Conflict"), || {
                        format!("got y_c={y_c:?} err={err_json:?}")
                    }),
                );
            }
            EffectKind::FirstCommitment => {
                // Distinct commitment terms must NOT auto-commit without fresh approval.
                att.check(
                    &format!("{label}_semantic_changed_requires_approval"),
                    ensure(y_c == Yield::Wait("Approval".into()), || {
                        format!("got {y_c:?}")
                    }),
                );
            }
        }
        let sess_after_c = q_c.session(&creds.p).expect("session after changed");
        att.check(
            &format!("{label}_semantic_changed_no_extra_effect"),
            ensure(
                count_effect_objects(kind, &sess_after_c) == 1 && sess_after_c.consumed == 1,
                || {
                    format!(
                        "changed mutated effects: count={} consumed={}",
                        count_effect_objects(kind, &sess_after_c),
                        sess_after_c.consumed
                    )
                },
            ),
        );
        drop(fx_c);
        close(q_c);

        // Variant 3: `fresh_equivalent` on an isolated cold copy from closed pre-replay snapshot.
        note_matrix_cell(att, effect_cmd, mode, cut, "fresh_equivalent", true);
        let fresh_dir = att.fresh_dir(&format!("{label}_fresh_copy")).join("d");
        copy_dir_all(&dir, &fresh_dir);
        let q_f = open(&fresh_dir);
        let fx_f = with_fixture(
            &q_f,
            &creds.p,
            mode,
            &seed.speaker,
            &seed.observer,
            base_boot + 1,
        );
        if !matches!(cut, Cut::AfterReceipt) {
            let tv_fc = q_f.turn(&creds.p, &seed.owner).expect("fresh cold turn");
            let end_fc = complete_effect_turn(
                &q_f,
                &creds.p,
                &peer,
                tv_fc.step,
                kind,
                "恢复完成，仅提交一次。",
                "eff-f-rec",
            );
            att.check(
                &format!("{label}_fresh_copy_baseline_output"),
                ensure(matches!(end_fc, TurnEnd::Output(_)), || {
                    format!("{end_fc:?}")
                }),
            );
        }
        let rc_f = accept_for_mode(
            &q_f,
            fx_f.as_ref(),
            &creds.p,
            &seed.speaker,
            "eff-fresh-accept",
            match kind {
                EffectKind::FirstCommitment => PROMPT_COMMIT,
                EffectKind::LocalNotice => PROMPT_NOTIFY,
            },
        )
        .expect("accept fresh_equivalent");
        let step_f = q_f
            .claim_text(&creds.p, "eff-fresh-claim", &rc_f.source_id)
            .expect("claim fresh");
        let tv_f = q_f.turn(&creds.p, &rc_f.source_id).expect("tv fresh");
        let basis_f = source_ref(&tv_f.candidate, &rc_f.source_id);
        let (f_id, f_tool, f_args) = match kind {
            EffectKind::FirstCommitment => (
                "call_eff_commit_f",
                "conscious_update",
                commit_args(&basis_f, COMMIT_DELTA, COMMIT_CRITERION),
            ),
            EffectKind::LocalNotice => (
                "call_eff_notify_f",
                "master_notify",
                notify_args(&basis_f, NOTICE_MSG),
            ),
        };
        peer.reply(calls(&[(f_id, f_tool, &f_args)]));
        match kind {
            EffectKind::LocalNotice => {
                peer.reply(answer("等效重复不新增副作用。"));
                let run_f = drive_turn(&q_f, &creds.p, step_f, KEY, 6, None, "eff-fresh", None);
                att.check(
                    &format!("{label}_fresh_equivalent_output"),
                    ensure(matches!(run_f.end, TurnEnd::Output(_)), || {
                        format!("got {:?}", run_f.end)
                    }),
                );
            }
            EffectKind::FirstCommitment => {
                // In Mode::Strict, do not enqueue an unconsumed answer() before checking
                // whether a fresh equivalent commitment parks at Approval or returns Conflict.
                let y_f = Runtime::new(&q_f, &creds.p)
                    .advance(&step_f, KEY.into())
                    .expect("advance fresh_equivalent commitment");
                let tv_f_end = q_f.turn(&creds.p, &rc_f.source_id).expect("tv f end");
                let err_json = tv_f_end
                    .reads
                    .iter()
                    .find(|r| r.call_id == f_id)
                    .and_then(|r| r.result.as_ref())
                    .and_then(|r| serde_json::from_str::<Value>(&r.content).ok())
                    .and_then(|v| v["error"].as_str().map(str::to_owned));
                let ok = matches!(&y_f, Yield::Wait(r) if r == "Approval")
                    || err_json.as_deref() == Some("Conflict")
                    || matches!(&y_f, Yield::Next(_));
                att.check(
                    &format!("{label}_fresh_equivalent_handled_without_autocommit"),
                    ensure(ok, || format!("got y_f={y_f:?} err={err_json:?}")),
                );
            }
        }
        att.check(
            &format!("{label}_fresh_equivalent_no_stale_peer_replies"),
            ensure(peer.pending() == 0, || {
                format!(
                    "fresh_equivalent left {} stale peer replies",
                    peer.pending()
                )
            }),
        );
        let sess_after_f = q_f.session(&creds.p).expect("session after fresh");
        att.check(
            &format!("{label}_fresh_equivalent_no_duplicate_effect"),
            ensure(
                count_effect_objects(kind, &sess_after_f) == 1 && sess_after_f.consumed == 1,
                || {
                    format!(
                        "fresh {kind:?} count={} consumed={}",
                        count_effect_objects(kind, &sess_after_f),
                        sess_after_f.consumed
                    )
                },
            ),
        );
        peer.clear();
        drop(fx_f);
        close(q_f);

        // Variant 4: `revoked` on an isolated cold copy (revoke read on original source -> Denied, zero disclosure).
        note_matrix_cell(att, effect_cmd, mode, cut, "revoked", true);
        let rev_dir = att.fresh_dir(&format!("{label}_revoked_copy")).join("d");
        copy_dir_all(&dir, &rev_dir);
        let q_r0 = open(&rev_dir);
        if !matches!(cut, Cut::AfterReceipt) {
            let tv_rc = q_r0.turn(&creds.p, &seed.owner).expect("revoked cold turn");
            let end_rc = complete_effect_turn(
                &q_r0,
                &creds.p,
                &peer,
                tv_rc.step,
                kind,
                "恢复完成，仅提交一次。",
                "eff-r-rec",
            );
            assert!(matches!(end_rc, TurnEnd::Output(_)), "got {end_rc:?}");
        }
        close(q_r0);
        set_read(&rev_dir, &creds, &seed.owner, false);

        // Prove original host `effect_key` receipt cannot be disclosed after revocation.
        let store_rev = Store::open(&rev_dir).expect("cold revoked Store::open");
        let h_rev = store_rev.authenticate(&creds.p).expect("cold revoked auth");
        let rev_rc = h_rev.receipt(&effect_key);
        drop(store_rev);
        att.check(
            &format!("{label}_revoked_effect_receipt_denied"),
            ensure(rev_rc == Err(Error::Denied), || {
                format!("revoked effect receipt returned {rev_rc:?}")
            }),
        );

        seed.boot_rev = base_boot + 2;
        let q = open(&rev_dir);
        let sess_rev = q.session(&creds.p).expect("revoked session");
        att.check(
            &format!("{label}_revoked_turn_denied"),
            ensure(q.turn(&creds.p, &seed.owner) == Err(Error::Denied), || {
                "turn visible".into()
            }),
        );
        att.check(
            &format!("{label}_revoked_no_disclosure"),
            ensure(count_effect_objects(kind, &sess_rev) == 0, || {
                format!(
                    "revoked session leaked {} objects",
                    count_effect_objects(kind, &sess_rev)
                )
            }),
        );
        if kind == EffectKind::LocalNotice {
            let (page, _) = q
                .notice_page(&creds.p, &NoticeFilter::default(), 16, None)
                .expect("notice_page revoked");
            att.check(
                &format!("{label}_revoked_notice_page_empty"),
                ensure(page.total == 0 && page.notices.is_empty(), || {
                    format!("revoked notice_page leaked {}", page.total)
                }),
            );
        }
        close(q);
    }
}

// ------------------------------------------------------------------ macros

macro_rules! cmd_replay_test {
    ($fn_name:ident, $kind:expr, $mode:expr) => {
        #[test]
        fn $fn_name() {
            const N: &str = stringify!($fn_name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return cmd_sigkill_child(ctx);
            }
            bounded(N, || {
                let att = Attempt::new(
                    N,
                    Meta {
                        path: "wp06_replay_matrix",
                        variant: N,
                        family_row: $kind.row_label(),
                        profile: $mode.as_str(),
                    },
                );
                att.guard(|| run_cmd_matrix(&att, N, $kind, $mode));
            });
        }
    };
}

macro_rules! effect_replay_test {
    ($fn_name:ident, $kind:expr, $mode:expr) => {
        #[test]
        fn $fn_name() {
            const N: &str = stringify!($fn_name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return effect_sigkill_child(ctx);
            }
            bounded(N, || {
                let att = Attempt::new(
                    N,
                    Meta {
                        path: "wp06_replay_matrix",
                        variant: N,
                        family_row: $kind.row_label(),
                        profile: $mode.as_str(),
                    },
                );
                att.guard(|| run_effect_matrix(&att, N, $kind, $mode));
            });
        }
    };
}

// d18 accept_text
cmd_replay_test!(
    d18_accept_text_replay_3x4_c_normal_wp06,
    CmdKind::AcceptText,
    RunMode::Normal
);
cmd_replay_test!(
    d18_accept_text_replay_3x4_c_fixture_wp06,
    CmdKind::AcceptText,
    RunMode::Fixture
);

// d19 settings_stage
cmd_replay_test!(
    d19_settings_stage_replay_3x4_c_normal_wp06,
    CmdKind::SettingsStage,
    RunMode::Normal
);
cmd_replay_test!(
    d19_settings_stage_replay_3x4_c_fixture_wp06,
    CmdKind::SettingsStage,
    RunMode::Fixture
);

// d20 settings_activate
cmd_replay_test!(
    d20_settings_activate_replay_3x4_c_normal_wp06,
    CmdKind::SettingsActivate,
    RunMode::Normal
);
cmd_replay_test!(
    d20_settings_activate_replay_3x4_c_fixture_wp06,
    CmdKind::SettingsActivate,
    RunMode::Fixture
);

// d21 grant_quota
cmd_replay_test!(
    d21_grant_quota_replay_3x4_c_normal_wp06,
    CmdKind::GrantQuota,
    RunMode::Normal
);
cmd_replay_test!(
    d21_grant_quota_replay_3x4_c_fixture_wp06,
    CmdKind::GrantQuota,
    RunMode::Fixture
);

// d22 renew_turn
cmd_replay_test!(
    d22_renew_turn_replay_3x4_c_normal_wp06,
    CmdKind::RenewTurn,
    RunMode::Normal
);
cmd_replay_test!(
    d22_renew_turn_replay_3x4_c_fixture_wp06,
    CmdKind::RenewTurn,
    RunMode::Fixture
);

// d23 input_review
cmd_replay_test!(
    d23_input_review_replay_3x4_c_normal_wp06,
    CmdKind::InputReview,
    RunMode::Normal
);
cmd_replay_test!(
    d23_input_review_replay_3x4_c_fixture_wp06,
    CmdKind::InputReview,
    RunMode::Fixture
);

// d24 turn_replan_at
cmd_replay_test!(
    d24_turn_replan_replay_3x4_c_normal_wp06,
    CmdKind::TurnReplanAt,
    RunMode::Normal
);
cmd_replay_test!(
    d24_turn_replan_replay_3x4_c_fixture_wp06,
    CmdKind::TurnReplanAt,
    RunMode::Fixture
);

// d25 turn_end_with_reason
cmd_replay_test!(
    d25_turn_end_replay_3x4_c_normal_wp06,
    CmdKind::TurnEndWithReason,
    RunMode::Normal
);
cmd_replay_test!(
    d25_turn_end_replay_3x4_c_fixture_wp06,
    CmdKind::TurnEndWithReason,
    RunMode::Fixture
);

// d26 first_commitment (conscious_update inside Runtime::advance)
effect_replay_test!(
    d26_first_commitment_replay_3x4_c_normal_wp06,
    EffectKind::FirstCommitment,
    RunMode::Normal
);
effect_replay_test!(
    d26_first_commitment_replay_3x4_c_fixture_wp06,
    EffectKind::FirstCommitment,
    RunMode::Fixture
);

// d27 local_notice (master_notify inside Runtime::advance)
effect_replay_test!(
    d27_local_notice_replay_3x4_c_normal_wp06,
    EffectKind::LocalNotice,
    RunMode::Normal
);
effect_replay_test!(
    d27_local_notice_replay_3x4_c_fixture_wp06,
    EffectKind::LocalNotice,
    RunMode::Fixture
);

// d28 approval_decide
cmd_replay_test!(
    d28_approval_decide_replay_3x4_c_normal_wp06,
    CmdKind::ApprovalDecide,
    RunMode::Normal
);
cmd_replay_test!(
    d28_approval_decide_replay_3x4_c_fixture_wp06,
    CmdKind::ApprovalDecide,
    RunMode::Fixture
);

// d29 acknowledge
cmd_replay_test!(
    d29_acknowledge_replay_3x4_c_normal_wp06,
    CmdKind::Acknowledge,
    RunMode::Normal
);
cmd_replay_test!(
    d29_acknowledge_replay_3x4_c_fixture_wp06,
    CmdKind::Acknowledge,
    RunMode::Fixture
);

// d30 reply_turn
cmd_replay_test!(
    d30_reply_turn_replay_3x4_c_normal_wp06,
    CmdKind::ReplyTurn,
    RunMode::Normal
);
cmd_replay_test!(
    d30_reply_turn_replay_3x4_c_fixture_wp06,
    CmdKind::ReplyTurn,
    RunMode::Fixture
);

// Dedicated regression test for known product defect (src/session.rs:849-855):
// `change_session` returns a cached `Ok(receipt)` on `acknowledge` replay without
// checking read permission on either the original notice source or the original
// ack receipt source. Kept separate so all 312 cells of the d18-d30 3x4 matrix run.
#[test]
fn d29_acknowledge_revoked_source_denied_wp06() {
    const N: &str = "d29_acknowledge_revoked_source_denied_wp06";
    bounded(N, || {
        let att = Attempt::new(
            N,
            Meta {
                path: "wp06_replay_matrix",
                variant: N,
                family_row: "d29 §5.10 acknowledge revoked defect",
                profile: "normal",
            },
        );
        att.guard(|| {
            let p = prepare_command(
                &att,
                "d29_defect_base",
                CmdKind::Acknowledge,
                RunMode::Normal,
            );
            let nid = p.seed.notice_id.as_deref().expect("notice id");
            let notice_src = p.seed.target_source.clone().expect("notice source");

            let q0 = open(&p.dir);
            let ack_rc = q0
                .acknowledge(&p.creds.p, &p.seed.key, nid)
                .expect("initial acknowledge");
            close(q0);

            // Case A: revoke original notice source -> must deny replay.
            let dir_notice = att.fresh_dir("d29_defect_notice_revoked").join("d");
            copy_dir_all(&p.dir, &dir_notice);
            set_read(&dir_notice, &p.creds, &notice_src, false);
            let q_n = open(&dir_notice);
            let res_notice = q_n.acknowledge(&p.creds.p, &p.seed.key, nid);
            close(q_n);

            // Case B: independently revoke original ack receipt source -> must deny replay.
            let dir_rc = att.fresh_dir("d29_defect_receipt_revoked").join("d");
            copy_dir_all(&p.dir, &dir_rc);
            set_read(&dir_rc, &p.creds, &ack_rc.source_id, false);
            let q_r = open(&dir_rc);
            let res_rc = q_r.acknowledge(&p.creds.p, &p.seed.key, nid);
            close(q_r);

            att.check(
                "d29_ack_revoked_notice_source_denied",
                ensure(res_notice == Err(Error::Denied), || {
                    format!("notice source revoked returned {res_notice:?}")
                }),
            );
            att.check(
                "d29_ack_revoked_receipt_source_denied",
                ensure(res_rc == Err(Error::Denied), || {
                    format!("ack receipt source revoked returned {res_rc:?}")
                }),
            );
        });
    });
}
