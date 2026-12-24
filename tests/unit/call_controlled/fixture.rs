//! Shared WP05 K0 setup and checks (cases.zh-CN.md §2 samples, Σc).
//!
//! Business state is prepared only through production entries:
//! `Store::create`, `record_input`, `append_events` with `Author::Model`,
//! `Handle::input`, grant and withdrawal handles on a cold Store, then the
//! Queue `Calls` commands. No SQL, no direct storage port and no fabricated
//! receipt. Hooks only observe, pause or arm a named fault; the code under
//! test makes every decision.
//!
//! Criteria go through `check`. Inside a case they are stage scoped: a
//! failure records the stage's first error (`stage_first_error`) and the run
//! continues, so one fault cannot mask another. The case fails at its end
//! with the first error. A broken precondition (`ok`) stops at once, after
//! reporting any earlier stage error first.
use super::receiver::{Arrival, OUTPUT, REMOTE_ID, Receiver, Reply, sse};
use super::{CRED, MODEL, T0};
use crate::call::{
    Budget, CallState, Calls, Endpoint, Layout, Limit, Limits, Metric, ModelLimits, RequestPlan,
    Resolved, Snapshot, Stop, Transmission, set_test_time,
};
use crate::log::{Author, Entry, InputRef, Span};
use crate::queue::{Config, Queue};
use crate::tests::support::{Attempt, sha256_hex, write_secret};
use crate::{Credentials, Error, SourceId, Status, Store, probe};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub(super) const WAIT: Duration = Duration::from_secs(10);
/// Command keys. The host chooses them, never model content.
pub(super) const KP: &str = "call-prepare";
pub(super) const KB: &str = "call-begin";
pub(super) const KF: &str = "call-finish";
/// The default synthetic closed history: Master, Model, Master, Model.
pub(super) const HISTORY: [&str; 4] = [
    "history question one",
    "history answer one",
    "history question two",
    "history answer two",
];
pub(super) const CURRENT: &str = "current short question";
pub(super) const CURRENT_U: &str = "independent work question";
pub(super) const RULES: &str = "Answer in one short sentence.";
pub(super) const TRUSTED: &str = "Host state: controlled trial, no tools.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ------------------------------------------------------- stage-scoped checks

struct Soft {
    stage: &'static str,
    failed: Vec<&'static str>,
    errors: Vec<String>,
}

thread_local! {
    static SOFT: RefCell<Option<Soft>> = const { RefCell::new(None) };
}

/// Starts stage-scoped checks on this test thread (called by the case macros).
pub(super) fn soft_begin() {
    SOFT.set(Some(Soft {
        stage: "setup",
        failed: Vec::new(),
        errors: Vec::new(),
    }));
}

/// Names the current stage for later failures.
pub(super) fn stage(name: &'static str) {
    SOFT.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.stage = name;
        }
    });
}

/// Records PASS, or the failure under the current stage and continues.
/// Outside a soft scope a failure stops at once.
pub(super) fn check(att: &Attempt, id: &str, r: Result<(), String>) {
    let Err(msg) = r else {
        return att.check(id, Ok(()));
    };
    let recorded = SOFT.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        let first = !s.failed.contains(&s.stage);
        if first {
            s.failed.push(s.stage);
        }
        s.errors.push(format!("[{}] {id}: {msg}", s.stage));
        Some((s.stage, first))
    });
    match recorded {
        Some((stage, first)) => att.note(
            if first {
                "stage_first_error"
            } else {
                "stage_error"
            },
            json!({ "stage": stage, "id": id, "detail": msg }),
        ),
        None => att.fail(id, &msg),
    }
}

/// Fails the case with its first stage error, if any.
pub(super) fn soft_finish(att: &Attempt) {
    let errors = SOFT.take().map(|s| s.errors).unwrap_or_default();
    if let Some(first) = errors.first() {
        att.fail(
            "stage_first_error",
            &format!("{first} (+{} later failures)", errors.len() - 1),
        );
    }
}

/// Stops now. An earlier stage error stays the reported first error.
pub(super) fn hard(att: &Attempt, id: &str, msg: &str) -> ! {
    let errors = SOFT.take().map(|s| s.errors).unwrap_or_default();
    if let Some(first) = errors.first() {
        att.fail("stage_first_error", &format!("{first}; then {id}: {msg}"));
    }
    att.fail(id, msg)
}

pub(super) fn eq<T: PartialEq + std::fmt::Debug>(
    what: &str,
    got: T,
    want: T,
) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

/// A precondition: the value or an immediate stop.
pub(super) fn ok<T>(att: &Attempt, id: &str, r: Result<T, Error>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => hard(att, id, &format!("{e:?}")),
    }
}

/// Debug text of an error for evidence notes.
pub(super) fn err_text<T>(r: &Result<T, Error>) -> Option<String> {
    r.as_ref().err().map(|e| format!("{e:?}"))
}

/// The current thread reads the fixed UTC clock T0 until dropped.
pub(super) struct Clock;
impl Clock {
    pub(super) fn fixed() -> Clock {
        set_test_time(Some(T0));
        Clock
    }
}
impl Drop for Clock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

// ------------------------------------------------------------------ domain

/// Persisted beside the domain (0600) so a SIGKILL child can use it.
#[derive(Serialize, Deserialize)]
pub(super) struct Fixture {
    pub creds: Credentials,
    /// Main slot, sent to the variant's receiver.
    pub plan: RequestPlan,
    /// Independent work U in the same domain, sent to its own receiver.
    pub plan_u: RequestPlan,
    /// Stored original text by source id, for independent codec expectations.
    pub texts: BTreeMap<String, String>,
}

pub(super) fn fixture_path(dir: &Path) -> PathBuf {
    dir.with_extension("call.json")
}

/// Controlled limits from cases §2: W=16384, I=14000, O=2048, R=0, G=S=512,
/// so U = min(14000, 16384-2048-0) - 512 - 512 = 12976.
pub(super) fn limits(port: u16) -> ModelLimits {
    ModelLimits {
        endpoint: Endpoint::Loopback(port),
        model: MODEL.into(),
        version: None,
        adapter_rev: 1,
        valid_until_ms: T0 + 3_600_000,
        evidence: "controlled-v1".into(),
        layout: Layout::AfterHistory,
        no_truncation: true,
        tools: true,
        native: window(),
    }
}

fn window() -> Limits {
    Limits {
        window: Limit::Known(16_384),
        input: Limit::Known(14_000),
        output: Limit::Known(2_048),
    }
}

fn plan(input: InputRef, history: Vec<Span>, grant_rev: u64, port: u16) -> RequestPlan {
    RequestPlan {
        input,
        history,
        instructions: RULES.into(),
        trusted: TRUSTED.into(),
        tools: Vec::new(),
        limits: limits(port),
        budget: Budget {
            configured: window(),
            output: 2_048,
            reasoning: 0,
            growth: 512,
            safety: 512,
        },
        settings_rev: 1,
        context_rev: 1,
        grant_rev,
        credit: 2,
        timeout_ms: 1_000,
        retry_limit: 1,
        backoff_ms: 10,
        step: None,
    }
}

/// The default domain: the two-pair `HISTORY`.
pub(super) fn domain(att: &Attempt, label: &str, port: u16, port_u: u16) -> (PathBuf, Fixture) {
    domain_with(att, label, port, port_u, &HISTORY.map(String::from))
}

/// A long closed history of `pairs` Master/Model pairs, ~150 bytes per text.
pub(super) fn long_history(pairs: usize) -> Vec<String> {
    let filler = "The controlled archive keeps this stable sentence so the shared \
                  history prefix is long enough to measure.";
    (0..pairs)
        .flat_map(|i| {
            [
                format!("history question {i:02}: {filler}"),
                format!("history answer {i:02}: {filler}"),
            ]
        })
        .collect()
}

/// A fresh domain with a closed history (`texts`, alternating Master and
/// Model) and two current inputs. The Store is dropped before returning.
pub(super) fn domain_with(
    att: &Attempt,
    label: &str,
    port: u16,
    port_u: u16,
    history_texts: &[String],
) -> (PathBuf, Fixture) {
    let dir = att.fresh_dir(label);
    let (store, creds) = ok(att, "create", Store::create(&dir));
    let mut texts = BTreeMap::new();
    let mut history: Vec<Span> = Vec::new();
    for (i, text) in history_texts.iter().enumerate() {
        let key = format!("history-{i}");
        let receipt = if i % 2 == 0 {
            store.record_input(&creds.p, &key, text)
        } else {
            let question = history.last().cloned().expect("question precedes answer");
            let answer = Entry {
                author: Author::Model,
                dependencies: vec![question],
                ..Entry::main(text.as_str())
            };
            store.append_events(&creds.p, &key, &[answer])
        };
        let receipt = ok(att, "history", receipt);
        texts.insert(receipt.source_id.0.clone(), text.clone());
        history.push(Span {
            source: receipt.source_id,
            rev: 1,
            start: 0,
            end: text.len(),
        });
    }
    for (key, text) in [("current", CURRENT), ("current-u", CURRENT_U)] {
        let receipt = ok(att, "current", store.record_input(&creds.p, key, text));
        texts.insert(receipt.source_id.0, text.into());
    }
    let (input, input_u) = {
        let p = ok(att, "auth_p", store.authenticate(&creds.p));
        let input = ok(att, "input", p.input("current")).expect("current input");
        let input_u = ok(att, "input_u", p.input("current-u")).expect("current-u input");
        (input, input_u)
    };
    let grant_rev = ok(att, "status", store.status()).grant_revision;
    drop(store);
    let fx = Fixture {
        creds,
        plan: plan(input, history.clone(), grant_rev, port),
        plan_u: plan(input_u, history, grant_rev, port_u),
        texts,
    };
    write_secret(
        &fixture_path(&dir),
        &serde_json::to_vec(&fx).expect("fixture"),
    );
    (dir, fx)
}

/// The resolved form the host is expected to build from the stored originals
/// of `plan`. Used only for independent codec expectations; every use is
/// cross-checked against bytes the receiver actually got.
pub(super) fn resolved(fx: &Fixture, plan: &RequestPlan) -> Resolved {
    let text = |id: &SourceId| fx.texts.get(&id.0).cloned().expect("known original");
    Resolved {
        plan: plan.clone(),
        history: plan.history.iter().map(|s| text(&s.source)).collect(),
        current: text(&plan.input.receipt.source_id),
    }
}

/// Revokes or restores p's read on `source` through the grant administrator
/// on a cold Store. The Queue must be closed. Returns the grant revision.
pub(super) fn set_read(
    att: &Attempt,
    dir: &Path,
    fx: &Fixture,
    source: &SourceId,
    allow: bool,
) -> u64 {
    let store = ok(att, "grant_store_open", Store::open(dir));
    let g = ok(att, "auth_g", store.authenticate(&fx.creds.g));
    ok(att, "set_read", g.set_read(source, allow));
    ok(att, "grant_status", store.status()).grant_revision
}

/// Withdraws `source` through a withdrawer the grant administrator issues,
/// on a cold Store. The Queue must be closed. Returns the grant revision.
pub(super) fn withdraw(att: &Attempt, dir: &Path, fx: &Fixture, source: &SourceId) -> u64 {
    let store = ok(att, "withdraw_store_open", Store::open(dir));
    let g = ok(att, "auth_g", store.authenticate(&fx.creds.g));
    let token = ok(att, "issue_withdrawer", g.issue_withdrawer());
    ok(att, "set_withdraw", g.set_withdraw(&token, source, true));
    let w = ok(att, "auth_withdrawer", store.authenticate(&token));
    ok(
        att,
        "withdraw",
        w.withdraw("withdraw-source", source, 1, "controlled withdrawal"),
    );
    ok(att, "withdraw_status", store.status()).grant_revision
}

// ------------------------------------------------------------------- queue

/// A boundary callback for SIGKILL children. It never returns at its cut.
pub(super) type Park = Arc<dyn Fn(&'static str, &str) + Send + Sync>;

/// Writer-thread hooks. `arm` installs exactly one named fault on the writer
/// thread at the next dispatch; `cuts` lists the `call_*` boundaries reached.
pub(super) struct Hooks {
    fault: Arc<Mutex<Option<&'static str>>>,
    cuts: Arc<Mutex<Vec<(&'static str, String)>>>,
}

impl Hooks {
    pub(super) fn arm(&self, fault: &'static str) {
        *lock(&self.fault) = Some(fault);
    }
    pub(super) fn hit(&self, site: &str, key: &str) -> bool {
        lock(&self.cuts).iter().any(|(s, k)| *s == site && k == key)
    }
    pub(super) fn cuts(&self) -> Vec<(&'static str, String)> {
        lock(&self.cuts).clone()
    }
}

pub(super) fn open(dir: &Path, park: Option<Park>) -> Result<(Queue, Hooks), Error> {
    let hooks = Hooks {
        fault: Arc::default(),
        cuts: Arc::default(),
    };
    let (fault, cuts) = (Arc::clone(&hooks.fault), Arc::clone(&hooks.cuts));
    let config = Config {
        hook: Some(Arc::new(move |point| match point {
            "writer_started" => {
                set_test_time(Some(T0));
                let (cuts, park) = (Arc::clone(&cuts), park.clone());
                probe::on_boundary(move |site, key| {
                    if site.starts_with("call_") {
                        lock(&cuts).push((site, key.to_owned()));
                    }
                    if let Some(park) = &park {
                        park(site, key)
                    }
                });
            }
            "before_dispatch" => {
                if let Some(name) = lock(&fault).take() {
                    probe::fail_next(name);
                }
            }
            _ => {}
        })),
        ..Config::default()
    };
    Queue::open(dir, config).map(|q| (q, hooks))
}

/// Waits until the writer has released the Store (Closed or Failed).
pub(super) fn close(q: Queue) -> Result<(), Error> {
    q.stop(WAIT)
}

/// Counts `call_outbound` emitted on the current (sending) thread.
pub(super) struct Outbound(Arc<AtomicUsize>);
impl Outbound {
    pub(super) fn install() -> Outbound {
        let n = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&n);
        probe::observe(move |stage| {
            if stage == "call_outbound" {
                seen.fetch_add(1, SeqCst);
            }
        });
        Outbound(n)
    }
    pub(super) fn shared(&self) -> Arc<AtomicUsize> {
        Arc::clone(&self.0)
    }
    pub(super) fn count(&self) -> usize {
        self.0.load(SeqCst)
    }
}

/// begin_send → send on this thread, witnessing exactly one local outbound.
pub(super) fn dispatch(
    att: &Attempt,
    q: &Queue,
    fx: &Fixture,
    key: &str,
    plan: &RequestPlan,
) -> (String, Transmission) {
    let permit = ok(
        att,
        "begin_send",
        q.begin_send(&fx.creds.p, key, plan.clone(), CRED.into()),
    );
    let attempt = permit.attempt_id().to_owned();
    let outbound = Outbound::install();
    let tx = permit.send();
    check(
        att,
        "local_outbound_once",
        eq("call_outbound on the send thread", outbound.count(), 1),
    );
    (attempt, tx)
}

/// prepare → begin_send → send → finish_call under `tag`-derived keys.
pub(super) fn full(
    att: &Attempt,
    q: &Queue,
    fx: &Fixture,
    plan: &RequestPlan,
    tag: &str,
) -> (String, Snapshot) {
    let p = &fx.creds.p;
    let prepared = ok(
        att,
        "prepare",
        q.prepare_call(p, &format!("{tag}-prepare"), plan.clone()),
    );
    expect(
        att,
        "prepared",
        Some(&prepared),
        Some((CallState::Prepared, 0, 0)),
    );
    let (attempt, tx) = dispatch(att, q, fx, &format!("{tag}-begin"), plan);
    let saved = ok(
        att,
        "finish_call",
        q.finish_call(p, &format!("{tag}-finish"), tx),
    );
    (attempt, saved)
}

// ------------------------------------------------------------------ checks

/// Σc business fields of one slot: state, attempts and debits. Debits plus
/// remaining always equal the frozen credit 2.
pub(super) fn expect(
    att: &Attempt,
    id: &str,
    snap: Option<&Snapshot>,
    want: Option<(CallState, u32, u64)>,
) {
    att.note("sigma_c", json!({ "at": id, "snapshot": snap }));
    check(
        att,
        id,
        eq(id, snap.map(|s| (s.state, s.attempts, s.debits)), want),
    );
    if let Some(s) = snap {
        check(
            att,
            &format!("{id}_credit"),
            eq("debits + remaining", s.debits + s.remaining, 2),
        );
    }
}

/// The first-generation slot of the main plan.
pub(super) fn snapshot(att: &Attempt, q: &Queue, fx: &Fixture) -> Option<Snapshot> {
    ok(
        att,
        "call_snapshot",
        q.call_snapshot(&fx.creds.p, &fx.plan.slot()),
    )
}

/// The arrival is the frozen request: POST to the fixed path with the
/// controlled bearer, and its digest is the bound wire digest.
pub(super) fn arrival(att: &Attempt, id: &str, a: &Arrival, wire_digest: &str) {
    check(
        att,
        id,
        eq(
            "method, path, bearer, body digest",
            (
                a.method.as_str(),
                a.path.as_str(),
                a.bearer,
                sha256_hex(&a.body),
            ),
            (
                "POST",
                "/inference/openai/v1/chat/completions",
                true,
                wire_digest.to_owned(),
            ),
        ),
    );
}

/// A Saved slot bound to `attempt`, with the receiver's exact stream as the
/// original and its visible text as the separate output.
pub(super) fn saved(att: &Attempt, q: &Queue, fx: &Fixture, snap: &Snapshot, attempt: &str) {
    let Some(s) = &snap.saved else {
        return check(
            att,
            "saved_present",
            Err("Saved slot without a saved result".into()),
        );
    };
    check(
        att,
        "saved_binding",
        eq(
            "attempt, stop, native stop, remote id, model",
            (
                s.attempt_id.as_str(),
                s.stop,
                s.native_stop.as_deref(),
                s.remote_id.as_deref(),
                s.model.as_deref(),
            ),
            (
                attempt,
                Stop::End,
                Some("stop"),
                Some(REMOTE_ID),
                Some(MODEL),
            ),
        ),
    );
    check(
        att,
        "saved_digests",
        eq(
            "original and output digests",
            (s.original_digest.clone(), s.output_digest.clone()),
            (sha256_hex(&sse()), sha256_hex(OUTPUT.as_bytes())),
        ),
    );
    check(
        att,
        "saved_usage",
        eq(
            "usage input, output",
            (s.usage.input, s.usage.output),
            (Metric::Known(10), Metric::Known(3)),
        ),
    );
    check(
        att,
        "saved_output_bytes",
        eq(
            "saved output",
            q.saved_output(&fx.creds.p, &snap.slot),
            Ok(OUTPUT.as_bytes().to_vec()),
        ),
    );
    check(
        att,
        "saved_output_denied_q",
        eq(
            "unprivileged q reads saved output",
            q.saved_output(&fx.creds.q, &snap.slot).is_err(),
            true,
        ),
    );
}

/// No new permit for a slot past Prepared, replaying the main plan. Only for
/// chains whose sent plan is `fx.plan` with an unchanged grant revision.
pub(super) fn no_new_permit(att: &Attempt, q: &Queue, fx: &Fixture, r: &Receiver, arrivals: usize) {
    no_new_permit_for(att, q, fx, r, &fx.plan, arrivals)
}

/// No new permit for a slot past Prepared: replaying `sent` (the plan that
/// actually went out, under its current grant) with the same key is a
/// Conflict, a new key is refused, and the receiver count stays put.
pub(super) fn no_new_permit_for(
    att: &Attempt,
    q: &Queue,
    fx: &Fixture,
    r: &Receiver,
    sent: &RequestPlan,
    arrivals: usize,
) {
    let p = &fx.creds.p;
    check(
        att,
        "replay_begin_conflict",
        eq(
            "begin_send replay",
            q.begin_send(p, KB, sent.clone(), CRED.into()).err(),
            Some(Error::Conflict),
        ),
    );
    let fresh = q.begin_send(p, "call-begin-again", sent.clone(), CRED.into());
    att.note("begin_again", json!({ "error": err_text(&fresh) }));
    check(
        att,
        "begin_again_refused",
        eq("new begin_send is refused", fresh.is_err(), true),
    );
    check(
        att,
        "arrivals_unchanged",
        eq("arrivals", r.count(), arrivals),
    );
}

/// Healthy domain e progresses during d's fault (independent receiver).
pub(super) fn healthy(att: &Attempt) {
    let r = Receiver::start(Reply::Complete);
    let (dir, fx) = domain(att, "healthy-e", r.port(), r.port());
    let (q, _) = ok(att, "e_open", open(&dir, None));
    let (attempt, snap) = full(att, &q, &fx, &fx.plan, "e");
    expect(att, "e_saved", Some(&snap), Some((CallState::Saved, 1, 1)));
    saved(att, &q, &fx, &snap, &attempt);
    check(att, "e_arrivals", eq("e arrivals", r.count(), 1));
    check(att, "e_close", eq("e close", close(q), Ok(())));
}

/// Business Σ counters except tx_head (a proven hold may be cleared).
fn business(s: &Status) -> [u64; 5] {
    [s.event_head, s.events, s.receipts, s.sources, s.references]
}

/// Queue::open must refuse a domain with an outstanding local hold.
pub(super) fn open_refused(att: &Attempt, dir: &Path) {
    match open(dir, None) {
        Ok((q, _)) => {
            let _ = close(q);
            check(
                att,
                "held_queue_open",
                Err("Queue::open accepted an outstanding hold".into()),
            );
        }
        Err(e) => {
            att.note("held_queue_open", json!({ "error": format!("{e:?}") }));
            check(att, "held_queue_open", Ok(()));
        }
    }
}

/// Cold Store::open of a domain that may hold `key`: new writes stay blocked,
/// q cannot reconcile, p's reconcile changes no business state.
pub(super) fn reconcile(
    att: &Attempt,
    dir: &Path,
    fx: &Fixture,
    key: &str,
    held: bool,
) -> Option<Snapshot> {
    let store = ok(att, "cold_store_open", Store::open(dir));
    let slot = fx.plan.slot();
    let before = ok(att, "cold_status", store.status());
    {
        let q = ok(att, "auth_q", store.authenticate(&fx.creds.q));
        check(
            att,
            "reconcile_denied_q",
            eq(
                "q reconciles p's command",
                q.reconcile_call(key, &slot).is_err(),
                true,
            ),
        );
    }
    let p = ok(att, "auth_p", store.authenticate(&fx.creds.p));
    if held {
        check(
            att,
            "held_new_write_blocked",
            eq(
                "new append while held",
                p.append("held-new-write", "new write", None).is_err(),
                true,
            ),
        );
    }
    let found = ok(att, "reconcile_call", p.reconcile_call(key, &slot));
    let after = ok(att, "cold_status_after", store.status());
    att.note(
        "reconcile",
        json!({ "key": key, "found": found, "before": before, "after": after }),
    );
    check(
        att,
        "reconcile_no_business_write",
        eq("business Σ", business(&after), business(&before)),
    );
    if let Some(s) = &found {
        check(att, "reconcile_slot", eq("slot", &s.slot, &slot));
    }
    found
}

/// Request JSON as the receiver decoded it (receipt-side checks).
pub(super) fn body(att: &Attempt, a: &Arrival) -> Value {
    serde_json::from_slice(&a.body).unwrap_or_else(|e| hard(att, "body_json", &e.to_string()))
}
