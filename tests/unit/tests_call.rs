//! WP05 K0 controlled cases, package 1T (docs/fix/2026-12-23-issue14-wp05/
//! cases.zh-CN.md §3 E1–E3, §4.1 K0.3/K0.5–K0.7, §5 C2; route.zh-CN.md for
//! the OpenCode Chat Completions protocol; same-slot replan per
//! modules/main.zh-CN.md:139, modules/provider.zh-CN.md:58 and
//! contracts/fields-runtime.zh-CN.md:13).
//!
//! Lane `c` only: real Store and Queue, the production `SendPermit::send`
//! adapter against `Endpoint::Loopback`, and an independent receiver on
//! 127.0.0.1 (`call_controlled/receiver.rs`). Nothing here reaches any other
//! host, and no test reads a credential file or private configuration.
//!
//! Here: the K0 normal-entry control with receipt-side b26 checks, receipt
//! sides of b07 and b34 (direct codec criteria belong to another session),
//! b31 binding drift before intent with same-slot replan recovery, and the
//! a12 three-transaction commit matrix. `call_controlled/recover.rs` holds
//! a13 and the SIGKILL C2 cuts. Every case opens fresh domains; credentials
//! stay in 0600 files beside them. Criteria are stage scoped (fixture.rs).

use crate::call::provider;
use crate::call::{
    CallSlot, CallState, Calls, Layout, Limit, Outcome, RequestPlan, Snapshot, Stop,
};
use crate::queue::Queue;
use crate::tests::support::{Attempt, sha256_hex};
use crate::{Error, SourceId};
use serde_json::{Value, json};

const MODEL: &str = "deepseek-v4.1-flash";
const CRED: &str = "controlled-key";
/// Fixed UTC test time (epoch ms), positive and within signed SQLite range.
const T0: u64 = 1_900_000_000_000;

/// One controlled case on a fixed clock with stage-scoped checks. Evidence
/// goes to a private attempt directory; the first error is kept.
macro_rules! case {
    ($name:ident, $row:literal, |$att:ident| $body:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            let $att = $crate::tests::support::Attempt::new(
                N,
                $crate::tests::support::Meta {
                    path: "wp05_k0",
                    variant: N,
                    family_row: $row,
                    profile: "normal",
                },
            );
            let _clock = $crate::tests_call::fixture::Clock::fixed();
            $crate::tests_call::fixture::soft_begin();
            $att.guard(|| {
                $body;
                $crate::tests_call::fixture::soft_finish(&$att)
            });
        }
    };
}

#[path = "call_controlled/fixture.rs"]
mod fixture;
#[path = "call_controlled/receiver.rs"]
mod receiver;
#[path = "call_controlled/recover.rs"]
mod recover;
#[path = "call_controlled/recovery.rs"]
mod recovery;
#[path = "call_controlled/system.rs"]
mod system;

use fixture::{
    CURRENT, Fixture, HISTORY, KB, KF, KP, RULES, TRUSTED, arrival, check, close, dispatch, domain,
    domain_with, eq, err_text, expect, full, hard, healthy, long_history, no_new_permit,
    no_new_permit_for, ok, open, open_refused, reconcile, resolved, saved, set_read, snapshot,
    stage, withdraw,
};
use receiver::{OUTPUT, Receiver, Reply, sse};

// --------------------------------------------------- K0 normal entry control

case!(
    k0_normal_entry_receipt_b26_c_normal_wp05,
    "E1 E2 E3; K0 control; b26 receipt",
    |att| {
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "d", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let (q, _) = ok(&att, "open", open(&dir, None));

        stage("prepare");
        let prepared = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        expect(
            &att,
            "prepared",
            Some(&prepared),
            Some((CallState::Prepared, 0, 0)),
        );
        check(
            &att,
            "prepared_frozen_times",
            eq(
                "slot, prepared_ms, deadline_ms, max_attempts, current_attempt",
                (
                    &prepared.slot,
                    prepared.prepared_ms,
                    prepared.deadline_ms,
                    prepared.max_attempts,
                    &prepared.current_attempt,
                ),
                (&fx.plan.slot(), T0, T0 + 1_000, 2, &None),
            ),
        );
        let replay = q.prepare_call(p, KP, fx.plan.clone());
        check(
            &att,
            "prepare_reused",
            eq("prepare replay", replay.as_ref().ok(), Some(&prepared)),
        );
        let mut other = fx.plan.clone();
        other.instructions.push_str(" Different body.");
        check(
            &att,
            "prepare_other_body_conflict",
            eq(
                "same key, other body",
                q.prepare_call(p, KP, other).err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "arrivals_before_intent", eq("arrivals", r.count(), 0));

        stage("begin_send");
        let permit = ok(
            &att,
            "begin_send",
            q.begin_send(p, KB, fx.plan.clone(), CRED.into()),
        );
        let attempt = permit.attempt_id().to_owned();
        check(
            &att,
            "attempt_id_nonempty",
            eq("attempt id empty", attempt.is_empty(), false),
        );
        let sending = snapshot(&att, &q, &fx);
        expect(
            &att,
            "sending",
            sending.as_ref(),
            Some((CallState::Sending, 1, 1)),
        );
        check(
            &att,
            "sending_attempt_and_wire",
            eq(
                "current attempt, wire digest",
                sending
                    .as_ref()
                    .map(|s| (s.current_attempt.clone(), s.wire_digest.clone())),
                Some((Some(attempt.clone()), prepared.wire_digest.clone())),
            ),
        );

        stage("send");
        let outbound = fixture::Outbound::install();
        let tx = permit.send();
        check(
            &att,
            "local_outbound_once",
            eq("call_outbound", outbound.count(), 1),
        );
        let got = r.arrivals();
        check(&att, "arrivals_once", eq("arrivals", got.len(), 1));
        let Some(first) = got.first() else {
            hard(&att, "arrival_present", "no request arrived")
        };
        arrival(&att, "arrival_bound", first, &prepared.wire_digest);
        // W3: raw stream and visible output are separate objects.
        check(
            &att,
            "transmission_raw",
            eq(
                "raw stream digest",
                sha256_hex(tx.raw()),
                sha256_hex(&sse()),
            ),
        );
        let complete = match tx.outcome() {
            Outcome::Complete { stop, output, .. } => Some((*stop, output.as_slice())),
            _ => None,
        };
        check(
            &att,
            "transmission_complete",
            eq(
                "stop, output",
                complete,
                Some((Stop::End, OUTPUT.as_bytes())),
            ),
        );

        stage("b26_receipt");
        let req = fixture::body(&att, first);
        let msgs = req["messages"].as_array().cloned().unwrap_or_default();
        let roles: Vec<&str> = msgs
            .iter()
            .map(|m| m["role"].as_str().unwrap_or("?"))
            .collect();
        check(
            &att,
            "b26_receipt_roles",
            eq(
                "roles",
                roles,
                vec![
                    "system",
                    "user",
                    "assistant",
                    "user",
                    "assistant",
                    "system",
                    "user",
                ],
            ),
        );
        let texts: Vec<&str> = msgs
            .iter()
            .map(|m| m["content"].as_str().unwrap_or("?"))
            .collect();
        let mut want = vec![RULES];
        want.extend(HISTORY);
        want.extend([TRUSTED, CURRENT]);
        check(&att, "b26_receipt_texts", eq("contents", texts, want));
        check(
            &att,
            "receipt_protocol_fields",
            eq(
                "model, stream, include_usage",
                (
                    &req["model"],
                    &req["stream"],
                    &req["stream_options"]["include_usage"],
                ),
                (&json!(MODEL), &json!(true), &json!(true)),
            ),
        );
        check(
            &att,
            "receipt_no_tools",
            eq("tool names", tool_names(&req), Vec::<&str>::new()),
        );
        let raw = String::from_utf8_lossy(&first.body);
        let leaked: Vec<&str> = fx
            .plan
            .history
            .iter()
            .map(|s| s.source.0.as_str())
            .chain([fx.plan.input.receipt.source_id.0.as_str(), CRED])
            .filter(|needle| raw.contains(needle))
            .collect();
        check(
            &att,
            "receipt_no_host_ids_or_credential",
            eq("found in body", leaked, Vec::<&str>::new()),
        );

        stage("save");
        let done = ok(&att, "finish_call", q.finish_call(p, KF, tx));
        expect(&att, "saved", Some(&done), Some((CallState::Saved, 1, 1)));
        saved(&att, &q, &fx, &done, &attempt);
        check(
            &att,
            "snapshot_denied_q",
            eq(
                "q sees p's slot",
                matches!(q.call_snapshot(&fx.creds.q, &fx.plan.slot()), Ok(Some(_))),
                false,
            ),
        );
        no_new_permit(&att, &q, &fx, &r, 1);
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("cold_reopen");
        let (q, _) = ok(&att, "reopen", open(&dir, None));
        let again = snapshot(&att, &q, &fx);
        check(
            &att,
            "reopen_reuses_saved",
            eq("snapshot after reopen", again.as_ref(), Some(&done)),
        );
        saved(&att, &q, &fx, &done, &attempt);
        check(&att, "reopen_arrivals", eq("arrivals", r.count(), 1));
        check(&att, "reclose", eq("close", close(q), Ok(())));
    }
);

/// Function names of the `tools` array as received (empty when absent).
fn tool_names(req: &Value) -> Vec<&str> {
    req["tools"]
        .as_array()
        .map(|t| {
            t.iter()
                .filter_map(|x| x["function"]["name"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

// ----------------------------------------- b07 / b26 / b34 receipt sides

/// The frozen estimate E for `plan`, from the production encoder.
fn estimate(att: &Attempt, fx: &Fixture, plan: &RequestPlan) -> u64 {
    ok(att, "encode", provider::encode(&resolved(fx, plan)))
        .inspection
        .budget
        .estimate
}

case!(
    t05_01_effective_limit_b07_encode_receipt_none_c_normal_wp05,
    "b07 receipt; E11",
    |att| {
        for (variant, d) in [("u_above", 1i64), ("u_equal", 0), ("u_below", -1)] {
            stage(variant);
            let r = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, variant, r.port(), r.port());
            let e = estimate(&att, &fx, &fx.plan);
            let mut plan = fx.plan.clone();
            let input = i64::try_from(e).expect("estimate") + 1_024 + d;
            plan.budget.configured.input = Limit::Known(u64::try_from(input).expect("input"));
            check(
                &att,
                &format!("b07_{variant}_usable"),
                eq(
                    "usable - estimate",
                    provider::usable(&plan.limits.native, &plan.budget).map(|u| u - e as i64),
                    Ok(d),
                ),
            );
            // E=U+1 is refused by the encoder itself (Range); that is expected.
            let frozen = provider::encode(&resolved(&fx, &plan));
            check(
                &att,
                &format!("b07_{variant}_encode"),
                eq("encode accepts", frozen.is_ok(), d >= 0),
            );
            let (q, _) = ok(&att, "open", open(&dir, None));
            let p = fx.creds.p.as_str();
            let permit = q
                .prepare_call(p, KP, plan.clone())
                .and_then(|_| q.begin_send(p, KB, plan.clone(), CRED.into()));
            att.note(
                &format!("b07_{variant}"),
                json!({
                    "estimate": e,
                    "input": input,
                    "encode_error": err_text(&frozen),
                    "permit_error": err_text(&permit),
                }),
            );
            match permit {
                Ok(permit) if d >= 0 => {
                    let done = ok(&att, "finish_call", q.finish_call(p, KF, permit.send()));
                    expect(
                        &att,
                        &format!("b07_{variant}_saved"),
                        Some(&done),
                        Some((CallState::Saved, 1, 1)),
                    );
                    check(
                        &att,
                        &format!("b07_{variant}_arrivals"),
                        eq("arrivals", r.count(), 1),
                    );
                    check(
                        &att,
                        &format!("b07_{variant}_received_frozen"),
                        eq(
                            "received body digest equals encode",
                            r.arrivals().first().map(|a| sha256_hex(&a.body)),
                            frozen.ok().map(|f| sha256_hex(&f.wire)),
                        ),
                    );
                }
                Ok(_) => check(
                    &att,
                    &format!("b07_{variant}_refused"),
                    Err("E=U+1 obtained a permit".into()),
                ),
                Err(x) if d >= 0 => check(
                    &att,
                    &format!("b07_{variant}_accepted"),
                    Err(format!("E<=U refused: {x:?}")),
                ),
                Err(_) => b07_below(&att, &q, &fx, &r, &plan),
            }
            check(
                &att,
                &format!("b07_{variant}_close"),
                eq("close", close(q), Ok(())),
            );
        }
    }
);

/// E=U+1: refused before any permit with zero outbound. Shrinking the
/// optional history by one whole pair and recomputing then arrives once.
fn b07_below(att: &Attempt, q: &Queue, fx: &Fixture, r: &Receiver, plan: &RequestPlan) {
    let p = fx.creds.p.as_str();
    check(att, "b07_u_below_arrivals", eq("arrivals", r.count(), 0));
    let before = snapshot(att, q, fx);
    check(
        att,
        "b07_u_below_no_intent",
        eq(
            "attempts, debits",
            before.as_ref().map_or((0, 0), |s| (s.attempts, s.debits)),
            (0, 0),
        ),
    );
    stage("u_below_shrink");
    let mut shrunk = plan.clone();
    shrunk.history.truncate(2);
    let frozen = ok(
        att,
        "encode_shrunk",
        provider::encode(&resolved(fx, &shrunk)),
    );
    check(
        att,
        "b07_shrunk_fits",
        eq(
            "estimate <= usable",
            provider::usable(&shrunk.limits.native, &shrunk.budget)
                .map(|u| (frozen.inspection.budget.estimate as i64) <= u),
            Ok(true),
        ),
    );
    let prepared = match &before {
        Some(s) => q.replan_call(p, "call-replan-shrunk", s, shrunk.clone()),
        None => q.prepare_call(p, "call-prepare-shrunk", shrunk.clone()),
    };
    let prepared = ok(att, "prepare_shrunk", prepared);
    let (attempt, tx) = dispatch(att, q, fx, "call-begin-shrunk", &shrunk);
    let done = ok(
        att,
        "finish_shrunk",
        q.finish_call(p, "call-finish-shrunk", tx),
    );
    expect(
        att,
        "b07_shrunk_saved",
        Some(&done),
        Some((CallState::Saved, 1, 1)),
    );
    saved(att, q, fx, &done, &attempt);
    check(att, "b07_shrunk_arrivals", eq("arrivals", r.count(), 1));
    if let Some(a) = r.arrivals().first() {
        arrival(att, "b07_shrunk_bound", a, &prepared.wire_digest);
        check(
            att,
            "b07_shrunk_received_frozen",
            eq("received body equals encode", a.body == frozen.wire, true),
        );
    }
}

/// One single change to the controlled capability declaration.
type Change = fn(&mut RequestPlan);

case!(
    t02_14_trusted_position_b26_inspect_receipt_counterexamples_none_c_normal_wp05,
    "b26 receipt; E3 E10",
    |att| {
        let variants: [(&'static str, Change); 7] = [
            ("head_only", |p| p.limits.layout = Layout::HeadOnly),
            ("metadata", |p| p.limits.layout = Layout::Metadata),
            ("user_text", |p| p.limits.layout = Layout::UserText),
            ("weak_priority", |p| p.limits.layout = Layout::WeakPriority),
            ("fake_result", |p| p.limits.layout = Layout::FakeResult),
            ("unknown", |p| p.limits.layout = Layout::Unknown),
            ("truncation_possible", |p| p.limits.no_truncation = false),
        ];
        for (variant, change) in variants {
            stage(variant);
            let r = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, variant, r.port(), r.port());
            let mut plan = fx.plan.clone();
            change(&mut plan);
            let (q, _) = ok(&att, "open", open(&dir, None));
            let p = fx.creds.p.as_str();
            check(
                &att,
                &format!("b26_{variant}_unsupported"),
                eq(
                    "prepare",
                    q.prepare_call(p, KP, plan).err(),
                    Some(Error::Unsupported),
                ),
            );
            check(
                &att,
                &format!("b26_{variant}_no_slot"),
                eq("slot", snapshot(&att, &q, &fx), None),
            );
            check(
                &att,
                &format!("b26_{variant}_arrivals"),
                eq("arrivals", r.count(), 0),
            );
            // Recovery: the qualifying layout passes and arrives exactly once.
            let (_, done) = full(&att, &q, &fx, &fx.plan, "recovered");
            expect(
                &att,
                &format!("b26_{variant}_recovered"),
                Some(&done),
                Some((CallState::Saved, 1, 1)),
            );
            check(
                &att,
                &format!("b26_{variant}_recovered_arrivals"),
                eq("arrivals", r.count(), 1),
            );
            check(
                &att,
                &format!("b26_{variant}_close"),
                eq("close", close(q), Ok(())),
            );
        }
    }
);

/// Pairs in the long controlled history (about 4 KB of history text, ~13x
/// the two-pair boundary, still well inside U=12976 for a byte estimate).
const LONG_PAIRS: usize = 16;

case!(
    xg_03_prefix_cost_b34_inspect_receipt_long_history_none_c_normal_wp05,
    "b34 receipt; long history",
    |att| {
        let r = Receiver::start(Reply::Complete);
        let history = long_history(LONG_PAIRS);
        let history_bytes: usize = history.iter().map(String::len).sum();
        let (dir, fx) = domain_with(&att, "d", r.port(), r.port(), &history);
        let fa = ok(&att, "encode_a", provider::encode(&resolved(&fx, &fx.plan)));
        let fb = ok(
            &att,
            "encode_b",
            provider::encode(&resolved(&fx, &fx.plan_u)),
        );
        let b = fa.inspection.stable_end;
        check(
            &att,
            "b34_same_boundary",
            eq("stable_end", fb.inspection.stable_end, b),
        );
        check(
            &att,
            "b34_boundary_covers_history",
            eq("stable_end >= history bytes", b >= history_bytes, true),
        );

        stage("send_two");
        let (q, _) = ok(&att, "open", open(&dir, None));
        full(&att, &q, &fx, &fx.plan, "a");
        full(&att, &q, &fx, &fx.plan_u, "b");
        check(&att, "close", eq("close", close(q), Ok(())));
        let got = r.arrivals();
        check(&att, "b34_arrivals", eq("arrivals", got.len(), 2));
        let [a, bb] = got.as_slice() else {
            hard(&att, "b34_two_bodies", "two received bodies required")
        };
        let (left, right) = (&a.body, &bb.body);
        check(
            &att,
            "b34_received_frozen",
            eq(
                "received equals encode",
                (left == &fa.wire, right == &fb.wire),
                (true, true),
            ),
        );

        stage("prefix");
        let common = left.iter().zip(right).take_while(|(x, y)| x == y).count();
        let input = &fx.plan.input.receipt.source_id;
        let current = fa
            .inspection
            .spans
            .iter()
            .find(|s| s.source.as_ref().is_some_and(|src| &src.source == input));
        att.note(
            "b34",
            json!({
                "unit": "byte",
                "pairs": LONG_PAIRS,
                "history_bytes": history_bytes,
                "boundary": b,
                "common": common,
                "first_difference": common,
                "difference_reason": "current input text",
                "left_len": left.len(),
                "right_len": right.len(),
            }),
        );
        check(
            &att,
            "b34_first_difference_in_current_input",
            eq(
                "first difference inside the current input span",
                current.map(|s| s.start <= common && common <= s.end),
                Some(true),
            ),
        );
        check(
            &att,
            "b34_common_covers_boundary",
            eq("common > boundary + 1", common > b + 1, true),
        );
        check(
            &att,
            "b34_prefix_at_boundary",
            eq("prefix(B)", provider::prefix(left, right, b), Ok(common)),
        );
        check(
            &att,
            "b34_prefix_boundary_plus_one",
            eq(
                "prefix(B+1)",
                provider::prefix(left, right, b + 1),
                Ok(common),
            ),
        );
        // Received copy, one byte changed at B-1, B and B+1 (L = B-1, B, B+1).
        for (name, at, want) in [
            ("one_byte_early", b - 1, None),
            ("at_boundary", b, Some(b)),
            ("one_byte_later", b + 1, Some(b + 1)),
        ] {
            let mut changed = right.clone();
            changed[at] ^= 0x01;
            check(
                &att,
                &format!("b34_{name}"),
                eq(
                    "prefix on changed copy",
                    provider::prefix(left, &changed, b).ok(),
                    want,
                ),
            );
        }
    }
);

// ---------------------------------- K0.3 b31 binding drift and replan

#[derive(Clone, Copy, PartialEq)]
enum Drift {
    Unchanged,
    Instructions,
    Trusted,
    ToolAdded,
    ToolRemoved,
    SchemaChanged,
    HistoryDropped,
    SettingsRev,
    ContextRev,
    Credit,
    BudgetShrink,
    Layout,
    Revoked,
    SourceWithdrawn,
    InputWithdrawn,
}

fn tool(name: &str, properties: Value) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "parameters": { "type": "object", "properties": properties },
        },
    })
}

fn with(plan: &RequestPlan, f: impl FnOnce(&mut RequestPlan)) -> RequestPlan {
    let mut c = plan.clone();
    f(&mut c);
    c
}

/// b31 base: the main plan with one tool; revisions start at 2 so that a
/// rollback is expressible.
fn b31_base(fx: &Fixture) -> RequestPlan {
    with(&fx.plan, |b| {
        b.tools = vec![tool("lookup", json!({}))];
        b.settings_rev = 2;
        b.context_rev = 2;
    })
}

/// The single change presented to begin_send after prepare, before intent.
/// Environment drifts present the unchanged body.
fn changed(base: &RequestPlan, drift: Drift) -> RequestPlan {
    with(base, |c| match drift {
        Drift::Unchanged | Drift::Revoked | Drift::SourceWithdrawn | Drift::InputWithdrawn => {}
        Drift::Instructions => c.instructions.push_str(" Changed."),
        Drift::Trusted => c.trusted.push_str(" Changed."),
        Drift::ToolAdded => c.tools.push(tool("search", json!({}))),
        Drift::ToolRemoved => c.tools.clear(),
        Drift::SchemaChanged => {
            c.tools = vec![tool("lookup", json!({ "query": { "type": "string" } }))]
        }
        Drift::HistoryDropped => c.history.truncate(2),
        Drift::SettingsRev => c.settings_rev += 1,
        Drift::ContextRev => c.context_rev += 1,
        Drift::Credit => c.credit = 1,
        Drift::BudgetShrink => c.budget.configured.input = Limit::Known(1_025),
        Drift::Layout => c.limits.layout = Layout::HeadOnly,
    })
}

/// Replacements the replan contract must refuse, before any legal one.
fn refused_replans(base: &RequestPlan, drift: Drift) -> Vec<(&'static str, RequestPlan)> {
    match drift {
        // Credit and the attempt terms are inherited; identity, revisions
        // may not roll back and at least one binding must change.
        Drift::Credit => vec![
            ("credit", changed(base, Drift::Credit)),
            ("timeout_ms", with(base, |c| c.timeout_ms += 1)),
            ("retry_limit", with(base, |c| c.retry_limit = 0)),
            ("backoff_ms", with(base, |c| c.backoff_ms += 1)),
            ("settings_rev_rollback", with(base, |c| c.settings_rev = 1)),
            ("context_rev_rollback", with(base, |c| c.context_rev = 1)),
            ("identical", base.clone()),
        ],
        Drift::BudgetShrink => vec![("over_shrink", changed(base, drift))],
        Drift::Layout => vec![("head_only", changed(base, drift))],
        _ => Vec::new(),
    }
}

/// The legal new body for the same slot. None: no legal replacement exists
/// (unchanged control, inherited credit terms, withdrawn input).
fn replacement(base: &RequestPlan, drift: Drift, grant_rev: u64) -> Option<RequestPlan> {
    match drift {
        Drift::Unchanged | Drift::Credit | Drift::InputWithdrawn => None,
        Drift::BudgetShrink => Some(with(base, |c| {
            c.budget.configured.input = Limit::Known(13_000)
        })),
        // The qualifying layout restored (the base declaration, the only
        // scripted controlled evidence) under a new context revision.
        Drift::Layout => Some(with(base, |c| c.context_rev += 1)),
        Drift::Revoked => Some(with(base, |c| c.grant_rev = grant_rev)),
        // Remove the whole withdrawn pair (spans 2 and 3).
        Drift::SourceWithdrawn => Some(with(base, |c| {
            c.history.truncate(2);
            c.grant_rev = grant_rev;
        })),
        other => Some(changed(base, other)),
    }
}

fn body_changes(drift: Drift) -> bool {
    matches!(
        drift,
        Drift::Instructions
            | Drift::Trusted
            | Drift::ToolAdded
            | Drift::ToolRemoved
            | Drift::SchemaChanged
            | Drift::HistoryDropped
            | Drift::SourceWithdrawn
    )
}

/// Sends `plan` on the current generation and checks the one arrival.
fn send_current(
    att: &Attempt,
    q: &Queue,
    fx: &Fixture,
    r: &Receiver,
    plan: &RequestPlan,
    bound: &Snapshot,
) -> Snapshot {
    let (attempt, tx) = dispatch(att, q, fx, KB, plan);
    check(att, "b31_arrivals_once", eq("arrivals", r.count(), 1));
    if let Some(a) = r.arrivals().first() {
        arrival(att, "b31_arrival_bound", a, &bound.wire_digest);
    }
    let done = ok(att, "finish_call", q.finish_call(&fx.creds.p, KF, tx));
    expect(
        att,
        "b31_saved",
        Some(&done),
        Some((CallState::Saved, 1, 1)),
    );
    check(
        att,
        "b31_saved_slot",
        eq("saved slot", &done.slot, &bound.slot),
    );
    saved(att, q, fx, &done, &attempt);
    no_new_permit_for(att, q, fx, r, plan, 1);
    done
}

/// The first generation after a withdrawal of one of its history sources:
/// its chain is no longer visible to its owner and must be refused, never
/// read. Otherwise it is Closed with no attempt or debit.
fn old_generation(att: &Attempt, q: &Queue, fx: &Fixture, drift: Drift, id: &str, slot: &CallSlot) {
    let old = q.call_snapshot(&fx.creds.p, slot);
    if drift == Drift::SourceWithdrawn {
        check(
            att,
            &format!("{id}_denied"),
            eq("old generation snapshot", old.err(), Some(Error::Denied)),
        );
    } else {
        let old = ok(att, id, old);
        expect(att, id, old.as_ref(), Some((CallState::Closed, 0, 0)));
    }
}

fn b31(att: &Attempt, drift: Drift) {
    let (r, ru) = (
        Receiver::start(Reply::Complete),
        Receiver::start(Reply::Complete),
    );
    let (dir, fx) = domain(att, "d", r.port(), ru.port());
    let p = fx.creds.p.as_str();
    let base = b31_base(&fx);

    stage("prepare");
    let (mut q, _) = ok(att, "open", open(&dir, None));
    let s0 = ok(att, "prepare", q.prepare_call(p, KP, base.clone()));
    expect(
        att,
        "b31_prepared",
        Some(&s0),
        Some((CallState::Prepared, 0, 0)),
    );
    check(
        att,
        "b31_first_generation",
        eq("slot", &s0.slot, &base.slot()),
    );

    // Environment change between prepare and begin_send, on a cold Store.
    let input = fx.plan.input.receipt.source_id.clone();
    let environment: Option<SourceId> = match drift {
        Drift::Revoked | Drift::InputWithdrawn => Some(input.clone()),
        Drift::SourceWithdrawn => Some(fx.plan.history[3].source.clone()),
        _ => None,
    };
    let mut grant_rev = base.grant_rev;
    if let Some(source) = &environment {
        stage("environment");
        check(att, "close_for_environment", eq("close", close(q), Ok(())));
        grant_rev = match drift {
            Drift::Revoked => set_read(att, &dir, &fx, source, false),
            _ => withdraw(att, &dir, &fx, source),
        };
        q = ok(att, "reopen_after_environment", open(&dir, None)).0;
    }

    stage("drift_before_intent");
    let result = q.begin_send(p, "call-begin-drift", changed(&base, drift), CRED.into());
    att.note("b31_begin", json!({ "error": err_text(&result) }));
    if drift == Drift::Unchanged {
        let permit = match result {
            Ok(permit) => permit,
            Err(e) => hard(att, "b31_unchanged_permit", &format!("{e:?}")),
        };
        let attempt = permit.attempt_id().to_owned();
        let done = ok(att, "finish_call", q.finish_call(p, KF, permit.send()));
        expect(
            att,
            "b31_unchanged_saved",
            Some(&done),
            Some((CallState::Saved, 1, 1)),
        );
        saved(att, &q, &fx, &done, &attempt);
        check(att, "b31_unchanged_arrivals", eq("arrivals", r.count(), 1));
        if let Some(a) = r.arrivals().first() {
            arrival(att, "b31_unchanged_bound", a, &s0.wire_digest);
        }
        check(att, "close", eq("close", close(q), Ok(())));
        return;
    }
    check(
        att,
        "b31_refused_before_intent",
        eq("permit issued", result.is_ok(), false),
    );
    check(att, "b31_zero_arrivals", eq("arrivals", r.count(), 0));

    // The current slot as its owner may see it now.
    let current = q.call_snapshot(p, &s0.slot);
    let expected = match drift {
        Drift::Revoked => {
            // While revoked the slot is not readable at all.
            check(
                att,
                "b31_revoked_denied",
                eq("call_snapshot", current.err(), Some(Error::Denied)),
            );
            stage("restore");
            check(att, "close_for_restore", eq("close", close(q), Ok(())));
            grant_rev = set_read(att, &dir, &fx, &input, true);
            q = ok(att, "reopen_restored", open(&dir, None)).0;
            ok(att, "restored_snapshot", q.call_snapshot(p, &s0.slot))
        }
        Drift::InputWithdrawn => {
            att.note(
                "b31_input_withdrawn_snapshot",
                json!({ "error": err_text(&current) }),
            );
            current.ok().flatten()
        }
        Drift::SourceWithdrawn => {
            // The chain still binds the withdrawn history source, so it must
            // be refused. The pre-withdrawal s0 is the replan predecessor:
            // storage checks it internally without disclosing the old source.
            check(
                att,
                "b31_withdrawn_snapshot_denied",
                eq("call_snapshot", current.err(), Some(Error::Denied)),
            );
            Some(s0.clone())
        }
        _ => ok(att, "snapshot", current),
    };
    // A fresh read only: for source_withdrawn `expected` is the earlier s0.
    if let Some(s) = expected
        .as_ref()
        .filter(|_| drift != Drift::SourceWithdrawn)
    {
        expect(
            att,
            "b31_zero_sends",
            Some(s),
            Some((CallState::Prepared, 0, 0)),
        );
        check(
            att,
            "b31_no_attempt",
            eq("current attempt", &s.current_attempt, &None),
        );
    }

    if drift == Drift::InputWithdrawn {
        // The original input is gone: this slot cannot be recovered.
        stage("unrecoverable");
        let stale = expected.as_ref().unwrap_or(&s0);
        // Current grant revision, so only the withdrawn input can refuse it.
        let attempt_plan = with(&base, |c| {
            c.context_rev += 1;
            c.grant_rev = grant_rev;
        });
        let replan = q.replan_call(p, "call-replan", stale, attempt_plan);
        att.note(
            "b31_input_withdrawn_replan",
            json!({ "error": err_text(&replan) }),
        );
        check(
            att,
            "b31_input_withdrawn_replan_refused",
            eq("replan", replan.is_ok(), false),
        );
        let again = q.begin_send(p, "call-begin-withdrawn", base.clone(), CRED.into());
        check(
            att,
            "b31_input_withdrawn_send_refused",
            eq("permit", again.is_ok(), false),
        );
        check(
            att,
            "b31_input_withdrawn_arrivals",
            eq("arrivals", r.count(), 0),
        );
        stage("unrelated_slot");
        // Issuing the withdrawer moved the grant revision; U binds the current one.
        let plan_u = with(&fx.plan_u, |c| c.grant_rev = grant_rev);
        let (attempt, done) = full(att, &q, &fx, &plan_u, "u");
        saved(att, &q, &fx, &done, &attempt);
        check(
            att,
            "b31_unrelated_arrivals",
            eq("U, main arrivals", (ru.count(), r.count()), (1, 0)),
        );
        check(att, "close", eq("close", close(q), Ok(())));
        return;
    }
    let expected = expected.unwrap_or_else(|| hard(att, "b31_expected", "no current snapshot"));

    stage("refused_replans");
    for (i, (name, plan)) in refused_replans(&base, drift).into_iter().enumerate() {
        let refused = q.replan_call(p, &format!("call-replan-refused-{i}"), &expected, plan);
        att.note(
            "b31_refused_replan",
            json!({ "change": name, "error": err_text(&refused) }),
        );
        check(
            att,
            &format!("b31_replan_{name}_refused"),
            eq("replan", refused.is_ok(), false),
        );
        let still = ok(att, "snapshot_after_refusal", q.call_snapshot(p, &s0.slot));
        expect(
            att,
            &format!("b31_replan_{name}_unchanged"),
            still.as_ref(),
            Some((CallState::Prepared, 0, 0)),
        );
    }
    check(
        att,
        "b31_refusals_zero_arrivals",
        eq("arrivals", r.count(), 0),
    );

    stage("replan");
    let Some(next) = replacement(&base, drift, grant_rev) else {
        // Credit: the inherited terms cannot be replanned; the first frozen
        // body is still valid and is the only one that may go out.
        stage("send_original");
        send_current(att, &q, &fx, &r, &base, &s0);
        check(att, "close", eq("close", close(q), Ok(())));
        return;
    };
    let next_wire = ok(
        att,
        "encode_replacement",
        provider::encode(&resolved(&fx, &next)),
    )
    .wire;
    let s1 = ok(
        att,
        "replan_call",
        q.replan_call(p, "call-replan", &expected, next.clone()),
    );
    expect(
        att,
        "b31_replanned",
        Some(&s1),
        Some((CallState::Prepared, 0, 0)),
    );
    check(
        att,
        "b31_successor_slot",
        eq(
            "role, owner, ordinal, generation",
            (
                s1.slot.role,
                &s1.slot.owner,
                s1.slot.ordinal,
                s1.slot.generation,
            ),
            (s0.slot.role, &s0.slot.owner, s0.slot.ordinal, 1),
        ),
    );
    check(
        att,
        "b31_successor_inherits",
        eq(
            "deadline_ms, max_attempts, remaining, new request id",
            (
                s1.deadline_ms,
                s1.max_attempts,
                s1.remaining,
                s1.request_id != s0.request_id,
            ),
            (s0.deadline_ms, s0.max_attempts, s0.remaining, true),
        ),
    );
    check(
        att,
        "b31_successor_wire",
        eq(
            "wire digest of the new body",
            s1.wire_digest.clone(),
            sha256_hex(&next_wire),
        ),
    );
    if body_changes(drift) {
        check(
            att,
            "b31_new_body",
            eq(
                "wire digest changed",
                s1.wire_digest != s0.wire_digest,
                true,
            ),
        );
    }
    old_generation(att, &q, &fx, drift, "b31_old_closed", &s0.slot);
    let replay = q.replan_call(p, "call-replan", &expected, next.clone());
    check(
        att,
        "b31_replan_replay",
        eq("replan replay", replay.as_ref().ok(), Some(&s1)),
    );
    let stale = q.replan_call(p, "call-replan-stale", &expected, next.clone());
    check(
        att,
        "b31_replan_stale_refused",
        eq("second successor", stale.is_ok(), false),
    );
    let old_body = q.begin_send(p, "call-begin-old", base.clone(), CRED.into());
    check(
        att,
        "b31_old_body_refused",
        eq("permit for old body", old_body.is_ok(), false),
    );
    check(
        att,
        "b31_replan_zero_arrivals",
        eq("arrivals", r.count(), 0),
    );

    stage("send_successor");
    let done = send_current(att, &q, &fx, &r, &next, &s1);
    if drift == Drift::Revoked {
        // The pre-revocation grant stays refused on its own, before any replay.
        check(
            att,
            "b31_old_grant_denied",
            eq(
                "begin_send with the old grant",
                q.begin_send(p, KB, base.clone(), CRED.into()).err(),
                Some(Error::Denied),
            ),
        );
        check(att, "b31_old_grant_arrivals", eq("arrivals", r.count(), 1));
    }
    if let Some(a) = r.arrivals().first() {
        let req = fixture::body(att, a);
        let names = tool_names(&req);
        match drift {
            Drift::ToolAdded => check(
                att,
                "b31_received_tools",
                eq("tools", names, vec!["lookup", "search"]),
            ),
            Drift::ToolRemoved => check(
                att,
                "b31_received_tools",
                eq("tools", names, Vec::<&str>::new()),
            ),
            Drift::SchemaChanged => check(
                att,
                "b31_received_schema",
                eq(
                    "lookup.query type",
                    &req["tools"][0]["function"]["parameters"]["properties"]["query"]["type"],
                    &json!("string"),
                ),
            ),
            _ => check(
                att,
                "b31_received_tools",
                eq("tools", names, vec!["lookup"]),
            ),
        }
    }
    check(att, "close", eq("close", close(q), Ok(())));

    stage("cold_reopen");
    let (q, _) = ok(att, "cold_open", open(&dir, None));
    let again = ok(att, "cold_snapshot", q.call_snapshot(p, &s1.slot));
    check(
        att,
        "b31_cold_successor",
        eq("successor after reopen", again.as_ref(), Some(&done)),
    );
    old_generation(att, &q, &fx, drift, "b31_cold_old_closed", &s0.slot);
    check(
        att,
        "b31_cold_arrivals",
        eq("arrivals", (r.count(), ru.count()), (1, 0)),
    );
    check(att, "reclose", eq("close", close(q), Ok(())));
}

macro_rules! b31 {
    ($($name:ident => $drift:ident,)*) => {$(
        case!($name, "b31 K0.3; E3", |att| b31(&att, Drift::$drift));
    )*};
}
b31! {
    t02_15_binding_drift_b31_begin_send_unchanged_before_intent_c_normal_wp05 => Unchanged,
    t02_15_binding_drift_b31_begin_send_instructions_before_intent_c_normal_wp05 => Instructions,
    t02_15_binding_drift_b31_begin_send_trusted_before_intent_c_normal_wp05 => Trusted,
    t02_15_binding_drift_b31_begin_send_tool_added_before_intent_c_normal_wp05 => ToolAdded,
    t02_15_binding_drift_b31_begin_send_tool_removed_before_intent_c_normal_wp05 => ToolRemoved,
    t02_15_binding_drift_b31_begin_send_schema_changed_before_intent_c_normal_wp05 => SchemaChanged,
    t02_15_binding_drift_b31_begin_send_history_dropped_before_intent_c_normal_wp05 => HistoryDropped,
    t02_15_binding_drift_b31_begin_send_settings_rev_before_intent_c_normal_wp05 => SettingsRev,
    t02_15_binding_drift_b31_begin_send_context_rev_before_intent_c_normal_wp05 => ContextRev,
    t02_15_binding_drift_b31_begin_send_credit_before_intent_c_normal_wp05 => Credit,
    t02_15_binding_drift_b31_begin_send_budget_shrink_before_intent_c_normal_wp05 => BudgetShrink,
    t02_15_binding_drift_b31_begin_send_layout_before_intent_c_normal_wp05 => Layout,
    t02_15_binding_drift_b31_begin_send_revoked_before_intent_c_normal_wp05 => Revoked,
    t02_15_binding_drift_b31_begin_send_source_withdrawn_before_intent_c_normal_wp05 => SourceWithdrawn,
    t02_15_binding_drift_b31_begin_send_input_withdrawn_before_intent_c_normal_wp05 => InputWithdrawn,
}

// ------------------------------------- K0.5 a12 three-transaction matrix

#[derive(Clone, Copy, PartialEq)]
enum Tx {
    Prepare,
    Begin,
    Save,
}

#[derive(Clone, Copy, PartialEq)]
enum Cut {
    ConfirmedBefore,
    ConfirmedAfter,
    AmbiguousBefore,
    AmbiguousAfter,
}

impl Cut {
    fn fault(self) -> Option<&'static str> {
        match self {
            Cut::ConfirmedBefore => Some("call_before_failed"),
            Cut::ConfirmedAfter => None,
            Cut::AmbiguousBefore => Some("call_before_unknown"),
            Cut::AmbiguousAfter => Some("call_after_unknown"),
        }
    }
    fn error(self) -> Option<Error> {
        match self {
            Cut::ConfirmedBefore => Some(Error::Storage),
            Cut::ConfirmedAfter => None,
            Cut::AmbiguousBefore | Cut::AmbiguousAfter => Some(Error::Unknown),
        }
    }
    fn committed(self) -> bool {
        matches!(self, Cut::ConfirmedAfter | Cut::AmbiguousAfter)
    }
    fn ambiguous(self) -> bool {
        matches!(self, Cut::AmbiguousBefore | Cut::AmbiguousAfter)
    }
}

fn a12(att: &Attempt, tx: Tx, cut: Cut) {
    let r = Receiver::start(Reply::Complete);
    let ru = Receiver::start(Reply::Complete);
    let (dir, fx) = domain(att, "d", r.port(), ru.port());
    let p = fx.creds.p.as_str();
    let (q, hooks) = ok(att, "open", open(&dir, None));
    let (site, key) = match tx {
        Tx::Prepare => ("call_prepare", KP),
        Tx::Begin => ("call_begin", KB),
        Tx::Save => ("call_save", KF),
    };
    stage("before_cut");
    let mut attempt = None;
    let mut pending = None;
    if tx != Tx::Prepare {
        ok(att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
    }
    if tx == Tx::Save {
        let (a, t) = dispatch(att, &q, &fx, KB, &fx.plan);
        attempt = Some(a);
        pending = Some(t);
    }
    let sent = usize::from(tx == Tx::Save);

    stage("cut");
    if let Some(name) = cut.fault() {
        hooks.arm(name);
    }
    let result = match (tx, pending.take()) {
        (Tx::Prepare, _) => q.prepare_call(p, KP, fx.plan.clone()).map(drop),
        // A permit from a fresh commit is dropped untransmitted: a lost
        // permit must never be minted again.
        (Tx::Begin, _) => q
            .begin_send(p, KB, fx.plan.clone(), CRED.into())
            .map(|permit| attempt = Some(permit.attempt_id().to_owned())),
        (Tx::Save, Some(t)) => q.finish_call(p, KF, t).map(drop),
        (Tx::Save, None) => unreachable!("save cut without a transmission"),
    };
    check(
        att,
        "a12_result",
        eq("command error", result.err(), cut.error()),
    );
    att.note("a12_cuts", json!({ "cuts": hooks.cuts() }));
    check(
        att,
        "a12_cut_before_reached",
        eq(
            "before-commit boundary",
            hooks.hit(&format!("{site}_before_commit"), key),
            true,
        ),
    );
    if cut != Cut::AmbiguousAfter {
        check(
            att,
            "a12_cut_after_reached",
            eq(
                "after-commit boundary",
                hooks.hit(&format!("{site}_after_commit"), key),
                cut.committed(),
            ),
        );
    }
    check(att, "a12_arrivals_at_cut", eq("arrivals", r.count(), sent));

    stage("unrelated_progress");
    if cut.ambiguous() {
        check(
            att,
            "a12_same_domain_writes_stop",
            eq(
                "new same-domain prepare",
                q.prepare_call(p, "u-prepare", fx.plan_u.clone()).err(),
                Some(Error::Stopped),
            ),
        );
        healthy(att);
    } else if tx == Tx::Begin && cut == Cut::ConfirmedAfter {
        // Committed but untransmitted: no second permit in this session.
        no_new_permit(att, &q, &fx, &r, 0);
    }
    let closed = close(q);
    att.note("a12_close", json!({ "result": format!("{closed:?}") }));

    if cut.ambiguous() {
        stage("reconcile");
        open_refused(att, &dir);
        let found = reconcile(att, &dir, &fx, key, true);
        let want = match (tx, cut.committed()) {
            (_, false) => None,
            (Tx::Prepare, true) => Some((CallState::Prepared, 0, 0)),
            // A committed intent reconciles as Sending or Uncertain (not
            // frozen which), with its one attempt and one debit.
            (Tx::Begin, true) => found
                .as_ref()
                .map(|s| (s.state, 1, 1))
                .filter(|w| matches!(w.0, CallState::Sending | CallState::Uncertain)),
            (Tx::Save, true) => Some((CallState::Saved, 1, 1)),
        };
        expect(att, "a12_reconciled", found.as_ref(), want);
    }

    stage("cold_open");
    let (q, _) = ok(att, "cold_open", open(&dir, None));
    let snap = snapshot(att, &q, &fx);
    let want = match (tx, cut.committed()) {
        (Tx::Prepare, false) => None,
        (Tx::Prepare, true) | (Tx::Begin, false) => Some((CallState::Prepared, 0, 0)),
        (Tx::Begin, true) | (Tx::Save, false) => Some((CallState::Uncertain, 1, 1)),
        (Tx::Save, true) => Some((CallState::Saved, 1, 1)),
    };
    expect(att, "a12_cold_snapshot", snap.as_ref(), want);
    if let (Some(s), Some(a)) = (&snap, &attempt) {
        check(
            att,
            "a12_original_attempt",
            eq("current attempt", s.current_attempt.as_ref(), Some(a)),
        );
    }

    stage("recovery");
    match (tx, cut.committed()) {
        (Tx::Prepare, false) | (Tx::Begin, false) => {
            // Proven absent: zero outbound so far, guards pass again, one arrival.
            if tx == Tx::Prepare {
                ok(att, "reprepare", q.prepare_call(p, KP, fx.plan.clone()));
            }
            let (a, t) = dispatch(att, &q, &fx, KB, &fx.plan);
            let done = ok(att, "finish_call", q.finish_call(p, KF, t));
            saved(att, &q, &fx, &done, &a);
            check(att, "a12_recovered_arrivals", eq("arrivals", r.count(), 1));
        }
        (Tx::Prepare, true) => {
            let replay = q.prepare_call(p, KP, fx.plan.clone());
            check(
                att,
                "a12_prepare_reused",
                eq("prepare replay", replay.as_ref().ok(), snap.as_ref()),
            );
            let (a, t) = dispatch(att, &q, &fx, KB, &fx.plan);
            let done = ok(att, "finish_call", q.finish_call(p, KF, t));
            saved(att, &q, &fx, &done, &a);
            check(att, "a12_recovered_arrivals", eq("arrivals", r.count(), 1));
        }
        (Tx::Begin, true) | (Tx::Save, false) => no_new_permit(att, &q, &fx, &r, sent),
        (Tx::Save, true) => {
            if let (Some(s), Some(a)) = (&snap, &attempt) {
                saved(att, &q, &fx, s, a);
            }
            no_new_permit(att, &q, &fx, &r, 1);
        }
    }
    check(
        att,
        "a12_unrelated_u_untouched",
        eq("U arrivals", ru.count(), 0),
    );
    check(att, "close", eq("close", close(q), Ok(())));
}

macro_rules! a12 {
    ($($name:ident => $tx:ident $cut:ident,)*) => {$(
        case!($name, "a12 K0.5; E1", |att| a12(&att, Tx::$tx, Cut::$cut));
    )*};
}
a12! {
    t02_02_send_save_cut_a12_commit_prepare_confirmed_before_commit_c_normal_wp05 => Prepare ConfirmedBefore,
    t02_02_send_save_cut_a12_commit_prepare_confirmed_after_commit_c_normal_wp05 => Prepare ConfirmedAfter,
    t02_02_send_save_cut_a12_commit_prepare_ambiguous_before_commit_c_normal_wp05 => Prepare AmbiguousBefore,
    t02_02_send_save_cut_a12_commit_prepare_ambiguous_after_commit_c_normal_wp05 => Prepare AmbiguousAfter,
    t02_02_send_save_cut_a12_commit_begin_send_confirmed_before_commit_c_normal_wp05 => Begin ConfirmedBefore,
    t02_02_send_save_cut_a12_commit_begin_send_confirmed_after_commit_c_normal_wp05 => Begin ConfirmedAfter,
    t02_02_send_save_cut_a12_commit_begin_send_ambiguous_before_commit_c_normal_wp05 => Begin AmbiguousBefore,
    t02_02_send_save_cut_a12_commit_begin_send_ambiguous_after_commit_c_normal_wp05 => Begin AmbiguousAfter,
    t02_02_send_save_cut_a12_commit_save_confirmed_before_commit_c_normal_wp05 => Save ConfirmedBefore,
    t02_02_send_save_cut_a12_commit_save_confirmed_after_commit_c_normal_wp05 => Save ConfirmedAfter,
    t02_02_send_save_cut_a12_commit_save_ambiguous_before_commit_c_normal_wp05 => Save AmbiguousBefore,
    t02_02_send_save_cut_a12_commit_save_ambiguous_after_commit_c_normal_wp05 => Save AmbiguousAfter,
}
