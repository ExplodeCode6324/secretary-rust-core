//! WP06 S6 state tests (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.10,
//! docs/architecture/acceptance/decisions/WP06-D.zh-CN.md d13, d14, d17).
//!
//! Controlled offline only. All business state is built through production
//! entries (`Store::create`, `Queue::settings_stage`/`settings_activate`,
//! `Queue::accept_text`/`accept_notice`/`claim_text`, `Runtime::advance`,
//! `Queue::present_notice`/`acknowledge`/`notice_page`, `Queue::configure_fixture`,
//! `Fixture::open`, and grant-admin `set_read`). No direct DB setup, no fake
//! receipts or permits, no ignored tests.

use super::fixture::{KEY, answer, bounded, calls, close, limits, set_read};
use super::text_fixture::{
    TextDomain, accept_and_claim, enable_fixture_isolation, eviction_settings, fixture_tokens,
    open_fixture, stage_and_activate,
};
use crate::call::{Limit, Limits, RequestPlan};
use crate::context::{self, CapabilityHealth, CropStrategy, HealthGate};
use crate::log::InputRef;
use crate::main::TextSource;
use crate::notification::{Inbox, NoticeFilter, verify_pages};
use crate::queue::Queue;
use crate::runtime::{NativeGroup, NativeResult, Runtime, Settings, StepContext, StepRef, Yield};
use crate::types::{CorrelationId, digest};
use crate::{Error, ReceiptOutcome, SourceId};
use serde_json::{Value, json};
use std::collections::BTreeSet;

// ----------------------------------------------------------------- helpers

fn source_ref(candidate: &str, owner: &SourceId) -> String {
    digest(json!([candidate, owner]).to_string().as_bytes())
}

fn advance(q: &Queue, token: &str, step: &StepRef) -> Result<Yield, Error> {
    Runtime::new(q, token).advance(step, KEY.into())
}

fn expect_next(r: Result<Yield, Error>, what: &str) -> StepRef {
    match r {
        Ok(Yield::Next(s)) => s,
        other => panic!("{what}: want Yield::Next, got {other:?}"),
    }
}

fn expect_output(r: Result<Yield, Error>, what: &str) -> String {
    match r {
        Ok(Yield::Output(id)) => id,
        other => panic!("{what}: want Yield::Output, got {other:?}"),
    }
}

fn result_of(q: &Queue, token: &str, owner: &SourceId, call_id: &str) -> NativeResult {
    let v = q.turn(token, owner).expect("turn view");
    v.groups
        .iter()
        .flat_map(|g| g.results.iter())
        .find(|r| r.call_id == call_id)
        .unwrap_or_else(|| panic!("missing result for {call_id}"))
        .clone()
}

fn latest_context_status(body: &Value) -> Value {
    let messages = body["messages"].as_array().expect("messages array");
    let sys = messages
        .iter()
        .rev()
        .find(|m| m["role"] == "system")
        .expect("trailing system message");
    let parsed: Value = serde_json::from_str(sys["content"].as_str().expect("system content str"))
        .expect("trusted system JSON");
    parsed["context_status"].clone()
}

fn opaque_key(sources: &[TextSource], id: &SourceId) -> String {
    sources
        .iter()
        .find(|s| &s.id == id)
        .map(|s| s.reference.clone())
        .unwrap_or_else(|| digest(id.0.as_bytes()))
}

fn probe_assembly(
    q: &Queue,
    tok: &str,
    owner: &SourceId,
    cfg: &Settings,
    groups: Vec<NativeGroup>,
    health: Option<&HealthGate>,
) -> Result<(context::Assembly, Vec<TextSource>), Error> {
    let session = q.session(tok)?;
    let turn = q.turn(tok, owner)?;
    let sources = session.sources(&turn.candidate);
    let current = sources
        .iter()
        .find(|s| s.id == *owner)
        .ok_or(Error::Denied)?;
    let work = crate::action::summary(&session.work, &sources)?;
    let trusted = json!({
        "mode": cfg.mode,
        "guidance": [],
        "authorized_source": { "ref": current.reference },
        "settings_revision": session.settings_rev,
        "work": work,
        "current_input_seq": current.seq,
        "notices": { "visible_count": session.notices["notices"].as_array().map_or(0, Vec::len) },
        "history_incomplete": session.restricted,
        "context_status": { "has_unrestored_forced_history": !session.forced_evicted.is_empty() },
    });
    let mut plan = RequestPlan {
        step: Some(StepContext {
            ordinal: groups.len() as u64,
            groups,
        }),
        input: InputRef::from_record(
            crate::Receipt {
                subjects: vec![owner.clone()],
                followups: vec![],
                result: None,
                outcome: ReceiptOutcome::Committed,
                command_id: "probe".into(),
                intent_digest: digest(b"probe"),
                tx_seq: 1,
                event_seq: current.seq,
                source_id: owner.clone(),
                domain_id: "probe".into(),
                restore_epoch: 0,
                takeover_id: "probe".into(),
                principal: "probe".into(),
            },
            "probe".into(),
            CorrelationId::generated(),
            current.length,
            digest(b"probe-input"),
        ),
        history: vec![],
        instructions: cfg.instructions.clone(),
        trusted: trusted.to_string(),
        tools: crate::action::tools(),
        limits: cfg.limits.clone(),
        budget: cfg.budget.clone(),
        settings_rev: session.settings_rev,
        context_rev: session.revision,
        grant_rev: 1,
        credit: 1,
        timeout_ms: cfg.timeout_ms,
        retry_limit: 0,
        backoff_ms: 0,
    };
    let assembly = context::assemble_with(&mut plan, &session, &sources, cfg, health)?;
    Ok((assembly, sources))
}

fn log_list_sse(id: &str) -> String {
    calls(&[(id, "log_list", "{}")])
}

fn log_read_sse(id: &str, reference: &str, offset: usize, max_bytes: usize) -> String {
    calls(&[(
        id,
        "log_read",
        &json!({ "ref": reference, "offset": offset, "max_bytes": max_bytes }).to_string(),
    )])
}

fn d17_settings(port: u16) -> Settings {
    let mut lim = limits(port);
    lim.native.window = Limit::Known(65_536);
    lim.native.input = Limit::Known(65_536);
    eviction_settings(lim, 65_536, 1)
}

fn create_work_items(
    q: &Queue,
    tok: &str,
    peer: &super::fixture::Peer,
    key_prefix: &str,
    count: usize,
) -> Vec<String> {
    const CHUNK: usize = 5;
    let mut ids = Vec::with_capacity(count);
    let mut idx = 0usize;
    let mut batch = 0usize;
    while idx < count {
        let end = (idx + CHUNK).min(count);
        let key = format!("{key_prefix}-b{batch}");
        let (accepted, step) = accept_and_claim(q, tok, &key, "Create tracked leads.").unwrap();
        let owner = accepted.source_id;
        let cand = q.turn(tok, &owner).expect("turn view").candidate;
        let basis = source_ref(&cand, &owner);
        let specs: Vec<(String, String)> = (idx..end)
            .map(|i| {
                let cid = format!("{key_prefix}_c{i:02}");
                let args = json!({
                    "op": "create",
                    "kind": "lead",
                    "basis": basis,
                    "delta": format!("{key_prefix}-{i:02}"),
                })
                .to_string();
                (cid, args)
            })
            .collect();
        let refs: Vec<(&str, &str, &str)> = specs
            .iter()
            .map(|(cid, args)| (cid.as_str(), "conscious_update", args.as_str()))
            .collect();
        peer.reply(calls(&refs));
        let next = expect_next(advance(q, tok, &step), &key);
        for (cid, _) in &specs {
            let res = result_of(q, tok, &owner, cid);
            let parsed: Value = serde_json::from_str(&res.content).expect("conscious_update JSON");
            let id = parsed["id"]
                .as_str()
                .unwrap_or_else(|| panic!("create {cid} failed: {res:?}"))
                .to_owned();
            ids.push(id);
        }
        peer.reply(answer("ok"));
        expect_output(advance(q, tok, &next), &format!("{key} finish"));
        idx = end;
        batch += 1;
    }
    ids
}

fn parse_query_result(q: &Queue, tok: &str, owner: &SourceId, cid: &str) -> Value {
    let res = result_of(q, tok, owner, cid);
    serde_json::from_str(&res.content)
        .unwrap_or_else(|e| panic!("conscious_query {cid} JSON error: {e}: {}", res.content))
}

fn run_query_turn(
    q: &Queue,
    tok: &str,
    peer: &super::fixture::Peer,
    key: &str,
    args: Value,
) -> (SourceId, Value) {
    let (acc, step) = accept_and_claim(q, tok, key, "Query work snapshot.").unwrap();
    let owner = acc.source_id;
    let cid = format!("{key}_q");
    peer.reply(calls(&[(
        cid.as_str(),
        "conscious_query",
        &args.to_string(),
    )]));
    let next = expect_next(advance(q, tok, &step), key);
    let out = parse_query_result(q, tok, &owner, &cid);
    peer.reply(answer("Query complete."));
    expect_output(advance(q, tok, &next), &format!("{key} finish"));
    (owner, out)
}

// =========================================================================
// d13 (T03-05): Forced eviction at 100, cold reopen, no crop at 101,
//               follow-up at 102 (absent / partial / complete / re-exit)
// =========================================================================

fn seed_d13_history(
    d: &TextDomain,
    q: &Queue,
    tok: &str,
    wide_cfg: &Settings,
) -> (SourceId, usize) {
    stage_and_activate(q, tok, "d13-wide", wide_cfg.clone()).unwrap();

    let h1_text = format!("HISTORY-ONE-ALPHA {}", "A".repeat(420));
    let h2_text = format!("HISTORY-TWO-BETA {}", "B".repeat(420));
    let h1_len = h1_text.len();

    let (r1, s1) = accept_and_claim(q, tok, "d13-h1", &h1_text).unwrap();
    let h1 = r1.source_id;
    d.peer
        .reply(answer(&format!("ack-one {}", "1".repeat(320))));
    expect_output(advance(q, tok, &s1), "d13 h1 answer");

    let (_r2, s2) = accept_and_claim(q, tok, "d13-h2", &h2_text).unwrap();
    d.peer
        .reply(answer(&format!("ack-two {}", "2".repeat(320))));
    expect_output(advance(q, tok, &s2), "d13 h2 answer");

    let before = q.session(tok).unwrap();
    assert_eq!(before.history.len(), 2, "two closed history pairs retained");
    assert!(before.evicted.is_empty());
    assert!(before.forced_evicted.is_empty());

    (h1, h1_len)
}

#[test]
fn d13_forced_eviction_100_101_102_reopen_and_reread_c_wp06() {
    bounded(
        "d13_forced_eviction_100_101_102_reopen_and_reread_c_wp06",
        || {
            let healthy = HealthGate {
                direct_read: CapabilityHealth::Healthy,
                ..Default::default()
            };
            let degraded = HealthGate {
                direct_read: CapabilityHealth::Degraded,
                ..Default::default()
            };

            // Derive the exact tight window threshold on a separate identical
            // probe fixture so turn 100 on the real domain can activate tight_cfg
            // BEFORE claiming turn 100 (without requiring a parked replan).
            let tight_window = {
                let pd = TextDomain::new();
                let ptok = pd.token();
                let pq = pd.open_queue();
                let pwide = eviction_settings(limits(pd.peer.port()), 16_384, 2);
                let (_ph1, _ph1_len) = seed_d13_history(&pd, &pq, ptok, &pwide);
                let (_pr100, pstep100) =
                    accept_and_claim(&pq, ptok, "d13-t100", "Turn 100 prompt.").unwrap();
                let full_probe = probe_assembly(&pq, ptok, &pstep100.owner, &pwide, vec![], None)
                    .expect("full probe")
                    .0;
                // Subtract 200 bytes so trimming small `work`/`notices` views cannot
                // make the full 2-pair history fit without forced eviction of h1.
                let mut tw = full_probe.estimate + 2048 + 512 - 200;
                let reduced_est = {
                    let mut probe_cfg = pwide.clone();
                    probe_cfg.budget.configured = Limits {
                        window: Limit::Known(tw),
                        input: probe_cfg.limits.native.input,
                        output: Limit::Known(2048),
                    };
                    let (reduced, _) = probe_assembly(
                        &pq,
                        ptok,
                        &pstep100.owner,
                        &probe_cfg,
                        vec![],
                        Some(&healthy),
                    )
                    .expect("forced eviction must fit with h1 evicted");
                    assert!(
                        reduced.status.forced_evicted_groups >= 1,
                        "probe must force eviction of at least one group"
                    );
                    reduced.estimate
                };
                tw = (reduced_est + 2048 + 512 + 128).min(full_probe.estimate + 2048 + 512 - 200);
                assert!(
                    tw < full_probe.estimate + 2048 + 512 - 100,
                    "tight window must be strictly below full 2-pair estimate even after view trimming"
                );
                let probe_tight_cfg = eviction_settings(limits(pd.peer.port()), tw, 2);
                // Degraded HealthGate must refuse forced eviction instead of cropping.
                assert!(
                    matches!(
                        probe_assembly(
                            &pq,
                            ptok,
                            &pstep100.owner,
                            &probe_tight_cfg,
                            vec![],
                            Some(&degraded)
                        ),
                        Err(Error::Capacity(_))
                    ),
                    "degraded direct readback must block forced eviction"
                );
                close(pq);
                tw
            };

            let d = TextDomain::new();
            let tok = d.token();
            let mut q = d.open_queue();

            // Generous window with retained_groups = 2 so both history pairs stay
            // until turn 100 forces eviction below retained_groups.
            let wide_cfg = eviction_settings(limits(d.peer.port()), 16_384, 2);
            let (h1, h1_len) = seed_d13_history(&d, &q, tok, &wide_cfg);

            // Activate tight settings BEFORE claiming turn 100 so production
            // Runtime::advance executes under tight_cfg directly.
            let tight_cfg = eviction_settings(limits(d.peer.port()), tight_window, 2);
            let (st100, _act100) =
                stage_and_activate(&q, tok, "d13-tight", tight_cfg.clone()).unwrap();
            assert!(st100.source_id.0 != h1.0);

            // --- State 100: forced eviction through production Runtime::advance ---
            let (_r100, step100) =
                accept_and_claim(&q, tok, "d13-t100", "Turn 100 prompt.").unwrap();

            d.peer
                .reply(answer("Turn 100 settled after forced eviction."));
            expect_output(advance(&q, tok, &step100), "d13 turn 100 output");

            let body100 = d.peer.bodies().last().unwrap().clone();
            let status100 = latest_context_status(&body100);
            assert_eq!(
                status100["crop_strategy"],
                json!("forced"),
                "turn 100 strategy"
            );
            assert_eq!(status100["safe_evicted_groups"], json!(0), "no safe crop");
            assert!(
                status100["forced_evicted_groups"].as_u64().unwrap_or(0) >= 1,
                "turn 100 must record forced eviction"
            );
            assert_eq!(status100["has_unrestored_forced_history"], json!(true));
            assert!(status100["history_manifest"].as_str().is_some());

            let after100 = q.session(tok).unwrap();
            assert!(
                after100.forced_evicted.contains(&h1),
                "h1 durably recorded in forced_evicted"
            );
            assert!(
                after100.evicted.contains(&h1),
                "h1 durably recorded in evicted"
            );

            // --- Cold reopen: durable forced_evicted survives ---
            close(q);
            q = d.open_queue();
            let cold = q.session(tok).unwrap();
            assert!(
                cold.forced_evicted.contains(&h1),
                "forced_evicted must survive cold reopen"
            );

            // --- State 101: generous window, NO new crop, counters NOT carried over ---
            stage_and_activate(&q, tok, "d13-wide-101", wide_cfg.clone()).unwrap();
            let (_r101, step101) =
                accept_and_claim(&q, tok, "d13-t101", "Turn 101 check.").unwrap();
            d.peer.reply(answer("Turn 101 no new crop."));
            expect_output(advance(&q, tok, &step101), "d13 turn 101 output");

            let body101 = d.peer.bodies().last().unwrap().clone();
            let status101 = latest_context_status(&body101);
            assert_eq!(
                status101["crop_strategy"],
                json!("none"),
                "turn 101 has no new crop"
            );
            assert_eq!(status101["safe_evicted_groups"], json!(0));
            assert_eq!(
                status101["forced_evicted_groups"],
                json!(0),
                "startup forced eviction counts must not carry into turn 101"
            );
            assert_eq!(
                status101["has_unrestored_forced_history"],
                json!(true),
                "unrestored forced history flag must remain true"
            );
            assert!(status101["history_manifest"].as_str().is_some());

            // --- State 102: follow-up absent / partial / complete / re-exit ---
            let (_r102, step102) =
                accept_and_claim(&q, tok, "d13-t102", "Follow up on h1.").unwrap();
            let half = h1_len / 2;

            // 1. Absent (no log_read active): full [0, h1_len) missing & forced_pending.
            let (a_absent, srcs) =
                probe_assembly(&q, tok, &step102.owner, &wide_cfg, vec![], Some(&healthy)).unwrap();
            let h1_key = opaque_key(&srcs, &h1);
            assert_eq!(a_absent.status.crop_strategy, CropStrategy::None);
            assert_eq!(a_absent.status.forced_evicted_groups, 0);
            assert!(a_absent.status.has_unrestored_forced_history);
            let absent_missing = a_absent
                .missing
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("h1 missing when absent");
            assert_eq!(
                (absent_missing.ranges[0].start, absent_missing.ranges[0].end),
                (0, h1_len)
            );
            let absent_fp = a_absent
                .forced_pending
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("h1 forced_pending when absent");
            assert_eq!(
                (absent_fp.ranges[0].start, absent_fp.ranges[0].end),
                (0, h1_len)
            );

            // Perform actual authorized log_list + log_read calls via Runtime::advance
            // so every active group passed to probe_assembly is real and validated.
            d.peer.reply(log_list_sse("l102"));
            let s102_1 = expect_next(advance(&q, tok, &step102), "102 log_list");
            let list: Value =
                serde_json::from_str(&result_of(&q, tok, &step102.owner, "l102").content).unwrap();
            let h1_ref = list["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["bytes"].as_u64() == Some(h1_len as u64))
                .expect("h1 ref in log_list")["ref"]
                .as_str()
                .unwrap()
                .to_owned();

            // 2. Partial real reread [0, half): missing shrinks to [half, h1_len),
            //    forced_pending stays [0, h1_len).
            d.peer.reply(log_read_sse("r102_p1", &h1_ref, 0, half));
            let s102_2 = expect_next(advance(&q, tok, &s102_1), "102 partial read");
            assert!(
                result_of(&q, tok, &step102.owner, "r102_p1")
                    .content
                    .contains("HISTORY-ONE-ALPHA")
            );
            let groups_half = q.turn(tok, &step102.owner).unwrap().groups;
            let (a_half, _) = probe_assembly(
                &q,
                tok,
                &step102.owner,
                &wide_cfg,
                groups_half,
                Some(&healthy),
            )
            .unwrap();
            let half_missing = a_half
                .missing
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("h1 still partially missing");
            assert_eq!(half_missing.ranges.len(), 1);
            assert_eq!(
                (half_missing.ranges[0].start, half_missing.ranges[0].end),
                (half, h1_len)
            );
            let half_fp = a_half
                .forced_pending
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("forced_pending remains intact on partial reread");
            assert_eq!(
                (half_fp.ranges[0].start, half_fp.ranges[0].end),
                (0, h1_len)
            );
            assert!(a_half.status.has_unrestored_forced_history);

            // 3. Complete real reread [0, h1_len): missing disappears,
            //    forced_pending stays [0, h1_len).
            d.peer.reply(log_read_sse("r102_p2", &h1_ref, half, h1_len));
            let s102_3 = expect_next(advance(&q, tok, &s102_2), "102 rest read");
            assert!(
                result_of(&q, tok, &step102.owner, "r102_p2")
                    .source
                    .is_some()
            );
            let groups_full = q.turn(tok, &step102.owner).unwrap().groups;
            let (a_full, _) = probe_assembly(
                &q,
                tok,
                &step102.owner,
                &wide_cfg,
                groups_full,
                Some(&healthy),
            )
            .unwrap();
            assert!(
                a_full
                    .missing
                    .entries
                    .iter()
                    .all(|e| e.source_key != h1_key),
                "h1 must disappear from missing when fully reread"
            );
            let full_fp = a_full
                .forced_pending
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("forced_pending stays intact on complete temporary reread");
            assert_eq!(
                (full_fp.ranges[0].start, full_fp.ranges[0].end),
                (0, h1_len)
            );
            assert!(a_full.status.has_unrestored_forced_history);

            // 4. Re-exit (reread no longer in active groups): missing reappears [0, h1_len).
            let (a_reexit, _) =
                probe_assembly(&q, tok, &step102.owner, &wide_cfg, vec![], Some(&healthy)).unwrap();
            let reexit_missing = a_reexit
                .missing
                .entries
                .iter()
                .find(|e| e.source_key == h1_key)
                .expect("h1 missing must reappear on re-exit");
            assert_eq!(
                (reexit_missing.ranges[0].start, reexit_missing.ranges[0].end),
                (0, h1_len)
            );
            assert_eq!(reexit_missing, absent_missing);

            d.peer.reply(answer("Verified h1 from log_read."));
            expect_output(advance(&q, tok, &s102_3), "102 output");

            close(q);
        },
    );
}

// =========================================================================
// d14 (T14-02): Two authorized independent view positions, per-client
//               presentation, explicit read across restart, revoked-read
// =========================================================================

#[test]
fn d14_two_views_present_read_reopen_and_revoked_c_wp06() {
    bounded(
        "d14_two_views_present_read_reopen_and_revoked_c_wp06",
        || {
            let d = TextDomain::new();
            let tok = d.token();
            let mut q = d.open_queue();
            let cfg = eviction_settings(limits(d.peer.port()), 16_384, 4);
            stage_and_activate(&q, tok, "d14-cfg", cfg).unwrap();

            // Publish one local inbox notice through production accept_notice + master_notify.
            let notice_source = {
                let acc = q
                    .accept_notice(
                        tok,
                        "d14-accept",
                        "请只在本地收件箱发布一次复议提醒。",
                        "d14-origin",
                        "local-reminder",
                        "d14-opp-1",
                    )
                    .unwrap();
                let step = q.claim_text(tok, "d14-claim", &acc.source_id).unwrap();
                let cand = q.turn(tok, &acc.source_id).unwrap().candidate;
                let basis = source_ref(&cand, &acc.source_id);
                d.peer.reply(calls(&[(
                    "n1",
                    "master_notify",
                    &json!({ "message": "复议提醒正文", "basis": basis }).to_string(),
                )]));
                let s1 = expect_next(advance(&q, tok, &step), "d14 notify");
                let res = result_of(&q, tok, &acc.source_id, "n1");
                assert!(
                    res.content.contains("notice_id"),
                    "notify receipt: {}",
                    res.content
                );
                d.peer.reply(answer("本地提醒已发布。"));
                expect_output(advance(&q, tok, &s1), "d14 notify finish");
                acc.source_id
            };

            let inbox: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            assert_eq!(inbox.notices.len(), 1);
            let notice_id = inbox.notices[0].id.clone();
            let published_ms = inbox.notices[0].published_ms;
            assert_eq!(inbox.notices[0].read_ms, None);
            assert!(inbox.notices[0].presented.is_empty());

            // Two authorized independent observation view positions.
            enable_fixture_isolation(&q, tok, 1, true).unwrap();
            let (spk1, obs1) = fixture_tokens();
            let (spk2, obs2) = fixture_tokens();
            let fx1 = open_fixture(&q, tok, &spk1, &obs1, true).unwrap();
            let fx2 = open_fixture(&q, tok, &spk2, &obs2, true).unwrap();

            // Repeated read-only sync at both positions: zero presentations, zero reads.
            for _ in 0..2 {
                let (p, next) = q
                    .notice_page(tok, &NoticeFilter::default(), 20, None)
                    .unwrap();
                assert!(next.is_none());
                verify_pages(std::slice::from_ref(&p)).unwrap();
                assert_eq!(p.notices.len(), 1);
                assert!(p.notices[0].presented.is_empty());
                assert_eq!(p.notices[0].read_ms, None);
                let s1 = fx1.observe_session(obs1.as_str()).unwrap();
                let s2 = fx2.observe_session(obs2.as_str()).unwrap();
                assert_eq!(s1.notices, s2.notices);
            }

            // Per-client presentation repeated at both clients: one entry per client,
            // first timestamp preserved, read_ms stays None.
            q.present_notice(tok, "d14-pa-1", &notice_id, "client-a")
                .unwrap();
            let after_pa1: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let t_a1 = *after_pa1.notices[0]
                .presented
                .get("client-a")
                .expect("client-a first presentation timestamp");
            std::thread::sleep(std::time::Duration::from_millis(5));
            q.present_notice(tok, "d14-pa-2", &notice_id, "client-a")
                .unwrap();
            q.present_notice(tok, "d14-pb-1", &notice_id, "client-b")
                .unwrap();
            let after_pb1: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let t_b1 = *after_pb1.notices[0]
                .presented
                .get("client-b")
                .expect("client-b first presentation timestamp");
            std::thread::sleep(std::time::Duration::from_millis(5));
            q.present_notice(tok, "d14-pb-2", &notice_id, "client-b")
                .unwrap();

            let after_present: Inbox =
                serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let n = &after_present.notices[0];
            assert_eq!(n.presented.len(), 2, "one presentation per client");
            assert_eq!(
                n.presented.get("client-a"),
                Some(&t_a1),
                "first client-a time kept"
            );
            assert_eq!(
                n.presented.get("client-b"),
                Some(&t_b1),
                "first client-b time kept"
            );
            assert_eq!(n.read_ms, None, "presentation must not mark read");

            // Unauthorized callers cannot present or mark read.
            for (label, bad_tok) in [
                ("guest_q", d.creds.q.as_str()),
                ("grant_g", d.creds.g.as_str()),
            ] {
                assert_eq!(
                    q.present_notice(
                        bad_tok,
                        &format!("d14-bad-p-{label}"),
                        &notice_id,
                        "client-x"
                    ),
                    Err(Error::Denied),
                    "{label} present_notice must be Denied"
                );
                assert_eq!(
                    q.acknowledge(bad_tok, &format!("d14-bad-a-{label}"), &notice_id),
                    Err(Error::Denied),
                    "{label} acknowledge must be Denied"
                );
            }
            let after_unauth: Inbox =
                serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            assert_eq!(after_unauth.notices[0].read_ms, None);
            assert_eq!(after_unauth.notices[0].presented.len(), 2);

            // Master explicit read: first read_ms recorded and preserved on repeat.
            q.acknowledge(tok, "d14-ack-1", &notice_id).unwrap();
            let after_ack1: Inbox =
                serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let t_read1 = after_ack1.notices[0].read_ms.expect("first read_ms");
            std::thread::sleep(std::time::Duration::from_millis(5));
            q.acknowledge(tok, "d14-ack-2", &notice_id).unwrap();
            let (unread_page, _) = q
                .notice_page(
                    tok,
                    &NoticeFilter {
                        unread_only: true,
                        ..Default::default()
                    },
                    20,
                    None,
                )
                .unwrap();
            assert!(
                unread_page.notices.is_empty(),
                "read notice excluded from unread_only"
            );

            drop(fx1);
            drop(fx2);
            close(q);

            // Cold reopen: published_ms, per-client presentations, and first read_ms survive.
            q = d.open_queue();
            let cold: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let cn = &cold.notices[0];
            assert_eq!(cn.published_ms, published_ms);
            assert_eq!(cn.read_ms, Some(t_read1));
            assert_eq!(cn.presented.get("client-a"), Some(&t_a1));
            assert_eq!(cn.presented.get("client-b"), Some(&t_b1));
            close(q);

            // Revoked read protection: notice hidden, present & acknowledge Denied.
            set_read(&d.dir, &d.creds, &notice_source, false);
            q = d.open_queue();
            let restricted_session = q.session(tok).unwrap();
            assert!(
                restricted_session.restricted,
                "revoked notice source marks restricted"
            );
            assert!(
                !restricted_session
                    .notices
                    .to_string()
                    .contains("复议提醒正文"),
                "revoked notice body must not be disclosed"
            );
            assert_eq!(
                q.acknowledge(tok, "d14-ack-revoked", &notice_id),
                Err(Error::Denied),
                "acknowledge must fail while source read is revoked"
            );
            assert_eq!(
                q.present_notice(tok, "d14-pres-revoked", &notice_id, "client-c"),
                Err(Error::Denied),
                "present_notice must fail while source read is revoked"
            );
            let (rev_page, _) = q
                .notice_page(tok, &NoticeFilter::default(), 20, None)
                .unwrap();
            assert!(
                rev_page.notices.is_empty(),
                "revoked notice must not appear in notice_page"
            );
            close(q);

            // Restore read: original state intact.
            set_read(&d.dir, &d.creds, &notice_source, true);
            q = d.open_queue();
            let restored: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            assert_eq!(restored.notices[0].read_ms, Some(t_read1));
            assert_eq!(restored.notices[0].presented.get("client-a"), Some(&t_a1));
            assert_eq!(restored.notices[0].presented.get("client-b"), Some(&t_b1));
            close(q);
        },
    );
}

// =========================================================================
// d17 (T12-05): Snapshot pagination 19/20/21, mutations, access revocation,
//               snapshot loss, no activity refresh / read lock, direct lookup
// =========================================================================

fn d17_pagination_case(count: usize) {
    let d = TextDomain::new();
    let tok = d.token();
    let q = d.open_queue();
    let cfg = d17_settings(d.peer.port());
    stage_and_activate(&q, tok, "d17-cfg", cfg).unwrap();

    let created = create_work_items(&q, tok, &d.peer, &format!("d17n{count}"), count);
    assert_eq!(created.len(), count);

    // Keep page 1 and page 2 on the same turn because conscious_query binds
    // its continuation cursor to step.owner (src/action.rs:569).
    let (acc, step) = accept_and_claim(&q, tok, "d17-page", "Query work snapshot.").unwrap();
    let owner = acc.source_id;
    d.peer.reply(calls(&[("d17_p1", "conscious_query", "{}")]));
    let s1 = expect_next(advance(&q, tok, &step), "d17-p1");
    let p1 = parse_query_result(&q, tok, &owner, "d17_p1");
    assert_eq!(
        p1["total"].as_u64(),
        Some(count as u64),
        "count={count} total"
    );

    let mut seen: BTreeSet<String> = p1["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect();

    let finish_step = if count <= 20 {
        assert_eq!(p1["items"].as_array().unwrap().len(), count);
        assert_eq!(p1["omitted"].as_u64(), Some(0));
        assert_eq!(p1["done"], json!(true));
        assert!(p1["cursor"].is_null());
        s1
    } else {
        assert_eq!(p1["items"].as_array().unwrap().len(), 20);
        assert_eq!(p1["omitted"].as_u64(), Some(1));
        assert_eq!(p1["done"], json!(false));
        let cur = p1["cursor"].as_str().expect("page 1 cursor for 21 items");

        d.peer.reply(calls(&[(
            "d17_p2",
            "conscious_query",
            &json!({ "cursor": cur }).to_string(),
        )]));
        let s2 = expect_next(advance(&q, tok, &s1), "d17-p2");
        let p2 = parse_query_result(&q, tok, &owner, "d17_p2");
        assert_eq!(p2["total"].as_u64(), Some(21));
        assert_eq!(p2["items"].as_array().unwrap().len(), 1);
        assert_eq!(p2["omitted"].as_u64(), Some(0));
        assert_eq!(p2["done"], json!(true));
        assert!(p2["cursor"].is_null());

        for item in p2["items"].as_array().unwrap() {
            assert!(
                seen.insert(item["id"].as_str().unwrap().to_owned()),
                "no duplicate across pages"
            );
        }
        s2
    };

    d.peer.reply(answer("Query complete."));
    expect_output(advance(&q, tok, &finish_step), "d17 page finish");
    assert_eq!(seen.len(), count, "union matches all created items");
    close(q);
}

#[test]
fn d17_conscious_query_pagination_19_c_wp06() {
    bounded("d17_conscious_query_pagination_19_c_wp06", || {
        d17_pagination_case(19);
    });
}

#[test]
fn d17_conscious_query_pagination_20_c_wp06() {
    bounded("d17_conscious_query_pagination_20_c_wp06", || {
        d17_pagination_case(20);
    });
}

#[test]
fn d17_conscious_query_pagination_21_c_wp06() {
    bounded("d17_conscious_query_pagination_21_c_wp06", || {
        d17_pagination_case(21);
    });
}

#[test]
fn d17_snapshot_stability_mutations_access_loss_and_direct_lookup_c_wp06() {
    bounded(
        "d17_snapshot_stability_mutations_access_loss_and_direct_lookup_c_wp06",
        || {
            let d = TextDomain::new();
            let tok = d.token();
            let mut q = d.open_queue();
            let cfg = d17_settings(d.peer.port());
            stage_and_activate(&q, tok, "d17s-cfg", cfg).unwrap();

            // Register 1 protected Work item with a prohibition.
            let (prot_acc, prot_step) = accept_and_claim(
                &q,
                tok,
                "d17-prot",
                "work:register 复议迁移 | prohibit: 未经确认禁止迁移",
            )
            .unwrap();
            let prot_source = prot_acc.source_id;
            d.peer.reply(answer("已登记保护事项。"));
            expect_output(advance(&q, tok, &prot_step), "d17 prot finish");

            let prot_id = q.session(tok).unwrap().work["items"][0]["id"]
                .as_str()
                .expect("protected item id")
                .to_owned();

            // Create 21 additional Work items (22 total) in batches of 5.
            let _ = create_work_items(&q, tok, &d.peer, "d17s", 21);

            let consumed_before = q.session(tok).unwrap().consumed;
            let work_before = q.session(tok).unwrap().work.clone();

            // Same-turn snapshot proof: page 1 -> real intervening write ->
            // page 2 on the same cursor/owner -> fresh query sees 23.
            let (snap_acc, snap_step) =
                accept_and_claim(&q, tok, "d17s-snap", "Query work snapshot.").unwrap();
            let snap_owner = snap_acc.source_id;
            let snap_cand = q.turn(tok, &snap_owner).unwrap().candidate;
            let snap_basis = source_ref(&snap_cand, &snap_owner);

            d.peer.reply(calls(&[("d17s_p1", "conscious_query", "{}")]));
            let s1 = expect_next(advance(&q, tok, &snap_step), "d17s-p1");
            let p1 = parse_query_result(&q, tok, &snap_owner, "d17s_p1");
            assert_eq!(p1["total"].as_u64(), Some(22));
            assert_eq!(p1["items"].as_array().unwrap().len(), 20);
            assert_eq!(p1["done"], json!(false));
            let cursor = p1["cursor"].as_str().expect("page 1 cursor").to_owned();

            // Verify pure query did not consume approvals or mutate Work.
            assert_eq!(q.session(tok).unwrap().consumed, consumed_before);
            assert_eq!(q.session(tok).unwrap().work, work_before);

            // Intervening write on the same turn adds a 23rd item.
            d.peer.reply(calls(&[(
                "d17s_add23",
                "conscious_update",
                &json!({
                    "op": "create",
                    "kind": "lead",
                    "basis": snap_basis,
                    "delta": "d17extra-00",
                })
                .to_string(),
            )]));
            let s2 = expect_next(advance(&q, tok, &s1), "d17s-add23");
            let add_res = result_of(&q, tok, &snap_owner, "d17s_add23");
            let add_json: Value = serde_json::from_str(&add_res.content).expect("add23 JSON");
            assert!(
                add_json["id"].as_str().is_some(),
                "intervening write must commit: {add_res:?}"
            );

            // Continuing with the original cursor on the SAME turn MUST still
            // see the 22-item snapshot.
            d.peer.reply(calls(&[(
                "d17s_p2",
                "conscious_query",
                &json!({ "cursor": cursor }).to_string(),
            )]));
            let s3 = expect_next(advance(&q, tok, &s2), "d17s-p2");
            let p2 = parse_query_result(&q, tok, &snap_owner, "d17s_p2");
            assert_eq!(p2["total"].as_u64(), Some(22), "snapshot total stays 22");
            assert_eq!(p2["items"].as_array().unwrap().len(), 2);
            assert_eq!(p2["done"], json!(true));
            let mut combined: BTreeSet<String> = p1["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_owned())
                .collect();
            for item in p2["items"].as_array().unwrap() {
                assert!(combined.insert(item["id"].as_str().unwrap().to_owned()));
            }
            assert_eq!(combined.len(), 22);

            // Fresh query on the same turn sees all 23 items.
            d.peer
                .reply(calls(&[("d17s_fresh", "conscious_query", "{}")]));
            let s4 = expect_next(advance(&q, tok, &s3), "d17s-fresh");
            let pf = parse_query_result(&q, tok, &snap_owner, "d17s_fresh");
            assert_eq!(pf["total"].as_u64(), Some(23));

            d.peer.reply(answer("Snapshot check complete."));
            expect_output(advance(&q, tok, &s4), "d17s snap finish");

            // Cross-turn cursor continuation MUST reject as ResyncRequired
            // because cursor binding includes step.owner (src/action.rs:569).
            let (_qx, px) =
                run_query_turn(&q, tok, &d.peer, "d17s-xturn", json!({ "cursor": cursor }));
            assert_eq!(px["error"], json!("ResyncRequired"));
            assert!(px.get("items").is_none());

            // Snapshot loss / corrupted cursor -> ResyncRequired, zero disclosure.
            let (_qb, pb) = run_query_turn(
                &q,
                tok,
                &d.peer,
                "d17s-badcur",
                json!({ "cursor": "lost-or-tampered-cursor" }),
            );
            assert_eq!(pb["error"], json!("ResyncRequired"));
            assert!(pb.get("items").is_none());

            // Direct protected Work lookup succeeds while authorized.
            let (_qd, pd) =
                run_query_turn(&q, tok, &d.peer, "d17s-direct", json!({ "id": prot_id }));
            assert_eq!(pd["total"].as_u64(), Some(1));
            assert_eq!(pd["item"]["protected"], json!(true));
            assert_eq!(pd["item"]["id"], json!(prot_id));
            assert!(
                pd["item"]["prohibitions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|p| p.as_str().is_some_and(|s| s.contains("未经确认禁止迁移"))),
                "direct lookup preserves prohibition"
            );

            // Revoke read on the protected item's source: direct lookup stops disclosing it.
            close(q);
            set_read(&d.dir, &d.creds, &prot_source, false);
            q = d.open_queue();

            let (_qdr, pdr) = run_query_turn(
                &q,
                tok,
                &d.peer,
                "d17s-direct-rev",
                json!({ "id": prot_id }),
            );
            assert_eq!(pdr["error"], json!("MissingEvidence"));
            assert!(!pdr.to_string().contains("复议迁移"));
            assert!(!pdr.to_string().contains("未经确认禁止迁移"));

            close(q);
        },
    );
}

// =========================================================================
// d14/d29: Cross-domain duplicate-source notice isolation & revoked receipt
// =========================================================================

#[allow(clippy::too_many_arguments)]
fn publish_notice(
    d: &TextDomain,
    q: &Queue,
    tok: &str,
    accept_key: &str,
    claim_key: &str,
    call_id: &str,
    input_text: &str,
    message: &str,
    origin: &str,
    purpose: &str,
    opportunity: &str,
) -> (SourceId, String, u64) {
    let acc = q
        .accept_notice(tok, accept_key, input_text, origin, purpose, opportunity)
        .unwrap();
    let step = q.claim_text(tok, claim_key, &acc.source_id).unwrap();
    let cand = q.turn(tok, &acc.source_id).unwrap().candidate;
    let basis = source_ref(&cand, &acc.source_id);
    d.peer.reply(calls(&[(
        call_id,
        "master_notify",
        &json!({ "message": message, "basis": basis }).to_string(),
    )]));
    let s1 = expect_next(advance(q, tok, &step), &format!("{claim_key} notify"));
    let res = result_of(q, tok, &acc.source_id, call_id);
    let parsed: Value = serde_json::from_str(&res.content).expect("master_notify JSON");
    let notice_id = parsed["notice_id"]
        .as_str()
        .unwrap_or_else(|| panic!("notify {call_id} failed: {res:?}"))
        .to_owned();
    let published_ms = parsed["published_ms"]
        .as_u64()
        .unwrap_or_else(|| panic!("notify {call_id} missing published_ms: {res:?}"));
    d.peer.reply(answer("ok"));
    expect_output(advance(q, tok, &s1), &format!("{claim_key} finish"));
    (acc.source_id, notice_id, published_ms)
}

#[test]
fn d14_d29_cross_domain_notice_isolation_and_same_domain_dedup_c_wp06() {
    bounded(
        "d14_d29_cross_domain_notice_isolation_and_same_domain_dedup_c_wp06",
        || {
            let a = TextDomain::new();
            let b = TextDomain::new();
            let tok_a = a.token();
            let tok_b = b.token();
            let qa = a.open_queue();
            let qb = b.open_queue();

            stage_and_activate(
                &qa,
                tok_a,
                "d29-a-cfg",
                eviction_settings(limits(a.peer.port()), 16_384, 4),
            )
            .unwrap();
            stage_and_activate(
                &qb,
                tok_b,
                "d29-b-cfg",
                eviction_settings(limits(b.peer.port()), 16_384, 4),
            )
            .unwrap();

            // Same (origin, purpose, opportunity) tuple across two fresh independent
            // domains, with different text.
            let origin = "shared-origin";
            let purpose = "local-reminder";
            let opp = "shared-opp-1";

            let (src_a, id_a, _pub_a) = publish_notice(
                &a,
                &qa,
                tok_a,
                "d29-a-accept",
                "d29-a-claim",
                "d29_na",
                "域名A独立本地提醒输入",
                "域名A提醒正文",
                origin,
                purpose,
                opp,
            );
            let (_src_b, id_b, _pub_b) = publish_notice(
                &b,
                &qb,
                tok_b,
                "d29-b-accept",
                "d29-b-claim",
                "d29_nb",
                "域名B独立本地提醒输入",
                "域名B提醒正文",
                origin,
                purpose,
                opp,
            );

            // Notice IDs generated in independent domains must differ.
            assert_ne!(
                id_a, id_b,
                "independent domains must not collide on notice_id for same tuple"
            );

            // In domain B, acknowledging or presenting domain A's notice ID with
            // B credentials must reject as MissingObject with zero side effects.
            let b_before = qb.session(tok_b).unwrap();
            let b_rev_before = b_before.revision;
            let b_notices_before = b_before.notices.clone();

            assert_eq!(
                qb.acknowledge(tok_b, "d29-b-ack-a", &id_a),
                Err(Error::MissingObject),
                "domain B acknowledge with domain A notice_id must reject MissingObject"
            );
            assert_eq!(
                qb.present_notice(tok_b, "d29-b-pres-a", &id_a, "client-b"),
                Err(Error::MissingObject),
                "domain B present_notice with domain A notice_id must reject MissingObject"
            );

            let b_after = qb.session(tok_b).unwrap();
            assert_eq!(
                b_after.revision, b_rev_before,
                "domain B must record no new event on rejected cross-domain notice_id"
            );
            assert_eq!(
                b_after.notices, b_notices_before,
                "domain B must record no read or presentation on rejected cross-domain notice_id"
            );

            // Same-domain same business key remains deduplicated.
            let dup_accept = qa
                .accept_notice(
                    tok_a,
                    "d29-a-accept",
                    "域名A独立本地提醒输入",
                    origin,
                    purpose,
                    opp,
                )
                .unwrap();
            assert_eq!(
                dup_accept.source_id, src_a,
                "same-domain same business key accept_notice must deduplicate"
            );

            let p1 = qa
                .present_notice(tok_a, "d29-a-pres-1", &id_a, "client-a")
                .unwrap();
            let a_rev_after_p = qa.session(tok_a).unwrap().revision;
            let p2 = qa
                .present_notice(tok_a, "d29-a-pres-1", &id_a, "client-a")
                .unwrap();
            assert_eq!(
                p1, p2,
                "same-domain same key present_notice must deduplicate"
            );
            assert_eq!(qa.session(tok_a).unwrap().revision, a_rev_after_p);

            let a1 = qa.acknowledge(tok_a, "d29-a-ack-1", &id_a).unwrap();
            let a_rev_after_a = qa.session(tok_a).unwrap().revision;
            let a2 = qa.acknowledge(tok_a, "d29-a-ack-1", &id_a).unwrap();
            assert_eq!(a1, a2, "same-domain same key acknowledge must deduplicate");
            assert_eq!(qa.session(tok_a).unwrap().revision, a_rev_after_a);

            close(qa);
            close(qb);
        },
    );
}

#[test]
fn d14_d29_revoked_notice_receipt_and_replay_denied_c_wp06() {
    bounded(
        "d14_d29_revoked_notice_receipt_and_replay_denied_c_wp06",
        || {
            let d = TextDomain::new();
            let tok = d.token();
            let mut q = d.open_queue();
            stage_and_activate(
                &q,
                tok,
                "d29r-cfg",
                eviction_settings(limits(d.peer.port()), 16_384, 4),
            )
            .unwrap();

            let (notice_source, notice_id, published_ms) = publish_notice(
                &d,
                &q,
                tok,
                "d29r-accept",
                "d29r-claim",
                "d29r_n1",
                "请发布一条用于撤权回执测试的提醒。",
                "撤权回执测试正文",
                "d29r-origin",
                "local-reminder",
                "d29r-opp-1",
            );

            let pres_receipt = q
                .present_notice(tok, "d29r-pres-ok", &notice_id, "client-a")
                .unwrap();
            let ack_receipt = q.acknowledge(tok, "d29r-ack-ok", &notice_id).unwrap();

            let before: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            let t_pres = *before.notices[0]
                .presented
                .get("client-a")
                .expect("client-a presentation timestamp");
            let t_read = before.notices[0].read_ms.expect("read_ms timestamp");

            close(q);

            // Confirm direct raw authorized h.receipt succeeds while readable.
            {
                let store = crate::Store::open(&d.dir).expect("cold Store::open");
                let h = store.authenticate(tok).expect("authenticate owner");
                assert_eq!(h.receipt("d29r-pres-ok"), Ok(Some(pres_receipt.clone())));
                assert_eq!(h.receipt("d29r-ack-ok"), Ok(Some(ack_receipt.clone())));
            }

            // Withdraw read grant on original notice input.
            set_read(&d.dir, &d.creds, &notice_source, false);

            // Direct raw authorized h.receipt lookup must return Denied.
            {
                let store = crate::Store::open(&d.dir).expect("cold Store::open revoked");
                let h = store.authenticate(tok).expect("authenticate owner");
                assert_eq!(
                    h.receipt("d29r-pres-ok"),
                    Err(Error::Denied),
                    "raw h.receipt for present_notice must be Denied after read withdrawal"
                );
                assert_eq!(
                    h.receipt("d29r-ack-ok"),
                    Err(Error::Denied),
                    "raw h.receipt for acknowledge must be Denied after read withdrawal"
                );
            }

            // Same-key replay and fresh new keys must both return Denied with zero side effects.
            q = d.open_queue();
            let rev_before = q.session(tok).unwrap().revision;

            assert_eq!(
                q.present_notice(tok, "d29r-pres-ok", &notice_id, "client-a"),
                Err(Error::Denied),
                "same-key present_notice replay must be Denied after read withdrawal"
            );
            assert_eq!(
                q.acknowledge(tok, "d29r-ack-ok", &notice_id),
                Err(Error::Denied),
                "same-key acknowledge replay must be Denied after read withdrawal"
            );
            assert_eq!(
                q.present_notice(tok, "d29r-pres-new", &notice_id, "client-b"),
                Err(Error::Denied),
                "fresh-key present_notice must be Denied after read withdrawal"
            );
            assert_eq!(
                q.acknowledge(tok, "d29r-ack-new", &notice_id),
                Err(Error::Denied),
                "fresh-key acknowledge must be Denied after read withdrawal"
            );

            assert_eq!(
                q.session(tok).unwrap().revision,
                rev_before,
                "rejected revoked-read operations must produce zero side effects"
            );

            close(q);

            // Restore read grant: original timestamps and receipts recovered.
            set_read(&d.dir, &d.creds, &notice_source, true);
            q = d.open_queue();
            let restored: Inbox = serde_json::from_value(q.session(tok).unwrap().notices).unwrap();
            assert_eq!(restored.notices[0].published_ms, published_ms);
            assert_eq!(restored.notices[0].presented.get("client-a"), Some(&t_pres));
            assert_eq!(restored.notices[0].read_ms, Some(t_read));
            close(q);

            let store = crate::Store::open(&d.dir).expect("cold Store::open restored");
            let h = store.authenticate(tok).expect("authenticate owner");
            assert_eq!(h.receipt("d29r-pres-ok"), Ok(Some(pres_receipt)));
            assert_eq!(h.receipt("d29r-ack-ok"), Ok(Some(ack_receipt)));
        },
    );
}

// =========================================================================
// d17 (revise7): Same-owner cursor stability under revision/subset cancel
//                and authorization revocation between pages
// =========================================================================

#[test]
fn d17_same_owner_cursor_cancel_revision_and_subset_c_wp06() {
    bounded(
        "d17_same_owner_cursor_cancel_revision_and_subset_c_wp06",
        || {
            let d = TextDomain::new();
            let tok = d.token();
            let q = d.open_queue();
            let cfg = d17_settings(d.peer.port());
            stage_and_activate(&q, tok, "d17m-cfg", cfg).unwrap();

            // Create 21 nonprotected leads in batches of 5. Because all leads have
            // due_at = None, Work::query sorts strictly by ascending item.id.
            let mut ids = create_work_items(&q, tok, &d.peer, "d17m", 21);
            ids.sort();
            assert_eq!(ids.len(), 21);
            let first_20_ids: Vec<String> = ids[..20].to_vec();
            let last_id = ids[20].clone();

            // Use the accepted Master cancel directive as the current owner itself
            // so FIFO claim ordering is satisfied while keeping page 1, the
            // intervening cancel, page 2 continuation, fresh Open query, and direct
            // lookup all on one turn.
            let cancel_line = format!("work:cancel {last_id} rev=1");
            let (snap_acc, snap_step) =
                accept_and_claim(&q, tok, "d17m-cancel-src", &cancel_line).unwrap();
            let snap_owner = snap_acc.source_id;
            let snap_cand = q.turn(tok, &snap_owner).unwrap().candidate;
            let cancel_basis = source_ref(&snap_cand, &snap_owner);

            // Page 1: 20 of 21 Open items in deterministic ID order.
            d.peer.reply(calls(&[(
                "d17m_p1",
                "conscious_query",
                &json!({ "state": "Open" }).to_string(),
            )]));
            let s1 = expect_next(advance(&q, tok, &snap_step), "d17m-p1");
            let p1 = parse_query_result(&q, tok, &snap_owner, "d17m_p1");
            assert_eq!(p1["total"].as_u64(), Some(21));
            assert_eq!(p1["done"], json!(false));
            assert_eq!(p1["omitted"].as_u64(), Some(1));
            let p1_ids: Vec<String> = p1["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                p1_ids, first_20_ids,
                "page 1 ordered IDs match sorted 0..20"
            );
            let cursor = p1["cursor"].as_str().expect("page 1 cursor").to_owned();

            // Intervening authorized cancel on the SAME turn bumps last_id rev 1->2
            // and removes it from the Open subset.
            d.peer.reply(calls(&[(
                "d17m_cancel",
                "conscious_update",
                &json!({
                    "op": "cancel",
                    "target": last_id,
                    "expected_rev": 1,
                    "basis": cancel_basis,
                    "delta": cancel_line,
                })
                .to_string(),
            )]));
            let s2 = expect_next(advance(&q, tok, &s1), "d17m-cancel");
            let cancel_res = result_of(&q, tok, &snap_owner, "d17m_cancel");
            let cancel_json: Value =
                serde_json::from_str(&cancel_res.content).expect("cancel JSON");
            assert_eq!(cancel_json["id"], json!(last_id));
            assert_eq!(
                cancel_json["rev"].as_u64(),
                Some(2),
                "cancel bumps rev to 2"
            );
            assert_eq!(cancel_json["state"], json!("Cancelled"));

            // Page 2 continuation on the SAME turn MUST stay frozen on the original
            // snapshot: total=21, last_id still Open at stale rev=1.
            d.peer.reply(calls(&[(
                "d17m_p2",
                "conscious_query",
                &json!({ "state": "Open", "cursor": cursor }).to_string(),
            )]));
            let s3 = expect_next(advance(&q, tok, &s2), "d17m-p2");
            let p2 = parse_query_result(&q, tok, &snap_owner, "d17m_p2");
            assert_eq!(
                p2["total"].as_u64(),
                Some(21),
                "frozen snapshot total stays 21"
            );
            assert_eq!(p2["items"].as_array().unwrap().len(), 1);
            assert_eq!(p2["done"], json!(true));
            assert!(p2["cursor"].is_null());
            let stale = &p2["items"][0];
            assert_eq!(stale["id"], json!(last_id));
            assert_eq!(
                stale["rev"].as_u64(),
                Some(1),
                "frozen member keeps stale rev=1"
            );
            assert_eq!(stale["state"], json!("Open"), "frozen member stays Open");

            // Fresh Open query reflects removal: total=20, ordered IDs == first_20_ids.
            d.peer.reply(calls(&[(
                "d17m_fresh",
                "conscious_query",
                &json!({ "state": "Open" }).to_string(),
            )]));
            let s4 = expect_next(advance(&q, tok, &s3), "d17m-fresh");
            let pf = parse_query_result(&q, tok, &snap_owner, "d17m_fresh");
            assert_eq!(
                pf["total"].as_u64(),
                Some(20),
                "fresh Open total drops to 20"
            );
            let fresh_ids: Vec<String> = pf["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                fresh_ids, first_20_ids,
                "cancelled item excluded from fresh Open list"
            );

            // Fresh direct lookup sees live rev=2 and Cancelled.
            d.peer.reply(calls(&[(
                "d17m_direct",
                "conscious_query",
                &json!({ "id": last_id }).to_string(),
            )]));
            let s5 = expect_next(advance(&q, tok, &s4), "d17m-direct");
            let pd = parse_query_result(&q, tok, &snap_owner, "d17m_direct");
            assert_eq!(pd["total"].as_u64(), Some(1));
            assert_eq!(pd["item"]["id"], json!(last_id));
            assert_eq!(pd["item"]["rev"].as_u64(), Some(2));
            assert_eq!(pd["item"]["state"], json!("Cancelled"));

            d.peer
                .reply(answer("Snapshot revision/subset check complete."));
            expect_output(advance(&q, tok, &s5), "d17m finish");
            close(q);
        },
    );
}

#[test]
fn d17_same_owner_cursor_revocation_between_pages_c_wp06() {
    bounded(
        "d17_same_owner_cursor_revocation_between_pages_c_wp06",
        || {
            let d = TextDomain::new();
            let tok = d.token();
            let mut q = d.open_queue();
            let cfg = d17_settings(d.peer.port());
            stage_and_activate(&q, tok, "d17r-cfg", cfg).unwrap();

            // Create 21 leads; batch 4 holds the single item created in its own turn
            // so revoking that source hides exactly one in-snapshot member.
            let ids = create_work_items(&q, tok, &d.peer, "d17r", 21);
            let target_id = ids[20].clone();
            let work_val = q.session(tok).unwrap().work;
            let target_entry = work_val["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["id"].as_str() == Some(target_id.as_str()))
                .expect("target item in session work");
            let target_summary = target_entry["summary"].as_str().unwrap().to_owned();
            let target_src: SourceId = serde_json::from_value(target_entry["basis"][0].clone())
                .expect("target basis SourceId");

            let (snap_acc, snap_step) =
                accept_and_claim(&q, tok, "d17r-snap", "Query Open snapshot.").unwrap();
            let snap_owner = snap_acc.source_id;

            // Page 1: 20 of 21 Open items while all 21 sources are readable.
            d.peer.reply(calls(&[(
                "d17r_p1",
                "conscious_query",
                &json!({ "state": "Open" }).to_string(),
            )]));
            let s1 = expect_next(advance(&q, tok, &snap_step), "d17r-p1");
            let p1 = parse_query_result(&q, tok, &snap_owner, "d17r_p1");
            assert_eq!(p1["total"].as_u64(), Some(21));
            assert_eq!(p1["done"], json!(false));
            let cursor = p1["cursor"].as_str().expect("page 1 cursor").to_owned();

            // Capture the authorized turn projection BEFORE revocation (single read).
            let turn_before = q.turn(tok, &snap_owner).expect("pre-revoke turn view");
            let groups_before = turn_before.groups.clone();
            assert!(
                turn_before.output.is_none(),
                "page 1 turn has no output yet"
            );

            // Revoke read grant on that single member's source between pages.
            close(q);
            set_read(&d.dir, &d.creds, &target_src, false);
            q = d.open_queue();

            // Continuing on the SAME owner/cursor after revocation MUST reject with
            // Err(Error::Denied), zero new state, and zero disclosure.
            let rev_before = q.session(tok).unwrap().revision;
            d.peer.reply(calls(&[(
                "d17r_p2",
                "conscious_query",
                &json!({ "state": "Open", "cursor": cursor }).to_string(),
            )]));
            assert_eq!(
                advance(&q, tok, &s1),
                Err(Error::Denied),
                "in-snapshot revocation between pages must deny continuation"
            );
            let session_after = q.session(tok).unwrap();
            assert!(
                session_after.restricted,
                "revoked member marks session restricted"
            );
            assert_eq!(
                session_after.revision, rev_before,
                "denied continuation must not advance session revision"
            );
            assert!(
                !session_after.work.to_string().contains(&target_id),
                "restricted session work must not disclose revoked item id"
            );
            assert!(
                !session_after.work.to_string().contains(&target_summary),
                "restricted session work must not disclose revoked item summary"
            );
            // The turn retains restricted (revoked-source) work: its read-only
            // projection is denied outright, so no page 1/page 2 payload leaks.
            assert_eq!(
                q.turn(tok, &snap_owner).map(|_| ()),
                Err(Error::Denied),
                "turn view retaining revoked work must be denied outright"
            );
            close(q);

            // Diagnostics only: restore access and prove the denied continuation
            // mutated nothing — no page 2 group, no output, same turn revision.
            set_read(&d.dir, &d.creds, &target_src, true);
            let q = d.open_queue();
            let turn_after = q.turn(tok, &snap_owner).expect("turn view after restore");
            assert_eq!(
                turn_after.groups, groups_before,
                "denied continuation must not record a page 2 tool group"
            );
            assert!(
                !turn_after
                    .groups
                    .iter()
                    .flat_map(|g| g.results.iter())
                    .any(|r| r.call_id == "d17r_p2"),
                "no page 2 result recorded"
            );
            assert!(
                turn_after.output.is_none(),
                "denied continuation must not emit output"
            );
            assert_eq!(
                turn_after.revision, turn_before.revision,
                "denied continuation must not advance turn revision"
            );
            assert_eq!(turn_after.step, turn_before.step, "turn step unchanged");
            close(q);
        },
    );
}
