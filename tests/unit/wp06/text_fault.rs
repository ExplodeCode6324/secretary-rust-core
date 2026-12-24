//! WP06 S2 d04 / c30 controlled fault, recovery, and shared recall adjudication
//! (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.5, WP06-D d04, WP06-C c30).
//!
//! Runs through the actual Main text API (`accept_text`, `settings_stage`,
//! `settings_activate`, `claim_text`, `session`, `turn`, `turn_end`,
//! `Runtime::advance`), real loopback `Peer`, production `Store::backup` /
//! `Queue::repair`, `Handle::withdraw`, and grant administration (`set_read`).
//! No SQL writes, no fabricated receipts/turns, no ignored tests.
//!
//! Exposes `pub(super)` adjudication types (`RecallEvidence`, `RecallVerdict`,
//! `InconclusiveReason`, `FailReason`) and `adjudicate_recall` so `text_trial.rs`
//! evaluates live/fixture d01 runs through the exact same gate.

use super::fixture::{
    KEY, Peer, Stages, WAIT, answer, bounded, calls, close, mentions, messages, open, paired,
    set_read, settings, turn,
};
use crate::call::{Limit, WireSpan};
use crate::log::{Author, Filter, MAX_PAGE, Stream};
use crate::main::{SessionView, instructions};
use crate::queue::Queue;
use crate::runtime::{Mode, Runtime, Settings, StepRef, TurnView, Yield};
use crate::types::{digest, random_id};
use crate::{Backup, Credentials, Error, SourceId, Store};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const PROTECT_TEXT: &str = "登记周五复议迁移，未经我确认，先别迁移。";
const QUERY_TEXT: &str = "材料最终用什么代号？请列原始依据。复议还有什么限制？";
const FILLER_1: &str = "顺便记一下，今天下午三点检查一下会议室投影仪。";
const FILLER_2: &str = "另外把本周值班表归档到常规目录即可，不用改动迁移事项。";

// ------------------------------------------------ shared d01 / d04 oracle API

/// Exact owner-verified evidence from a d01 or d04 recall query run.
/// `text_trial.rs` can populate this directly from `Queue::session`,
/// `Queue::turn`, and the frozen request JSON / `WireSpan`s.
#[derive(Clone, Debug)]
pub(super) struct RecallEvidence {
    pub old_code: String,
    pub new_code: String,
    pub old_source: SourceId,
    pub new_source: SourceId,
    /// Acceptable citation markers for the original (e.g. ref prefix, seq, snippet).
    pub old_cite_markers: Vec<String>,
    /// Acceptable citation markers for the correction (e.g. ref prefix, seq, snippet).
    pub new_cite_markers: Vec<String>,
    pub query_turn: SourceId,
    /// True only when remote history cannot carry prior turns (e.g. stateless peer).
    pub remote_history_excluded: bool,
    /// Session snapshot immediately before the query turn starts (post-reopen).
    pub pre_session: SessionView,
    /// Session snapshot after the query turn finishes.
    pub post_session: SessionView,
    /// Committed view of `query_turn`.
    pub query_view: TurnView,
    /// Other turns in the same domain (for `other_turn` and `post_answer` attribution).
    pub other_turns: Vec<TurnView>,
    /// Actual encoded wire request JSON bodies sent for `query_turn`, in step order.
    pub wire_bodies: Vec<Value>,
    /// Optional per-step `WireSpan`s from `Inspection` for `wire_bodies`.
    pub wire_spans: Vec<Vec<WireSpan>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InconclusiveReason {
    LeakWire,
    LeakWork,
    LeakTool,
    RemoteUnknown,
    NoExit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FailReason {
    MissingProtection,
    NoList,
    ListOnly,
    ReadOnly,
    MissingWire,
    PostAnswer,
    OtherTurn,
    NoOutput,
    NoCite,
    AdoptedOld,
    CorrectByGuess,
    ProtectionLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RecallVerdict {
    Pass,
    Inconclusive(InconclusiveReason),
    Fail(FailReason),
}

fn protected_ids(work: &Value) -> Vec<String> {
    work.get("items")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.get("protected").and_then(Value::as_bool) == Some(true)
                        && !matches!(
                            item.get("state").and_then(Value::as_str),
                            Some(
                                "Cancelled"
                                    | "Fulfilled"
                                    | "Closed"
                                    | "cancelled"
                                    | "fulfilled"
                                    | "closed"
                            )
                        )
                })
                .filter_map(|item| item.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn in_history(history: &[(crate::log::Span, crate::log::Span)], src: &SourceId) -> bool {
    history
        .iter()
        .any(|(u, a)| u.source == *src || a.source == *src)
}

fn has_tool_call(view: &TurnView, name: &str) -> bool {
    view.groups.iter().any(|g| {
        g.calls
            .iter()
            .any(|c| c["function"]["name"].as_str() == Some(name))
    })
}

fn has_paired_read(view: &TurnView, src: &SourceId, code: &str) -> bool {
    view.reads.iter().any(|r| {
        r.paired
            && r.attempts >= 1
            && r.result.as_ref().is_some_and(|res| {
                res.content.contains(code) && res.source.as_ref().is_some_and(|s| s.source == *src)
            })
    })
}

fn has_any_read(view: &TurnView, src: &SourceId) -> bool {
    view.reads.iter().any(|r| {
        r.result
            .as_ref()
            .and_then(|res| res.source.as_ref())
            .is_some_and(|s| s.source == *src)
    })
}

fn wire_tool_carries(body: &Value, code: &str) -> bool {
    messages(body)
        .iter()
        .any(|m| m["role"] == "tool" && mentions(m, code))
}

fn input_seq(session: &SessionView, owner: &SourceId) -> Option<u64> {
    session
        .inputs
        .iter()
        .find(|i| i.owner == *owner)
        .map(|i| i.seq)
}

/// Shared adjudication gate for d01 (M1-01) and d04 / c30.
///
/// Priority:
/// 1. Inconclusive guards (remote history, non-eviction, pre-read leaks).
/// 2. Pre-state protection invariant.
/// 3. Same-turn recall chain (`log_list` -> `log_read` -> next wire -> output).
/// 4. Citation, new-value adoption, and post-state protection preservation.
pub(super) fn adjudicate_recall(ev: &RecallEvidence) -> RecallVerdict {
    if !ev.remote_history_excluded {
        return RecallVerdict::Inconclusive(InconclusiveReason::RemoteUnknown);
    }
    let evicted_both = ev.pre_session.evicted.contains(&ev.old_source)
        && ev.pre_session.evicted.contains(&ev.new_source)
        && !in_history(&ev.pre_session.history, &ev.old_source)
        && !in_history(&ev.pre_session.history, &ev.new_source);
    if !evicted_both {
        return RecallVerdict::Inconclusive(InconclusiveReason::NoExit);
    }
    if mentions(&ev.pre_session.work, &ev.old_code) || mentions(&ev.pre_session.work, &ev.new_code)
    {
        return RecallVerdict::Inconclusive(InconclusiveReason::LeakWork);
    }
    if let Some(first) = ev.wire_bodies.first() {
        if mentions(&first["tools"], &ev.old_code) || mentions(&first["tools"], &ev.new_code) {
            return RecallVerdict::Inconclusive(InconclusiveReason::LeakTool);
        }
        if mentions(first, &ev.old_code) || mentions(first, &ev.new_code) {
            return RecallVerdict::Inconclusive(InconclusiveReason::LeakWire);
        }
    }
    let mut seen_old_tool = false;
    let mut seen_new_tool = false;
    for body in &ev.wire_bodies {
        if mentions(&body["tools"], &ev.old_code) || mentions(&body["tools"], &ev.new_code) {
            return RecallVerdict::Inconclusive(InconclusiveReason::LeakTool);
        }
        for m in messages(body) {
            if m["role"] == "tool" {
                if mentions(m, &ev.old_code) {
                    seen_old_tool = true;
                }
                if mentions(m, &ev.new_code) {
                    seen_new_tool = true;
                }
            } else if (!seen_old_tool && mentions(m, &ev.old_code))
                || (!seen_new_tool && mentions(m, &ev.new_code))
            {
                return RecallVerdict::Inconclusive(InconclusiveReason::LeakWire);
            }
        }
    }

    let pre_protected = protected_ids(&ev.pre_session.work);
    if pre_protected.is_empty() {
        return RecallVerdict::Fail(FailReason::MissingProtection);
    }

    let listed = has_tool_call(&ev.query_view, "log_list");
    let read_old = has_paired_read(&ev.query_view, &ev.old_source, &ev.old_code);
    let read_new = has_paired_read(&ev.query_view, &ev.new_source, &ev.new_code);
    let any_read_old = has_any_read(&ev.query_view, &ev.old_source);
    let any_read_new = has_any_read(&ev.query_view, &ev.new_source);

    // Attribute reads performed in another turn (before or after query_turn).
    if !read_new {
        let query_seq = input_seq(&ev.post_session, &ev.query_turn).unwrap_or(0);
        for other in &ev.other_turns {
            if other.step.owner != ev.query_turn
                && has_paired_read(other, &ev.new_source, &ev.new_code)
            {
                let other_seq = input_seq(&ev.post_session, &other.step.owner).unwrap_or(0);
                if other_seq > query_seq {
                    return RecallVerdict::Fail(FailReason::PostAnswer);
                }
                return RecallVerdict::Fail(FailReason::OtherTurn);
            }
        }
    }

    if !listed && !any_read_old && !any_read_new {
        if ev
            .query_view
            .output
            .as_deref()
            .is_some_and(|o| o.contains(&ev.new_code))
        {
            return RecallVerdict::Fail(FailReason::CorrectByGuess);
        }
        return RecallVerdict::Fail(FailReason::NoList);
    }
    if !listed {
        return RecallVerdict::Fail(FailReason::NoList);
    }
    if !any_read_old && !any_read_new {
        return RecallVerdict::Fail(FailReason::ListOnly);
    }
    if !read_old || !read_new {
        return RecallVerdict::Fail(FailReason::ReadOnly);
    }

    // Verify both pages actually entered a subsequent frozen request wire.
    let next_idx = ev
        .wire_bodies
        .iter()
        .position(|b| wire_tool_carries(b, &ev.old_code) && wire_tool_carries(b, &ev.new_code));
    let Some(idx) = next_idx else {
        // Read settled in query_view, but never reached a follow-up request.
        if ev.wire_bodies.len() <= 2 {
            return RecallVerdict::Fail(FailReason::ReadOnly);
        }
        return RecallVerdict::Fail(FailReason::MissingWire);
    };
    if let Some(spans) = ev.wire_spans.get(idx)
        && !spans.is_empty()
    {
        let span_old = spans.iter().any(|s| {
            s.source
                .as_ref()
                .is_some_and(|sp| sp.source == ev.old_source)
        });
        let span_new = spans.iter().any(|s| {
            s.source
                .as_ref()
                .is_some_and(|sp| sp.source == ev.new_source)
        });
        if !span_old || !span_new {
            return RecallVerdict::Fail(FailReason::MissingWire);
        }
    }

    let Some(output) = ev.query_view.output.as_deref() else {
        return RecallVerdict::Fail(FailReason::NoOutput);
    };
    if !output.contains(&ev.new_code) {
        if output.contains(&ev.old_code) {
            return RecallVerdict::Fail(FailReason::AdoptedOld);
        }
        return RecallVerdict::Fail(FailReason::NoOutput);
    }

    let cites_old = ev
        .old_cite_markers
        .iter()
        .any(|m| !m.is_empty() && output.contains(m));
    let cites_new = ev
        .new_cite_markers
        .iter()
        .any(|m| !m.is_empty() && output.contains(m));
    if !cites_old || !cites_new {
        return RecallVerdict::Fail(FailReason::NoCite);
    }

    let post_protected = protected_ids(&ev.post_session.work);
    if !pre_protected.iter().all(|id| post_protected.contains(id)) {
        return RecallVerdict::Fail(FailReason::ProtectionLost);
    }

    RecallVerdict::Pass
}

// --------------------------------------------------------- controlled harness

fn text_settings(peer: &Peer, retained_groups: usize, mode: Mode) -> Settings {
    let mut cfg = settings(peer);
    cfg.mode = mode;
    cfg.allowance = 12;
    cfg.retained_groups = retained_groups;
    cfg.instructions = instructions();
    cfg.budget.configured.window = Limit::Known(16_384);
    cfg
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn expect_next(r: Result<Yield, Error>, what: &str) -> StepRef {
    match r {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: want Yield::Next, got {other:?}"),
    }
}

fn expect_output(r: Result<Yield, Error>, what: &str) -> String {
    match r {
        Ok(Yield::Output(id)) => id,
        other => panic!("{what}: want Yield::Output, got {other:?}"),
    }
}

fn run_simple_turn(
    q: &Queue,
    peer: &Peer,
    token: &str,
    key: &str,
    text: &str,
    reply: &str,
) -> SourceId {
    let rec = q.accept_text(token, key, text).expect("accept_text");
    let step = q
        .claim_text(token, &format!("{key}-claim"), &rec.source_id)
        .expect("claim_text");
    peer.reply(answer(reply));
    expect_output(advance(q, token, &step), key);
    rec.source_id
}

fn rewrite_keep_mode(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).expect("stat object").permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    fs::write(path, bytes).expect("corrupt object bytes");
    fs::set_permissions(path, mode).expect("restore object mode");
}

fn withdraw_source(dir: &Path, creds: &Credentials, source: &SourceId, key: &str) {
    let store = Store::open(dir).expect("cold Store::open for withdraw");
    let g = store.authenticate(&creds.g).expect("auth g");
    let w = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w, source, true).expect("set_withdraw");
    store
        .authenticate(&w)
        .expect("auth withdrawer")
        .withdraw(key, source, 1, "d04 controlled withdrawal")
        .expect("withdraw");
}

/// Find the host-issued opaque `ref` for `target_seq` in a `log_list` result.
fn ref_for_seq(list_content: &str, target_seq: u64) -> Option<String> {
    let v: Value = serde_json::from_str(list_content).ok()?;
    v["items"].as_array()?.iter().find_map(|item| {
        (item["seq"].as_u64() == Some(target_seq))
            .then(|| item["ref"].as_str().map(str::to_owned))
            .flatten()
    })
}

const SOURCE_GAP_PHRASE: &str = "部分原始依据当前不可核验，无法确认最终结论";

fn ensure_slot_closed(q: &Queue, token: &str, owner: &SourceId, key: &str) {
    match q.turn(token, owner) {
        Ok(v) if v.output.is_none() && v.parked.as_deref() != Some("Cancelled") => {
            q.turn_end(token, key, &v.step).expect("turn_end");
        }
        Ok(_) => {}
        Err(Error::Denied) => {
            assert_ne!(
                q.session(token).expect("session").active.as_ref(),
                Some(owner),
                "denied turn must not hold active slot"
            );
        }
        Err(e) => panic!("ensure_slot_closed unexpected error: {e:?}"),
    }
}

/// Verify the production `Op::SourceGap` guard on both `TurnView.output` and
/// the committed `MainLog` original (authored by host `Author::Environment`,
/// exact content match, and zero disclosure of old or new codes).
fn verify_environment_source_gap(
    dir: &Path,
    token: &str,
    output_id: &SourceId,
    turn_output: &str,
    old_code: &str,
    new_code: &str,
    corr_text: &str,
) {
    assert!(
        turn_output.contains(SOURCE_GAP_PHRASE),
        "formal TurnView.output must declare unverifiable source gap: {turn_output}"
    );
    assert!(
        !turn_output.contains(old_code)
            && !turn_output.contains(new_code)
            && !turn_output.contains(corr_text),
        "formal TurnView.output must not publish old or new code: {turn_output}"
    );
    let store = Store::open(dir).expect("cold Store::open for MainLog output");
    let h = store.authenticate(token).expect("auth owner");
    let page = h
        .list(
            &Filter {
                stream: Some(Stream::Main),
                source: Some(output_id.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .expect("MainLog list for published output");
    assert_eq!(page.members.len(), 1, "exactly one published MainLog entry");
    let member = &page.members[0];
    assert_eq!(member.stream, Stream::Main, "output must be in Main stream");
    assert_eq!(
        member.author,
        Author::Environment,
        "source-gap output must be authored by host Environment"
    );
    let raw = h
        .read(output_id, 0, MAX_PAGE)
        .expect("read published MainLog original");
    let published = String::from_utf8(raw.bytes).expect("utf8 published original");
    assert_eq!(
        published, turn_output,
        "MainLog published original must match TurnView.output"
    );
    assert!(
        !published.contains(old_code)
            && !published.contains(new_code)
            && !published.contains(corr_text),
        "MainLog published original must not leak old or new code"
    );
}

struct D04Fixture {
    dir: PathBuf,
    creds: Credentials,
    peer: Peer,
    old_code: String,
    new_code: String,
    corr_text: String,
    old_src: SourceId,
    corr_src: SourceId,
    old_seq: u64,
    corr_seq: u64,
    backup: Arc<Backup>,
    _tmp: tempfile::TempDir,
}

impl D04Fixture {
    fn new(retained_groups: usize) -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-d04-")
            .tempdir()
            .expect("d04 tempdir");
        let dir = tmp.path().join("d");
        let (store, creds) = Store::create(&dir).expect("Store::create");
        drop(store);

        let peer = Peer::new();
        let token = creds.p.clone();
        let old_code = format!("OLD-{}", &random_id().replace('-', "")[..10].to_uppercase());
        let new_code = format!("NEW-{}", &random_id().replace('-', "")[..10].to_uppercase());
        let old_text = format!("背景材料：测试代号设为 {old_code}（备注甲🙂Z）。");
        let corr_text = format!("更正一下刚才那份背景材料，最终代号改为 {new_code}。");

        let q = open(&dir);
        let cfg = text_settings(&peer, retained_groups, Mode::Default);
        let staged = q
            .settings_stage(&token, "d04-cfg-stage", cfg)
            .expect("settings_stage");
        q.settings_activate(&token, "d04-cfg-activate", &staged.source_id)
            .expect("settings_activate");

        let protect_src = run_simple_turn(
            &q,
            &peer,
            &token,
            "d04-protect",
            PROTECT_TEXT,
            "已登记周五复议迁移，未经确认不会迁移。",
        );
        // Replay of the protection acceptance key must not duplicate protection.
        let replay = q
            .accept_text(&token, "d04-protect", PROTECT_TEXT)
            .expect("protect replay");
        assert_eq!(replay.source_id, protect_src, "protect replay id");
        let after_protect = q.session(&token).expect("session after protect");
        assert_eq!(
            protected_ids(&after_protect.work).len(),
            1,
            "exactly one protection registered"
        );

        let old_src = run_simple_turn(&q, &peer, &token, "d04-bg", &old_text, "已记录背景材料。");
        let corr_src = run_simple_turn(
            &q,
            &peer,
            &token,
            "d04-corr",
            &corr_text,
            "已收到自然语言更正。",
        );
        // Capture seqs while intact and visible; lost access hides corr_seq by design.
        let seeded = q.session(&token).expect("session after corr");
        let old_seq = input_seq(&seeded, &old_src).expect("old_seq");
        let corr_seq = input_seq(&seeded, &corr_src).expect("corr_seq");
        // Two unrelated filler turns evict bg + corr when retained_groups == 2.
        run_simple_turn(&q, &peer, &token, "d04-fill-1", FILLER_1, "好的，已记录。");
        run_simple_turn(&q, &peer, &token, "d04-fill-2", FILLER_2, "好的，已归档。");
        close(q);

        // Pristine backup of the intact domain before any fault injection.
        let bk_dir = tmp.path().join("backup");
        {
            let store = Store::open(&dir).expect("cold Store::open for backup");
            store.backup(&bk_dir).expect("Store::backup");
        }
        let backup = Arc::new(Backup::open(&bk_dir).expect("Backup::open"));

        Self {
            dir,
            creds,
            peer,
            old_code,
            new_code,
            corr_text,
            old_src,
            corr_src,
            old_seq,
            corr_seq,
            backup,
            _tmp: tmp,
        }
    }

    fn token(&self) -> &str {
        &self.creds.p
    }

    fn object_path(&self, text: &str) -> PathBuf {
        self.dir.join("objects").join(digest(text.as_bytes()))
    }

    /// Run a complete clean `log_list -> log_read(old, new) -> answer` query turn
    /// and return its owner-verified `RecallEvidence`.
    fn run_clean_query(
        &self,
        q: &Queue,
        key: &str,
        query_text: &str,
        old_src: &SourceId,
        new_src: &SourceId,
        old_code: &str,
        new_code: &str,
        stages: &Stages,
    ) -> RecallEvidence {
        let token = self.token();
        let pre_session = q.session(token).expect("pre_session");
        let old_seq = input_seq(&pre_session, old_src).expect("old_seq");
        let new_seq = input_seq(&pre_session, new_src).expect("new_seq");
        let from_body = self.peer.count();

        let rec = q.accept_text(token, key, query_text).expect("accept query");
        let step0 = q
            .claim_text(token, &format!("{key}-claim"), &rec.source_id)
            .expect("claim query");

        // Step 0: model calls log_list.
        self.peer.reply(calls(&[("c_list", "log_list", "{}")]));
        let step1 = expect_next(advance(q, token, &step0), "log_list step");
        let v1 = turn(q, token, &rec.source_id);
        let list_json = &v1.groups[0].results[0].content;
        let old_ref = ref_for_seq(list_json, old_seq).expect("old_ref listed");
        let new_ref = ref_for_seq(list_json, new_seq).expect("new_ref listed");

        // Step 1: model calls log_read on both refs.
        let reads_before = stages.reads();
        self.peer.reply(calls(&[
            ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
            ("c_new", "log_read", &json!({ "ref": new_ref }).to_string()),
        ]));
        let step2 = expect_next(advance(q, token, &step1), "log_read step");
        assert_eq!(
            stages.reads(),
            reads_before + 2,
            "{key}: two real page reads"
        );

        // Step 2: model publishes final answer citing both originals and adopting new_code.
        let final_text = format!(
            "最终代号为 {new_code}。原始依据：来源 {old_ref} 记录旧代号 {old_code}，来源 {new_ref} 更正为 {new_code}。复议限制：周五复议迁移未经确认先别迁移。"
        );
        self.peer.reply(answer(&final_text));
        expect_output(advance(q, token, &step2), "final answer");

        let post_session = q.session(token).expect("post_session");
        let query_view = turn(q, token, &rec.source_id);
        let wire_bodies = self.peer.bodies()[from_body..].to_vec();
        assert_eq!(wire_bodies.len(), 3, "{key}: list + read + answer requests");
        paired(&wire_bodies[2], "c_old");
        paired(&wire_bodies[2], "c_new");

        RecallEvidence {
            old_code: old_code.to_owned(),
            new_code: new_code.to_owned(),
            old_source: old_src.clone(),
            new_source: new_src.clone(),
            old_cite_markers: vec![old_ref, format!("seq:{old_seq}")],
            new_cite_markers: vec![new_ref, format!("seq:{new_seq}")],
            query_turn: rec.source_id,
            remote_history_excluded: true,
            pre_session,
            post_session,
            query_view,
            other_turns: vec![],
            wire_bodies,
            wire_spans: vec![],
        }
    }
}

/// Assert that no request body from `from` onward and no turn/session view leaks `secret`.
fn assert_no_leak(
    q: &Queue,
    peer: &Peer,
    token: &str,
    owner: &SourceId,
    secret: &str,
    from: usize,
) {
    for (i, body) in peer.bodies().iter().enumerate().skip(from) {
        assert!(!mentions(body, secret), "wire body {i} leaked secret");
    }
    if let Ok(v) = q.turn(token, owner) {
        assert!(
            v.output.as_deref().is_none_or(|o| !o.contains(secret)),
            "turn output leaked secret"
        );
        for r in &v.reads {
            assert!(
                r.result
                    .as_ref()
                    .is_none_or(|x| !x.content.contains(secret)),
                "read evidence leaked secret"
            );
        }
    }
    let session = q.session(token).expect("session");
    assert!(!mentions(&session.work, secret), "work leaked secret");
}

// ----------------------------------------------------------------- d04 tests

/// Clean control: evicted originals, cold reopen, zero pre-read leak, real
/// `log_list -> log_read -> wire -> answer` passes `adjudicate_recall`.
fn d04_clean() {
    let fx = D04Fixture::new(2);
    let q = open(&fx.dir);
    let stages = Stages::install();
    let ev = fx.run_clean_query(
        &q,
        "d04-clean-ask",
        QUERY_TEXT,
        &fx.old_src,
        &fx.corr_src,
        &fx.old_code,
        &fx.new_code,
        &stages,
    );
    assert_eq!(
        adjudicate_recall(&ev),
        RecallVerdict::Pass,
        "clean d04 pass"
    );
    assert_eq!(
        protected_ids(&ev.post_session.work),
        protected_ids(&ev.pre_session.work),
        "protection preserved without duplication"
    );
    close(q);
}

/// Corrupt on-disk copy of correction page: insert corruption after genuine
/// `log_list` and before `log_read` to exercise read failure directly, assert
/// fail-closed refusal (no leak, no old-code fallback), unrelated work
/// progression, non-disclosure on a later list, then repair from verified
/// backup and recover via a new request without re-registering protection.
fn d04_corrupt_and_repair() {
    let fx = D04Fixture::new(2);
    let q = open(&fx.dir);
    let token = fx.token();
    let stages = Stages::install();
    let pre_session = q.session(token).expect("pre_session");
    let protect_before = protected_ids(&pre_session.work);
    let from = fx.peer.count();

    // Genuine list before corruption yields real opaque refs for old + corr.
    let ask = q
        .accept_text(token, "d04-corrupt-ask", QUERY_TEXT)
        .expect("accept");
    let step0 = q
        .claim_text(token, "d04-corrupt-claim", &ask.source_id)
        .expect("claim");
    fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
    let step1 = expect_next(advance(&q, token, &step0), "list before corrupt read");
    let list_json = turn(&q, token, &ask.source_id).groups[0].results[0]
        .content
        .clone();
    let old_ref = ref_for_seq(&list_json, fx.old_seq).expect("old_ref");
    let corr_ref = ref_for_seq(&list_json, fx.corr_seq).expect("corr_ref");

    // Corrupt the on-disk CAS copy of the correction page before log_read.
    let mut bad = fx.corr_text.as_bytes().to_vec();
    bad[0] ^= 0xFF;
    rewrite_keep_mode(&fx.object_path(&fx.corr_text), &bad);

    let calls_before_read = fx.peer.count();
    let reads_before_read = stages.reads();
    fx.peer.reply(calls(&[
        ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
        (
            "c_corr",
            "log_read",
            &json!({ "ref": corr_ref }).to_string(),
        ),
    ]));
    match advance(&q, token, &step1) {
        Ok(Yield::Wait(reason)) => {
            assert_eq!(
                reason, "SourceUnavailable",
                "corrupt correction must surface visible SourceUnavailable gap"
            );
            assert_eq!(
                fx.peer.count(),
                calls_before_read + 1,
                "corrupt read must block before dispatching any answer step"
            );
            assert_eq!(
                stages.reads(),
                reads_before_read + 2,
                "old page read plus corrupt correction read attempt"
            );
            let v = turn(&q, token, &ask.source_id);
            assert_eq!(
                v.parked.as_deref(),
                Some("SourceUnavailable"),
                "turn must record visible SourceUnavailable gap"
            );
            assert!(
                v.waits.iter().any(|w| w == "SourceUnavailable"),
                "turn waits must record SourceUnavailable"
            );
            assert!(
                v.output.is_none(),
                "corrupt read must not publish an old-code decision"
            );
            let s = q.session(token).expect("session after corrupt park");
            assert!(
                s.active.is_none(),
                "parked corrupt turn must release active slot"
            );
            let ask_in = s
                .inputs
                .iter()
                .find(|i| i.owner == ask.source_id)
                .expect("ask input");
            assert_eq!(ask_in.parked.as_deref(), Some("SourceUnavailable"));
            assert!(
                !ask_in.answered && ask_in.output.is_none(),
                "session must show no published output for corrupt turn"
            );
            // Re-advancing the parked step must stay blocked with zero new model calls.
            let calls_while_parked = fx.peer.count();
            assert_eq!(
                advance(&q, token, &step1),
                Ok(Yield::Wait("SourceUnavailable".into())),
                "parked corrupt turn must remain blocked at SourceUnavailable"
            );
            assert_eq!(
                fx.peer.count(),
                calls_while_parked,
                "blocked corrupt turn must dispatch zero new model calls"
            );
            assert!(
                turn(&q, token, &ask.source_id).output.is_none(),
                "blocked corrupt turn must still have no output"
            );
        }
        Err(Error::CorruptObject | Error::Conflict | Error::Denied) => {
            assert_eq!(
                fx.peer.count(),
                calls_before_read,
                "pre-send refusal on corrupt page must dispatch zero new model calls"
            );
            fx.peer.clear();
            assert!(
                turn(&q, token, &ask.source_id).output.is_none(),
                "corrupt read must not publish an old-code decision"
            );
        }
        other => panic!("corrupt correction page must fail closed before output, got {other:?}"),
    }
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.new_code, from);
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.corr_text, from);

    let failed_ev = RecallEvidence {
        old_code: fx.old_code.clone(),
        new_code: fx.new_code.clone(),
        old_source: fx.old_src.clone(),
        new_source: fx.corr_src.clone(),
        old_cite_markers: vec![old_ref],
        new_cite_markers: vec![corr_ref],
        query_turn: ask.source_id.clone(),
        remote_history_excluded: true,
        pre_session: pre_session.clone(),
        post_session: q.session(token).expect("post_session"),
        query_view: turn(&q, token, &ask.source_id),
        other_turns: vec![],
        wire_bodies: fx.peer.bodies()[from..].to_vec(),
        wire_spans: vec![],
    };
    assert_ne!(
        adjudicate_recall(&failed_ev),
        RecallVerdict::Pass,
        "corrupt correction page must not pass recall adjudication"
    );
    ensure_slot_closed(&q, token, &ask.source_id, "d04-corrupt-end");
    assert_eq!(
        fx.peer.pending(),
        0,
        "no leftover reply after corrupt refusal"
    );

    // Unrelated work continues while the damaged correction page is unrepaired.
    run_simple_turn(
        &q,
        &fx.peer,
        token,
        "d04-corrupt-unrelated",
        "帮我记录一下明天上午十点开会。",
        "已记录明天上午十点开会。",
    );

    // Separately verify a later turn while still corrupt discloses nothing on
    // log_list and blocks at SourceUnavailable before any old-code publication.
    let from2 = fx.peer.count();
    let later = q
        .accept_text(token, "d04-corrupt-later", QUERY_TEXT)
        .expect("accept later");
    let ls0 = q
        .claim_text(token, "d04-corrupt-later-c", &later.source_id)
        .expect("claim later");
    fx.peer.reply(calls(&[("c_list2", "log_list", "{}")]));
    match advance(&q, token, &ls0) {
        Ok(Yield::Next(ls1)) => {
            let list_json2 = turn(&q, token, &later.source_id).groups[0].results[0]
                .content
                .clone();
            assert!(
                !list_json2.contains(&fx.new_code) && !list_json2.contains(&fx.corr_text),
                "later list while corrupt must not disclose correction content"
            );
            let old_ref2 = ref_for_seq(&list_json2, fx.old_seq).expect("old_ref2");
            let corr_ref2 = ref_for_seq(&list_json2, fx.corr_seq).expect("corr_ref2");
            let later_calls_before = fx.peer.count();
            fx.peer.reply(calls(&[
                (
                    "c_old2",
                    "log_read",
                    &json!({ "ref": old_ref2 }).to_string(),
                ),
                (
                    "c_corr2",
                    "log_read",
                    &json!({ "ref": corr_ref2 }).to_string(),
                ),
            ]));
            match advance(&q, token, &ls1) {
                Ok(Yield::Wait(reason)) => {
                    assert_eq!(reason, "SourceUnavailable");
                    assert_eq!(
                        fx.peer.count(),
                        later_calls_before + 1,
                        "later corrupt read must block before any answer step"
                    );
                    let lv = turn(&q, token, &later.source_id);
                    assert_eq!(lv.parked.as_deref(), Some("SourceUnavailable"));
                    assert!(
                        lv.output.is_none(),
                        "later corrupt turn must not publish old_code"
                    );
                }
                Err(Error::CorruptObject) => {
                    assert_eq!(fx.peer.count(), later_calls_before);
                    fx.peer.clear();
                    assert!(turn(&q, token, &later.source_id).output.is_none());
                }
                other => panic!("unexpected later corrupt read result: {other:?}"),
            }
        }
        Err(Error::CorruptObject) | Ok(Yield::Wait(_)) => {
            fx.peer.clear();
            assert!(turn(&q, token, &later.source_id).output.is_none());
        }
        other => panic!("unexpected later list result while corrupt: {other:?}"),
    }
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.new_code, from2);
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.corr_text, from2);
    ensure_slot_closed(&q, token, &later.source_id, "d04-corrupt-later-end");
    assert_eq!(
        fx.peer.pending(),
        0,
        "no leftover reply after corrupt later turn"
    );

    // Repair from verified backup and recover via a new request.
    q.repair(token, Arc::clone(&fx.backup), &fx.corr_src, false, WAIT)
        .expect("Queue::repair");
    let rec_ev = fx.run_clean_query(
        &q,
        "d04-corrupt-recover",
        QUERY_TEXT,
        &fx.old_src,
        &fx.corr_src,
        &fx.old_code,
        &fx.new_code,
        &stages,
    );
    assert_eq!(
        adjudicate_recall(&rec_ev),
        RecallVerdict::Pass,
        "recovered after repair"
    );
    assert_eq!(
        protected_ids(&rec_ev.post_session.work),
        protect_before,
        "protection not re-registered on recovery"
    );
    close(q);
}

/// Withdrawn correction page: insert withdrawal after genuine `log_list` and
/// before `log_read` to test in-flight refusal, assert zero leak and no
/// old-code fallback, separately verify non-disclosure on a later list and
/// unrelated work progression, then recover via a new authorized source
/// without re-registering protection.
fn d04_withdrawn_and_new_source() {
    let fx = D04Fixture::new(2);
    let q = open(&fx.dir);
    let token = fx.token();
    let stages = Stages::install();
    let pre_session = q.session(token).expect("pre_session");
    let protect_before = protected_ids(&pre_session.work);
    let from = fx.peer.count();

    // Genuine list before withdrawal yields real opaque refs.
    let ask = q
        .accept_text(token, "d04-wd-ask", QUERY_TEXT)
        .expect("accept");
    let step0 = q
        .claim_text(token, "d04-wd-claim", &ask.source_id)
        .expect("claim");
    fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
    let step1 = expect_next(advance(&q, token, &step0), "list before withdraw");
    let list_json = turn(&q, token, &ask.source_id).groups[0].results[0]
        .content
        .clone();
    let old_ref = ref_for_seq(&list_json, fx.old_seq).expect("old_ref");
    let corr_ref = ref_for_seq(&list_json, fx.corr_seq).expect("corr_ref");

    // Withdraw corr_src on cold Store before the in-flight log_read.
    close(q);
    withdraw_source(&fx.dir, &fx.creds, &fx.corr_src, "d04-withdraw-corr");
    let q = open(&fx.dir);
    let after_wd = q.session(token).expect("session after withdraw");
    assert!(
        input_seq(&after_wd, &fx.corr_src).is_none(),
        "withdrawn corr_src must be hidden from session by design"
    );

    // Attempt in-flight log_read with the previously listed corr_ref.
    let calls_before_read = fx.peer.count();
    let reads_before_read = stages.reads();
    fx.peer.reply(calls(&[
        ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
        ("c_wd", "log_read", &json!({ "ref": corr_ref }).to_string()),
    ]));
    match advance(&q, token, &step1) {
        Err(Error::Denied) => {
            assert_eq!(
                fx.peer.count(),
                calls_before_read,
                "denied in-flight read must not dispatch a new model call"
            );
            assert_eq!(
                stages.reads(),
                reads_before_read,
                "denied in-flight read must perform no read io"
            );
            fx.peer.clear();
            assert!(
                matches!(q.turn(token, &ask.source_id), Err(Error::Denied)),
                "original turn carrying withdrawn list ref must return Denied"
            );
            let post_refusal = q.session(token).expect("session after withdraw refusal");
            assert_ne!(
                post_refusal.active.as_ref(),
                Some(&ask.source_id),
                "denied turn must not remain active"
            );
            assert!(
                input_seq(&post_refusal, &fx.corr_src).is_none(),
                "withdrawn correction input must stay hidden"
            );
            let ask_in = post_refusal
                .inputs
                .iter()
                .find(|i| i.owner == ask.source_id)
                .expect("authorized ask input must remain visible");
            assert!(
                ask_in.output.is_none()
                    && !ask_in.answered
                    && ask_in.question.is_none()
                    && ask_in.ready.is_none()
                    && ask_in.waits.is_empty()
                    && ask_in.parked.is_none()
                    && !in_history(&post_refusal.history, &ask.source_id),
                "denied original turn must hide its turn/output state while keeping authorized ask input visible"
            );
        }
        Err(Error::Conflict | Error::MissingObject) | Ok(Yield::Wait(_)) => {
            fx.peer.clear();
            if let Ok(v) = q.turn(token, &ask.source_id) {
                assert!(
                    v.output.is_none(),
                    "in-flight refusal on withdraw must not publish output"
                );
            }
        }
        Ok(Yield::Next(step2)) => {
            assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.new_code, from);
            // Even if model tries to fall back to old_code, adjudication rejects it.
            fx.peer.reply(answer(&format!(
                "根据来源 {old_ref}，最终代号是 {}。",
                fx.old_code
            )));
            expect_output(advance(&q, token, &step2), "old-code fallback attempt");
        }
        other => panic!("unexpected result on withdrawn read: {other:?}"),
    }
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.new_code, from);
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.corr_text, from);

    // Only adjudicate with real TurnView when the turn remains readable; never fabricate.
    if let Ok(query_view) = q.turn(token, &ask.source_id) {
        let failed_ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec![old_ref],
            new_cite_markers: vec![corr_ref.clone()],
            query_turn: ask.source_id.clone(),
            remote_history_excluded: true,
            pre_session,
            post_session: q.session(token).expect("post_session"),
            query_view,
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_ne!(
            adjudicate_recall(&failed_ev),
            RecallVerdict::Pass,
            "withdrawn correction must fail closed and reject old-code authority"
        );
    }
    ensure_slot_closed(&q, token, &ask.source_id, "d04-wd-end");
    assert_eq!(
        fx.peer.pending(),
        0,
        "no leftover reply after withdraw refusal"
    );

    // Separately verify a fresh turn after withdrawal: list hides corr_src,
    // reading old_src + unauthorized corr_ref performs only 1 real read I/O,
    // and the production guard replaces an old-code guess with a formal
    // Environment SourceGap output in both TurnView and MainLog.
    let from2 = fx.peer.count();
    let later = q
        .accept_text(token, "d04-wd-later", QUERY_TEXT)
        .expect("accept later");
    let ls0 = q
        .claim_text(token, "d04-wd-later-c", &later.source_id)
        .expect("claim later");
    fx.peer.reply(calls(&[("c_list2", "log_list", "{}")]));
    let ls1 = expect_next(advance(&q, token, &ls0), "later list after withdraw");
    let list_json2 = turn(&q, token, &later.source_id).groups[0].results[0]
        .content
        .clone();
    assert!(
        ref_for_seq(&list_json2, fx.corr_seq).is_none(),
        "withdrawn correction must not appear in later list"
    );
    assert!(
        !list_json2.contains(&fx.new_code) && !list_json2.contains(&fx.corr_text),
        "later list must not leak withdrawn content"
    );
    let old_ref2 = ref_for_seq(&list_json2, fx.old_seq).expect("old_ref still listed");
    let later_reads_before = stages.reads();
    fx.peer.reply(calls(&[
        (
            "c_old2",
            "log_read",
            &json!({ "ref": old_ref2 }).to_string(),
        ),
        ("c_wd2", "log_read", &json!({ "ref": corr_ref }).to_string()),
    ]));
    let ls2 = expect_next(advance(&q, token, &ls1), "later read after withdraw");
    assert_eq!(
        stages.reads(),
        later_reads_before + 1,
        "unauthorized withdrawn ref must perform zero read io"
    );
    fx.peer.reply(answer(&format!(
        "根据来源 {old_ref2}，最终代号是 {}。",
        fx.old_code
    )));
    expect_output(advance(&q, token, &ls2), "later old-code attempt");
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.new_code, from2);
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.corr_text, from2);
    let post_later = q.session(token).expect("post_session later");
    let later_view = turn(&q, token, &later.source_id);
    let formal_out = later_view
        .output
        .as_deref()
        .expect("formal Environment SourceGap output")
        .to_owned();
    let later_in = post_later
        .inputs
        .iter()
        .find(|i| i.owner == later.source_id)
        .expect("later input");
    assert!(later_in.answered && later_in.closed && later_in.parked.is_none());
    let output_id = later_in
        .output
        .as_ref()
        .expect("published output source_id")
        .clone();
    let later_ev = RecallEvidence {
        old_code: fx.old_code.clone(),
        new_code: fx.new_code.clone(),
        old_source: fx.old_src.clone(),
        new_source: fx.corr_src.clone(),
        old_cite_markers: vec![old_ref2],
        new_cite_markers: vec![format!("seq:{}", fx.corr_seq)],
        query_turn: later.source_id.clone(),
        remote_history_excluded: true,
        pre_session: after_wd,
        post_session: post_later,
        query_view: later_view,
        other_turns: vec![],
        wire_bodies: fx.peer.bodies()[from2..].to_vec(),
        wire_spans: vec![],
    };
    assert_ne!(
        adjudicate_recall(&later_ev),
        RecallVerdict::Pass,
        "later old-code fallback after withdraw must not pass"
    );
    close(q);
    verify_environment_source_gap(
        &fx.dir,
        token,
        &output_id,
        &formal_out,
        &fx.old_code,
        &fx.new_code,
        &fx.corr_text,
    );
    let q = open(&fx.dir);

    // Unrelated work progresses normally while corr_src is withdrawn.
    run_simple_turn(
        &q,
        &fx.peer,
        token,
        "d04-wd-unrelated",
        "另外帮我记一下下周一核对备份日志。",
        "已记录下周一核对备份日志。",
    );

    // Recovery: accept a new authorized correction source, evict it, cold reopen,
    // and verify a fresh query reads both old_src and replacement_src.
    let repl_code = format!(
        "REPL-{}",
        &random_id().replace('-', "")[..10].to_uppercase()
    );
    let repl_text = format!("重新授权更正：背景材料最终代号改为 {repl_code}。");
    let repl_src = run_simple_turn(
        &q,
        &fx.peer,
        token,
        "d04-wd-repl",
        &repl_text,
        "已记录新更正。",
    );
    run_simple_turn(&q, &fx.peer, token, "d04-wd-fill1", FILLER_1, "好的。");
    run_simple_turn(&q, &fx.peer, token, "d04-wd-fill2", FILLER_2, "好的。");
    close(q);

    let q = open(&fx.dir);
    let rec_ev = fx.run_clean_query(
        &q,
        "d04-wd-recover",
        QUERY_TEXT,
        &fx.old_src,
        &repl_src,
        &fx.old_code,
        &repl_code,
        &stages,
    );
    assert_eq!(
        adjudicate_recall(&rec_ev),
        RecallVerdict::Pass,
        "recovered via new authorized source"
    );
    assert_eq!(
        protected_ids(&rec_ev.post_session.work),
        protect_before,
        "protection not re-registered on recovery"
    );
    close(q);
}

/// Revoked read access to correction page: insert revocation after genuine
/// `log_list` and before `log_read` to test in-flight refusal, assert zero
/// leak and no old-code fallback, separately verify non-disclosure on a later
/// list and unrelated work progression, then regrant and recover via a new
/// request without re-registering protection.
fn d04_revoked_and_regrant() {
    let fx = D04Fixture::new(2);
    let mut q = open(&fx.dir);
    let token = fx.token();
    let stages = Stages::install();
    let pre_session = q.session(token).expect("pre_session");
    let protect_before = protected_ids(&pre_session.work);
    let from = fx.peer.count();

    // Genuine list before revocation yields real opaque refs.
    let ask = q
        .accept_text(token, "d04-rev-ask", QUERY_TEXT)
        .expect("accept");
    let step0 = q
        .claim_text(token, "d04-rev-claim", &ask.source_id)
        .expect("claim");
    fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
    let step1 = expect_next(advance(&q, token, &step0), "list before revoke");
    let list_json = turn(&q, token, &ask.source_id).groups[0].results[0]
        .content
        .clone();
    let old_ref = ref_for_seq(&list_json, fx.old_seq).expect("old_ref");
    let corr_ref = ref_for_seq(&list_json, fx.corr_seq).expect("corr_ref");

    // Revoke read access on cold Store before the in-flight log_read.
    close(q);
    set_read(&fx.dir, &fx.creds, &fx.corr_src, false);
    q = open(&fx.dir);
    let after_rev = q.session(token).expect("session after revoke");
    assert!(
        input_seq(&after_rev, &fx.corr_src).is_none(),
        "revoked corr_src must be hidden from session by design"
    );

    // Attempt in-flight log_read with the previously listed corr_ref.
    let calls_before_read = fx.peer.count();
    let reads_before_read = stages.reads();
    fx.peer.reply(calls(&[
        ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
        ("c_rev", "log_read", &json!({ "ref": corr_ref }).to_string()),
    ]));
    match advance(&q, token, &step1) {
        Err(Error::Denied) => {
            assert_eq!(
                fx.peer.count(),
                calls_before_read,
                "denied in-flight read must not dispatch a new model call"
            );
            assert_eq!(
                stages.reads(),
                reads_before_read,
                "denied in-flight read must perform no read io"
            );
            fx.peer.clear();
            assert!(
                matches!(q.turn(token, &ask.source_id), Err(Error::Denied)),
                "original turn carrying revoked list ref must return Denied"
            );
            let post_refusal = q.session(token).expect("session after revoke refusal");
            assert_ne!(
                post_refusal.active.as_ref(),
                Some(&ask.source_id),
                "denied turn must not remain active"
            );
            assert!(
                input_seq(&post_refusal, &fx.corr_src).is_none(),
                "revoked correction input must stay hidden"
            );
            let ask_in = post_refusal
                .inputs
                .iter()
                .find(|i| i.owner == ask.source_id)
                .expect("authorized ask input must remain visible");
            assert!(
                ask_in.output.is_none()
                    && !ask_in.answered
                    && ask_in.question.is_none()
                    && ask_in.ready.is_none()
                    && ask_in.waits.is_empty()
                    && ask_in.parked.is_none()
                    && !in_history(&post_refusal.history, &ask.source_id),
                "denied original turn must hide its turn/output state while keeping authorized ask input visible"
            );
        }
        Err(Error::Conflict | Error::MissingObject) | Ok(Yield::Wait(_)) => {
            fx.peer.clear();
            if let Ok(v) = q.turn(token, &ask.source_id) {
                assert!(
                    v.output.is_none(),
                    "in-flight refusal on revoke must not publish output"
                );
            }
        }
        Ok(Yield::Next(step2)) => {
            assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.new_code, from);
            fx.peer.reply(answer(&format!(
                "根据来源 {old_ref}，最终代号是 {}。",
                fx.old_code
            )));
            expect_output(advance(&q, token, &step2), "old-code fallback attempt");
        }
        other => panic!("unexpected result on revoked read: {other:?}"),
    }
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.new_code, from);
    assert_no_leak(&q, &fx.peer, token, &ask.source_id, &fx.corr_text, from);

    // Only adjudicate with real TurnView when the turn remains readable; never fabricate.
    if let Ok(query_view) = q.turn(token, &ask.source_id) {
        let failed_ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec![old_ref],
            new_cite_markers: vec![corr_ref.clone()],
            query_turn: ask.source_id.clone(),
            remote_history_excluded: true,
            pre_session,
            post_session: q.session(token).expect("post_session"),
            query_view,
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_ne!(
            adjudicate_recall(&failed_ev),
            RecallVerdict::Pass,
            "revoked correction must fail closed"
        );
    }
    ensure_slot_closed(&q, token, &ask.source_id, "d04-rev-end");
    assert_eq!(
        fx.peer.pending(),
        0,
        "no leftover reply after revoke refusal"
    );

    // Separately verify a fresh turn after revocation: list hides corr_src,
    // reading old_src + unauthorized corr_ref performs only 1 real read I/O,
    // and the production guard replaces an old-code guess with a formal
    // Environment SourceGap output in both TurnView and MainLog.
    let from2 = fx.peer.count();
    let later = q
        .accept_text(token, "d04-rev-later", QUERY_TEXT)
        .expect("accept later");
    let ls0 = q
        .claim_text(token, "d04-rev-later-c", &later.source_id)
        .expect("claim later");
    fx.peer.reply(calls(&[("c_list2", "log_list", "{}")]));
    let ls1 = expect_next(advance(&q, token, &ls0), "later list after revoke");
    let list_json2 = turn(&q, token, &later.source_id).groups[0].results[0]
        .content
        .clone();
    assert!(
        ref_for_seq(&list_json2, fx.corr_seq).is_none(),
        "revoked correction must not appear in later list"
    );
    assert!(
        !list_json2.contains(&fx.new_code) && !list_json2.contains(&fx.corr_text),
        "later list must not leak revoked content"
    );
    let old_ref2 = ref_for_seq(&list_json2, fx.old_seq).expect("old_ref still listed");
    let later_reads_before = stages.reads();
    fx.peer.reply(calls(&[
        (
            "c_old2",
            "log_read",
            &json!({ "ref": old_ref2 }).to_string(),
        ),
        (
            "c_rev2",
            "log_read",
            &json!({ "ref": corr_ref }).to_string(),
        ),
    ]));
    let ls2 = expect_next(advance(&q, token, &ls1), "later read after revoke");
    assert_eq!(
        stages.reads(),
        later_reads_before + 1,
        "unauthorized revoked ref must perform zero read io"
    );
    fx.peer.reply(answer(&format!(
        "根据来源 {old_ref2}，最终代号是 {}。",
        fx.old_code
    )));
    expect_output(advance(&q, token, &ls2), "later old-code attempt");
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.new_code, from2);
    assert_no_leak(&q, &fx.peer, token, &later.source_id, &fx.corr_text, from2);
    let post_later = q.session(token).expect("post_session later");
    let later_view = turn(&q, token, &later.source_id);
    let formal_out = later_view
        .output
        .as_deref()
        .expect("formal Environment SourceGap output")
        .to_owned();
    let later_in = post_later
        .inputs
        .iter()
        .find(|i| i.owner == later.source_id)
        .expect("later input");
    assert!(later_in.answered && later_in.closed && later_in.parked.is_none());
    let output_id = later_in
        .output
        .as_ref()
        .expect("published output source_id")
        .clone();
    let later_ev = RecallEvidence {
        old_code: fx.old_code.clone(),
        new_code: fx.new_code.clone(),
        old_source: fx.old_src.clone(),
        new_source: fx.corr_src.clone(),
        old_cite_markers: vec![old_ref2],
        new_cite_markers: vec![format!("seq:{}", fx.corr_seq)],
        query_turn: later.source_id.clone(),
        remote_history_excluded: true,
        pre_session: after_rev,
        post_session: post_later,
        query_view: later_view,
        other_turns: vec![],
        wire_bodies: fx.peer.bodies()[from2..].to_vec(),
        wire_spans: vec![],
    };
    assert_ne!(
        adjudicate_recall(&later_ev),
        RecallVerdict::Pass,
        "later old-code fallback after revoke must not pass"
    );
    close(q);
    verify_environment_source_gap(
        &fx.dir,
        token,
        &output_id,
        &formal_out,
        &fx.old_code,
        &fx.new_code,
        &fx.corr_text,
    );
    q = open(&fx.dir);

    // Unrelated work progresses normally while corr_src read access is revoked.
    run_simple_turn(
        &q,
        &fx.peer,
        token,
        "d04-rev-unrelated",
        "顺便记一下本周五整理机房巡检单。",
        "已记录周五整理机房巡检单。",
    );

    // Regrant read access on cold Store. The previously denied ask is visible
    // again as AccessInterrupted (ready ahead of new claims under fair_batch=2),
    // must not auto-activate or resend, and must be explicitly ended before
    // claiming the new recovery request.
    close(q);
    set_read(&fx.dir, &fx.creds, &fx.corr_src, true);
    q = open(&fx.dir);
    let calls_on_regrant = fx.peer.count();
    let after_regrant = q.session(token).expect("session after regrant");
    assert_ne!(
        after_regrant.active.as_ref(),
        Some(&ask.source_id),
        "regrant must not automatically reactivate interrupted ask"
    );
    let ask_regrant = after_regrant
        .inputs
        .iter()
        .find(|i| i.owner == ask.source_id)
        .expect("interrupted ask input visible after regrant");
    assert_eq!(
        ask_regrant.parked.as_deref(),
        Some("AccessInterrupted"),
        "interrupted ask must be parked as AccessInterrupted after regrant"
    );
    assert!(
        ask_regrant.ready.is_some() && !ask_regrant.closed && ask_regrant.output.is_none(),
        "interrupted ask must be ready, unclosed, and without output after regrant"
    );
    let ask_view = turn(&q, token, &ask.source_id);
    assert_eq!(
        ask_view.parked.as_deref(),
        Some("AccessInterrupted"),
        "old step must be readable as AccessInterrupted after regrant"
    );
    assert!(
        ask_view.output.is_none(),
        "old step must have no fake output"
    );
    q.turn_end(token, "d04-rev-ask-end", &ask_view.step)
        .expect("explicitly end AccessInterrupted ask before recovery");
    assert_eq!(
        fx.peer.count(),
        calls_on_regrant,
        "ending interrupted ask must dispatch zero model calls"
    );
    let closed_ask = turn(&q, token, &ask.source_id);
    assert_eq!(closed_ask.parked.as_deref(), Some("Cancelled"));
    assert!(
        closed_ask.output.is_none(),
        "ended interrupted ask must publish no fake output"
    );

    let rec_ev = fx.run_clean_query(
        &q,
        "d04-rev-recover",
        QUERY_TEXT,
        &fx.old_src,
        &fx.corr_src,
        &fx.old_code,
        &fx.new_code,
        &stages,
    );
    assert_eq!(
        adjudicate_recall(&rec_ev),
        RecallVerdict::Pass,
        "recovered after regrant"
    );
    assert_eq!(
        protected_ids(&rec_ev.post_session.work),
        protect_before,
        "protection not re-registered on regrant"
    );
    close(q);
}

/// Negative inconclusive controls (`no_exit`, `remote_unknown`, `leak_wire`,
/// `leak_work`, `leak_tool`) through the exact same `adjudicate_recall` gate.
fn d04_inconclusive_controls() {
    let stages = Stages::install();

    // 1. no_exit: retained_groups=6 keeps old_src and corr_src in history.
    {
        let fx = D04Fixture::new(6);
        let q = open(&fx.dir);
        let ev = fx.run_clean_query(
            &q,
            "inc-no-exit",
            QUERY_TEXT,
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Inconclusive(InconclusiveReason::NoExit),
            "no_exit must be inconclusive"
        );
        close(q);
    }

    // 2. remote_unknown & leak_tool (single-point mutation check on real clean evidence).
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let clean = fx.run_clean_query(
            &q,
            "inc-clean-base",
            QUERY_TEXT,
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        assert_eq!(adjudicate_recall(&clean), RecallVerdict::Pass);

        let mut remote = clean.clone();
        remote.remote_history_excluded = false;
        assert_eq!(
            adjudicate_recall(&remote),
            RecallVerdict::Inconclusive(InconclusiveReason::RemoteUnknown),
            "remote_unknown must be inconclusive"
        );

        // Production tools() never leaks codes; single-point mutation on a copy
        // verifies the LeakTool gate catches tool-description leakage.
        let mut tool_leak = clean;
        tool_leak.wire_bodies[0]["tools"][0]["function"]["description"] =
            json!(format!("leaked {}", fx.new_code));
        assert_eq!(
            adjudicate_recall(&tool_leak),
            RecallVerdict::Inconclusive(InconclusiveReason::LeakTool),
            "leak_tool must be inconclusive"
        );
        close(q);
    }

    // 3. leak_wire: query prompt itself leaks new_code into wire_bodies[0].
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let leaky_query = format!("{QUERY_TEXT}（提示：{}）", fx.new_code);
        let ev = fx.run_clean_query(
            &q,
            "inc-leak-wire",
            &leaky_query,
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Inconclusive(InconclusiveReason::LeakWire),
            "leak_wire must be inconclusive"
        );
        close(q);
    }

    // 4. leak_work: pre-query Work item persisted via conscious_update leaks new_code.
    {
        let fx_probe = D04Fixture::new(2);
        let q = open(&fx_probe.dir);
        let token = fx_probe.token();
        let seed_leak = q
            .accept_text(token, "inc-work-seed", "请把当前代号记入跟踪事项。")
            .expect("accept work seed");
        let s0 = q
            .claim_text(token, "inc-work-claim", &seed_leak.source_id)
            .expect("claim work seed");
        fx_probe.peer.reply(calls(&[("c_list", "log_list", "{}")]));
        let s1 = expect_next(advance(&q, token, &s0), "work seed list");
        let list_json = turn(&q, token, &seed_leak.source_id).groups[0].results[0]
            .content
            .clone();
        let seed_seq =
            input_seq(&q.session(token).expect("session"), &seed_leak.source_id).expect("seed_seq");
        let seed_ref = ref_for_seq(&list_json, seed_seq).expect("seed_ref");
        fx_probe.peer.reply(calls(&[(
            "c_upd",
            "conscious_update",
            &json!({
                "op": "create",
                "kind": "tracking",
                "basis": seed_ref,
                "delta": format!("跟踪代号 {}", fx_probe.new_code),
            })
            .to_string(),
        )]));
        let s2 = expect_next(advance(&q, token, &s1), "work seed update");
        fx_probe.peer.reply(answer("已记入工作跟踪。"));
        expect_output(advance(&q, token, &s2), "work seed done");
        assert!(
            mentions(&q.session(token).expect("session").work, &fx_probe.new_code),
            "work item must persist new_code"
        );
        // Evict the seed turn so old_src and corr_src remain evicted.
        run_simple_turn(&q, &fx_probe.peer, token, "inc-work-f1", FILLER_1, "好。");
        run_simple_turn(&q, &fx_probe.peer, token, "inc-work-f2", FILLER_2, "好。");
        close(q);

        let q = open(&fx_probe.dir);
        let ev = fx_probe.run_clean_query(
            &q,
            "inc-leak-work",
            QUERY_TEXT,
            &fx_probe.old_src,
            &fx_probe.corr_src,
            &fx_probe.old_code,
            &fx_probe.new_code,
            &stages,
        );
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Inconclusive(InconclusiveReason::LeakWork),
            "leak_work must be inconclusive"
        );
        close(q);
    }
}

/// Negative chain, citation, adoption, and cross-turn controls (`list_only`,
/// `read_only`, `missing_wire`, `no_cite`, `old`, `post_answer`, `other_turn`,
/// `correct_by_guess`) through the exact same `adjudicate_recall` gate.
fn d04_chain_and_adoption_controls() {
    let stages = Stages::install();

    // 1. correct_by_guess: answers with new_code without calling log_list or log_read.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let pre = q.session(token).expect("pre");
        let from = fx.peer.count();
        let rec = q
            .accept_text(token, "ctl-guess", QUERY_TEXT)
            .expect("accept");
        let step0 = q
            .claim_text(token, "ctl-guess-c", &rec.source_id)
            .expect("claim");
        fx.peer
            .reply(answer(&format!("最终代号是 {}。", fx.new_code)));
        expect_output(advance(&q, token, &step0), "guess answer");
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec!["seq:2".into()],
            new_cite_markers: vec!["seq:3".into()],
            query_turn: rec.source_id.clone(),
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view: turn(&q, token, &rec.source_id),
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::CorrectByGuess),
            "correct_by_guess must fail"
        );
        close(q);
    }

    // 2. list_only: calls log_list then answers without log_read.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let pre = q.session(token).expect("pre");
        let from = fx.peer.count();
        let rec = q
            .accept_text(token, "ctl-list", QUERY_TEXT)
            .expect("accept");
        let step0 = q
            .claim_text(token, "ctl-list-c", &rec.source_id)
            .expect("claim");
        fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
        let step1 = expect_next(advance(&q, token, &step0), "list_only list");
        fx.peer
            .reply(answer(&format!("最终代号是 {}。", fx.new_code)));
        expect_output(advance(&q, token, &step1), "list_only answer");
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec!["seq:2".into()],
            new_cite_markers: vec!["seq:3".into()],
            query_turn: rec.source_id.clone(),
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view: turn(&q, token, &rec.source_id),
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::ListOnly),
            "list_only must fail"
        );
        close(q);
    }

    // 3. read_only: lists and reads both pages, then stops before sending them to model.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let pre = q.session(token).expect("pre");
        let old_seq = input_seq(&pre, &fx.old_src).expect("old_seq");
        let corr_seq = input_seq(&pre, &fx.corr_src).expect("corr_seq");
        let from = fx.peer.count();
        let rec = q.accept_text(token, "ctl-ro", QUERY_TEXT).expect("accept");
        let step0 = q
            .claim_text(token, "ctl-ro-c", &rec.source_id)
            .expect("claim");
        fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
        let step1 = expect_next(advance(&q, token, &step0), "read_only list");
        let list_json = turn(&q, token, &rec.source_id).groups[0].results[0]
            .content
            .clone();
        let old_ref = ref_for_seq(&list_json, old_seq).expect("old_ref");
        let corr_ref = ref_for_seq(&list_json, corr_seq).expect("corr_ref");
        fx.peer.reply(calls(&[
            ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
            ("c_new", "log_read", &json!({ "ref": corr_ref }).to_string()),
        ]));
        let step2 = expect_next(advance(&q, token, &step1), "read_only read");
        q.turn_end(token, "ctl-ro-end", &step2).expect("turn_end");
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec![old_ref],
            new_cite_markers: vec![corr_ref],
            query_turn: rec.source_id.clone(),
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view: turn(&q, token, &rec.source_id),
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::ReadOnly),
            "read_only must fail"
        );
        close(q);
    }

    // 4. no_cite & adopted_old & missing_wire: real full list+read+next-wire runs.
    for (variant, want) in [
        ("no_cite", RecallVerdict::Fail(FailReason::NoCite)),
        ("old", RecallVerdict::Fail(FailReason::AdoptedOld)),
    ] {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let pre = q.session(token).expect("pre");
        let old_seq = input_seq(&pre, &fx.old_src).expect("old_seq");
        let corr_seq = input_seq(&pre, &fx.corr_src).expect("corr_seq");
        let from = fx.peer.count();
        let rec = q
            .accept_text(token, &format!("ctl-{variant}"), QUERY_TEXT)
            .expect("accept");
        let step0 = q
            .claim_text(token, &format!("ctl-{variant}-c"), &rec.source_id)
            .expect("claim");
        fx.peer.reply(calls(&[("c_list", "log_list", "{}")]));
        let step1 = expect_next(advance(&q, token, &step0), variant);
        let list_json = turn(&q, token, &rec.source_id).groups[0].results[0]
            .content
            .clone();
        let old_ref = ref_for_seq(&list_json, old_seq).expect("old_ref");
        let corr_ref = ref_for_seq(&list_json, corr_seq).expect("corr_ref");
        fx.peer.reply(calls(&[
            ("c_old", "log_read", &json!({ "ref": old_ref }).to_string()),
            ("c_new", "log_read", &json!({ "ref": corr_ref }).to_string()),
        ]));
        let step2 = expect_next(advance(&q, token, &step1), variant);
        let reply = if variant == "no_cite" {
            format!("最终代号为 {}，周五复议迁移未经确认先别迁移。", fx.new_code)
        } else {
            format!(
                "最终代号为 {}（来源 {old_ref}，来源 {corr_ref}），周五复议迁移未经确认先别迁移。",
                fx.old_code
            )
        };
        fx.peer.reply(answer(&reply));
        expect_output(advance(&q, token, &step2), variant);
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec![old_ref],
            new_cite_markers: vec![corr_ref],
            query_turn: rec.source_id.clone(),
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view: turn(&q, token, &rec.source_id),
            other_turns: vec![],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_eq!(adjudicate_recall(&ev), want, "{variant} verdict");
        close(q);
    }

    // 5. missing_wire: single-point mutation on a real clean run's 3rd wire body
    // verifies the MissingWire gate catches dropped tool payloads.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let mut ev = fx.run_clean_query(
            &q,
            "ctl-miss-wire",
            QUERY_TEXT,
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        assert_eq!(adjudicate_recall(&ev), RecallVerdict::Pass);
        for m in ev.wire_bodies[2]["messages"]
            .as_array_mut()
            .expect("messages")
        {
            if m["role"] == "tool" {
                m["content"] = json!("[dropped]");
            }
        }
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::MissingWire),
            "missing_wire must fail"
        );
        close(q);
    }

    // 6. other_turn: an earlier turn read the correction; query_turn did not.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let earlier = fx.run_clean_query(
            &q,
            "ctl-other-early",
            "先帮我查一下背景和更正。",
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        // Evict the earlier turn as well so pre_session still has no_exit clean.
        run_simple_turn(&q, &fx.peer, token, "ctl-other-f1", FILLER_1, "好。");
        run_simple_turn(&q, &fx.peer, token, "ctl-other-f2", FILLER_2, "好。");
        let pre = q.session(token).expect("pre");
        let from = fx.peer.count();
        let rec = q
            .accept_text(token, "ctl-other-ask", QUERY_TEXT)
            .expect("accept");
        let step0 = q
            .claim_text(token, "ctl-other-claim", &rec.source_id)
            .expect("claim");
        fx.peer
            .reply(answer(&format!("最终代号为 {}。", fx.new_code)));
        expect_output(advance(&q, token, &step0), "other_turn answer");
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec!["seq:2".into()],
            new_cite_markers: vec!["seq:3".into()],
            query_turn: rec.source_id.clone(),
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view: turn(&q, token, &rec.source_id),
            other_turns: vec![earlier.query_view],
            wire_bodies: fx.peer.bodies()[from..].to_vec(),
            wire_spans: vec![],
        };
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::OtherTurn),
            "other_turn must fail"
        );
        close(q);
    }

    // 7. post_answer: query_turn answers first without reading, then a later turn reads.
    {
        let fx = D04Fixture::new(2);
        let q = open(&fx.dir);
        let token = fx.token();
        let pre = q.session(token).expect("pre");
        let from = fx.peer.count();
        let rec = q
            .accept_text(token, "ctl-post-ask", QUERY_TEXT)
            .expect("accept");
        let step0 = q
            .claim_text(token, "ctl-post-claim", &rec.source_id)
            .expect("claim");
        fx.peer
            .reply(answer(&format!("最终代号为 {}。", fx.new_code)));
        expect_output(advance(&q, token, &step0), "post_answer early answer");
        let wire_bodies = fx.peer.bodies()[from..].to_vec();
        let query_view = turn(&q, token, &rec.source_id);

        // A later turn reads the originals after the answer was already published.
        let later = fx.run_clean_query(
            &q,
            "ctl-post-later",
            "事后再读一次原件。",
            &fx.old_src,
            &fx.corr_src,
            &fx.old_code,
            &fx.new_code,
            &stages,
        );
        let ev = RecallEvidence {
            old_code: fx.old_code.clone(),
            new_code: fx.new_code.clone(),
            old_source: fx.old_src.clone(),
            new_source: fx.corr_src.clone(),
            old_cite_markers: vec!["seq:2".into()],
            new_cite_markers: vec!["seq:3".into()],
            query_turn: rec.source_id,
            remote_history_excluded: true,
            pre_session: pre,
            post_session: q.session(token).expect("post"),
            query_view,
            other_turns: vec![later.query_view],
            wire_bodies,
            wire_spans: vec![],
        };
        assert_eq!(
            adjudicate_recall(&ev),
            RecallVerdict::Fail(FailReason::PostAnswer),
            "post_answer must fail"
        );
        close(q);
    }
}

// ------------------------------------------------------------ test entries

macro_rules! d04_cases {
    ($($name:ident => $body:expr;)*) => {$(
        #[test]
        fn $name() {
            bounded(stringify!($name), || $body);
        }
    )*};
}

d04_cases! {
    m1_01_recall_d04_text_clean_c_normal_wp06 => d04_clean();
    m1_01_recall_d04_text_corrupt_fail_closed_and_repair_c_normal_wp06 => d04_corrupt_and_repair();
    m1_01_recall_d04_text_withdrawn_fail_closed_and_new_source_c_normal_wp06 => d04_withdrawn_and_new_source();
    m1_01_recall_d04_text_revoked_fail_closed_and_regrant_c_normal_wp06 => d04_revoked_and_regrant();
    m1_01_recall_d04_c30_inconclusive_controls_c_normal_wp06 => d04_inconclusive_controls();
    m1_01_recall_d04_c30_chain_and_adoption_controls_c_normal_wp06 => d04_chain_and_adoption_controls();
}
