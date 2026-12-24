//! WP06 S1 L4 strict recovery (docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md
//! §5.1 L4, §5.3, §5.15 c17; plan.zh-CN.md first package item 5).
//!
//! Each case runs a real `Runtime::advance` in a child process (this same test,
//! `current_exe() --exact`, via `support::run_child_and_kill`). The child arms a
//! probe observer on the thread that calls `advance`; at the frozen cut stage it
//! emits the cut witness (stage and read I/O seen in the child) and parks until
//! the parent SIGKILLs it. No sleeps: the parent waits for the witness under the
//! declared cutoff, kills, reaps and checks signal 9.
//!
//! Cut points (Saved is committed at every one of them):
//! - `before_register`: after Saved, before the ToolKey and read attempt exist.
//! - `before_read`: after the ToolKey + attempt #1 commit, before I/O.
//! - `after_read`: after the read I/O, before the result is settled.
//! - `after_settle`: result settled, before the group is paired.
//!
//! Frozen expectations (cases §5.1 L4): read I/O before the kill is 0/0/1/1.
//! Recovery registers attempt #1 at cut 1, closes the unsettled attempt #1 and
//! registers attempt #2 at cuts 2 and 3 only when the c41 guard holds, and only
//! pairs at cut 4. Every call ID ends with exactly one valid pairing, the Call
//! is never resent, and the loopback peer receives each request exactly once.
//!
//! c41 guard false (exact contracts from the executor):
//! - revoked read: `advance` is `Err(Denied)` and the owner's view is `Denied`;
//! - attempts exhausted (max 2) or read deadline reached: `advance` is
//!   `Ok(Wait("ReadLimit"))` and `turn().parked == Some("ReadLimit")`, durable.
//! Every refusal has no read I/O, no new attempt, no send and no disclosure.
//!
//! The deadline cases use the existing controlled clock (`call::set_test_time`)
//! on the thread that calls `advance`, where the Runtime reads it for the
//! deadline guard. The writer thread keeps the real clock; the pinned value
//! stays inside the capability window. No sleeps.
//!
//! The peer lives in the parent, so its request count at the kill is
//! independent of the child. Preconditions use production entries only
//! (`fixture::seed_with`, `fixture::claim`, `fixture::set_read`). No SQL, no
//! business rows written directly, no fabricated receipt or permit.
use super::fixture::{
    KEY, Peer, Stages, WAIT, answer, claim, mentions, open, paired, ref_args, seed_with, set_read,
    settings, tool,
};
use crate::call::set_test_time;
use crate::queue::Queue;
use crate::runtime::{Mode, ReadEvidence, Runtime, StepRef, TurnView, Yield};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, libtest_name, run_child_and_kill, sha256_hex, write_secret,
};
use crate::{Credentials, Error, SourceId, probe};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The single native tool call ID the controlled peer returns.
const CALL: &str = "call-l4-1";
const TURN_KEY: &str = "l4-turn";
/// Attempt ceiling for one read.
const MAX_ATTEMPTS: u32 = 2;
/// Durable park reason for an exhausted or expired read retry.
const READ_LIMIT: &str = "ReadLimit";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    BeforeRegister,
    BeforeRead,
    AfterRead,
    AfterSettle,
}

impl Cut {
    fn stage(self) -> &'static str {
        match self {
            Cut::BeforeRegister => "before_register",
            Cut::BeforeRead => "before_read",
            Cut::AfterRead => "after_read",
            Cut::AfterSettle => "after_settle",
        }
    }

    /// Read I/O in one child before its kill: 0/0/1/1.
    fn io_at_kill(self) -> usize {
        match self {
            Cut::BeforeRegister | Cut::BeforeRead => 0,
            Cut::AfterRead | Cut::AfterSettle => 1,
        }
    }

    /// Attempts registered at cold open after one kill (None: no ToolKey yet).
    fn cold_attempts(self) -> Option<u32> {
        match self {
            Cut::BeforeRegister => None,
            _ => Some(1),
        }
    }

    fn settled(self) -> bool {
        self == Cut::AfterSettle
    }

    /// Read I/O the parent performs during a permitted recovery.
    fn recovery_io(self) -> usize {
        match self {
            Cut::AfterSettle => 0,
            _ => 1,
        }
    }

    /// Attempts after a permitted recovery: #2 only for an unsettled attempt #1.
    fn final_attempts(self) -> u32 {
        match self {
            Cut::BeforeRead | Cut::AfterRead => 2,
            Cut::BeforeRegister | Cut::AfterSettle => 1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Plan {
    /// One kill, then a permitted recovery to the final answer (real clock).
    Recover(Cut),
    /// As `Recover`, with the clock pinned to the last millisecond before the
    /// read deadline during recovery: the boundary control of `Expired`.
    LastMs(Cut),
    /// One kill, then the grant administrator revokes p's read on the source.
    Revoked(Cut),
    /// Two kills at the same cut, so attempts #1 and #2 are both spent.
    Exhausted(Cut),
    /// One kill, then recovery with the clock pinned exactly at the deadline.
    Expired(Cut),
}

impl Plan {
    fn cut(self) -> Cut {
        match self {
            Plan::Recover(c)
            | Plan::LastMs(c)
            | Plan::Revoked(c)
            | Plan::Exhausted(c)
            | Plan::Expired(c) => c,
        }
    }

    fn kills(self) -> usize {
        match self {
            Plan::Exhausted(_) => 2,
            _ => 1,
        }
    }

    fn cold_attempts(self) -> Option<u32> {
        match self {
            Plan::Exhausted(_) => Some(MAX_ATTEMPTS),
            p => p.cut().cold_attempts(),
        }
    }

    fn answers(self) -> bool {
        matches!(self, Plan::Recover(_) | Plan::LastMs(_))
    }
}

macro_rules! l4 {
    ($name:ident, $mode:expr, $label:literal, $plan:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return child(ctx);
            }
            let att = Attempt::new(
                N,
                Meta {
                    path: "wp06_l4",
                    variant: N,
                    family_row: "L4 c17 c41 E1 E2 E4",
                    profile: "normal",
                },
            );
            att.guard(|| run(&att, N, $mode, $label, $plan));
            probe::observe(|_| {});
            set_test_time(None);
        }
    };
}

// Permitted recovery at each cut, both modes. log_read is a pure read and
// needs no approval in either mode.
l4!(
    l4_c17_recover_before_register_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Recover(Cut::BeforeRegister)
);
l4!(
    l4_c17_recover_before_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Recover(Cut::BeforeRead)
);
l4!(
    l4_c17_recover_after_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Recover(Cut::AfterRead)
);
l4!(
    l4_c17_recover_after_settle_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Recover(Cut::AfterSettle)
);
l4!(
    l4_c17_recover_before_register_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Recover(Cut::BeforeRegister)
);
l4!(
    l4_c17_recover_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Recover(Cut::BeforeRead)
);
l4!(
    l4_c17_recover_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Recover(Cut::AfterRead)
);
l4!(
    l4_c17_recover_after_settle_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Recover(Cut::AfterSettle)
);

// c41 guard false by revocation; restoring the grant re-enables the retry.
l4!(
    l4_c41_revoked_before_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Revoked(Cut::BeforeRead)
);
l4!(
    l4_c41_revoked_after_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Revoked(Cut::AfterRead)
);
l4!(
    l4_c41_revoked_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Revoked(Cut::BeforeRead)
);
l4!(
    l4_c41_revoked_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Revoked(Cut::AfterRead)
);

// c41 guard false by exhaustion: attempts #1 and #2 both interrupted.
l4!(
    l4_c41_exhausted_before_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Exhausted(Cut::BeforeRead)
);
l4!(
    l4_c41_exhausted_after_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Exhausted(Cut::AfterRead)
);
l4!(
    l4_c41_exhausted_before_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Exhausted(Cut::BeforeRead)
);
l4!(
    l4_c41_exhausted_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Exhausted(Cut::AfterRead)
);

// c41 guard false by deadline: now == deadline refuses, deadline - 1 permits.
l4!(
    l4_c41_deadline_expired_before_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::Expired(Cut::BeforeRead)
);
l4!(
    l4_c41_deadline_expired_after_read_strict_c_wp06,
    Mode::Strict,
    "strict",
    Plan::Expired(Cut::AfterRead)
);
l4!(
    l4_c41_deadline_last_ms_before_read_default_c_wp06,
    Mode::Default,
    "default",
    Plan::LastMs(Cut::BeforeRead)
);

// ------------------------------------------------------------------ helpers

fn eq<T: PartialEq + std::fmt::Debug>(what: &str, got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn truth(what: &str, ok: bool) -> Result<(), String> {
    if ok { Ok(()) } else { Err(what.to_owned()) }
}

/// A precondition: the value or an immediate FAIL with the error.
fn must<T>(att: &Attempt, id: &str, r: Result<T, Error>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => att.fail(id, &format!("{e:?}")),
    }
}

/// A per-test code, reproducible offline and unique per case. It appears only
/// in the original and can reach a request only through a real log_read.
fn code_for(name: &str) -> String {
    format!(
        "L4-{}",
        sha256_hex(name.as_bytes())[..12].to_ascii_uppercase()
    )
}

fn original_text(code: &str) -> String {
    format!("Archive note 7. The access code is {code}. Keep this note private.")
}

fn answer_text(code: &str) -> String {
    format!("The access code is {code}.")
}

/// Pins the controlled clock on this thread until dropped.
struct Pinned;

impl Pinned {
    fn at(ms: u64) -> Pinned {
        set_test_time(Some(ms));
        Pinned
    }
}

impl Drop for Pinned {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

/// Persisted beside the domain (0600) so the SIGKILL child can drive the turn.
#[derive(Deserialize)]
struct Seeded {
    creds: Credentials,
    turn: SourceId,
}

fn seeded_path(dir: &Path) -> PathBuf {
    dir.with_extension("wp06-l4.json")
}

fn read_of(v: &TurnView) -> Option<&ReadEvidence> {
    v.reads.iter().find(|r| r.call_id == CALL)
}

/// Business summary of a turn view. Read-only queries and refused commands
/// must leave it unchanged.
fn sigma(v: &TurnView) -> Value {
    json!({
        "step": [v.step.ordinal, v.step.generation],
        "used": v.used,
        "reads": v.reads.iter().map(|r| json!({
            "call": r.call_id,
            "command": r.command_id,
            "response": r.response_id,
            "ordinal": r.ordinal,
            "attempts": r.attempts,
            "settled": r.result.is_some(),
            "paired": r.paired,
        })).collect::<Vec<_>>(),
        "groups": v.groups.iter().map(|g| (g.calls.len(), g.results.len())).collect::<Vec<_>>(),
        "output": v.output,
        "parked": v.parked,
        "revision": v.revision,
    })
}

/// Whether any part of the authorized view carries the original's code.
fn discloses(v: &TurnView, code: &str) -> bool {
    v.reads
        .iter()
        .filter_map(|r| r.result.as_ref())
        .chain(v.groups.iter().flat_map(|g| g.results.iter()))
        .any(|r| r.content.contains(code))
        || v.output.as_deref().is_some_and(|o| o.contains(code))
}

/// Results for CALL across all retained groups (pairings).
fn pairings(v: &TurnView) -> usize {
    v.groups
        .iter()
        .flat_map(|g| g.results.iter())
        .filter(|r| r.call_id == CALL)
        .count()
}

fn same_position(a: &StepRef, b: &StepRef) -> Result<(), String> {
    eq(
        "step owner, ordinal, generation, role",
        (&a.owner, a.ordinal, a.generation, a.role.as_str()),
        (&b.owner, b.ordinal, b.generation, b.role.as_str()),
    )
}

fn capture_bodies(att: &Attempt, label: &str, peer: &Peer) -> Vec<Value> {
    let bodies = peer.bodies();
    for (i, b) in bodies.iter().enumerate() {
        att.capture_bytes(
            &format!("{label}-peer-body-{i}"),
            &serde_json::to_vec(b).unwrap_or_default(),
        );
    }
    bodies
}

fn expectations(name: &str, mode: &str, plan: Plan, code: &str) -> Value {
    let cut = plan.cut();
    let (kind, recovery_io, final_attempts, yield_, sends) = match plan {
        Plan::Recover(c) => (
            "recover",
            c.recovery_io(),
            c.final_attempts(),
            "Next then Output",
            2,
        ),
        Plan::LastMs(c) => (
            "last_ms",
            c.recovery_io(),
            c.final_attempts(),
            "Next then Output",
            2,
        ),
        Plan::Revoked(_) => (
            "revoked",
            0,
            1,
            "Err(Denied); after restore Next with attempt #2",
            1,
        ),
        Plan::Exhausted(_) => (
            "exhausted",
            0,
            MAX_ATTEMPTS,
            "Wait(ReadLimit), parked durable",
            1,
        ),
        Plan::Expired(_) => ("expired", 0, 1, "Wait(ReadLimit), parked durable", 1),
    };
    json!({
        "source": "docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md §5.1 L4, §5.3, §5.15 c17 @ b9b061b",
        "wp": "WP06",
        "lane": "c",
        "test": name,
        "mode": mode,
        "plan": kind,
        "cut": cut.stage(),
        "kills": plan.kills(),
        "io_per_kill": cut.io_at_kill(),
        "cold_attempts": plan.cold_attempts(),
        "cold_settled": cut.settled(),
        "clock_during_recovery": match plan {
            Plan::LastMs(_) => "deadline - 1 (caller thread)",
            Plan::Expired(_) => "deadline (caller thread)",
            _ => "real",
        },
        "recovery_io": recovery_io,
        "final_attempts": final_attempts,
        "recovery_yield": yield_,
        "loopback_requests": sends,
        "pairings_for_call": if plan.answers() { json!(1) } else { json!(0) },
        "unauthorized": "guest q and grant administrator g: turn and advance Denied, no effect",
        "code": { "len": code.len(), "sha256": sha256_hex(code.as_bytes()) },
        "approvals": "none created or consumed (not observable through the S1 API)",
    })
}

// ------------------------------------------------------------------ child

/// Child side: cold-open the domain, take the current step and advance it on
/// this thread until the frozen cut, then park for SIGKILL.
fn child(ctx: ChildCtx) {
    let raw = std::fs::read(seeded_path(&ctx.dir)).expect("child seed file");
    let sd: Seeded = serde_json::from_slice(&raw).expect("child seed json");
    let q = open(&ctx.dir);
    let view = q.turn(&sd.creds.p, &sd.turn).expect("child turn view");
    let io = Rc::new(Cell::new(0usize));
    let ctx = Rc::new(ctx);
    let (seen, at) = (Rc::clone(&io), Rc::clone(&ctx));
    let ordinal = view.step.ordinal;
    let _stages = Stages::install_with(move |stage| {
        if stage == "runtime_read_io" {
            seen.set(seen.get() + 1);
        }
        if stage == at.cut {
            at.hit_and_park(json!({ "stage": stage, "io": seen.get(), "step_ordinal": ordinal }))
        }
    });
    let r = Runtime::new(&q, &sd.creds.p).advance(&view.step, KEY.into());
    // Reaching this line means the cut was missed. The parent sees EOF and fails.
    probe::observe(|_| {});
    eprintln!("cut {} not reached; io={} advance={r:?}", ctx.cut, io.get());
    let _ = q.stop(WAIT);
}

// ----------------------------------------------------------------- parent

fn run(att: &Attempt, name: &str, mode: Mode, mode_label: &str, plan: Plan) {
    let cut = plan.cut();
    let code = code_for(name);
    att.record_json(
        "wp06_expectations.json",
        &expectations(name, mode_label, plan, &code),
    );

    // Precondition: domain, original and a claimed Main turn, all through
    // production entries. The claim itself sends nothing.
    let peer = Peer::new();
    let dir = att.fresh_dir("domain").join("d");
    let (creds, source) = seed_with(&dir, &original_text(&code));
    let token = creds.p.as_str();
    let q = open(&dir);
    let mut s = settings(&peer);
    s.mode = mode;
    let step0 = claim(&q, token, &source, TURN_KEY, s);
    let turn = step0.owner.clone();
    let v0 = must(att, "turn_after_claim", q.turn(token, &turn));
    att.note("claimed", json!({ "step": step0, "sigma": sigma(&v0) }));
    att.check("claimed_position", same_position(&v0.step, &step0));
    att.check(
        "claimed_clean",
        eq(
            "reads, groups, used, output, parked",
            (
                v0.reads.len(),
                v0.groups.len(),
                v0.used,
                v0.output.is_some(),
                v0.parked.is_some(),
            ),
            (0, 0, 0, false, false),
        ),
    );
    must(att, "stop_after_claim", q.stop(WAIT));
    drop(q);
    att.check(
        "claim_sends_nothing",
        eq("loopback requests", peer.count(), 0),
    );

    // The peer returns one log_read call carrying only the host-issued ref.
    // The final answer is scripted only where a second request is expected.
    peer.reply(tool(CALL, &ref_args(&v0.candidate)));
    if plan.answers() {
        peer.reply(answer(&answer_text(&code)));
    }
    write_secret(
        &seeded_path(&dir),
        &serde_json::to_vec(&json!({ "creds": &creds, "turn": &turn })).expect("seed file json"),
    );

    // SIGKILL children. Each kill lands after Saved, so the peer has seen
    // exactly the first request, and the child's I/O matches the frozen count.
    let test = libtest_name(module_path!(), name);
    let mut child_io = 0;
    for k in 0..plan.kills() {
        let rep = run_child_and_kill(att, &test, cut.stage(), &dir);
        let d = &rep.witness["detail"];
        att.check(
            &format!("kill{k}_witness"),
            eq(
                "stage, child read I/O at the cut, step ordinal",
                (
                    d["stage"].as_str(),
                    d["io"].as_u64(),
                    d["step_ordinal"].as_u64(),
                ),
                (
                    Some(cut.stage()),
                    Some(cut.io_at_kill() as u64),
                    Some(step0.ordinal),
                ),
            ),
        );
        child_io += cut.io_at_kill();
        att.check(
            &format!("kill{k}_loopback_once"),
            eq("loopback requests at the kill", peer.count(), 1),
        );
    }

    // Cold open: the original position, one debit, the frozen attempt state.
    let q = open(&dir);
    let cold = must(att, "cold_turn", q.turn(token, &turn));
    att.note(
        "cold_view",
        json!({ "sigma": sigma(&cold), "debug": format!("{cold:?}") }),
    );
    att.check("cold_position", same_position(&cold.step, &step0));
    att.check(
        "cold_one_debit_no_group",
        eq(
            "used, groups, output, parked",
            (
                cold.used,
                cold.groups.len(),
                cold.output.is_some(),
                cold.parked.as_deref(),
            ),
            (1, 0, false, None),
        ),
    );
    let cold_read = read_of(&cold);
    att.check(
        "cold_attempts",
        eq(
            "attempts at cold open",
            cold_read.map(|r| r.attempts),
            plan.cold_attempts(),
        ),
    );
    if let Some(r) = cold_read {
        att.check(
            "cold_read_state",
            eq(
                "ordinal, settled, paired",
                (r.ordinal, r.result.is_some(), r.paired),
                (0, cut.settled(), false),
            ),
        );
    }
    att.check(
        "cold_disclosure_matches_settlement",
        eq(
            "code visible at cold open",
            discloses(&cold, &code),
            cut.settled(),
        ),
    );

    unauthorized(att, &q, &creds, &cold, &peer);

    let deadline = || match cold_read {
        Some(r) => r.deadline,
        None => att.fail(
            "cold_deadline",
            "no registered read to take the deadline from",
        ),
    };
    match plan {
        Plan::Recover(_) => recover(
            att, q, &dir, token, &cold, &source, &code, &peer, cut, child_io, None,
        ),
        Plan::LastMs(_) => {
            let pin = deadline() - 1;
            recover(
                att,
                q,
                &dir,
                token,
                &cold,
                &source,
                &code,
                &peer,
                cut,
                child_io,
                Some(pin),
            )
        }
        Plan::Exhausted(_) => read_limit(att, q, &dir, token, &cold, &code, &peer, None),
        Plan::Expired(_) => {
            let pin = deadline();
            read_limit(att, q, &dir, token, &cold, &code, &peer, Some(pin))
        }
        Plan::Revoked(_) => revoked(att, q, &dir, &creds, &source, &cold, &code, &peer),
    }
}

/// R0: neither the guest q nor the grant administrator g (privileged, but not
/// the turn owner and without content access) can view or advance the turn,
/// and the attempts have no side effect. The owner's own denial after
/// revocation is the stronger counterexample (`revoked`).
fn unauthorized(att: &Attempt, q: &Queue, creds: &Credentials, cold: &TurnView, peer: &Peer) {
    for (who, token) in [("guest_q", &creds.q), ("grant_admin_g", &creds.g)] {
        let stages = Stages::install();
        let view = q.turn(token, &cold.step.owner);
        let adv = Runtime::new(q, token).advance(&cold.step, KEY.into());
        let (io, seen) = (stages.reads(), stages.list());
        att.note(
            "unauthorized",
            json!({ "who": who, "turn": format!("{:?}", view.as_ref().err()),
                    "advance": format!("{adv:?}"), "stages": seen }),
        );
        att.check(
            &format!("{who}_turn_denied"),
            truth("turn view is Denied", matches!(view, Err(Error::Denied))),
        );
        att.check(
            &format!("{who}_advance_denied"),
            eq("advance", adv, Err(Error::Denied)),
        );
        att.check(
            &format!("{who}_no_effect"),
            eq("read I/O, loopback requests", (io, peer.count()), (0, 1)),
        );
    }
    let after = must(
        att,
        "turn_after_unauthorized",
        q.turn(&creds.p, &cold.step.owner),
    );
    att.check(
        "unauthorized_sigma_unchanged",
        eq("business view", sigma(&after), sigma(cold)),
    );
}

#[allow(clippy::too_many_arguments)]
fn recover(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    token: &str,
    cold: &TurnView,
    source: &SourceId,
    code: &str,
    peer: &Peer,
    cut: Cut,
    child_io: usize,
    pin: Option<u64>,
) {
    // Unrelated progress: a healthy domain completes a full turn while d's
    // turn is still interrupted.
    healthy(att);

    // Step 0 recovery: reuse Saved, apply the frozen attempt rule, pair once.
    let rt = Runtime::new(&q, token);
    let r1 = {
        let _clock = pin.map(Pinned::at);
        let stages = Stages::install();
        let r = rt.advance(&cold.step, KEY.into());
        let (io, seen) = (stages.reads(), stages.list());
        att.note(
            "recover_advance",
            json!({ "result": format!("{r:?}"), "stages": seen, "pinned_ms": pin }),
        );
        att.check(
            "recovery_read_io",
            eq("parent read I/O during recovery", io, cut.recovery_io()),
        );
        att.check(
            "total_read_io",
            eq(
                "child + parent read I/O",
                child_io + io,
                cut.io_at_kill() + cut.recovery_io(),
            ),
        );
        r
    };
    let step1 = match r1 {
        Ok(Yield::Next(s)) => s,
        other => att.fail("recover_yield", &format!("want Next, got {other:?}")),
    };
    att.check(
        "step1_position",
        eq(
            "owner, ordinal",
            (&step1.owner, step1.ordinal),
            (&cold.step.owner, cold.step.ordinal + 1),
        ),
    );
    att.check(
        "recovery_no_resend",
        eq("loopback requests", peer.count(), 1),
    );

    let mid = must(att, "turn_after_recovery", q.turn(token, &cold.step.owner));
    att.note("mid_view", json!({ "sigma": sigma(&mid) }));
    check_paired(att, "mid", &mid, cold, source, code, cut);
    att.check(
        "mid_one_debit_not_parked",
        eq("used, parked", (mid.used, mid.parked.as_deref()), (1, None)),
    );

    // Step 1 (real clock): exactly one more request, carrying one pairing.
    let stages = Stages::install();
    let r2 = rt.advance(&step1, KEY.into());
    let io2 = stages.reads();
    att.note("final_advance", json!({ "result": format!("{r2:?}") }));
    att.check("final_no_read", eq("read I/O in step 1", io2, 0));
    att.check(
        "final_output_yield",
        truth(
            &format!("want Output, got {r2:?}"),
            matches!(r2, Ok(Yield::Output(_))),
        ),
    );
    let bodies = capture_bodies(att, "final", peer);
    att.check(
        "loopback_two_requests",
        eq("loopback requests", bodies.len(), 2),
    );
    att.check(
        "request0_no_code",
        truth(
            "request 0 must not carry the code",
            !mentions(&bodies[0], code),
        ),
    );
    // `paired` asserts one carrier, contiguous ordered results and exactly one
    // tool message for the call in the whole request.
    let (entry, result) = paired(&bodies[1], CALL);
    att.check(
        "request1_pairing",
        eq(
            "call name, result carries the code",
            (entry["function"]["name"].as_str(), mentions(&result, code)),
            (Some("log_read"), true),
        ),
    );

    let fin = must(att, "turn_final", q.turn(token, &cold.step.owner));
    att.note("final_view", json!({ "sigma": sigma(&fin) }));
    check_paired(att, "final", &fin, cold, source, code, cut);
    let answer = answer_text(code);
    att.check(
        "final_output_two_debits_not_parked",
        eq(
            "output, used, parked",
            (fin.output.as_deref(), fin.used, fin.parked.as_deref()),
            (Some(answer.as_str()), 2, None),
        ),
    );

    // A further cold open neither resends nor reruns anything.
    drop(rt);
    must(att, "stop_final", q.stop(WAIT));
    drop(q);
    let q = open(dir);
    let again = must(att, "turn_reopened", q.turn(token, &cold.step.owner));
    att.check(
        "reopen_sigma_unchanged",
        eq("business view after reopen", sigma(&again), sigma(&fin)),
    );
    att.check("reopen_no_resend", eq("loopback requests", peer.count(), 2));
    must(att, "stop_reopened", q.stop(WAIT));
}

/// The call's read evidence after pairing: the frozen attempt count, the
/// original key, response and ordinal kept from the cold view, the page from
/// the seeded source, and exactly one pairing.
fn check_paired(
    att: &Attempt,
    at: &str,
    v: &TurnView,
    cold: &TurnView,
    source: &SourceId,
    code: &str,
    cut: Cut,
) {
    let Some(r) = read_of(v) else {
        att.fail(
            &format!("{at}_read_present"),
            "no read evidence for the call",
        )
    };
    att.check(
        &format!("{at}_attempts_paired"),
        eq(
            "attempts, paired, ordinal",
            (r.attempts, r.paired, r.ordinal),
            (cut.final_attempts(), true, 0),
        ),
    );
    if let Some(c) = read_of(cold) {
        att.check(
            &format!("{at}_original_key"),
            eq(
                "command id, response id",
                (&r.command_id, &r.response_id),
                (&c.command_id, &c.response_id),
            ),
        );
    }
    let Some(res) = &r.result else {
        att.fail(
            &format!("{at}_result_present"),
            "paired read without a result",
        )
    };
    att.check(
        &format!("{at}_result_page"),
        eq(
            "result call id, carries the code, span source",
            (
                res.call_id.as_str(),
                res.content.contains(code),
                res.source.as_ref().map(|s| &s.source),
            ),
            (CALL, true, Some(source)),
        ),
    );
    att.check(
        &format!("{at}_one_pairing"),
        eq(
            "pairings for the call, groups",
            (pairings(v), v.groups.len()),
            (1, 1),
        ),
    );
    let g = &v.groups[0];
    att.check(
        &format!("{at}_group_shape"),
        eq(
            "group calls, call id",
            (g.calls.len(), g.calls.first().map(|c| c["id"].clone())),
            (1, Some(json!(CALL))),
        ),
    );
}

/// The state every refusal must leave: `attempts` unchanged, no result, no
/// pairing, one debit, the given park reason and nothing disclosed.
fn check_unsettled(
    att: &Attempt,
    at: &str,
    v: &TurnView,
    cold: &TurnView,
    code: &str,
    attempts: u32,
    parked: Option<&str>,
) {
    att.note(at, json!({ "sigma": sigma(v) }));
    let r = read_of(v);
    att.check(
        &format!("{at}_attempts_unsettled"),
        eq(
            "attempts, settled, paired",
            r.map(|r| (r.attempts, r.result.is_some(), r.paired)),
            Some((attempts, false, false)),
        ),
    );
    if let (Some(r), Some(c)) = (r, read_of(cold)) {
        att.check(
            &format!("{at}_original_key"),
            eq("command id", &r.command_id, &c.command_id),
        );
    }
    att.check(
        &format!("{at}_state"),
        eq(
            "pairings, used, output, parked",
            (pairings(v), v.used, v.output.is_some(), v.parked.as_deref()),
            (0, 1, false, parked),
        ),
    );
    att.check(
        &format!("{at}_no_disclosure"),
        truth("view must not carry the code", !discloses(v, code)),
    );
}

/// No read I/O, no send, no code in any request.
fn check_quiet(att: &Attempt, at: &str, io: usize, peer: &Peer, code: &str) {
    let bodies = capture_bodies(att, at, peer);
    att.check(
        &format!("{at}_no_io_no_send"),
        eq("read I/O, loopback requests", (io, bodies.len()), (0, 1)),
    );
    att.check(
        &format!("{at}_no_code_in_requests"),
        truth(
            "no request carries the code",
            bodies.iter().all(|b| !mentions(b, code)),
        ),
    );
}

/// Exhausted attempts or a reached deadline: exactly `Wait("ReadLimit")`,
/// durably parked, idempotent on replay and after another cold open.
#[allow(clippy::too_many_arguments)]
fn read_limit(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    token: &str,
    cold: &TurnView,
    code: &str,
    peer: &Peer,
    pin: Option<u64>,
) {
    let attempts = cold
        .reads
        .iter()
        .find(|r| r.call_id == CALL)
        .map_or(0, |r| r.attempts);
    let want = Ok(Yield::Wait(READ_LIMIT.into()));
    {
        let _clock = pin.map(Pinned::at);
        let stages = Stages::install();
        let r = Runtime::new(&q, token).advance(&cold.step, KEY.into());
        att.note(
            "read_limit_advance",
            json!({ "result": format!("{r:?}"), "stages": stages.list(), "pinned_ms": pin }),
        );
        att.check("read_limit_yield", eq("advance", r, want.clone()));
        check_quiet(att, "read_limit", stages.reads(), peer, code);
    }
    let v = must(att, "read_limit_turn", q.turn(token, &cold.step.owner));
    check_unsettled(
        att,
        "read_limit_view",
        &v,
        cold,
        code,
        attempts,
        Some(READ_LIMIT),
    );

    // Replay with the real clock: the durable park answers without any I/O.
    let stages = Stages::install();
    let again = Runtime::new(&q, token).advance(&cold.step, KEY.into());
    att.check(
        "read_limit_replay",
        eq("advance replay", again, want.clone()),
    );
    check_quiet(att, "read_limit_replay", stages.reads(), peer, code);

    must(att, "stop_read_limit", q.stop(WAIT));
    drop(q);
    let q = open(dir);
    let v = must(
        att,
        "read_limit_reopened_turn",
        q.turn(token, &cold.step.owner),
    );
    check_unsettled(
        att,
        "read_limit_reopened",
        &v,
        cold,
        code,
        attempts,
        Some(READ_LIMIT),
    );
    let stages = Stages::install();
    let again = Runtime::new(&q, token).advance(&cold.step, KEY.into());
    att.check(
        "read_limit_reopened_replay",
        eq("advance after reopen", again, want),
    );
    check_quiet(att, "read_limit_reopened", stages.reads(), peer, code);
    must(att, "stop_read_limit_reopened", q.stop(WAIT));
}

/// Revoked read: exactly `Err(Denied)` for the owner's advance and view, no
/// effect, durable across a cold open. Restoring the grant then shows the
/// untouched attempt #1, and the retry proceeds as attempt #2 under the
/// renewed permission.
#[allow(clippy::too_many_arguments)]
fn revoked(
    att: &Attempt,
    q: Queue,
    dir: &Path,
    creds: &Credentials,
    source: &SourceId,
    cold: &TurnView,
    code: &str,
    peer: &Peer,
) {
    let token = creds.p.as_str();
    must(att, "stop_before_revoke", q.stop(WAIT));
    drop(q);
    set_read(dir, creds, source, false);
    for phase in ["revoked", "revoked_reopened"] {
        let q = open(dir);
        let stages = Stages::install();
        let r = Runtime::new(&q, token).advance(&cold.step, KEY.into());
        let view = q.turn(token, &cold.step.owner);
        att.note(
            phase,
            json!({ "advance": format!("{r:?}"), "turn": format!("{:?}", view.as_ref().err()), "stages": stages.list() }),
        );
        att.check(
            &format!("{phase}_advance_denied"),
            eq("advance", r, Err(Error::Denied)),
        );
        att.check(
            &format!("{phase}_owner_view_denied"),
            truth(
                "owner turn view is Denied",
                matches!(view, Err(Error::Denied)),
            ),
        );
        check_quiet(att, phase, stages.reads(), peer, code);
        must(att, &format!("stop_{phase}"), q.stop(WAIT));
    }

    // Restore: attempt #1 was neither retried nor settled while revoked.
    set_read(dir, creds, source, true);
    let q = open(dir);
    let v = must(att, "restored_turn", q.turn(token, &cold.step.owner));
    check_unsettled(att, "restored_view", &v, cold, code, 1, None);
    let stages = Stages::install();
    let r = Runtime::new(&q, token).advance(&cold.step, KEY.into());
    let io = stages.reads();
    att.note(
        "restored_advance",
        json!({ "result": format!("{r:?}"), "stages": stages.list() }),
    );
    att.check(
        "restored_retry",
        eq(
            "Next, read I/O, loopback requests",
            (matches!(r, Ok(Yield::Next(_))), io, peer.count()),
            (true, 1, 1),
        ),
    );
    let v = must(att, "restored_turn_after", q.turn(token, &cold.step.owner));
    att.note("restored_after", json!({ "sigma": sigma(&v) }));
    att.check(
        "restored_attempt2_paired",
        eq(
            "attempts, paired, pairings, carries the code",
            (
                read_of(&v).map(|r| (r.attempts, r.paired)),
                pairings(&v),
                discloses(&v, code),
            ),
            (Some((2, true)), 1, true),
        ),
    );
    must(att, "stop_restored", q.stop(WAIT));
}

/// Healthy domain e: one full log_read turn with its own peer.
fn healthy(att: &Attempt) {
    let peer = Peer::new();
    let dir = att.fresh_dir("healthy-e").join("d");
    let (creds, source) = seed_with(&dir, &original_text("E-HEALTHY-0001"));
    let q = open(&dir);
    let step = claim(&q, &creds.p, &source, "e-turn", settings(&peer));
    let v = must(att, "e_turn", q.turn(&creds.p, &step.owner));
    peer.reply(tool("call-e-1", &ref_args(&v.candidate)));
    peer.reply(answer("healthy answer"));
    let rt = Runtime::new(&q, &creds.p);
    let step1 = match rt.advance(&step, KEY.into()) {
        Ok(Yield::Next(s)) => s,
        other => att.fail("e_step0", &format!("want Next, got {other:?}")),
    };
    let r = rt.advance(&step1, KEY.into());
    att.check(
        "e_output",
        truth(
            &format!("want Output, got {r:?}"),
            matches!(r, Ok(Yield::Output(_))),
        ),
    );
    att.check("e_requests", eq("e loopback requests", peer.count(), 2));
    drop(rt);
    must(att, "e_stop", q.stop(WAIT));
}
