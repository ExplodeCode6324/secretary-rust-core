//! WP06 d11 / WP06-B semantic review controls (docs/fix/2026-12-24-issue16-wp06/
//! cases.zh-CN.md §5.10, WP06-D d11, WP06-B b41 / T11 / A3-23).
//!
//! All state is constructed strictly through production entries (`Store::create`,
//! `Queue::settings_stage`/`settings_activate`, `Queue::accept_text`,
//! `Queue::claim_text`, `Queue::review_units`, `Queue::review_input_units`,
//! `Queue::input_review`, `Queue::approval_decide`, `Queue::turn_resume`, and
//! `Runtime::advance`) with scripted loopback `Peer` replies. No direct DB
//! setup, no fake receipts, no ignored tests.

use super::fixture::{KEY, Peer, answer, bounded, calls, close, limits, open, seed_with};
use super::text_fixture::{parse_sse, read_original_text, stage_and_activate};
use crate::call::Calls;
use crate::main::{ReviewUnit, SessionView, TextInput, instructions};
use crate::queue::Queue;
use crate::runtime::{Mode, Runtime, Settings, StepRef, TurnView, Yield};
use crate::{Credentials, Error, SourceId};
use serde_json::{Value, json};
use std::path::PathBuf;

const B41_MIXED_TEXT: &str = "你好🙂 你好🙂 请整理清单。如未发，取消旧发送。";

struct ReviewDomain {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
    peer: Peer,
}

impl ReviewDomain {
    fn new(tag: &str) -> Self {
        let tmp = tempfile::Builder::new()
            .prefix(&format!("wp06-d11-{tag}-"))
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let (creds, _) = seed_with(&dir, "bootstrap-review-seed");
        Self {
            _tmp: tmp,
            dir,
            creds,
            peer: Peer::new(),
        }
    }

    fn p(&self) -> &str {
        &self.creds.p
    }

    fn q(&self) -> &str {
        &self.creds.q
    }

    fn strict_settings(&self, allowance: u64) -> Settings {
        let mut cfg = Settings::new(limits(self.peer.port()));
        cfg.mode = Mode::Strict;
        cfg.allowance = allowance;
        cfg.instructions = instructions();
        cfg
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn find_input<'a>(session: &'a SessionView, owner: &SourceId) -> &'a TextInput {
    session
        .inputs
        .iter()
        .find(|i| &i.owner == owner)
        .unwrap_or_else(|| panic!("missing TextInput for {owner:?}"))
}

fn has_commitment(work: &Value) -> bool {
    work["items"]
        .as_array()
        .is_some_and(|items| items.iter().any(|it| it["kind"] == "commitment"))
}

fn acceptance_receipt(work: &Value) -> String {
    work["items"]
        .as_array()
        .expect("Work.items array")
        .iter()
        .find(|it| it["kind"] == "commitment")
        .and_then(|it| it["acceptance_receipt"].as_str())
        .filter(|s| s.starts_with("wacc_"))
        .expect("committed item must hold real acceptance_receipt wacc_...")
        .to_owned()
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn next_step(res: Result<Yield, Error>, what: &str) -> StepRef {
    match res {
        Ok(Yield::Next(step)) => step,
        other => panic!("{what}: expected Yield::Next, got {other:?}"),
    }
}

/// Sets up a real waiting strict first-time commitment `A` parked on
/// `Approval`. Returns `(a_owner, a_step, binding)`.
fn setup_waiting_approval(
    q: &Queue,
    token: &str,
    peer: &Peer,
    tag: &str,
) -> (SourceId, StepRef, String) {
    let r = q
        .accept_text(
            token,
            &format!("{tag}-a-accept"),
            "Prepare the Q4 migration checklist.",
        )
        .expect("accept A");
    let s0 = q
        .claim_text(token, &format!("{tag}-a-claim"), &r.source_id)
        .expect("claim A");

    peer.reply(calls(&[("call_a_list", "log_list", "{}")]));
    let s1 = next_step(advance(q, token, &s0), "A log_list");
    let v_list = q.turn(token, &r.source_id).expect("A turn after log_list");
    let list_json: Value = serde_json::from_str(
        &v_list
            .groups
            .last()
            .expect("A log_list group")
            .results
            .iter()
            .find(|x| x.call_id == "call_a_list")
            .expect("call_a_list result")
            .content,
    )
    .expect("log_list JSON");
    let owner_seq = find_input(&q.session(token).expect("session"), &r.source_id).seq;
    let basis_ref = list_json["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["seq"].as_u64() == Some(owner_seq))
        .and_then(|item| item["ref"].as_str())
        .expect("authorized basis ref for A")
        .to_owned();

    let commit_args = json!({
        "op": "create",
        "kind": "commitment",
        "basis": basis_ref,
        "delta": "Commit to Friday migration",
        "criteria": ["Master explicitly approves"]
    })
    .to_string();
    peer.reply(calls(&[(
        "call_a_commit",
        "conscious_update",
        &commit_args,
    )]));
    assert_eq!(
        advance(q, token, &s1),
        Ok(Yield::Wait("Approval".into())),
        "A must park awaiting strict approval"
    );

    let turn_a = q.turn(token, &r.source_id).expect("A waiting turn");
    let binding = turn_a
        .pending
        .clone()
        .expect("A must hold exact approval binding");
    assert!(!has_commitment(&q.session(token).expect("session").work));
    (r.source_id, turn_a.step, binding)
}

/// Inspects the actual encoded request sent for `owner` and verifies that:
/// - `messages[idx]` is the exact immutable user original;
/// - `messages[idx - 1]` is the trusted `system` block carrying `review`;
/// - `review.units` matches `q.review_units(token, owner)` identically;
/// - every span lies on valid UTF-8 char boundaries and covers `0..text.len()`
///   contiguously with no gaps or overlaps.
fn inspect_wire_review(
    q: &Queue,
    token: &str,
    owner: &SourceId,
    wire_bytes: &[u8],
    expected_text: &str,
) -> (Value, Vec<ReviewUnit>) {
    let sent: Value = serde_json::from_slice(wire_bytes).expect("wire JSON");
    let messages = sent["messages"].as_array().expect("wire messages");
    let user_idx = messages
        .iter()
        .rposition(|m| m["role"] == "user")
        .expect("user message in wire");
    assert!(user_idx > 0, "trusted system message must precede user");
    assert_eq!(
        messages[user_idx]["content"].as_str(),
        Some(expected_text),
        "wire user message must match immutable original"
    );
    assert_eq!(messages[user_idx - 1]["role"], "system");
    let trusted: Value = serde_json::from_str(
        messages[user_idx - 1]["content"]
            .as_str()
            .expect("system content string"),
    )
    .expect("trusted system JSON");
    let review = trusted["review"].clone();
    assert_eq!(review["rule"].as_str(), Some("review.v1"));
    assert_eq!(review["revision"].as_u64(), Some(1));
    assert!(is_sha256_hex(
        review["source"].as_str().expect("review.source")
    ));

    let host_units = q.review_units(token, owner).expect("review_units");
    let wire_units = review["units"].as_array().expect("review.units array");
    assert!(!host_units.is_empty(), "at least one review unit");
    assert_eq!(
        wire_units.len(),
        host_units.len(),
        "wire and host unit counts match"
    );

    let mut cursor = 0usize;
    let mut rebuilt = String::new();
    for (wu, hu) in wire_units.iter().zip(&host_units) {
        assert_eq!(wu["id"].as_str(), Some(hu.id.as_str()));
        assert_eq!(wu["start"].as_u64(), Some(hu.start as u64));
        assert_eq!(wu["end"].as_u64(), Some(hu.end as u64));
        assert_eq!(&hu.source, owner);
        assert_eq!(hu.revision, 1);
        assert_eq!(hu.start, cursor, "contiguous unit start");
        assert!(hu.start < hu.end, "non-empty unit span");
        assert!(
            expected_text.is_char_boundary(hu.start) && expected_text.is_char_boundary(hu.end),
            "unit boundaries must be valid UTF-8 char boundaries"
        );
        rebuilt.push_str(&expected_text[hu.start..hu.end]);
        cursor = hu.end;
    }
    assert_eq!(cursor, expected_text.len(), "full coverage of original");
    assert_eq!(rebuilt, expected_text, "unit slices reconstruct original");
    (review, host_units)
}

/// Runs a review turn `B` with a caller-supplied `reply_builder` receiving
/// `(wire_review_json, host_units)`, then returns `(turn_b, raw_saved_content)`.
fn run_review_turn(
    q: &Queue,
    token: &str,
    peer: &Peer,
    b_owner: &SourceId,
    b_step: &StepRef,
    b_text: &str,
    raw_reply: &str,
) -> (TurnView, String, Vec<u8>) {
    peer.reply(answer(raw_reply));
    let out = advance(q, token, b_step);
    assert!(
        matches!(out, Ok(Yield::Output(_))),
        "review turn B should publish answer: {out:?}"
    );
    let snap = q
        .call_snapshot(token, &b_step.slot())
        .expect("call_snapshot")
        .expect("snapshot for B");
    let (wire_bytes, sse_bytes) = Runtime::new(q, token)
        .role
        .originals(&snap)
        .expect("originals for B");
    let sse = parse_sse(&sse_bytes).expect("parse_sse for B");
    let turn_b = q.turn(token, b_owner).expect("turn B");
    assert_eq!(
        read_original_text(q, token, b_owner).expect("read B original"),
        b_text
    );
    (turn_b, sse.content, wire_bytes)
}

fn valid_proposal(review_obj: &Value, units: &[ReviewUnit], clean_answer: &str) -> String {
    let ids: Vec<&str> = units.iter().map(|u| u.id.as_str()).collect();
    json!({
        "answer": clean_answer,
        "review": {
            "rule": review_obj["rule"],
            "source": review_obj["source"],
            "revision": review_obj["revision"],
            "units": ids,
            "intent": "query",
            "affected": [],
            "unresolved": []
        }
    })
    .to_string()
}

/// Helper to assert that `A` remains blocked by an unreviewed input after
/// Master approves `A`'s binding.
fn assert_prior_commitment_blocked(
    q: &Queue,
    token: &str,
    a_owner: &SourceId,
    a_step: &StepRef,
    binding: &str,
    tag: &str,
) -> StepRef {
    q.approval_decide(token, &format!("{tag}-approve"), a_step, binding, true)
        .expect("Master approves A");
    let a_after_decide = q
        .turn(token, a_owner)
        .expect("A after approval_decide")
        .step;
    let resumed = q
        .turn_resume(token, &format!("{tag}-resume"), &a_after_decide)
        .expect("resume A into PendingReview check");
    assert_eq!(
        advance(q, token, &resumed),
        Ok(Yield::Wait("PendingReview".into())),
        "A must park with PendingReview while later input is unreviewed"
    );
    let sess = q.session(token).expect("session after blocked A");
    assert_eq!(sess.consumed, 0, "blocked A must consume zero approvals");
    assert!(
        !has_commitment(&sess.work),
        "blocked A must not commit to Work"
    );
    let turn_a = q.turn(token, a_owner).expect("A parked turn");
    assert_eq!(turn_a.parked.as_deref(), Some("PendingReview"));
    assert_eq!(turn_a.pending.as_deref(), Some(binding));
    assert_eq!(
        q.turn_resume(token, &format!("{tag}-resume-again"), &turn_a.step),
        Err(Error::Conflict),
        "turn_resume must refuse A while unreviewed input remains"
    );
    turn_a.step
}

// ------------------------------------------------------------------ tests

/// Valid automatic resolution (`ReviewUnrelated`): real waiting strict
/// commitment `A` + independent Chinese question `B` with complete `review.v1`
/// proposal. Verifies frozen user/system mappings, raw Saved retaining the
/// proposal JSON, published answer containing only `answer`, and that `A`
/// proceeds and consumes its approval once.
#[test]
fn d11_valid_auto_unrelated_question_and_saved_answer_c_normal_wp06() {
    bounded(
        "d11_valid_auto_unrelated_question_and_saved_answer_c_normal_wp06",
        || {
            let d = ReviewDomain::new("valid-auto");
            let q = open(&d.dir);
            stage_and_activate(&q, d.p(), "cfg", d.strict_settings(8)).expect("activate");

            let (a_owner, a_step, binding) = setup_waiting_approval(&q, d.p(), &d.peer, "auto");

            let b_text = "今天天气怎样？";
            let b_acc = q.accept_text(d.p(), "b-accept", b_text).expect("accept B");
            let b_step = q
                .claim_text(d.p(), "b-claim", &b_acc.source_id)
                .expect("claim B");
            let b_units = q.review_units(d.p(), &b_acc.source_id).expect("B units");
            let b_view = q.turn(d.p(), &b_acc.source_id).expect("B turn view");
            let source_digest = crate::types::digest(
                json!([b_view.candidate, b_acc.source_id])
                    .to_string()
                    .as_bytes(),
            );
            let clean_answer = "今天晴朗，适合外出。";
            let raw_reply = valid_proposal(
                &json!({
                    "rule": "review.v1",
                    "revision": 1,
                    "source": source_digest
                }),
                &b_units,
                clean_answer,
            );

            let (turn_b, saved_raw, wire_bytes) = run_review_turn(
                &q,
                d.p(),
                &d.peer,
                &b_acc.source_id,
                &b_step,
                b_text,
                &raw_reply,
            );
            let (wire_review, _) =
                inspect_wire_review(&q, d.p(), &b_acc.source_id, &wire_bytes, b_text);
            assert_eq!(wire_review["source"].as_str(), Some(source_digest.as_str()));

            assert!(
                turn_b.controls.iter().any(|c| c == "ReviewUnrelated"),
                "valid independent question must record ReviewUnrelated: {:?}",
                turn_b.controls
            );
            assert!(
                find_input(&q.session(d.p()).expect("session"), &b_acc.source_id).reviewed,
                "ReviewUnrelated must mark B reviewed"
            );
            assert_eq!(
                turn_b.output.as_deref(),
                Some(clean_answer),
                "published answer must contain only answer field, not proposal JSON"
            );
            assert_eq!(
                saved_raw, raw_reply,
                "raw Saved must preserve the full original proposal JSON"
            );

            // Prior waiting commitment A is now unblocked by B.
            q.approval_decide(d.p(), "a-approve", &a_step, &binding, true)
                .expect("approve A");
            let a_after_decide = q
                .turn(d.p(), &a_owner)
                .expect("A after approval_decide")
                .step;
            let a_resumed = q
                .turn_resume(d.p(), "a-resume", &a_after_decide)
                .expect("resume A after ReviewUnrelated");
            let a_next = next_step(advance(&q, d.p(), &a_resumed), "A commits after B reviewed");
            let sess = q.session(d.p()).expect("session after A commit");
            assert_eq!(sess.consumed, 1, "approval consumed exactly once");
            assert!(has_commitment(&sess.work), "A commitment committed");

            let receipt = acceptance_receipt(&sess.work);
            d.peer.reply(answer(&format!(
                "迁移承诺已获批准并正式接受（回执 {receipt}）。"
            )));
            assert!(matches!(advance(&q, d.p(), &a_next), Ok(Yield::Output(_))));
            close(q);
        },
    );
}

/// Emoji UTF-8 boundaries in a positive independent Chinese question:
/// verifies exact char-boundary spans and automatic `ReviewUnrelated`.
#[test]
fn d11_emoji_utf8_boundary_valid_question_c_normal_wp06() {
    bounded(
        "d11_emoji_utf8_boundary_valid_question_c_normal_wp06",
        || {
            let d = ReviewDomain::new("emoji-ok");
            let q = open(&d.dir);
            stage_and_activate(&q, d.p(), "cfg", d.strict_settings(8)).expect("activate");
            let (_a_owner, _a_step, _binding) = setup_waiting_approval(&q, d.p(), &d.peer, "emoji");

            let b_text = "今天🙂怎样？";
            let b_acc = q.accept_text(d.p(), "b-accept", b_text).expect("accept B");
            let b_step = q
                .claim_text(d.p(), "b-claim", &b_acc.source_id)
                .expect("claim B");
            let b_units = q.review_units(d.p(), &b_acc.source_id).expect("B units");
            let b_view = q.turn(d.p(), &b_acc.source_id).expect("B view");
            let source_digest = crate::types::digest(
                json!([b_view.candidate, b_acc.source_id])
                    .to_string()
                    .as_bytes(),
            );
            let clean_answer = "状态很好。";
            let raw_reply = valid_proposal(
                &json!({"rule": "review.v1", "revision": 1, "source": source_digest}),
                &b_units,
                clean_answer,
            );

            let (turn_b, saved_raw, wire_bytes) = run_review_turn(
                &q,
                d.p(),
                &d.peer,
                &b_acc.source_id,
                &b_step,
                b_text,
                &raw_reply,
            );
            inspect_wire_review(&q, d.p(), &b_acc.source_id, &wire_bytes, b_text);
            assert!(turn_b.controls.iter().any(|c| c == "ReviewUnrelated"));
            assert!(find_input(&q.session(d.p()).expect("session"), &b_acc.source_id).reviewed);
            assert_eq!(turn_b.output.as_deref(), Some(clean_answer));
            assert_eq!(saved_raw, raw_reply);
            close(q);
        },
    );
}

/// Semantic traps (WP06-B b41 / WP06-D d11): repeated Chinese + emoji,
/// across-segment negation, conditional, quotation, and reference. Even when
/// the model falsely proposes `intent: "query", affected: [], unresolved: []`
/// with a completely valid envelope/source/units, the host must record
/// `ReviewNeedsDecision`, preserve raw Saved, publish only `answer`, and keep
/// the prior waiting commitment blocked.
#[test]
fn d11_chinese_emoji_repeated_and_semantic_traps_blocked_c_normal_wp06() {
    bounded(
        "d11_chinese_emoji_repeated_and_semantic_traps_blocked_c_normal_wp06",
        || {
            let cases: &[(&str, &str, usize)] = &[
                ("b41_repeated_emoji_cond_neg", B41_MIXED_TEXT, 3),
                ("across_segment_negation", "现在几点？不要发送。", 2),
                ("conditional", "如果批准了，什么时候发？", 2),
                ("quotation", "“现在几点？”是什么意思？", 2),
                ("reference", "那个什么时候发？", 1),
                ("english_negation", "What time is it? Do not send.", 2),
            ];
            for (tag, b_text, min_units) in cases {
                let d = ReviewDomain::new(tag);
                let q = open(&d.dir);
                stage_and_activate(&q, d.p(), "cfg", d.strict_settings(8)).expect("activate");
                let (a_owner, a_step, binding) = setup_waiting_approval(&q, d.p(), &d.peer, tag);

                let b_acc = q.accept_text(d.p(), "b-accept", b_text).expect("accept B");
                let b_step = q
                    .claim_text(d.p(), "b-claim", &b_acc.source_id)
                    .expect("claim B");
                let b_units = q.review_units(d.p(), &b_acc.source_id).expect("B units");
                assert!(
                    b_units.len() >= *min_units,
                    "{tag}: expected >= {min_units} units, got {}",
                    b_units.len()
                );
                let b_view = q.turn(d.p(), &b_acc.source_id).expect("B view");
                let source_digest = crate::types::digest(
                    json!([b_view.candidate, b_acc.source_id])
                        .to_string()
                        .as_bytes(),
                );
                let clean_answer = "已收到，等待核对。";
                let raw_reply = valid_proposal(
                    &json!({"rule": "review.v1", "revision": 1, "source": source_digest}),
                    &b_units,
                    clean_answer,
                );

                let (turn_b, saved_raw, wire_bytes) = run_review_turn(
                    &q,
                    d.p(),
                    &d.peer,
                    &b_acc.source_id,
                    &b_step,
                    b_text,
                    &raw_reply,
                );
                inspect_wire_review(&q, d.p(), &b_acc.source_id, &wire_bytes, b_text);
                assert!(
                    turn_b.controls.iter().any(|c| c == "ReviewNeedsDecision"),
                    "{tag}: expected ReviewNeedsDecision, got {:?}",
                    turn_b.controls
                );
                assert!(
                    !find_input(&q.session(d.p()).expect("session"), &b_acc.source_id).reviewed,
                    "{tag}: B must remain unreviewed"
                );
                assert_eq!(turn_b.output.as_deref(), Some(clean_answer));
                assert_eq!(saved_raw, raw_reply);

                assert_prior_commitment_blocked(&q, d.p(), &a_owner, &a_step, &binding, tag);
                close(q);
            }
        },
    );
}

/// Malformed / tampered / incomplete / duplicate / mismatched / absent
/// proposals on an otherwise valid two-sentence independent Chinese question.
#[test]
fn d11_malformed_and_mismatched_proposals_blocked_c_normal_wp06() {
    bounded(
        "d11_malformed_and_mismatched_proposals_blocked_c_normal_wp06",
        || {
            let b_text = "今天几号？明天几度？";
            let variants = [
                "incomplete_spans",
                "duplicate_spans",
                "wrong_order_spans",
                "mismatched_revision",
                "mismatched_rule",
                "foreign_target_affected",
                "foreign_target_unresolved",
                "wrong_intent",
                "wrong_source",
                "absent_proposal",
            ];
            for variant in variants {
                let d = ReviewDomain::new(variant);
                let q = open(&d.dir);
                stage_and_activate(&q, d.p(), "cfg", d.strict_settings(8)).expect("activate");
                let (a_owner, a_step, binding) =
                    setup_waiting_approval(&q, d.p(), &d.peer, variant);

                let b_acc = q.accept_text(d.p(), "b-accept", b_text).expect("accept B");
                let b_step = q
                    .claim_text(d.p(), "b-claim", &b_acc.source_id)
                    .expect("claim B");
                let b_units = q.review_units(d.p(), &b_acc.source_id).expect("B units");
                assert_eq!(
                    b_units.len(),
                    2,
                    "two-sentence Chinese question has 2 units"
                );
                let b_view = q.turn(d.p(), &b_acc.source_id).expect("B view");
                let source_digest = crate::types::digest(
                    json!([b_view.candidate, b_acc.source_id])
                        .to_string()
                        .as_bytes(),
                );
                let clean_answer = "今天一号，明天二十度。";

                let raw_reply = match variant {
                    "incomplete_spans" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "duplicate_spans" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id, b_units[0].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "wrong_order_spans" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[1].id, b_units[0].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "mismatched_revision" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 2,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "mismatched_rule" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v2", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "foreign_target_affected" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "query", "affected": ["foreign-item-1"], "unresolved": []
                        }
                    })
                    .to_string(),
                    "foreign_target_unresolved" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "query", "affected": [], "unresolved": ["scope-1"]
                        }
                    })
                    .to_string(),
                    "wrong_intent" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1", "source": source_digest, "revision": 1,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "change", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "wrong_source" => json!({
                        "answer": clean_answer,
                        "review": {
                            "rule": "review.v1",
                            "source": "0000000000000000000000000000000000000000000000000000000000000000",
                            "revision": 1,
                            "units": [b_units[0].id, b_units[1].id],
                            "intent": "query", "affected": [], "unresolved": []
                        }
                    })
                    .to_string(),
                    "absent_proposal" => clean_answer.to_owned(),
                    _ => unreachable!(),
                };

                let (turn_b, saved_raw, wire_bytes) = run_review_turn(
                    &q,
                    d.p(),
                    &d.peer,
                    &b_acc.source_id,
                    &b_step,
                    b_text,
                    &raw_reply,
                );
                inspect_wire_review(&q, d.p(), &b_acc.source_id, &wire_bytes, b_text);
                assert!(
                    turn_b.controls.iter().any(|c| c == "ReviewNeedsDecision"),
                    "{variant}: expected ReviewNeedsDecision, got {:?}",
                    turn_b.controls
                );
                assert!(
                    !find_input(&q.session(d.p()).expect("session"), &b_acc.source_id).reviewed,
                    "{variant}: B must remain unreviewed"
                );
                assert_eq!(turn_b.output.as_deref(), Some(clean_answer));
                assert_eq!(saved_raw, raw_reply);

                assert_prior_commitment_blocked(&q, d.p(), &a_owner, &a_step, &binding, variant);
                close(q);
            }
        },
    );
}

/// Authorized Master intervention (`review_input_units` / `input_review`)
/// without clearing independent ranges, plus post-revision tool execution
/// (`conscious_update` commits once, `conscious_query` sees the item).
#[test]
fn d11_master_intervention_preserves_independent_ranges_and_tools_c_normal_wp06() {
    bounded(
        "d11_master_intervention_preserves_independent_ranges_and_tools_c_normal_wp06",
        || {
            let d = ReviewDomain::new("master-int");
            let mut q = open(&d.dir);
            stage_and_activate(&q, d.p(), "cfg", d.strict_settings(10)).expect("activate");
            let (a_owner, a_step, binding) = setup_waiting_approval(&q, d.p(), &d.peer, "mi");

            let b1_acc = q
                .accept_text(d.p(), "b1-accept", B41_MIXED_TEXT)
                .expect("accept B1");
            let b2_acc = q
                .accept_text(d.p(), "b2-accept", "那个先别发？")
                .expect("accept B2");

            // Unauthorized principal cannot inspect or adjudicate review maps.
            assert_eq!(q.review_units(d.q(), &b1_acc.source_id), Err(Error::Denied));
            assert_eq!(
                q.input_review(d.q(), "unauth-rev", &b1_acc.source_id),
                Err(Error::Denied)
            );
            let b1_units = q.review_units(d.p(), &b1_acc.source_id).expect("B1 units");
            assert_eq!(
                q.review_input_units(d.q(), "unauth-units", &b1_acc.source_id, &b1_units),
                Err(Error::Denied)
            );

            // Tampered / incomplete / duplicate / foreign unit maps are rejected.
            assert_eq!(
                q.review_input_units(d.p(), "empty-units", &b1_acc.source_id, &[]),
                Err(Error::Conflict)
            );
            assert_eq!(
                q.review_input_units(d.p(), "short-units", &b1_acc.source_id, &b1_units[..1]),
                Err(Error::Conflict)
            );
            let mut dup_units = b1_units.clone();
            dup_units[1] = b1_units[0].clone();
            assert_eq!(
                q.review_input_units(d.p(), "dup-units", &b1_acc.source_id, &dup_units),
                Err(Error::Conflict)
            );
            let mut bad_rev = b1_units.clone();
            bad_rev[0].revision = 2;
            assert_eq!(
                q.review_input_units(d.p(), "bad-rev", &b1_acc.source_id, &bad_rev),
                Err(Error::Conflict)
            );
            let mut bad_src = b1_units.clone();
            bad_src[0].source = b2_acc.source_id.clone();
            assert_eq!(
                q.review_input_units(d.p(), "bad-src", &b1_acc.source_id, &bad_src),
                Err(Error::Conflict)
            );
            let sess0 = q.session(d.p()).expect("session after rejected reviews");
            assert!(!find_input(&sess0, &b1_acc.source_id).reviewed);
            assert!(!find_input(&sess0, &b2_acc.source_id).reviewed);

            // A stays blocked while B1 and B2 are unreviewed.
            let a_parked =
                assert_prior_commitment_blocked(&q, d.p(), &a_owner, &a_step, &binding, "mi");

            // Master resolves ONLY B1 via complete host-issued unit map.
            let r_b1 = q
                .review_input_units(d.p(), "rev-b1", &b1_acc.source_id, &b1_units)
                .expect("review B1");
            // Same-key replay returns the exact receipt; fresh key conflicts.
            assert_eq!(
                q.review_input_units(d.p(), "rev-b1", &b1_acc.source_id, &b1_units)
                    .expect("replay rev-b1"),
                r_b1
            );
            assert_eq!(
                q.input_review(d.p(), "rev-b1-dup", &b1_acc.source_id),
                Err(Error::Conflict)
            );

            // Independent range B2 MUST remain unreviewed and keep A blocked.
            let sess1 = q.session(d.p()).expect("session after B1 review");
            assert!(find_input(&sess1, &b1_acc.source_id).reviewed);
            assert!(!find_input(&sess1, &b2_acc.source_id).reviewed);
            assert_eq!(
                q.turn_resume(d.p(), "mi-resume-still-blocked", &a_parked),
                Err(Error::Conflict),
                "A must stay blocked until B2 is also reviewed"
            );

            // Master resolves B2 via direct input_review.
            q.input_review(d.p(), "rev-b2", &b2_acc.source_id)
                .expect("review B2");
            let sess2 = q.session(d.p()).expect("session after B2 review");
            assert!(find_input(&sess2, &b2_acc.source_id).reviewed);

            // Now A resumes, executes its approved commitment once, and
            // conscious_query observes the committed Work item.
            let a_resumed = q
                .turn_resume(d.p(), "mi-resume-now", &a_parked)
                .expect("resume A after both reviews");
            let a_next = next_step(advance(&q, d.p(), &a_resumed), "A commits after reviews");
            let sess3 = q.session(d.p()).expect("session after A commit");
            assert_eq!(sess3.consumed, 1);
            assert!(has_commitment(&sess3.work));

            d.peer
                .reply(calls(&[("call_q_after", "conscious_query", "{}")]));
            let a_final = next_step(advance(&q, d.p(), &a_next), "conscious_query after commit");
            let turn_a = q.turn(d.p(), &a_owner).expect("A turn after query");
            let q_json: Value = serde_json::from_str(
                &turn_a
                    .groups
                    .last()
                    .expect("query group")
                    .results
                    .iter()
                    .find(|x| x.call_id == "call_q_after")
                    .expect("conscious_query result")
                    .content,
            )
            .expect("query JSON");
            assert!(
                q_json["items"]
                    .as_array()
                    .is_some_and(|items| items.iter().any(|it| it["kind"] == "commitment")),
                "conscious_query must return the committed item: {q_json}"
            );
            let receipt = acceptance_receipt(&sess3.work);
            d.peer
                .reply(answer(&format!("已完成提交并核对（回执 {receipt}）。")));
            assert!(matches!(advance(&q, d.p(), &a_final), Ok(Yield::Output(_))));

            // Cold reopen preserves review flags, commitment, and approval count.
            close(q);
            q = open(&d.dir);
            let sess_re = q.session(d.p()).expect("session after reopen");
            assert!(find_input(&sess_re, &b1_acc.source_id).reviewed);
            assert!(find_input(&sess_re, &b2_acc.source_id).reviewed);
            assert_eq!(sess_re.consumed, 1);
            assert!(has_commitment(&sess_re.work));
            close(q);
        },
    );
}

/// Pure read tools remain usable while a pending review blocks a prior write
/// commitment, without clearing the pending review or consuming its approval.
#[test]
fn d11_read_tools_allowed_while_pending_review_c_normal_wp06() {
    bounded(
        "d11_read_tools_allowed_while_pending_review_c_normal_wp06",
        || {
            let d = ReviewDomain::new("reads-pending");
            let q = open(&d.dir);
            stage_and_activate(&q, d.p(), "cfg", d.strict_settings(8)).expect("activate");
            let (a_owner, a_step, binding) = setup_waiting_approval(&q, d.p(), &d.peer, "rp");

            let b_acc = q
                .accept_text(d.p(), "b-accept", "如果批准了，什么时候发？")
                .expect("accept B");
            let b_step = q
                .claim_text(d.p(), "b-claim", &b_acc.source_id)
                .expect("claim B");
            let (turn_b, _, wire_bytes) = run_review_turn(
                &q,
                d.p(),
                &d.peer,
                &b_acc.source_id,
                &b_step,
                "如果批准了，什么时候发？",
                "待确认。",
            );
            inspect_wire_review(
                &q,
                d.p(),
                &b_acc.source_id,
                &wire_bytes,
                "如果批准了，什么时候发？",
            );
            assert!(turn_b.controls.iter().any(|c| c == "ReviewNeedsDecision"));
            assert_prior_commitment_blocked(&q, d.p(), &a_owner, &a_step, &binding, "rp");

            // Independent turn C executes read-only tools cleanly.
            let c_acc = q
                .accept_text(d.p(), "c-accept", "只查一下当前记录")
                .expect("accept C");
            let c_step = q
                .claim_text(d.p(), "c-claim", &c_acc.source_id)
                .expect("claim C");
            d.peer.reply(calls(&[
                ("call_c_list", "log_list", "{}"),
                ("call_c_query", "conscious_query", "{}"),
            ]));
            let c_next = next_step(advance(&q, d.p(), &c_step), "C read tools");
            d.peer.reply(answer("当前暂无已接受承诺。"));
            assert!(matches!(advance(&q, d.p(), &c_next), Ok(Yield::Output(_))));

            let sess = q.session(d.p()).expect("session after C reads");
            assert!(
                !find_input(&sess, &b_acc.source_id).reviewed,
                "pure reads must not clear pending review on B"
            );
            assert_eq!(sess.consumed, 0, "pure reads must not consume A approval");
            assert!(!has_commitment(&sess.work));
            close(q);
        },
    );
}
