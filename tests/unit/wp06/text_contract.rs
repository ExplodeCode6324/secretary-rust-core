//! WP06 §5.10 business entry field-selection contract tests (f238–f278).
//!
//! Complements `fields.rs` and `text_bind.rs` (H1–H6 tool proofs) by validating
//! the public business entry points in `docs/architecture/acceptance/decisions/
//! WP06-fields.csv` rows `f238–f278` and `WP06-fields.zh-CN.md` (业务入口):
//! - `f238–f239`: `main.accept` disjoint `text` vs `authorized_source` arms,
//!   host-only binding, empty/unicode/repeat/replay/conflict, foreign/missing
//!   source rejection, and zero side effects on invalid inputs.
//! - `f240–f242`: `settings.stage` / `settings.activate` host-only binding,
//!   invalid candidate rejection preserving active config, staged vs active
//!   separation, superseded/foreign/wrong-kind IDs, and no auto-activation of
//!   parked turns.
//! - `f243–f246`: `turn.resume` host-only binding, target/revision guards,
//!   uncleared-wait refusal, `grant_quota` / `auto_grant_quota` separation,
//!   and `AutoRenew` closed-schema all-or-nothing deserialization.
//! - `f247–f250`: `call.renew` (`renew_turn`) vs `turn.replan`
//!   (`turn_replan_at`) non-substitution on both `Capacity` and
//!   `ExpiredUnsent` slots, host-only binding, idempotency, and zero-effect
//!   failures.
//! - `f251–f255`: `input.review` Master-only binding, complete `ReviewUnit`
//!   map verification (partial/tampered/reordered rejected), and replay vs
//!   conflict checks.
//! - `f256–f260`: `Main.assess` host-only boundary (absent from `action::tools`
//!   and rejected as `UnlistedTool` if invoked by the model; `Op::Assess` is
//!   `pub(crate)` with no public write entry).
//! - `f261–f268`: `turn.replan` / `turn.end` host-only binding, field bounds,
//!   unicode reason preservation, replay vs conflict, and zero-effect failures.
//! - `f269–f278`: `conscious_query` cursor/filter guards, `conscious_update`
//!   create vs change arm exclusivity and strict approval non-confirmation,
//!   and `master_notify` basis/idempotency checks.
//!
//! API gaps explicitly surfaced by this snapshot (not masked or faked):
//! - `f238–f239`: `accept_text` and `accept_source` are separate typed Rust
//!   methods, so mixing both arms in one call is statically unreachable on the
//!   public API; legacy S1 `main_accept` still accepts both `(text, source)`
//!   for `Origin::Accept`.
//! - `f242`: `settings_activate` takes `(token, key, staged)` with no caller
//!   `expected_rev` parameter.
//! - `f245–f246`: `turn_resume` takes `(token, key, step)` with no paired
//!   `grant_id?` / `increment?` parameters; top-up is split into separate
//!   `grant_quota` and `auto_grant_quota` methods.
//! - `f249–f250`: `renew_turn` binds `expected: &CallStatus` and `basis: &str`
//!   without a separate `expected_rev: u64` parameter.
//! - `f253–f255`: `input_review` / `review_input_units` do not take
//!   `expected_rev`, `basis`, or `decision` enum parameters.

use super::fixture::{KEY, Peer, WAIT, answer, bounded, calls, close, limits};
use super::text_fixture::{
    TextDomain, accept_and_claim, enable_fixture_isolation, fixture_tokens, open_fixture,
    stage_and_activate, text_settings,
};
use crate::action;
use crate::call::{CallState, Calls, Limit, Limits, now_ms, set_test_time};
use crate::log::MAX_PAGE;
use crate::main::ReviewUnit;
use crate::queue::{Config, Lane, Queue};
use crate::runtime::{AutoRenew, Mode, Runtime, Settings, StepRef, Yield};
use crate::{Error, SourceId};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

macro_rules! cases {
    ($($name:ident => $body:expr;)*) => {$(
        #[test]
        fn $name() {
            bounded(stringify!($name), || $body);
        }
    )*};
}

// ----------------------------------------------------------------- helpers

struct TestClock(Arc<AtomicU64>);

impl TestClock {
    fn new(ms: u64) -> Self {
        set_test_time(Some(ms));
        Self(Arc::new(AtomicU64::new(ms)))
    }

    fn set(&self, ms: u64) {
        self.0.store(ms, Ordering::SeqCst);
        set_test_time(Some(ms));
    }

    fn shared(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.0)
    }
}

impl Drop for TestClock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

fn open_clocked(dir: &Path, clock: &TestClock) -> Queue {
    let shared = clock.shared();
    let config = Config {
        hook: Some(Arc::new(move |point| {
            if matches!(point, "writer_started" | "before_dispatch") {
                set_test_time(Some(shared.load(Ordering::SeqCst)));
            }
        })),
        ..Config::default()
    };
    Queue::open(dir, config).expect("open clocked queue")
}

fn call(id: &str, name: &str, args: &Value) -> String {
    calls(&[(id, name, &args.to_string())])
}

fn wire_authorized_ref(body: &Value) -> String {
    let msgs = body["messages"].as_array().expect("messages array");
    for msg in msgs {
        if msg["role"] != "system" {
            continue;
        }
        if let Some(raw) = msg["content"].as_str()
            && let Ok(parsed) = serde_json::from_str::<Value>(raw)
            && let Some(r) = parsed["authorized_source"]["ref"].as_str()
        {
            return r.to_owned();
        }
    }
    panic!("trusted system block missing authorized_source.ref");
}

fn discover_ref(q: &Queue, d: &TextDomain, step: &StepRef, call_id: &str) -> (StepRef, String) {
    let before = d.peer.count();
    d.peer.reply(call(call_id, "log_list", &json!({})));
    let next_step = match Runtime::new(q, d.token()).advance(step, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => panic!("{call_id}: expected Yield::Next, got {other:?}"),
    };
    let auth_ref = wire_authorized_ref(&d.peer.bodies()[before]);
    (next_step, auth_ref)
}

fn latest_tool_json(q: &Queue, token: &str, owner: &SourceId) -> Value {
    let tv = q.turn(token, owner).expect("turn view");
    let raw = &tv
        .reads
        .last()
        .expect("tool evidence")
        .result
        .as_ref()
        .expect("settled result")
        .content;
    serde_json::from_str(raw).unwrap_or_else(|e| panic!("tool JSON parse error: {e} ({raw})"))
}

fn sized_settings(peer: &Peer, window: u64, input: u64, mode: Mode, allowance: u64) -> Settings {
    let mut cfg = text_settings(limits(peer.port()));
    cfg.mode = mode;
    cfg.allowance = allowance;
    cfg.budget.configured = Limits {
        window: Limit::Known(window),
        input: Limit::Known(input),
        output: Limit::Known(2048),
    };
    cfg.budget.output = 2048;
    cfg.budget.reasoning = 0;
    cfg.budget.growth = 0;
    cfg.budget.safety = 512;
    cfg
}

/// ~5.8 KB UTF-8 (41 CJK chars × 3 bytes × 47), matching the proven d02
/// indivisible input size: exceeds `U_small = min(8400, 11000-2048)-512` with
/// base context (parks on `Capacity`) yet fits default settings' native
/// `I=14000` window, so explicit `turn.replan` has a legitimate success arm.
fn indivisible_prompt() -> String {
    let chunk =
        "不可拆分评审材料：单写入线程串行提交、实时授权复验、显式重规划移交与冷重启幂等核对。";
    chunk.repeat(47)
}

// --------------------------------------------------- 1. f238–f239 main.accept

/// f238–f239: `accept_text` and `accept_source` are disjoint typed input arms.
/// Verifies host-only binding, empty/unicode/repeat/replay/conflict rules,
/// missing/foreign source rejection, and zero side effects on failures.
fn contract_f238_f239_main_accept_disjoint_arms() {
    let d = TextDomain::new();
    let foreign = TextDomain::new();
    let q = d.open_queue();
    let fq = foreign.open_queue();
    let tok = d.token();

    // Host-only: guest q, grant admin g, and fixture speaker/observer denied.
    let (speaker, observer) = fixture_tokens();
    enable_fixture_isolation(&q, tok, 1, false).expect("enable fixture");
    let fx = open_fixture(&q, tok, &speaker, &observer, false).expect("open fixture");
    for (who, bad_tok) in [
        ("guest_q", d.creds.q.as_str()),
        ("grant_g", d.creds.g.as_str()),
        ("speaker", speaker.as_str()),
        ("observer", observer.as_str()),
    ] {
        assert_eq!(
            q.accept_text(bad_tok, &format!("c-acc-t-{who}"), "hi"),
            Err(Error::Denied),
            "{who}: accept_text denied"
        );
        assert_eq!(
            q.accept_source(
                bad_tok,
                &format!("c-acc-s-{who}"),
                &SourceId("missing".into())
            ),
            Err(Error::Denied),
            "{who}: accept_source denied"
        );
    }
    drop(fx);

    let before = q.session(tok).expect("session before");
    assert!(before.inputs.is_empty());

    // f238 text arm: empty/whitespace rejected with zero effects.
    for (label, bad) in [("empty", ""), ("spaces", "   \n\t  ")] {
        assert_eq!(
            q.accept_text(tok, &format!("c-empty-{label}"), bad),
            Err(Error::Invalid),
            "accept_text rejects {label}"
        );
    }
    assert!(
        q.session(tok)
            .expect("session after empty")
            .inputs
            .is_empty(),
        "empty accept_text leaves zero inputs"
    );

    // f238 positive: unicode + repeated text + same-key replay vs conflict.
    let uni = "合同文本甲🙂Z";
    let r1 = q.accept_text(tok, "c-txt-1", uni).expect("accept unicode");
    let r1_replay = q
        .accept_text(tok, "c-txt-1", uni)
        .expect("same-key same-payload replay");
    assert_eq!(r1_replay.source_id, r1.source_id);
    assert_eq!(r1_replay.tx_seq, r1.tx_seq);
    assert_eq!(
        q.accept_text(tok, "c-txt-1", "different payload"),
        Err(Error::Conflict),
        "same-key different payload fails Conflict"
    );
    let r2 = q
        .accept_text(tok, "c-txt-2", uni)
        .expect("repeated text distinct key");
    assert_ne!(
        r2.source_id, r1.source_id,
        "repeated text under distinct key creates distinct input"
    );

    // f239 authorized_source arm: missing and foreign-domain sources rejected.
    let foreign_src = fq
        .accept_text(foreign.token(), "c-foreign-src", "foreign original")
        .expect("foreign accept")
        .source_id;
    let inputs_before_bad_src = q.session(tok).expect("session").inputs.len();
    for (label, bad_src) in [
        ("missing", SourceId("src-does-not-exist".into())),
        ("foreign_domain", foreign_src),
    ] {
        assert!(
            q.accept_source(tok, &format!("c-bad-src-{label}"), &bad_src)
                .is_err(),
            "accept_source rejects {label}"
        );
    }
    assert_eq!(
        q.session(tok).expect("session").inputs.len(),
        inputs_before_bad_src,
        "rejected accept_source adds zero inputs"
    );

    // f239 positive: valid owned source accepted once, replays idempotently,
    // rejects same key with different source, and rejects whitespace-only source.
    let src_ok = q
        .submit(Lane::Normal, tok, "c-orig-ok", "授权原件内容", None)
        .expect("submit orig")
        .wait(WAIT)
        .expect("commit orig")
        .source_id;
    let src_blank = q
        .submit(Lane::Normal, tok, "c-orig-blank", "   ", None)
        .expect("submit blank")
        .wait(WAIT)
        .expect("commit blank")
        .source_id;
    assert_eq!(
        q.accept_source(tok, "c-acc-blank", &src_blank),
        Err(Error::Invalid),
        "whitespace-only authorized source rejected"
    );
    let rs1 = q
        .accept_source(tok, "c-acc-src-1", &src_ok)
        .expect("accept valid source");
    let rs1_replay = q
        .accept_source(tok, "c-acc-src-1", &src_ok)
        .expect("accept_source replay");
    assert_eq!(rs1_replay.source_id, rs1.source_id);
    assert_eq!(
        q.accept_source(tok, "c-acc-src-1", &r1.source_id),
        Err(Error::Conflict),
        "accept_source same key different source fails Conflict"
    );

    close(fq);
    close(q);
}

// -------------------------------------------- 2. f240–f242 settings stage/act

/// f240–f242: `settings.stage` / `settings.activate` host-only binding,
/// invalid candidate rejection preserving active settings, staged vs active
/// separation, superseded/foreign/wrong-kind IDs, and no auto-activation.
fn contract_f240_f242_settings_stage_and_activate() {
    let d = TextDomain::new();
    let foreign = TextDomain::new();
    let q = d.open_queue();
    let fq = foreign.open_queue();
    let tok = d.token();

    // Activate initial valid baseline (small window to test no auto-activation).
    let base_cfg = sized_settings(&d.peer, 11_000, 8_400, Mode::Default, 6);
    stage_and_activate(&q, tok, "s-base", base_cfg).expect("activate base");
    let base_sess = q.session(tok).expect("base session");
    let base_rev = base_sess.settings_rev;

    // Park input A on Capacity under base settings.
    let (ra, step_a) = accept_and_claim(&q, tok, "s-a", &indivisible_prompt()).expect("claim A");
    assert_eq!(
        Runtime::new(&q, tok).advance(&step_a, KEY.into()),
        Ok(Yield::Wait("Capacity".into()))
    );
    let parked_a = q.turn(tok, &ra.source_id).expect("parked A").step;

    // Host-only: guest q, admin g, fixture speaker/observer denied.
    let good_cfg = d.default_settings();
    let (speaker, observer) = fixture_tokens();
    enable_fixture_isolation(&q, tok, 1, false).expect("enable fixture");
    let fx = open_fixture(&q, tok, &speaker, &observer, false).expect("open fixture");
    for (who, bad_tok) in [
        ("guest_q", d.creds.q.as_str()),
        ("grant_g", d.creds.g.as_str()),
        ("speaker", speaker.as_str()),
        ("observer", observer.as_str()),
    ] {
        assert_eq!(
            q.settings_stage(bad_tok, &format!("s-bad-{who}"), good_cfg.clone()),
            Err(Error::Denied),
            "{who}: settings_stage denied"
        );
    }
    drop(fx);

    // Invalid candidates rejected; active settings_rev and staged stay intact.
    let mut bad_allowance = good_cfg.clone();
    bad_allowance.allowance = 0;
    let mut bad_page = good_cfg.clone();
    bad_page.page_bytes = MAX_PAGE + 1;
    let mut bad_instr = good_cfg.clone();
    bad_instr.instructions = "   ".into();
    let mut bad_retained = good_cfg.clone();
    bad_retained.retained_groups = 0;
    let mut bad_auto = good_cfg.clone();
    bad_auto.auto_renew = Some(AutoRenew {
        batch_size: 0,
        max_batches: 1,
        renewal_window_ms: 1000,
    });
    let mut bad_model = good_cfg.clone();
    bad_model.limits.model = "wrong-model".into();

    for (label, cfg, expected) in [
        ("allowance_0", bad_allowance, Error::Invalid),
        ("page_gt_max", bad_page, Error::Invalid),
        ("blank_instructions", bad_instr, Error::Invalid),
        ("retained_0", bad_retained, Error::Invalid),
        ("auto_renew_batch_0", bad_auto, Error::Invalid),
        ("unsupported_model", bad_model, Error::Unsupported),
    ] {
        assert_eq!(
            q.settings_stage(tok, &format!("s-inv-{label}"), cfg),
            Err(expected),
            "invalid candidate {label}"
        );
    }
    let after_inv = q.session(tok).expect("session after invalid");
    assert_eq!(after_inv.settings_rev, base_rev);
    assert_eq!(after_inv.staged, None);

    // Staging valid cfg1 does NOT change active settings_rev or activate A.
    let staged1 = q
        .settings_stage(tok, "s-stage-1", good_cfg.clone())
        .expect("stage 1");
    let s1 = q.session(tok).expect("session after stage 1");
    assert_eq!(s1.settings_rev, base_rev);
    assert_eq!(s1.staged.as_ref(), Some(&staged1.source_id));
    assert_eq!(s1.active, None);

    // Same-key replay vs different-payload conflict.
    assert_eq!(
        q.settings_stage(tok, "s-stage-1", good_cfg.clone()),
        Ok(staged1.clone())
    );
    let mut other_cfg = good_cfg.clone();
    other_cfg.allowance = good_cfg.allowance + 1;
    assert_eq!(
        q.settings_stage(tok, "s-stage-1", other_cfg.clone()),
        Err(Error::Conflict)
    );

    // Wrong-kind (text input ID), missing ID, foreign staged ID all rejected.
    let foreign_staged = fq
        .settings_stage(foreign.token(), "f-stage", foreign.default_settings())
        .expect("foreign stage")
        .source_id;
    for (label, bad_id) in [
        ("wrong_kind_text", ra.source_id.clone()),
        ("missing", SourceId("missing-stage".into())),
        ("foreign_domain", foreign_staged),
    ] {
        assert_eq!(
            q.settings_activate(tok, &format!("s-act-bad-{label}"), &bad_id),
            Err(Error::Conflict),
            "settings_activate rejects {label}"
        );
    }

    // Staging cfg2 supersedes staged1; activating staged1 is rejected.
    let staged2 = q
        .settings_stage(tok, "s-stage-2", other_cfg)
        .expect("stage 2");
    assert_eq!(
        q.settings_activate(tok, "s-act-old", &staged1.source_id),
        Err(Error::Conflict),
        "superseded staged settings cannot be activated"
    );
    let act2 = q
        .settings_activate(tok, "s-act-2", &staged2.source_id)
        .expect("activate 2");
    assert_eq!(
        q.settings_activate(tok, "s-act-2", &staged2.source_id),
        Ok(act2),
        "settings_activate same-key replay is idempotent"
    );
    assert_eq!(
        q.settings_activate(tok, "s-act-2", &staged1.source_id),
        Err(Error::Conflict),
        "settings_activate same-key different ID fails Conflict"
    );

    // Switch advanced settings_rev and cleared staged, with ZERO auto-activation.
    let after_act = q.session(tok).expect("session after activate");
    assert!(after_act.settings_rev > base_rev);
    assert_eq!(after_act.staged, None);
    assert_eq!(after_act.active, None);
    assert_eq!(d.peer.count(), 0);
    let tv_a = q.turn(tok, &ra.source_id).expect("turn A after switch");
    assert_eq!(tv_a.step, parked_a);
    assert_eq!(tv_a.parked.as_deref(), Some("Capacity"));

    close(fq);
    close(q);
}

// ----------------------------------------- 3. f243–f246 turn.resume & quota

/// f243–f246: `turn_resume` host-only binding, revision/target guards,
/// uncleared-wait refusal, `grant_quota` / `auto_grant_quota` checks, and
/// `AutoRenew` closed-schema all-or-nothing deserialization.
fn contract_f243_f246_turn_resume_and_paired_quota_schema() {
    // AutoRenew closed schema: all fields present succeeds; partial/extra fails.
    assert!(
        serde_json::from_value::<AutoRenew>(json!({
            "batch_size": 2,
            "max_batches": 3,
            "renewal_window_ms": 5000
        }))
        .is_ok()
    );
    for (label, bad) in [
        (
            "missing_window",
            json!({ "batch_size": 2, "max_batches": 3 }),
        ),
        (
            "missing_max",
            json!({ "batch_size": 2, "renewal_window_ms": 5000 }),
        ),
        (
            "missing_batch",
            json!({ "max_batches": 3, "renewal_window_ms": 5000 }),
        ),
        (
            "null_batch",
            json!({ "batch_size": null, "max_batches": 3, "renewal_window_ms": 5000 }),
        ),
        (
            "extra_field",
            json!({ "batch_size": 2, "max_batches": 3, "renewal_window_ms": 5000, "extra": 1 }),
        ),
    ] {
        assert!(
            serde_json::from_value::<AutoRenew>(bad).is_err(),
            "AutoRenew rejects {label}"
        );
    }

    let d = TextDomain::new();
    let q = d.open_queue();
    let tok = d.token();
    let mut cfg = d.default_settings();
    cfg.allowance = 1;
    stage_and_activate(&q, tok, "r-cfg", cfg).expect("activate");

    // Exhaust allowance=1 so turn parks on Quota (step 0 uses tool, step 1 parks).
    let (ra, step0) = accept_and_claim(&q, tok, "r-a", "查一下日志").expect("claim A");
    let (step1, _) = discover_ref(&q, &d, &step0, "r_list");
    assert_eq!(
        Runtime::new(&q, tok).advance(&step1, KEY.into()),
        Ok(Yield::Wait("Quota".into()))
    );
    let parked = q.turn(tok, &ra.source_id).expect("parked Quota").step;

    // Host-only: guest q, admin g, fixture speaker/observer denied.
    let (speaker, observer) = fixture_tokens();
    enable_fixture_isolation(&q, tok, 1, false).expect("enable fixture");
    let fx = open_fixture(&q, tok, &speaker, &observer, false).expect("open fixture");
    for (who, bad_tok) in [
        ("guest_q", d.creds.q.as_str()),
        ("grant_g", d.creds.g.as_str()),
        ("speaker", speaker.as_str()),
        ("observer", observer.as_str()),
    ] {
        assert_eq!(
            q.turn_resume(bad_tok, &format!("r-res-{who}"), &parked),
            Err(Error::Denied),
            "{who}: turn_resume denied"
        );
        assert_eq!(
            q.grant_quota(bad_tok, &format!("r-gq-{who}"), &parked, 1),
            Err(Error::Denied),
            "{who}: grant_quota denied"
        );
        assert_eq!(
            q.auto_grant_quota(bad_tok, &format!("r-agq-{who}"), &parked),
            Err(Error::Denied),
            "{who}: auto_grant_quota denied"
        );
    }
    drop(fx);

    // Uncleared Quota wait blocks turn_resume.
    assert_eq!(
        q.turn_resume(tok, "r-resume-before-grant", &parked),
        Err(Error::Conflict),
        "turn_resume cannot clear Quota wait"
    );

    // Stale / future / wrong-role / missing-owner StepRefs rejected.
    let mut stale = parked.clone();
    stale.revision -= 1;
    let mut future = parked.clone();
    future.revision += 99;
    let mut wrong_role = parked.clone();
    wrong_role.role = "Other".into();
    let mut wrong_owner = parked.clone();
    wrong_owner.owner = SourceId("nonexistent".into());
    for (label, bad_step) in [
        ("stale", stale),
        ("future", future),
        ("wrong_role", wrong_role),
        ("wrong_owner", wrong_owner),
    ] {
        assert!(
            q.turn_resume(tok, &format!("r-bad-{label}"), &bad_step)
                .is_err(),
            "turn_resume rejects {label}"
        );
    }

    // auto_grant_quota denied without configured auto_renew policy.
    assert_eq!(
        q.auto_grant_quota(tok, "r-auto-no-policy", &parked),
        Err(Error::Denied)
    );

    // grant_quota rejects zero and overflow increments; zero side effects.
    assert_eq!(
        q.grant_quota(tok, "r-grant-zero", &parked, 0),
        Err(Error::Invalid)
    );
    assert_eq!(
        q.grant_quota(tok, "r-grant-overflow", &parked, u64::MAX),
        Err(Error::Invalid)
    );
    assert_eq!(q.turn(tok, &ra.source_id).expect("turn").allowance, 1);

    // Valid grant_quota (+2) updates allowance once; duplicate key does not re-increment.
    let gq = q
        .grant_quota(tok, "r-grant-ok", &parked, 2)
        .expect("grant_quota +2");
    assert_eq!(
        q.grant_quota(tok, "r-grant-ok", &parked, 2),
        Ok(gq),
        "duplicate grant_quota replays without extra increment"
    );
    let after_grant = q.turn(tok, &ra.source_id).expect("after grant");
    assert_eq!(after_grant.allowance, 3, "used=1 + extra=2");
    assert!(after_grant.waits.is_empty());

    // Now turn_resume clears parked state and finishes cleanly.
    let resumed = q
        .turn_resume(tok, "r-resume-ok", &after_grant.step)
        .expect("turn_resume after grant");
    d.peer.reply(answer("续额后完成。"));
    assert!(matches!(
        Runtime::new(&q, tok).advance(&resumed, KEY.into()),
        Ok(Yield::Output(_))
    ));
    assert_eq!(
        q.grant_quota(tok, "r-grant-after-done", &resumed, 1),
        Err(Error::Conflict),
        "grant_quota rejected without Quota wait"
    );

    close(q);
}

// ---------------------------------- 4. f247–f250 call.renew vs turn.replan

/// f247–f250: `call.renew` (`renew_turn`) and `turn.replan` (`turn_replan_at`)
/// never substitute for each other on either `Capacity` or `ExpiredUnsent`.
fn contract_f247_f250_call_renew_not_turn_replan() {
    let base_ms = now_ms().expect("clock");
    let clock = TestClock::new(base_ms);

    // Part A: On ExpiredUnsent, turn_replan_at MUST fail; only renew_turn issues gen 1.
    let d = TextDomain::new();
    let q = open_clocked(&d.dir, &clock);
    stage_and_activate(&q, d.token(), "rn-cfg1", d.default_settings()).expect("cfg1");
    let (ra, step0) = accept_and_claim(&q, d.token(), "rn-a", "续期测试").expect("claim");
    // Wrong credential commits Prepared without sending.
    assert_eq!(
        Runtime::new(&q, d.token()).advance(&step0, "wrong-cred".into()),
        Err(Error::Denied)
    );
    let prep = q
        .call_snapshot(d.token(), &step0.slot())
        .expect("snapshot")
        .expect("Prepared present");
    assert_eq!(prep.state, CallState::Prepared);
    assert_eq!(prep.slot.generation, 0);
    close(q);

    // Advance past deadline and reopen so Call transitions to Closed ExpiredUnsent.
    clock.set(prep.deadline_ms.saturating_add(1));
    let q = open_clocked(&d.dir, &clock);
    let closed_status = q
        .call_status(d.token(), &step0.slot())
        .expect("call_status");
    assert_eq!(closed_status.snapshot.state, CallState::Closed);
    assert_eq!(
        closed_status.disposition,
        Some(crate::call::Disposition::ExpiredUnsent)
    );
    assert_eq!(
        Runtime::new(&q, d.token()).advance(&step0, KEY.into()),
        Ok(Yield::Wait("ExpiredUnsent".into()))
    );
    let parked = q.turn(d.token(), &ra.source_id).expect("parked").step;

    // Activate newer compatible settings; turn_replan_at still MUST NOT substitute for call.renew,
    // and turn_resume must refuse rather than silently rebinding under changed settings.
    stage_and_activate(&q, d.token(), "rn-cfg2", d.default_settings()).expect("cfg2");
    let new_rev = q.session(d.token()).expect("session").settings_rev;
    assert_eq!(
        q.turn_replan_at(d.token(), "rn-try-replan", &parked, new_rev),
        Err(Error::Conflict),
        "turn_replan_at must not substitute for call.renew on ExpiredUnsent"
    );
    assert_eq!(
        q.turn_resume(d.token(), "rn-resume-after-cfg2", &parked),
        Err(Error::Conflict),
        "turn_resume must refuse ExpiredUnsent after intervening settings change"
    );
    assert_eq!(
        q.call_snapshot(d.token(), &parked.slot())
            .expect("snap")
            .expect("old snap")
            .state,
        CallState::Closed
    );
    assert_eq!(d.peer.count(), 0, "refused replan/resume never transmits");
    close(q);

    // Part A2: Separate equivalent fresh ExpiredUnsent arm WITHOUT intervening settings change.
    // Proves authorized legitimate turn_resume + renew_turn issuing generation 1 idempotently.
    let d_ok = TextDomain::new();
    let q_ok = open_clocked(&d_ok.dir, &clock);
    stage_and_activate(&q_ok, d_ok.token(), "rn2-cfg1", d_ok.default_settings()).expect("cfg1");
    let (ra2, step2) = accept_and_claim(&q_ok, d_ok.token(), "rn2-a", "续期正例").expect("claim2");
    assert_eq!(
        Runtime::new(&q_ok, d_ok.token()).advance(&step2, "wrong-cred".into()),
        Err(Error::Denied)
    );
    let prep2 = q_ok
        .call_snapshot(d_ok.token(), &step2.slot())
        .expect("snapshot2")
        .expect("Prepared present2");
    assert_eq!(prep2.state, CallState::Prepared);
    assert_eq!(prep2.slot.generation, 0);
    close(q_ok);

    clock.set(prep2.deadline_ms.saturating_add(1));
    let q_ok = open_clocked(&d_ok.dir, &clock);
    let closed2 = q_ok
        .call_status(d_ok.token(), &step2.slot())
        .expect("call_status2");
    assert_eq!(closed2.snapshot.state, CallState::Closed);
    assert_eq!(
        closed2.disposition,
        Some(crate::call::Disposition::ExpiredUnsent)
    );
    assert_eq!(
        Runtime::new(&q_ok, d_ok.token()).advance(&step2, KEY.into()),
        Ok(Yield::Wait("ExpiredUnsent".into()))
    );
    let parked2 = q_ok
        .turn(d_ok.token(), &ra2.source_id)
        .expect("parked2")
        .step;

    // Resume only restores active slot without issuing a new Call.
    let resumed2 = q_ok
        .turn_resume(d_ok.token(), "rn2-resume", &parked2)
        .expect("turn_resume without settings change");
    assert_eq!(
        q_ok.call_snapshot(d_ok.token(), &resumed2.slot())
            .expect("snap2")
            .expect("old snap2")
            .state,
        CallState::Closed
    );

    // Host-only check on renew_turn: guest q & admin g denied.
    for (who, bad_tok) in [
        ("guest_q", d_ok.creds.q.as_str()),
        ("grant_g", d_ok.creds.g.as_str()),
    ] {
        assert_eq!(
            q_ok.renew_turn(
                bad_tok,
                &format!("rn2-bad-{who}"),
                &resumed2,
                &closed2,
                "expired_unsent"
            ),
            Err(Error::Denied),
            "{who}: renew_turn denied"
        );
    }

    // Wrong-owner StepRef rejected with zero new Calls.
    let mut wrong_step = resumed2.clone();
    wrong_step.owner = SourceId("other-owner".into());
    assert_eq!(
        q_ok.renew_turn(
            d_ok.token(),
            "rn2-wrong-owner",
            &wrong_step,
            &closed2,
            "expired_unsent"
        ),
        Err(Error::Conflict)
    );

    let renewed = q_ok
        .renew_turn(
            d_ok.token(),
            "rn2-ok",
            &resumed2,
            &closed2,
            "expired_unsent_renewal",
        )
        .expect("legitimate renew_turn without settings change");
    assert_eq!(renewed.slot.generation, 1);
    assert_eq!(renewed.state, CallState::Prepared);
    assert_eq!(
        q_ok.renew_turn(
            d_ok.token(),
            "rn2-ok",
            &resumed2,
            &closed2,
            "expired_unsent_renewal",
        ),
        Ok(renewed),
        "renew_turn replay is idempotent"
    );
    assert_eq!(d_ok.peer.count(), 0, "renew never transmits");
    close(q_ok);

    // Part B: On Capacity (no CallSnapshot), renew_turn cannot substitute for turn_replan_at.
    // The thread-local TestClock is still installed; open with the same hook so
    // writer and caller observe one consistent host clock.
    let d2 = TextDomain::new();
    let q2 = open_clocked(&d2.dir, &clock);
    stage_and_activate(
        &q2,
        d2.token(),
        "cap-small",
        sized_settings(&d2.peer, 11_000, 8_400, Mode::Default, 6),
    )
    .expect("small");
    let (rb, sb0) =
        accept_and_claim(&q2, d2.token(), "cap-b", &indivisible_prompt()).expect("claim");
    assert_eq!(
        Runtime::new(&q2, d2.token()).advance(&sb0, KEY.into()),
        Ok(Yield::Wait("Capacity".into()))
    );
    let parked_b = q2.turn(d2.token(), &rb.source_id).expect("parked B").step;
    assert_eq!(
        q2.call_snapshot(d2.token(), &parked_b.slot())
            .expect("no snap"),
        None,
        "Capacity park has no predecessor CallSlot for call.renew"
    );
    stage_and_activate(&q2, d2.token(), "cap-big", d2.default_settings()).expect("big");
    let big_rev = q2.session(d2.token()).expect("big sess").settings_rev;
    let replanned_b = q2
        .turn_replan_at(d2.token(), "cap-replan-ok", &parked_b, big_rev)
        .expect("turn_replan_at succeeds on Capacity");
    assert_eq!(replanned_b.owner, parked_b.owner);
    assert_eq!(
        replanned_b.generation, 0,
        "Capacity replan has no prior Call"
    );
    assert!(replanned_b.revision > parked_b.revision);
    let tv_b = q2.turn(d2.token(), &rb.source_id).expect("replanned B");
    assert_eq!(tv_b.parked, None);
    assert!(tv_b.waits.is_empty());
    assert_eq!(tv_b.settings_rev, big_rev);
    assert_eq!(
        q2.turn_replan_at(d2.token(), "cap-replan-ok", &parked_b, big_rev),
        Ok(replanned_b.clone()),
        "turn_replan_at replay is idempotent"
    );
    assert_eq!(
        q2.call_snapshot(d2.token(), &replanned_b.slot())
            .expect("no snap after replan"),
        None,
        "turn.replan issues no Call; call.renew remains the only Call-issuing arm"
    );
    assert_eq!(d2.peer.count(), 0, "replan never transmits");
    close(q2);
}

// -------------------------------------------- 5. f251–f255 input.review

/// f251–f255: `input.review` is Master-only, verifies the complete
/// `ReviewUnit` map (rejects partial/tampered/reordered), and enforces replay
/// vs conflict semantics with zero side effects on failure.
fn contract_f251_f255_input_review_master_only() {
    // ReviewUnit closed schema check.
    assert!(
        serde_json::from_value::<ReviewUnit>(json!({
            "id": "u1",
            "source": "s1",
            "revision": 1,
            "start": 0,
            "end": 1,
            "extra": true
        }))
        .is_err()
    );

    let d = TextDomain::new();
    let foreign = TextDomain::new();
    let q = d.open_queue();
    let fq = foreign.open_queue();
    let tok = d.token();

    let r = q
        .accept_text(tok, "rv-in", "第一句。第二句？第三句！")
        .expect("accept multi-unit input");
    let foreign_id = fq
        .accept_text(foreign.token(), "rv-f-in", "外来输入。")
        .expect("foreign accept")
        .source_id;
    let units = q.review_units(tok, &r.source_id).expect("review_units");
    assert!(units.len() >= 2, "expected multiple review units");

    // Master-only: guest q, admin g, fixture speaker/observer all denied.
    let (speaker, observer) = fixture_tokens();
    enable_fixture_isolation(&q, tok, 1, false).expect("enable fixture");
    let fx = open_fixture(&q, tok, &speaker, &observer, false).expect("open fixture");
    for (who, bad_tok) in [
        ("guest_q", d.creds.q.as_str()),
        ("grant_g", d.creds.g.as_str()),
        ("speaker", speaker.as_str()),
        ("observer", observer.as_str()),
    ] {
        assert_eq!(
            q.review_units(bad_tok, &r.source_id),
            Err(Error::Denied),
            "{who}: review_units denied"
        );
        assert_eq!(
            q.input_review(bad_tok, &format!("rv-d1-{who}"), &r.source_id),
            Err(Error::Denied),
            "{who}: input_review denied"
        );
        assert_eq!(
            q.review_input_units(bad_tok, &format!("rv-d2-{who}"), &r.source_id, &units),
            Err(Error::Denied),
            "{who}: review_input_units denied"
        );
    }
    drop(fx);

    // Unknown / foreign-domain SourceId rejected.
    assert_eq!(
        q.input_review(tok, "rv-missing", &SourceId("no-such".into())),
        Err(Error::Denied)
    );
    assert_eq!(
        q.input_review(tok, "rv-foreign", &foreign_id),
        Err(Error::Denied)
    );

    // Partial, empty, tampered, and reordered ReviewUnit slices rejected.
    let partial = &units[..units.len() - 1];
    let mut reordered = units.clone();
    reordered.swap(0, 1);
    let mut tampered = units.clone();
    tampered[0].id = "forged-unit-id".into();
    for (label, bad_units) in [
        ("empty", [].as_slice()),
        ("partial", partial),
        ("reordered", reordered.as_slice()),
        ("tampered", tampered.as_slice()),
    ] {
        assert_eq!(
            q.review_input_units(tok, &format!("rv-bad-{label}"), &r.source_id, bad_units),
            Err(Error::Conflict),
            "review_input_units rejects {label}"
        );
    }
    assert!(
        !q.session(tok)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == r.source_id)
            .expect("input")
            .reviewed,
        "failed reviews must leave reviewed=false"
    );

    // Valid complete map marks reviewed=true; replay ok; repeat/changed key conflicts.
    let ok = q
        .review_input_units(tok, "rv-ok", &r.source_id, &units)
        .expect("review_input_units ok");
    assert_eq!(
        q.review_input_units(tok, "rv-ok", &r.source_id, &units),
        Ok(ok),
        "same-key same-units replay returns identical receipt"
    );
    assert_eq!(
        q.review_input_units(tok, "rv-ok", &r.source_id, partial),
        Err(Error::Conflict),
        "same-key changed units fails Conflict"
    );
    assert_eq!(
        q.input_review(tok, "rv-again", &r.source_id),
        Err(Error::Conflict),
        "already-reviewed input cannot be reviewed again"
    );
    assert!(
        q.session(tok)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == r.source_id)
            .expect("input")
            .reviewed
    );

    close(fq);
    close(q);
}

// -------------------------------------------- 6. f256–f260 Main.assess

/// f256–f260: `Main.assess` is strictly host-internal (`Op::Assess` is
/// `pub(crate)`). Neither `Main.assess` nor any governance/review entry is
/// exposed in `action::tools()`, and model calls to them fail `UnlistedTool`
/// with zero side effects.
fn contract_f256_f260_main_assess_host_only() {
    let tools = action::tools();
    let tool_names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t["function"]["name"].as_str())
        .collect();
    for forbidden in [
        "Main.assess",
        "main_assess",
        "assess",
        "input.review",
        "input_review",
        "settings.stage",
        "settings.activate",
        "turn.resume",
        "call.renew",
        "turn.replan",
        "turn.end",
    ] {
        assert!(
            !tool_names.contains(&forbidden),
            "host/control entry `{forbidden}` must not appear in model tools"
        );
    }

    let d = TextDomain::new();
    let q = d.open_queue();
    let tok = d.token();
    stage_and_activate(&q, tok, "ma-cfg", d.default_settings()).expect("activate");
    let (r, step) = accept_and_claim(&q, tok, "ma-t", "不要修改状态").expect("claim");

    // 1) Dotted host-only names ("Main.assess", "input.review") are invalid on the
    //    tool wire; provider::native_calls rejects them and parks InvalidResponse
    //    before any local tool registration or execution occurs.
    d.peer.reply(calls(&[
        (
            "try_assess",
            "Main.assess",
            r#"{"input_seq":1,"decision":"unrelated"}"#,
        ),
        (
            "try_review",
            "input.review",
            r#"{"input_seq":1,"decision":"unrelated"}"#,
        ),
    ]));
    assert_eq!(
        Runtime::new(&q, tok).advance(&step, KEY.into()),
        Ok(Yield::Wait("InvalidResponse".into())),
        "dotted host-only tool names must park InvalidResponse before execution"
    );
    let tv_dotted = q.turn(tok, &r.source_id).expect("turn after dotted names");
    assert!(
        tv_dotted.reads.is_empty(),
        "invalid wire tool names must not register or execute any read/tool"
    );
    assert!(
        !q.session(tok)
            .expect("sess")
            .inputs
            .iter()
            .find(|i| i.owner == r.source_id)
            .expect("input")
            .reviewed,
        "dotted model tool attempts must never mark input reviewed"
    );
    close(q);

    // 2) Wire-valid unadvertised names ("main_assess", "input_review") pass wire
    //    parsing and are explicitly denied at role dispatch as UnlistedTool with
    //    zero state mutation.
    let d2 = TextDomain::new();
    let q2 = d2.open_queue();
    let tok2 = d2.token();
    stage_and_activate(&q2, tok2, "ma-cfg-2", d2.default_settings()).expect("activate 2");
    let (r2, step2) = accept_and_claim(&q2, tok2, "ma-t-2", "不要修改状态").expect("claim 2");
    let sess_before = q2.session(tok2).expect("sess2 before");
    d2.peer.reply(calls(&[
        (
            "try_assess_valid_wire",
            "main_assess",
            r#"{"input_seq":1,"decision":"unrelated"}"#,
        ),
        (
            "try_review_valid_wire",
            "input_review",
            r#"{"input_seq":1,"decision":"unrelated"}"#,
        ),
    ]));
    assert!(matches!(
        Runtime::new(&q2, tok2).advance(&step2, KEY.into()),
        Ok(Yield::Next(_))
    ));
    let tv2 = q2.turn(tok2, &r2.source_id).expect("turn 2");
    assert_eq!(tv2.reads.len(), 2);
    for ev in &tv2.reads {
        let parsed: Value =
            serde_json::from_str(&ev.result.as_ref().expect("res").content).expect("json");
        assert_eq!(parsed["error"], json!("UnlistedTool"));
    }
    let sess_after = q2.session(tok2).expect("sess2 after");
    assert_eq!(sess_after.work, sess_before.work);
    assert_eq!(sess_after.notices, sess_before.notices);
    assert!(
        !sess_after
            .inputs
            .iter()
            .find(|i| i.owner == r2.source_id)
            .expect("input 2")
            .reviewed,
        "wire-valid unadvertised tool attempts must never mark input reviewed"
    );
    close(q2);
}

// ----------------------------------------- 7. f261–f268 turn.replan / turn.end

/// f261–f268: `turn_end_with_reason` field bounds, host-only binding, unicode
/// reason preservation, idempotency, and same-key changed-reason conflict.
fn contract_f261_f268_turn_end_bounds_and_isolation() {
    let d = TextDomain::new();
    let q = d.open_queue();
    let tok = d.token();
    stage_and_activate(&q, tok, "te-cfg", d.default_settings()).expect("activate");
    let (ra, step) = accept_and_claim(&q, tok, "te-a", "待终止任务").expect("claim");

    // Empty / whitespace reason rejected; turn remains active and open.
    for (label, bad_reason) in [("empty", ""), ("whitespace", "  \n\t ")] {
        assert_eq!(
            q.turn_end_with_reason(tok, &format!("te-bad-{label}"), &step, bad_reason),
            Err(Error::Invalid),
            "turn_end_with_reason rejects {label} reason"
        );
    }
    assert_eq!(
        q.session(tok).expect("sess").active.as_ref(),
        Some(&ra.source_id)
    );

    // Non-Master denied.
    for (who, bad_tok) in [
        ("guest_q", d.creds.q.as_str()),
        ("grant_g", d.creds.g.as_str()),
    ] {
        assert_eq!(
            q.turn_end_with_reason(bad_tok, &format!("te-d-{who}"), &step, "user_cancelled"),
            Err(Error::Denied)
        );
    }

    // Wrong role / stale revision rejected.
    let mut wrong_role = step.clone();
    wrong_role.role = "Other".into();
    let mut stale = step.clone();
    stale.revision -= 1;
    assert_eq!(
        q.turn_end_with_reason(tok, "te-role", &wrong_role, "ok"),
        Err(Error::Conflict)
    );
    assert_eq!(
        q.turn_end_with_reason(tok, "te-stale", &stale, "ok"),
        Err(Error::Conflict)
    );

    // Valid unicode reason closes turn, replays identically, rejects changed reason.
    let reason = "用户主动终止甲🙂";
    let rc = q
        .turn_end_with_reason(tok, "te-ok", &step, reason)
        .expect("turn_end_with_reason ok");
    assert_eq!(
        q.turn_end_with_reason(tok, "te-ok", &step, reason),
        Ok(rc),
        "same-key same-reason replays identically"
    );
    assert_eq!(
        q.turn_end_with_reason(tok, "te-ok", &step, "other_reason"),
        Err(Error::Conflict),
        "same-key changed reason fails Conflict"
    );
    let tv = q.turn(tok, &ra.source_id).expect("ended turn");
    assert_eq!(tv.parked.as_deref(), Some("Cancelled"));
    assert_eq!(tv.end_reason.as_deref(), Some(reason));
    let sess = q.session(tok).expect("sess after end");
    assert_eq!(sess.active, None);
    assert!(
        sess.inputs
            .iter()
            .any(|i| i.owner == ra.source_id && i.closed)
    );

    close(q);
}

// ------------------------- 8. f269–f278 query, update & master_notify arms

/// f269–f278: `conscious_query` cursor/filter validation, `conscious_update`
/// create-vs-change arm exclusivity & strict unapproved commitment barrier,
/// and `master_notify` basis/message/idempotency rules.
fn contract_f269_f278_query_update_and_notify_contracts() {
    let d = TextDomain::new();
    let q = d.open_queue();
    let tok = d.token();
    let mut cfg = d.default_settings();
    cfg.mode = Mode::Strict;
    stage_and_activate(&q, tok, "qun-cfg", cfg).expect("activate Strict");

    let rec = q
        .accept_notice(
            tok,
            "qun-in",
            "记录承诺并发布一条本地提醒甲🙂",
            "origin-c",
            "purpose-c",
            "opp-c",
        )
        .expect("accept_notice");
    let step0 = q
        .claim_text(tok, "qun-claim", &rec.source_id)
        .expect("claim");
    let (mut cur, auth_ref) = discover_ref(&q, &d, &step0, "qun_list");

    // f269–f270 conscious_query: tampered cursor rejected.
    d.peer.reply(call(
        "q_bad_cur",
        "conscious_query",
        &json!({ "cursor": "forged-cursor" }),
    ));
    cur = match Runtime::new(&q, tok).advance(&cur, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => panic!("expected Next, got {other:?}"),
    };
    assert_eq!(
        latest_tool_json(&q, tok, &rec.source_id)["error"],
        json!("ResyncRequired")
    );

    // f271–f276 conscious_update: create vs change arm exclusivity & unknown op/kind.
    let invalid_updates = [
        (
            "bad_op",
            json!({ "op": "bogus", "basis": auth_ref, "delta": "d" }),
        ),
        (
            "create_no_kind",
            json!({ "op": "create", "basis": auth_ref, "delta": "d" }),
        ),
        (
            "create_with_target",
            json!({ "op": "create", "kind": "tracking", "target": "w1", "basis": auth_ref, "delta": "d" }),
        ),
        (
            "create_with_rev",
            json!({ "op": "create", "kind": "tracking", "expected_rev": 1, "basis": auth_ref, "delta": "d" }),
        ),
        (
            "change_with_kind",
            json!({ "op": "progress", "kind": "tracking", "target": "w1", "expected_rev": 1, "basis": auth_ref, "delta": "d" }),
        ),
        (
            "change_no_target",
            json!({ "op": "progress", "expected_rev": 1, "basis": auth_ref, "delta": "d" }),
        ),
        (
            "change_no_rev",
            json!({ "op": "progress", "target": "w1", "basis": auth_ref, "delta": "d" }),
        ),
        (
            "change_zero_rev",
            json!({ "op": "progress", "target": "w1", "expected_rev": 0, "basis": auth_ref, "delta": "d" }),
        ),
    ];
    let sess_before = q.session(tok).expect("sess before invalid updates");
    for chunk in invalid_updates.chunks(4) {
        let batch: Vec<(String, &str, String)> = chunk
            .iter()
            .map(|(id, args)| ((*id).to_owned(), "conscious_update", args.to_string()))
            .collect();
        let borrowed: Vec<(&str, &str, &str)> = batch
            .iter()
            .map(|(id, name, args)| (id.as_str(), *name, args.as_str()))
            .collect();
        d.peer.reply(calls(&borrowed));
        cur = match Runtime::new(&q, tok).advance(&cur, KEY.into()) {
            Ok(Yield::Next(s)) => s,
            other => panic!("expected Next, got {other:?}"),
        };
        let tv = q.turn(tok, &rec.source_id).expect("turn");
        for ev in &tv.reads[tv.reads.len() - chunk.len()..] {
            let parsed: Value =
                serde_json::from_str(&ev.result.as_ref().expect("res").content).expect("json");
            assert_eq!(parsed["error"], json!("InvalidArguments"), "{}", ev.call_id);
        }
    }
    assert_eq!(q.session(tok).expect("sess").work, sess_before.work);

    // f277–f278 master_notify: empty message and forged basis rejected with zero notices.
    d.peer.reply(calls(&[
        (
            "n_empty",
            "master_notify",
            &json!({ "message": "   ", "basis": auth_ref }).to_string(),
        ),
        (
            "n_bad_basis",
            "master_notify",
            &json!({ "message": "hi", "basis": "not-a-ref" }).to_string(),
        ),
    ]));
    cur = match Runtime::new(&q, tok).advance(&cur, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => panic!("expected Next, got {other:?}"),
    };
    let tv = q.turn(tok, &rec.source_id).expect("turn");
    let n_tail = &tv.reads[tv.reads.len() - 2..];
    assert_eq!(
        serde_json::from_str::<Value>(&n_tail[0].result.as_ref().unwrap().content).unwrap()["error"],
        json!("InvalidArguments")
    );
    assert_eq!(
        serde_json::from_str::<Value>(&n_tail[1].result.as_ref().unwrap().content).unwrap()["error"],
        json!("UnauthorizedReference")
    );
    assert_eq!(q.session(tok).expect("sess").notices, sess_before.notices);

    // First commitment in Strict mode parks Approval and does NOT mutate Work.
    d.peer.reply(call(
        "u_commit_strict",
        "conscious_update",
        &json!({
            "op": "create",
            "kind": "commitment",
            "basis": auth_ref,
            "delta": "严格模式首次承诺测试",
            "criteria": ["批准后才可确认"]
        }),
    ));
    assert_eq!(
        Runtime::new(&q, tok).advance(&cur, KEY.into()),
        Ok(Yield::Wait("Approval".into()))
    );
    let sess_wait = q.session(tok).expect("sess while awaiting approval");
    assert_eq!(sess_wait.work, sess_before.work);
    assert_eq!(sess_wait.consumed, 0);

    close(q);
}

// ------------------------------------------------------------------ cases

cases! {
    contract_f238_f239_main_accept_disjoint_arms_c_default_wp06 => contract_f238_f239_main_accept_disjoint_arms();
    contract_f240_f242_settings_stage_and_activate_c_default_wp06 => contract_f240_f242_settings_stage_and_activate();
    contract_f243_f246_turn_resume_and_paired_quota_schema_c_default_wp06 => contract_f243_f246_turn_resume_and_paired_quota_schema();
    contract_f247_f250_call_renew_not_turn_replan_c_default_wp06 => contract_f247_f250_call_renew_not_turn_replan();
    contract_f251_f255_input_review_master_only_c_default_wp06 => contract_f251_f255_input_review_master_only();
    contract_f256_f260_main_assess_host_only_c_default_wp06 => contract_f256_f260_main_assess_host_only();
    contract_f261_f268_turn_end_bounds_and_isolation_c_default_wp06 => contract_f261_f268_turn_end_bounds_and_isolation();
    contract_f269_f278_query_update_and_notify_contracts_c_strict_wp06 => contract_f269_f278_query_update_and_notify_contracts();
}
