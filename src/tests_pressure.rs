//! WP04-C same-disk media pressure: c05, c06, c32, c33, c36 and the `evidence`
//! system path in both recovery orders (WP04-C.en.md, cases.en.md §6,
//! system-tests.en.md `evidence`). One `#[test]` per CSV record, named by the
//! first nine columns. The runner parses the name back into its row tokens,
//! so behaviour is driven by the row itself, not by a parallel table.
//!
//! Run last and serially: `cargo test tests_pressure -- --test-threads=1`.
//! Every test also takes `SERIAL` and runs on its own disposable private domain
//! under `WP04_TEST_ROOT` (or the OS temp dir). Unit pressure rows mock free
//! space via `Trace::control`, while the `evidence` system path uses real
//! same-disk `fstatvfs` sampling calibrated on the exact same batch via
//! `Trace::witness_preflight` + `Trace::limits` (the disk is never filled).
//! Authoritative write loss uses the legitimate `probe::fail_next`.
//! Business state is set up and checked only through production entries.
//! Credentials stay in memory. If `WP04_EVIDENCE_DIR` is set, a private
//! evidence file goes to `<candidate>/<run>/<test_name>/<attempt>/`.
#![allow(clippy::bool_assert_comparison)]

use crate::trace::*;
use crate::{Credentials, Error, Handle, Receipt, Recovery, Status, Store, probe};
use serde_json::{Value, json};
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Reserve L, recovery watermark H > L + W + 1 for any W within one volume.
const L: u64 = 1 << 20;
const H: u64 = L + 2 * VOLUME_LIMIT;
const ROOMY: u64 = 1 << 50;
const FUNDED: u64 = 1 << 40;
const PAD: usize = 1024;
const PAD_MIN: usize = OVERHEAD + 32;
const MIN: &str = "m";
/// Only releases a held worker if the test itself never does (a failure).
const WATCHDOG: Duration = Duration::from_secs(30);
const POINTS: &[&str] = &["open", "append", "gap", "seal", "dir_sync"];

static SERIAL: Mutex<()> = Mutex::new(());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ------------------------------------------------------------ names, evidence

#[derive(Clone, Copy, PartialEq, Debug)]
enum Profile {
    Normal,
    Fixture,
}

/// Splits a frozen CSV name into its row tokens. Each slot lists the legal
/// tokens; the longest match wins, and nothing may remain.
fn parse(
    name: &'static str,
    prefix: &str,
    slots: &[&[&'static str]],
) -> (Vec<&'static str>, Profile) {
    let (mut rest, profile) = [
        ("_c_normal_wp04", Profile::Normal),
        ("_c_fixture_wp04", Profile::Fixture),
    ]
    .into_iter()
    .find_map(|(sfx, p)| Some((name.strip_prefix(prefix)?.strip_suffix(sfx)?, p)))
    .unwrap_or_else(|| panic!("{name} is not a frozen CSV name"));
    let tokens = slots
        .iter()
        .map(|slot| {
            let tok = slot
                .iter()
                .copied()
                .filter(|t| {
                    rest.strip_prefix(t)
                        .is_some_and(|r| r.is_empty() || r.starts_with('_'))
                })
                .max_by_key(|t| t.len())
                .unwrap_or_else(|| panic!("{name}: unexpected token at {rest}"));
            rest = rest[tok.len()..].strip_prefix('_').unwrap_or("");
            tok
        })
        .collect();
    assert!(rest.is_empty(), "{name}: trailing {rest}");
    (tokens, profile)
}

fn point(tok: &str) -> Point {
    match tok {
        "open" => Point::Open,
        "append" => Point::Append,
        "gap" => Point::Gap,
        "seal" => Point::Seal,
        "dir_sync" => Point::DirSync,
        _ => unreachable!("{tok}"),
    }
}

struct Ev(Vec<Value>);

impl Ev {
    fn note(&mut self, kind: &str, v: Value) {
        self.0.push(json!([kind, v]));
    }
}

/// Serializes the test, keeps the first error and persists private evidence.
fn run(name: &'static str, body: impl FnOnce(&mut Ev)) {
    let _serial = lock(&SERIAL);
    let mut ev = Ev(Vec::new());
    let r = catch_unwind(AssertUnwindSafe(|| body(&mut ev)));
    let first = r.as_ref().err().map(|p| {
        p.downcast_ref::<String>()
            .cloned()
            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
            .unwrap_or_default()
    });
    if let Err(e) = persist(name, &ev, first.as_deref()) {
        if let Err(p) = r {
            eprintln!("evidence write failed for {name}: {e}");
            resume_unwind(p);
        }
        panic!("evidence write failed for {name}: {e}");
    }
    if let Err(p) = r {
        resume_unwind(p)
    }
}

fn persist(name: &str, ev: &Ev, first: Option<&str>) -> Result<(), String> {
    let Some(root) = std::env::var_os("WP04_EVIDENCE_DIR").filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    static RUN: OnceLock<String> = OnceLock::new();
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let run = RUN.get_or_init(|| {
        env("WP04_RUN").unwrap_or_else(|| {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            format!("run-{secs}-{}", std::process::id())
        })
    });
    let base = PathBuf::from(root)
        .join(env("WP04_CANDIDATE").unwrap_or_else(|| "uncommitted".into()))
        .join(run)
        .join(name);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&base)
        .map_err(|e| format!("create evidence dir {}: {e}", base.display()))?;
    let mut last_err = None;
    let dir = (1..1000)
        .map(|n| base.join(format!("{n:03}")))
        .find(|d| match DirBuilder::new().mode(0o700).create(d) {
            Ok(()) => true,
            Err(e) => {
                last_err = Some(e);
                false
            }
        })
        .ok_or_else(|| match last_err {
            Some(e) => format!("allocate attempt dir under {}: {e}", base.display()),
            None => format!("exhausted attempt dirs under {}", base.display()),
        })?;
    let doc = json!({
        "wp": "WP04", "test_name": name, "dependency": "controlled",
        "disposition": if first.is_some() { "FAIL" } else { "PASS" },
        "first_error": first, "notes": ev.0,
    });
    let bytes =
        serde_json::to_vec_pretty(&doc).map_err(|e| format!("serialize evidence json: {e}"))?;
    let file_path = dir.join("evidence.json");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file_path)
        .map_err(|e| format!("create {}: {e}", file_path.display()))?;
    file.write_all(&bytes)
        .map_err(|e| format!("write {}: {e}", file_path.display()))?;
    Ok(())
}

fn hj(h: &Health) -> Value {
    json!({
        "impaired": h.impaired, "queued": h.queued, "written": h.written, "dropped": h.dropped,
        "alerts": h.alerts, "probes": h.probes, "sealed": h.sealed, "bytes": h.bytes,
        "first": h.first, "last": h.last,
    })
}

// ------------------------------------------------------ attested measurement

#[derive(Clone, Copy, Debug, Default)]
enum Free {
    /// Far above H.
    #[default]
    Roomy,
    /// F − W = L + d with one-byte blocks, so W = max(1, bytes).
    Rel(i64),
    /// F fixed, one-byte blocks.
    Abs(u64),
    /// Block = bytes + 1, so W is one block and F − W = L while F − bytes = L + 1.
    Round,
}

#[derive(Clone, Copy, Debug, Default)]
struct Fx {
    free: Free,
    fail_sample: bool,
    fail_io: bool,
}

const ROOMY_FX: Fx = Fx {
    free: Free::Roomy,
    fail_sample: false,
    fail_io: false,
};

const fn at(free: Free) -> Fx {
    Fx {
        free,
        fail_sample: false,
        fail_io: false,
    }
}

/// One guard call as the worker saw it. `sample` is None when sampling failed.
#[derive(Clone, Copy, Debug)]
struct Call {
    point: Point,
    bytes: u64,
    sample: Option<(u64, u64)>,
    fail_io: bool,
}

/// `once` answers the first guard at `target` after arming; `rest` answers all others.
#[derive(Default)]
struct Plan {
    target: Option<Point>,
    once: Fx,
    rest: Fx,
    hit: Option<usize>,
    calls: Vec<Call>,
}

fn sample_for(fx: Fx, bytes: u64) -> Option<(u64, u64)> {
    (!fx.fail_sample).then(|| match fx.free {
        Free::Roomy => (ROOMY, 1),
        Free::Rel(d) => ((bytes.max(1) + L).checked_add_signed(d).expect("free"), 1),
        Free::Abs(f) => (f, 1),
        Free::Round => (L + bytes + 1, bytes + 1),
    })
}

/// Independent oracle for W: whole blocks, at least one.
fn alloc(c: &Call) -> Option<u64> {
    c.sample.map(|(_, b)| c.bytes.div_ceil(b).max(1) * b)
}

fn lim(budget: u64) -> Limits {
    Limits {
        low: L,
        high: H,
        budget,
    }
}

fn cj(c: &Call) -> Value {
    json!({ "point": format!("{:?}", c.point), "bytes": c.bytes, "sample": c.sample, "fail_io": c.fail_io })
}

fn install(t: &Trace, plan: &Arc<Mutex<Plan>>) {
    let plan = Arc::clone(plan);
    t.control(Some(Arc::new(move |point: Point, bytes: u64| -> Control {
        let mut p = lock(&plan);
        let fx = if p.target == Some(point) && p.hit.is_none() {
            p.hit = Some(p.calls.len());
            p.once
        } else {
            p.rest
        };
        let sample = sample_for(fx, bytes);
        p.calls.push(Call {
            point,
            bytes,
            sample,
            fail_io: fx.fail_io,
        });
        Control {
            sample,
            fail_sample: fx.fail_sample,
            fail_io: fx.fail_io,
            ..Default::default()
        }
    })));
}

// --------------------------------------------------------------- the domain

struct Hold {
    release: mpsc::Sender<()>,
    timed_out: Arc<AtomicBool>,
}

struct Dom {
    dir: PathBuf,
    store: Option<Store>,
    creds: Credentials,
    plan: Arc<Mutex<Plan>>,
    profile: Profile,
    _tmp: tempfile::TempDir,
}

fn scratch() -> tempfile::TempDir {
    let b = tempfile::Builder::new().prefix("wp04-pressure-").to_owned();
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("disposable test root")
}

impl Dom {
    /// Fresh domain, profile applied, one sealed predecessor and an open
    /// current segment, healthy writer, no gap yet (negative control).
    fn new(profile: Profile) -> Dom {
        let tmp = scratch();
        let dir = tmp.path().join("domain");
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("domain dir");
        let (store, creds) = Store::create(&dir).expect("create domain");
        let d = Dom {
            dir,
            store: Some(store),
            creds,
            plan: Default::default(),
            profile,
            _tmp: tmp,
        };
        d.attach();
        assert!(d.t().rotate(), "setup: seal the startup segment");
        assert!(
            d.t().mark() && d.t().flush(),
            "setup: healthy writer on a fresh segment"
        );
        assert_eq!(
            proven_gaps(&d.dir),
            0,
            "negative control: no gap before any loss"
        );
        d
    }

    fn attach(&self) {
        *lock(&self.plan) = Plan::default();
        let t = self.t();
        install(t, &self.plan);
        assert!(t.limits(lim(FUNDED)), "limits accepted");
        let iso = (self.profile == Profile::Fixture).then_some(Isolation {
            storage: true,
            credentials: true,
            session: true,
            target: true,
            until_ms: u64::MAX,
            revision: 1,
        });
        t.configure(iso).expect("configure profile");
        assert_eq!(
            t.ready().fixture,
            self.profile == Profile::Fixture,
            "profile active"
        );
        assert!(t.flush(), "writer healthy after attach");
    }

    fn store(&self) -> &Store {
        self.store.as_ref().expect("store open")
    }
    fn t(&self) -> &Trace {
        self.store().trace()
    }
    fn h(&self) -> Health {
        self.t().status()
    }
    fn business(&self) -> Status {
        self.store().status().expect("business status")
    }
    fn p(&self) -> Handle<'_> {
        self.store()
            .authenticate(&self.creds.p)
            .expect("authenticate p")
    }
    fn append(&self, key: &str) -> Receipt {
        self.p()
            .append(key, MIN, None)
            .unwrap_or_else(|e| panic!("business append {key}: {e:?}"))
    }
    fn close(&mut self) {
        self.store = None;
    }
    fn reopen(&mut self) {
        self.store = Some(Store::open(&self.dir).expect("cold reopen"));
        self.attach();
    }
    fn segs(&self) -> Vec<Segment> {
        catalog(&self.dir).expect("catalog")
    }

    /// Sets limits, then the plan. Returns the index of the first call after arming.
    fn arm(&self, target: Option<Point>, once: Fx, rest: Fx, budget: u64) -> usize {
        assert!(self.t().limits(lim(budget)), "limits update refused");
        let mut p = lock(&self.plan);
        (p.target, p.once, p.rest, p.hit) = (target, once, rest, None);
        p.calls.len()
    }

    fn calls(&self, from: usize) -> (Vec<Call>, Option<usize>) {
        let p = lock(&self.plan);
        (p.calls[from..].to_vec(), p.hit.map(|i| i - from))
    }

    /// Parks the worker inside its next frame write.
    fn hold(&self) -> Hold {
        let (held, held_rx) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let (gate, armed) = (Mutex::new(gate), AtomicBool::new(true));
        let timed_out = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&timed_out);
        self.t().cut(Some(Arc::new(move |stage: &'static str| {
            if stage == "half_frame" && armed.swap(false, SeqCst) {
                let _ = held.send(());
                if lock(&gate).recv_timeout(WATCHDOG).is_err() {
                    flag.store(true, SeqCst);
                }
            }
        })));
        let _ = self.t().mark();
        held_rx
            .recv_timeout(WATCHDOG)
            .expect("worker never reached half_frame");
        Hold { release, timed_out }
    }

    /// Releases the worker, waits for the barrier and returns flush's health.
    fn release(&self, h: Hold) -> bool {
        let _ = h.release.send(());
        let ok = self.t().flush();
        self.t().cut(None);
        assert!(
            !h.timed_out.load(SeqCst),
            "the held worker was freed by the watchdog: something waited on it"
        );
        ok
    }

    /// Fills the bounded queue until the first observation is dropped.
    fn saturate(&self) -> u64 {
        let (cap, d0) = (self.t().ready().queue, self.h().dropped);
        for _ in 0..=2 * cap + 8 {
            let _ = self.t().pad(PAD_MIN);
            let h = self.h();
            assert!(h.queued <= cap, "queue stays bounded at {cap}");
            if h.dropped > d0 {
                return h.dropped;
            }
        }
        panic!("queue of {cap} never saturated while the worker was held");
    }

    /// Steps before the guard at `point`: a sealed predecessor for Open, a
    /// pending loss for Gap.
    fn prep(&self, point: Point) -> Option<Hold> {
        match point {
            Point::Open => {
                assert!(self.t().rotate(), "seal before a fresh open");
                None
            }
            Point::Gap => {
                let h = self.hold();
                self.saturate();
                Some(h)
            }
            _ => None,
        }
    }

    /// The action that reaches `point`. Returns the writer's own success report.
    fn fire(&self, point: Point, hold: Option<Hold>) -> bool {
        let t = self.t();
        match point {
            Point::Open => t.mark() && t.flush(),
            Point::Append => t.pad(PAD) && t.flush(),
            Point::Gap => self.release(hold.expect("held worker")),
            Point::Seal | Point::DirSync => t.rotate(),
        }
    }

    /// Bytes the writer requests at `point`, measured on this domain with roomy space.
    fn calibrate(&self, point: Point) -> u64 {
        let hold = self.prep(point);
        let from = self.arm(Some(point), ROOMY_FX, ROOMY_FX, FUNDED);
        assert!(
            self.fire(point, hold),
            "calibration of {point:?} stays healthy"
        );
        let (calls, hit) = self.calls(from);
        let bytes =
            calls[hit.unwrap_or_else(|| panic!("{point:?} never reached: {calls:?}"))].bytes;
        self.arm(None, ROOMY_FX, ROOMY_FX, FUNDED);
        assert!(
            self.t().mark() && self.t().flush(),
            "open segment after calibration"
        );
        bytes
    }

    /// Next frame fails after its guard passed.
    fn impair(&self) -> Health {
        self.arm(
            Some(Point::Append),
            Fx {
                fail_io: true,
                ..ROOMY_FX
            },
            ROOMY_FX,
            FUNDED,
        );
        let _ = self.t().pad(PAD);
        assert!(!self.t().flush(), "flush reports the failed write");
        let h = self.h();
        assert!(
            h.impaired && h.first.is_some(),
            "impaired with a first error"
        );
        h
    }

    /// c06 with F ≥ H and a passing preflight: one probe, fresh volume.
    fn recover_ok(&self) {
        let p0 = self.h().probes;
        self.arm(None, ROOMY_FX, ROOMY_FX, FUNDED);
        assert!(self.t().recover(), "probe at F ≥ H with passing preflight");
        let h = self.h();
        assert!(
            !h.impaired && h.probes == p0 + 1,
            "exactly one successful probe"
        );
        assert!(self.t().flush(), "healthy after recovery");
    }

    fn file(&self, s: &Segment) -> PathBuf {
        [
            self.dir.join(&s.path),
            self.dir.join("observations").join(&s.path),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .expect("segment file")
    }
}

fn open_seg<'a>(segs: &'a [Segment], boot: &str) -> &'a Segment {
    segs.iter()
        .filter(|s| !s.sealed && s.boot == boot)
        .max_by_key(|s| s.seq)
        .expect("an open segment in this boot")
}

/// Proven gap reports: decoded gap frames or sealed footers with positive loss.
fn proven_gaps(dir: &Path) -> usize {
    let frames = entries(dir).expect("entries");
    frames
        .iter()
        .filter(|v| v["stage"] == "gap" || v["operation"] == "gap")
        .count()
        + catalog(dir)
            .expect("catalog")
            .iter()
            .filter(|s| s.sealed && s.lost > 0)
            .count()
}

/// Unconfirmed tails (`UNKNOWN`, never a proven loss count).
fn unconfirmed_gaps(dir: &Path) -> usize {
    catalog(dir)
        .expect("catalog")
        .iter()
        .filter(|s| !s.sealed && s.gap)
        .count()
}

/// Earlier segments survive unchanged, tracked by `(boot, seq)` across
/// `.open.trace` -> `.sealed.trace` atomic publish renames.
fn preserved(before: &[Segment], after: &[Segment], strict: bool) {
    for b in before.iter().filter(|b| strict || b.sealed) {
        let a = after
            .iter()
            .find(|a| a.boot == b.boot && a.seq == b.seq)
            .unwrap_or_else(|| panic!("segment ({}, seq {}) vanished", b.boot, b.seq));
        assert_eq!(
            (&a.digest, a.bytes, a.trusted, a.sealed, a.frames),
            (&b.digest, b.bytes, b.trusted, b.sealed, b.frames),
            "segment ({}, seq {}) was rewritten",
            b.boot,
            b.seq
        );
    }
}

// ------------------------------------------------------------- c05 and c33

const ALLOW: (bool, Option<bool>, Option<bool>) = (true, Some(true), Some(true));
const NO_SPACE: (bool, Option<bool>, Option<bool>) = (false, Some(true), Some(false));
const NO_BUDGET: (bool, Option<bool>, Option<bool>) = (false, Some(false), None);
const NO_SAMPLE: (bool, Option<bool>, Option<bool>) = (false, None, None);

/// `budget`: Some(k) is W + k from calibration; None is funded.
/// `want`: (allowed, budget_ok, space_ok), unevaluated stays None.
struct Spec {
    once: Fx,
    budget: Option<i64>,
    want: (bool, Option<bool>, Option<bool>),
}

fn c05(name: &'static str, ev: &mut Ev) {
    let variants = &[
        "above_l",
        "equal_l",
        "below_l",
        "budget_short",
        "sample_failed",
    ];
    let (tok, profile) = parse(
        name,
        "fx_32_free_space_c05_",
        &[POINTS, variants, &["preflight"]],
    );
    let spec = match tok[1] {
        "above_l" => Spec {
            once: at(Free::Rel(1)),
            budget: Some(0),
            want: ALLOW,
        },
        "equal_l" => Spec {
            once: at(Free::Rel(0)),
            budget: Some(0),
            want: NO_SPACE,
        },
        "below_l" => Spec {
            once: at(Free::Rel(-1)),
            budget: Some(0),
            want: NO_SPACE,
        },
        "budget_short" => Spec {
            once: at(Free::Rel(1)),
            budget: Some(-1),
            want: NO_BUDGET,
        },
        _ => Spec {
            once: Fx {
                fail_sample: true,
                ..ROOMY_FX
            },
            budget: Some(0),
            want: NO_SAMPLE,
        },
    };
    media(ev, point(tok[0]), profile, spec);
}

fn c33(name: &'static str, ev: &mut Ev) {
    let variants = &[
        "budget_plus_one",
        "budget_exact",
        "budget_short_equal_l",
        "budget_short_below_l",
        "rounding",
        "sample_unavailable",
        "race_after_check",
    ];
    let (tok, profile) = parse(
        name,
        "fx_33_budget_race_c33_preflight_",
        &[variants, POINTS],
    );
    let spec = match tok[0] {
        "budget_plus_one" => Spec {
            once: at(Free::Rel(1)),
            budget: Some(1),
            want: ALLOW,
        },
        "budget_exact" => Spec {
            once: at(Free::Rel(1)),
            budget: Some(0),
            want: ALLOW,
        },
        "budget_short_equal_l" => Spec {
            once: at(Free::Rel(0)),
            budget: Some(-1),
            want: NO_BUDGET,
        },
        "budget_short_below_l" => Spec {
            once: at(Free::Rel(-1)),
            budget: Some(-1),
            want: NO_BUDGET,
        },
        "rounding" => Spec {
            once: at(Free::Round),
            budget: None,
            want: NO_SPACE,
        },
        "sample_unavailable" => Spec {
            once: Fx {
                fail_sample: true,
                ..ROOMY_FX
            },
            budget: None,
            want: NO_SAMPLE,
        },
        _ => Spec {
            once: Fx {
                free: Free::Rel(1),
                fail_io: true,
                fail_sample: false,
            },
            budget: None,
            want: ALLOW,
        },
    };
    media(ev, point(tok[1]), profile, spec);
}

/// One guard decision at one write point, checked three ways: the product's
/// pure preflight on the exact inputs the worker saw, the live writer's health
/// against the guard results of every call, and the physical effect at the
/// point. Then business commit, c06 recovery and a cold reopen.
fn media(ev: &mut Ev, point: Point, profile: Profile, spec: Spec) {
    // Calibrate on an identical fresh domain so `d` has no sequence/width drift.
    let cal = Dom::new(profile).calibrate(point);
    let mut d = Dom::new(profile);
    let receipts0 = d.business().receipts;
    let budget = spec.budget.map_or(FUNDED, |k| {
        cal.max(1).checked_add_signed(k).expect("budget")
    });
    let before = d.segs();
    let cur_seg = open_seg(&before, d.t().boot());
    let cur_id = (cur_seg.boot.clone(), cur_seg.seq);
    let hold = d.prep(point);
    let (h0, n0, g0) = (d.h(), d.segs().len(), proven_gaps(&d.dir));
    let from = d.arm(Some(point), spec.once, ROOMY_FX, budget);
    let fired = d.fire(point, hold);
    let (calls, hit) = d.calls(from);
    let h1 = d.h();
    ev.note(
        "health",
        json!({ "before": hj(&h0), "after": hj(&h1), "fired": fired }),
    );
    ev.note("calls", json!(calls.iter().map(cj).collect::<Vec<_>>()));

    let i = hit.unwrap_or_else(|| panic!("{point:?} guard never reached"));
    let c = calls[i];
    if spec.budget.is_some() {
        assert_eq!(
            c.bytes, cal,
            "{point:?} bytes drifted from calibration: budget exactness unverifiable"
        );
    }
    let (ind_allowed, ind_b, ind_s, ind_round) = match c.sample {
        None => (false, None, None, None),
        Some((free, block)) => match c.bytes.max(1).div_ceil(block).checked_mul(block) {
            None => (false, Some(false), None, None),
            Some(w) if w > budget => (false, Some(false), None, Some(w)),
            Some(w) => {
                let s_ok = free.checked_sub(w).is_some_and(|left| left > L);
                (s_ok, Some(true), Some(s_ok), Some(w))
            }
        },
    };
    assert_eq!(
        (ind_allowed, ind_b, ind_s),
        spec.want,
        "independent preflight oracle at {point:?}"
    );
    assert_eq!(
        ind_round,
        alloc(&c),
        "independent rounded allocation at {point:?}"
    );
    let chk = preflight(c.sample, c.bytes, lim(budget));
    ev.note(
        "fx07",
        json!({ "point": format!("{point:?}"), "bytes": c.bytes, "budget": budget, "low": L,
                "K": c.sample.is_some(), "B": chk.budget_ok, "S": chk.space_ok,
                "rounded": chk.rounded, "allowed": chk.allowed, "fail_io": c.fail_io }),
    );
    assert_eq!(
        (chk.allowed, chk.budget_ok, chk.space_ok),
        (ind_allowed, ind_b, ind_s),
        "preflight at {point:?}"
    );
    assert_eq!(chk.rounded, ind_round, "rounded allocation at {point:?}");
    let denied = !spec.want.0 || c.fail_io;
    let bad = calls
        .iter()
        .position(|k| k.fail_io || !preflight(k.sample, k.bytes, lim(budget)).allowed);
    let order_ok = if denied {
        bad == Some(i)
    } else {
        bad.is_none_or(|b| b > i)
    };
    assert!(order_ok, "first refused guard {bad:?}, target {i}");
    assert_eq!(
        h1.impaired,
        bad.is_some(),
        "live health follows the guard results"
    );
    assert_eq!(
        fired,
        bad.is_none(),
        "writer reports success iff every guarded write ran"
    );
    match point {
        Point::Open if !c.fail_io => {
            assert_eq!(
                d.segs().len(),
                n0 + usize::from(!denied),
                "segment created iff Open allowed"
            )
        }
        Point::Append if denied => assert!(
            h1.written == h0.written && h1.dropped > h0.dropped,
            "frame lost"
        ),
        Point::Append => assert!(h1.written > h0.written, "frame written"),
        Point::Gap => assert_eq!(
            proven_gaps(&d.dir) > g0,
            !denied,
            "gap report written iff allowed"
        ),
        Point::Seal | Point::DirSync => {
            assert_eq!(
                h1.sealed,
                h0.sealed + u64::from(bad.is_none()),
                "seal advertised only after both syncs"
            )
        }
        _ => {}
    }
    if denied {
        assert!(
            h1.first.is_some() && h1.alerts > h0.alerts,
            "first error and independent alert"
        );
    }

    d.arm(None, ROOMY_FX, ROOMY_FX, FUNDED);
    let r = d.append("k-min");
    if h1.impaired {
        d.recover_ok();
    }
    d.close();
    let after = catalog(&d.dir).expect("catalog after close");
    preserved(&before, &after, false);
    match point {
        Point::Seal if denied => {
            let failed = after
                .iter()
                .find(|s| s.boot == cur_id.0 && s.seq == cur_id.1)
                .expect("failed segment kept");
            assert!(!failed.sealed, "a failed seal is never completed later");
        }
        Point::DirSync => {}
        _ if denied || point == Point::Gap => {
            assert!(
                proven_gaps(&d.dir) > g0 || unconfirmed_gaps(&d.dir) > 0,
                "loss shown as a gap or unconfirmed tail"
            );
        }
        _ => {}
    }
    d.reopen();
    assert_eq!(
        d.p().receipt("k-min"),
        Ok(Some(r)),
        "original key after reopen"
    );
    assert_eq!(d.business().receipts, receipts0 + 1, "exactly one receipt");
}

// --------------------------------------------------------------------- c06

fn c06(name: &'static str, ev: &mut Ev) {
    let variants = &[
        "at_h",
        "below_h",
        "above_h",
        "failed_guard_at_h",
        "failed_guard_below_h",
        "failed_guard_above_h",
        "probe_error_at_h",
        "probe_error_above_h",
    ];
    let (tok, profile) = parse(name, "fx_33_budget_race_c06_probe_", &[variants, &["none"]]);
    let v = tok[0];
    let free = match v {
        _ if v.ends_with("below_h") => H - 1,
        _ if v.ends_with("above_h") => H + 1,
        _ => H,
    };
    let funded = !v.starts_with("failed_guard");
    let error = v.starts_with("probe_error");
    let eligible = free >= H && funded;

    let mut d = Dom::new(profile);
    d.impair();
    let r1 = d.append("k-impaired");
    let (before, h0) = (d.segs(), d.h());
    let failing = Fx {
        free: Free::Abs(free),
        fail_io: true,
        fail_sample: false,
    };
    // "Refuse preflight by budget alone": a zero budget funds no write.
    let budget = if funded { FUNDED } else { 0 };
    let from = d.arm(
        error.then_some(Point::Open),
        failing,
        at(Free::Abs(free)),
        budget,
    );
    let ok = d.t().recover();
    let (calls, hit) = d.calls(from);
    let (h1, after) = (d.h(), d.segs());
    ev.note(
        "probe",
        json!({ "free": free, "H": H, "budget": budget, "ok": ok,
        "before": hj(&h0), "after": hj(&h1), "calls": calls.iter().map(cj).collect::<Vec<_>>() }),
    );
    preserved(&before, &after, true);
    if eligible && !error {
        assert!(
            ok && !h1.impaired && h1.probes == h0.probes + 1,
            "one successful probe"
        );
        let fresh: Vec<&Segment> = after
            .iter()
            .filter(|s| !before.iter().any(|b| b.boot == s.boot && b.seq == s.seq))
            .collect();
        let last = before.iter().map(|s| s.seq).max().unwrap_or(0);
        assert!(
            fresh.len() == 1 && fresh[0].seq > last && fresh[0].boot == d.t().boot(),
            "exactly one fresh volume with a new ordinal"
        );
        assert!(d.t().flush());
    } else if eligible {
        assert!(
            !ok && h1.impaired && h1.probes == h0.probes + 1,
            "probe ran and failed"
        );
        assert!(hit.is_some(), "the probe actually attempted its open");
        d.arm(None, ROOMY_FX, ROOMY_FX, FUNDED);
        assert!(!d.t().recover(), "back off: no immediate retry");
        let h2 = d.h();
        assert!(
            h2.impaired && h2.probes == h1.probes,
            "no probe during back-off"
        );
    } else {
        assert!(
            !ok && h1.impaired && h1.probes == h0.probes,
            "no probe below H or after a refused preflight"
        );
        assert_eq!(after.len(), before.len(), "no volume opened");
    }
    let r2 = d.append("k-after-probe");
    d.close();
    d.reopen();
    assert_eq!(
        d.p().receipt("k-impaired"),
        Ok(Some(r1)),
        "business independent of the probe"
    );
    assert_eq!(
        d.p().receipt("k-after-probe"),
        Ok(Some(r2)),
        "business independent of the probe"
    );
}

// --------------------------------------------------------------------- c32

fn c32(name: &'static str, ev: &mut Ev) {
    let variants = &[
        "available",
        "queue_full",
        "slow_reader",
        "unwritable",
        "gap_report_failed",
    ];
    let (tok, profile) = parse(
        name,
        "fx_13_sink_failure_c32_enqueue_",
        &[variants, &["none"]],
    );
    let mut d = Dom::new(profile);
    let (h0, g0, receipts0) = (d.h(), proven_gaps(&d.dir), d.business().receipts);
    let mut keys = Vec::new();
    match tok[0] {
        "available" => {
            keys.push(("k-available", d.append("k-available")));
            assert!(d.t().flush());
            let h = d.h();
            assert!(
                h.written > h0.written && h.dropped == h0.dropped && !h.impaired,
                "queued and recorded"
            );
            let frames = entries(&d.dir).expect("entries");
            assert!(
                frames.iter().any(|v| v["operation"] == "append"),
                "append observation recorded"
            );
        }
        "queue_full" => {
            let hold = d.hold();
            let full = d.saturate();
            keys.push(("k-full", d.append("k-full")));
            let h = d.h();
            ev.note("saturated", hj(&h));
            assert!(
                h.dropped > full,
                "the business append's observation was dropped, not awaited"
            );
            assert!(d.release(hold), "writer healthy once the backlog drains");
            assert!(!d.h().impaired, "saturation alone is not media failure");
            assert!(
                proven_gaps(&d.dir) > g0,
                "post-allocation loss shown as a gap"
            );
        }
        "slow_reader" => {
            let segs = d.segs();
            let mut file = File::open(d.file(open_seg(&segs, d.t().boot()))).expect("open segment");
            let mut head = [0u8; 8];
            file.read_exact(&mut head).expect("reader started");
            let who = d.p().binding().expect("binding").principal;
            let view = match profile {
                Profile::Normal => {
                    let g = d.t().grant(&who, "s-obs", "main", Capability::Observe);
                    assert!(g.is_err(), "normal profile issues no observer grant");
                    None
                }
                Profile::Fixture => {
                    let g = d
                        .t()
                        .grant(&who, "s-obs", "main", Capability::Observe)
                        .expect("observer grant");
                    let first = d.store().evidence(&g, "", None, 1).expect("first page");
                    Some((g, first))
                }
            };
            for k in ["k-slow-1", "k-slow-2", "k-slow-3"] {
                keys.push((k, d.append(k)));
            }
            assert!(d.t().flush());
            let h = d.h();
            assert!(
                h.written > h0.written && h.dropped == h0.dropped && !h.impaired,
                "paused readers cost nothing"
            );
            let mut rest = Vec::new();
            file.read_to_end(&mut rest).expect("reader finishes");
            if let Some((g, first)) = view {
                let mut pages = vec![first];
                while let Some(next) = pages
                    .last()
                    .filter(|p| !p.done)
                    .and_then(|p| p.next.clone())
                {
                    assert!(pages.len() < 100_000, "view makes progress");
                    pages.push(
                        d.store()
                            .evidence(&g, "", Some(&next), 1)
                            .expect("continue view"),
                    );
                }
                assert!(
                    pages.last().is_some_and(|p| p.done) && verify_pages(&pages),
                    "slow view verifies"
                );
            }
        }
        v => {
            let segs = d.segs();
            let cur_seg = open_seg(&segs, d.t().boot());
            let cur_id = (cur_seg.boot.clone(), cur_seg.seq);
            d.arm(
                None,
                ROOMY_FX,
                Fx {
                    fail_io: true,
                    ..ROOMY_FX
                },
                FUNDED,
            );
            let _ = d.t().pad(PAD);
            assert!(!d.t().flush(), "media write denied");
            let h1 = d.h();
            assert!(
                h1.impaired && h1.first.is_some() && h1.alerts > h0.alerts,
                "impaired, alerted"
            );
            keys.push(("k-unwritable", d.append("k-unwritable")));
            assert!(
                d.h().dropped > h1.dropped,
                "observations dropped while business advances"
            );
            assert_eq!(
                proven_gaps(&d.dir),
                g0,
                "no proven gap before a report is written"
            );
            if v == "unwritable" {
                d.recover_ok();
                assert!(
                    proven_gaps(&d.dir) > g0,
                    "loss shown as a gap after recovery"
                );
            } else {
                let p0 = d.h().probes;
                let from = d.arm(
                    Some(Point::Gap),
                    Fx {
                        fail_io: true,
                        ..ROOMY_FX
                    },
                    ROOMY_FX,
                    FUNDED,
                );
                assert!(
                    !d.t().recover(),
                    "failed gap report keeps the writer impaired"
                );
                assert!(
                    d.calls(from).1.is_some(),
                    "gap report attempted during recovery"
                );
                let h2 = d.h();
                assert!(h2.impaired && h2.probes == p0 + 1, "one probe, impaired");
                d.close();
                assert_eq!(
                    proven_gaps(&d.dir),
                    g0,
                    "unprovable loss stays UNKNOWN, never a fabricated proven gap"
                );
                assert!(
                    unconfirmed_gaps(&d.dir) > 0,
                    "unconfirmed tail must mark UNKNOWN gap"
                );
                let failed = catalog(&d.dir).expect("catalog");
                let failed = failed
                    .iter()
                    .find(|s| s.boot == cur_id.0 && s.seq == cur_id.1)
                    .expect("segment kept");
                assert!(
                    !failed.sealed && failed.gap,
                    "unconfirmed tail, no repair writes"
                );
                d.reopen();
                assert!(
                    d.t().flush() && !d.h().impaired,
                    "fresh boot writes a continuous range"
                );
            }
        }
    }
    keys.push(("k-next", d.append("k-next")));
    d.close();
    d.reopen();
    let n = keys.len() as u64;
    for (k, r) in keys {
        assert_eq!(d.p().receipt(k), Ok(Some(r)), "receipt {k} after reopen");
    }
    assert_eq!(d.business().receipts, receipts0 + n, "one receipt per key");
}

// --------------------------------------------------------------------- c36

fn c36(name: &'static str, ev: &mut Ev) {
    let (tok, profile) = parse(
        name,
        "fx_29_correlated_loss_c36_alert_",
        &[&["first", "repeated", "after_interval"], &["none"]],
    );
    let mut d = Dom::new(profile);
    let a0 = d.h().alerts;
    let h1 = d.impair();
    assert_eq!(h1.alerts, a0 + 1, "first failure emits one alert");
    for _ in 0..3 {
        let _ = d.t().mark();
    }
    let h = d.h();
    assert!(
        h.impaired && h.bytes == h1.bytes && h.dropped > h1.dropped,
        "status accessible, no recursive disk writes"
    );
    ev.note("first", hj(&h));
    if tok[0] != "first" {
        d.recover_ok();
        let h2 = d.impair();
        ev.note("repeated", hj(&h2));
        assert_eq!(h2.alerts, a0 + 1, "repeat in the same window suppressed");
        if tok[0] == "after_interval" {
            assert!(
                d.t().alert_interval(Duration::from_millis(25)),
                "set short alert interval"
            );
            d.recover_ok();
            std::thread::sleep(Duration::from_millis(40));
            let h3 = d.impair();
            ev.note("after_interval", hj(&h3));
            assert_eq!(h3.alerts, a0 + 2, "reported again after the window");
        }
    }
    d.recover_ok();
    let r = d.append("k-alert");
    assert!(
        d.t().flush() && !d.h().impaired,
        "writes and status work after repair"
    );
    d.close();
    d.reopen();
    assert_eq!(d.p().receipt("k-alert"), Ok(Some(r)));
}

// ------------------------------------------------- evidence system path

/// Revoked observers get no details; normal issues no observer grant at all.
fn observer(d: &Dom, ev: &mut Ev) {
    let t = d.t();
    let who = d.p().binding().expect("binding").principal;
    let g = t.grant(&who, "s-obs", "main", Capability::Observe);
    let Profile::Fixture = d.profile else {
        assert!(g.is_err(), "normal profile issues no observer grant");
        ev.note(
            "observer",
            json!({
                "profile": "normal",
                "grant_issued": false,
                "continuation_checked": false,
                "continuation_reason": "normal_no_grant",
            }),
        );
        return;
    };
    let g = g.expect("observer grant");
    let page = d
        .store()
        .evidence(&g, "append", None, 1)
        .expect("authorized page");
    assert!(
        !page.rows.is_empty() && page.rows.iter().all(|r| r.operation == "append"),
        "filtered rows"
    );
    let _ = t.retract(&g);
    assert!(
        d.store().evidence(&g, "append", None, 1).is_err(),
        "revoked observer: no new view"
    );
    let continuation_checked = if let Some(next) = page.next.as_deref() {
        assert!(
            d.store().evidence(&g, "append", Some(next), 1).is_err(),
            "revoked observer: no continuation"
        );
        true
    } else {
        false
    };
    ev.note(
        "observer",
        json!({
            "profile": "fixture",
            "grant_issued": true,
            "rows": page.rows.len(),
            "done": page.done,
            "has_next": page.next.is_some(),
            "continuation_checked": continuation_checked,
            "continuation_reason": if continuation_checked { "checked_revoked" } else { "no_next_cursor" },
        }),
    );
}

/// Clears `witness_preflight` on drop so an early panic cannot leave a parked
/// callback installed during `Drop for Trace`.
struct WitnessGuard<'a>(&'a Trace);

impl Drop for WitnessGuard<'_> {
    fn drop(&mut self) {
        self.0.witness_preflight(None);
    }
}

/// Calibrates `F - W = L` on the exact same real `fstatvfs` batch using
/// `Trace::witness_preflight` + `Trace::limits` without filling the disk.
fn impair_same_disk_append(d: &Dom, ev: &mut Ev, phase: &str) {
    d.t().control(None);
    assert!(
        d.t().mark() && d.t().flush(),
        "{phase}: open segment ready on real disk"
    );
    let (pre_tx, pre_rx) = mpsc::sync_channel::<PreflightWitness>(1);
    let (release_tx, release_rx) = mpsc::sync_channel::<()>(1);
    let (post_tx, post_rx) = mpsc::sync_channel::<PreflightWitness>(1);
    let release_rx = Mutex::new(release_rx);
    let armed = AtomicBool::new(true);
    let awaiting_post = AtomicBool::new(false);
    let timed_out = Arc::new(AtomicBool::new(false));
    let timed_out_cb = Arc::clone(&timed_out);
    let guard = WitnessGuard(d.t());
    d.t()
        .witness_preflight(Some(Arc::new(move |w: PreflightWitness| {
            if w.point == Point::Append && !w.probe {
                if w.check.is_none() && armed.swap(false, SeqCst) {
                    awaiting_post.store(true, SeqCst);
                    let _ = pre_tx.send(w);
                    if lock(&release_rx).recv_timeout(WATCHDOG).is_err() {
                        timed_out_cb.store(true, SeqCst);
                    }
                } else if w.check.is_some() && awaiting_post.swap(false, SeqCst) {
                    let _ = post_tx.send(w);
                }
            }
        })));
    let _ = d.t().pad(PAD);
    let pre = pre_rx
        .recv_timeout(WATCHDOG)
        .unwrap_or_else(|_| panic!("{phase}: Append pre-witness never arrived"));
    assert!(
        pre.real && pre.point == Point::Append && !pre.probe,
        "{phase}: pre-witness must be real non-probe Append: {pre:?}"
    );
    let (free, block) = pre
        .sample
        .unwrap_or_else(|| panic!("{phase}: real fstatvfs sample missing: {pre:?}"));
    assert!(block > 0, "{phase}: invalid filesystem block size");
    let w = pre
        .bytes
        .max(1)
        .div_ceil(block)
        .checked_mul(block)
        .expect("rounded W");
    let margin = 16u64.checked_mul(block).expect("margin");
    assert!(
        free > w.saturating_add(margin),
        "{phase}: host disk free={free} too small for safe calibration w={w}"
    );
    let low_limits = Limits {
        low: free.checked_sub(w).expect("F - W"),
        high: free.checked_add(margin).expect("H > F"),
        budget: FUNDED,
    };
    assert!(
        d.t().limits(low_limits),
        "{phase}: apply calibrated real same-disk limits"
    );
    // Release worker BEFORE flush() to avoid deadlock.
    let _ = release_tx.send(());
    let post = post_rx
        .recv_timeout(WATCHDOG)
        .unwrap_or_else(|_| panic!("{phase}: Append post-witness never arrived"));
    drop(guard);
    assert!(
        !timed_out.load(SeqCst),
        "{phase}: preflight witness worker timed out"
    );
    assert!(
        post.real && post.point == pre.point && !post.probe,
        "{phase}: post-witness mismatch: {post:?}"
    );
    assert_eq!(
        (post.bytes, post.sample),
        (pre.bytes, pre.sample),
        "{phase}: post-witness must match exact same batch sample"
    );
    assert_eq!(
        (post.limits.low, post.limits.high, post.limits.budget),
        (low_limits.low, low_limits.high, low_limits.budget),
        "{phase}: worker did not observe updated limits on the same batch"
    );
    let chk = post.check.expect("post-witness check");
    assert_eq!(
        (chk.allowed, chk.rounded, chk.budget_ok, chk.space_ok),
        (false, Some(w), Some(true), Some(false)),
        "{phase}: exact F - W = L must fail space check only"
    );
    assert!(
        !d.t().flush() && d.h().impaired,
        "{phase}: observation must be impaired at real same-disk F - W = L"
    );
    ev.note(
        "same_disk",
        json!({
            "phase": phase,
            "point": format!("{:?}", post.point),
            "real": post.real,
            "bytes": post.bytes,
            "free": free,
            "block": block,
            "w": w,
            "original_limits": { "low": pre.limits.low, "high": pre.limits.high, "budget": pre.limits.budget },
            "applied_limits": { "low": post.limits.low, "high": post.limits.high, "budget": post.limits.budget },
            "check": { "allowed": chk.allowed, "rounded": chk.rounded, "budget_ok": chk.budget_ok, "space_ok": chk.space_ok },
        }),
    );
}

/// Runs `Trace::recover()` on real same-disk `fstatvfs` and verifies the
/// witnessed probe decision against `F` and `H`.
fn witness_real_probe(d: &Dom, ev: &mut Ev, phase: &str, expect_ok: bool) -> bool {
    let seen = Arc::new(Mutex::new(Vec::<PreflightWitness>::new()));
    let seen_cb = Arc::clone(&seen);
    let guard = WitnessGuard(d.t());
    d.t()
        .witness_preflight(Some(Arc::new(move |w: PreflightWitness| {
            if w.probe && w.check.is_some() {
                lock(&seen_cb).push(w);
            }
        })));
    let ok = d.t().recover();
    drop(guard);
    let probes = lock(&seen).clone();
    assert_eq!(
        ok, expect_ok,
        "{phase}: real same-disk probe outcome mismatch; probes={probes:?}"
    );
    assert!(
        !probes.is_empty(),
        "{phase}: recovery probe was never witnessed"
    );
    for w in &probes {
        assert!(
            w.real && w.probe,
            "{phase}: probe witness must use real fstatvfs: {w:?}"
        );
        let (free, _block) = w.sample.expect("real probe sample");
        let chk = w.check.expect("probe check");
        if expect_ok {
            assert!(
                free >= w.limits.high && chk.allowed,
                "{phase}: accepted probe must satisfy F >= H and allowed: {w:?}"
            );
        } else {
            assert!(
                free < w.limits.high,
                "{phase}: refused probe expected F < H: {w:?}"
            );
        }
    }
    let last = probes.last().unwrap();
    let chk = last.check.unwrap();
    ev.note(
        "same_disk_probe",
        json!({
            "phase": phase,
            "ok": ok,
            "point": format!("{:?}", last.point),
            "real": last.real,
            "bytes": last.bytes,
            "sample": last.sample,
            "limits": { "low": last.limits.low, "high": last.limits.high, "budget": last.limits.budget },
            "check": { "allowed": chk.allowed, "rounded": chk.rounded, "budget_ok": chk.budget_ok, "space_ok": chk.space_ok },
        }),
    );
    ok
}

/// Calibrates `H = F + 1` on the exact same real `fstatvfs` probe batch via
/// `Trace::witness_preflight` + the owned `Trace::limit_control` while keeping
/// `Trace::recover` on the owning caller thread, and verifies that all other
/// preflight checks pass while `F < H` strictly refuses the probe.
fn witness_real_probe_below_h(d: &Dom, ev: &mut Ev, phase: &str) -> bool {
    const PROBE_WAIT: Duration = Duration::from_secs(5);
    let probes0 = d.h().probes;
    assert!(
        d.h().impaired,
        "{phase}: writer must be impaired before probe"
    );
    assert!(
        d.h().next_probe.is_none(),
        "{phase}: no probe backoff before below_H check"
    );

    let set_limits = d.t().limit_control();
    let (pre_tx, pre_rx) = mpsc::sync_channel::<PreflightWitness>(1);
    let (release_tx, release_rx) = mpsc::sync_channel::<()>(1);
    let (post_tx, post_rx) = mpsc::sync_channel::<PreflightWitness>(1);
    let release_rx = Mutex::new(release_rx);
    let armed = AtomicBool::new(true);
    let awaiting_post = AtomicBool::new(false);
    let timed_out = Arc::new(AtomicBool::new(false));
    let timed_out_cb = Arc::clone(&timed_out);
    let guard = WitnessGuard(d.t());
    d.t()
        .witness_preflight(Some(Arc::new(move |w: PreflightWitness| {
            if w.probe {
                if w.check.is_none() && armed.swap(false, SeqCst) {
                    awaiting_post.store(true, SeqCst);
                    let _ = pre_tx.send(w);
                    if lock(&release_rx).recv_timeout(PROBE_WAIT).is_err() {
                        timed_out_cb.store(true, SeqCst);
                    }
                } else if w.check.is_some() && awaiting_post.swap(false, SeqCst) {
                    let _ = post_tx.send(w);
                }
            }
        })));

    let (pre, below_h_limits, post, ok) = std::thread::scope(|s| {
        let calibrator = s.spawn(move || {
            let release_tx = release_tx;
            let pre = pre_rx
                .recv_timeout(PROBE_WAIT)
                .unwrap_or_else(|_| panic!("{phase}: probe pre-witness never arrived"));
            assert!(
                pre.real && pre.probe,
                "{phase}: pre-witness must be real probe: {pre:?}"
            );
            let (free, block) = pre
                .sample
                .unwrap_or_else(|| panic!("{phase}: real probe fstatvfs sample missing: {pre:?}"));
            assert!(block > 0, "{phase}: invalid filesystem block size");
            let w = pre
                .bytes
                .max(1)
                .div_ceil(block)
                .checked_mul(block)
                .expect("rounded W");
            assert!(
                free.checked_sub(w).is_some_and(|left| left > L),
                "{phase}: host disk free={free} too small for L={L} and w={w}"
            );
            assert!(
                w <= FUNDED,
                "{phase}: rounded w={w} exceeds budget={FUNDED}"
            );
            let high = free.checked_add(1).expect("H > F");
            assert!(L < high, "{phase}: L={L} must be below H={high}");
            let below_h_limits = Limits {
                low: L,
                high,
                budget: FUNDED,
            };
            assert!(
                set_limits(below_h_limits),
                "{phase}: apply calibrated same-batch below_H limits"
            );
            // Release worker BEFORE waiting on post-witness to avoid deadlock.
            let _ = release_tx.send(());
            drop(release_tx);
            let post = post_rx
                .recv_timeout(PROBE_WAIT)
                .unwrap_or_else(|_| panic!("{phase}: probe post-witness never arrived"));
            (pre, below_h_limits, post)
        });
        // Keep Trace::recover on its original caller thread.
        let ok = d.t().recover();
        let (pre, below_h_limits, post) = calibrator.join().unwrap_or_else(|e| resume_unwind(e));
        (pre, below_h_limits, post, ok)
    });
    drop(guard);

    assert!(
        !timed_out.load(SeqCst),
        "{phase}: probe preflight witness worker timed out"
    );
    assert!(
        post.real && post.probe && post.point == pre.point,
        "{phase}: probe post-witness mismatch: {post:?}"
    );
    assert_eq!(
        (post.bytes, post.sample),
        (pre.bytes, pre.sample),
        "{phase}: probe post-witness must match exact same batch sample"
    );
    assert_eq!(
        (post.limits.low, post.limits.high, post.limits.budget),
        (
            below_h_limits.low,
            below_h_limits.high,
            below_h_limits.budget
        ),
        "{phase}: worker did not observe updated below_H limits on the same batch"
    );
    let (free, block) = post.sample.expect("real probe sample");
    let w = pre
        .bytes
        .max(1)
        .div_ceil(block)
        .checked_mul(block)
        .expect("rounded W");
    let chk = post.check.expect("probe post-witness check");
    assert_eq!(
        (chk.allowed, chk.rounded, chk.budget_ok, chk.space_ok),
        (true, Some(w), Some(true), Some(true)),
        "{phase}: all non-H preflight conditions must pass while F < H: {post:?}"
    );
    assert!(
        free < post.limits.high,
        "{phase}: refused probe expected F < H: {post:?}"
    );
    assert!(
        !ok,
        "{phase}: real same-disk probe outcome mismatch; post={post:?}"
    );
    let h = d.h();
    assert!(
        h.impaired && h.probes == probes0 && h.next_probe.is_none(),
        "{phase}: refused F < H probe must stay impaired without consuming a probe attempt or starting backoff"
    );
    ev.note(
        "same_disk_probe",
        json!({
            "phase": phase,
            "ok": ok,
            "point": format!("{:?}", post.point),
            "real": post.real,
            "bytes": post.bytes,
            "sample": post.sample,
            "free": free,
            "block": block,
            "w": w,
            "original_limits": { "low": pre.limits.low, "high": pre.limits.high, "budget": pre.limits.budget },
            "applied_limits": { "low": post.limits.low, "high": post.limits.high, "budget": post.limits.budget },
            "limits": { "low": post.limits.low, "high": post.limits.high, "budget": post.limits.budget },
            "check": { "allowed": chk.allowed, "rounded": chk.rounded, "budget_ok": chk.budget_ok, "space_ok": chk.space_ok },
            "probes_before": probes0,
            "probes_after": h.probes,
        }),
    );
    ok
}

/// F − W = L on the shared disk (calibrated on the exact same real `fstatvfs`
/// batch via `Trace::witness_preflight`), then authoritative write loss
/// overlaid, then both faults cleared in order.
fn evidence(name: &'static str, ev: &mut Ev) {
    let (tok, profile) = parse(name, "evidence_", &[&["logs_first", "business_first"]]);
    let logs_first = tok[0] == "logs_first";
    let mut d = Dom::new(profile);
    let e = Dom::new(profile);
    assert_ne!(e.dir, d.dir, "healthy domain e must be distinct from d");
    let r0 = d.append("e0");
    assert!(d.t().flush(), "healthy control");
    let (before, g0) = (d.segs(), proven_gaps(&d.dir));
    let real_ok = Limits {
        low: L,
        high: H,
        budget: FUNDED,
    };
    impair_same_disk_append(&d, ev, "initial");
    let h1 = d.h();
    assert!(h1.impaired && h1.alerts > 0, "independent alert");
    let r1 = d.append("e1");
    let p = d.p();
    probe::fail_next("db_write_failed");
    assert_eq!(
        p.append("e2", MIN, None),
        Err(Error::Storage),
        "authoritative write failure"
    );
    assert_eq!(
        p.append("e3", MIN, None),
        Err(Error::Stopped),
        "writes stop immediately"
    );
    assert_eq!(
        d.store().authenticate(&d.creds.p).err(),
        Some(Error::Stopped),
        "new auth also Stopped"
    );
    assert!(d.h().impaired, "independent status accessible");
    ev.note("fx08", json!({ "order": tok[0], "first_error": "Storage", "next": "Stopped", "health": hj(&d.h()) }));
    // While d is stopped and before reopen, write and read on distinct healthy domain e.
    let e_body = "independent-healthy-e";
    let ep = e.p();
    let er = ep
        .append("e-while-d-stopped", e_body, None)
        .expect("independent healthy domain e append while d is stopped");
    assert_eq!(
        ep.receipt("e-while-d-stopped"),
        Ok(Some(er.clone())),
        "e receipt while d is stopped"
    );
    let e_page = ep
        .read(&er.source_id, 0, e_body.len() + 16)
        .expect("e read while d is stopped");
    assert_eq!(
        e_page.bytes,
        e_body.as_bytes(),
        "e body matches while d is stopped"
    );
    assert!(
        e_page.done && e_page.next.is_none(),
        "e body read completes"
    );
    drop(ep);
    ev.note(
        "independent_domain",
        json!({
            "order": tok[0],
            "d_stopped": true,
            "before_reopen": true,
            "distinct_dir": e.dir != d.dir,
            "e_key": "e-while-d-stopped",
            "e_tx_seq": er.tx_seq,
            "e_event_seq": er.event_seq,
            "e_read_len": e_page.bytes.len(),
            "e_body_matches": true,
        }),
    );
    if logs_first {
        assert!(d.t().limits(real_ok), "restore real limits");
        let p0 = d.h().probes;
        assert!(
            witness_real_probe(&d, ev, "logs_first_recover", true),
            "log recovery succeeds on real disk"
        );
        assert!(
            !d.h().impaired && d.h().probes == p0 + 1 && d.t().flush(),
            "log recovery clears impairment"
        );
        assert_eq!(
            p.append("e3", MIN, None),
            Err(Error::Stopped),
            "log recovery cannot clear Stopped"
        );
        assert_eq!(
            d.store().authenticate(&d.creds.p).err(),
            Some(Error::Stopped),
            "auth stays Stopped"
        );
        drop(p);
        d.close();
        d.reopen();
    } else {
        drop(p);
        d.close();
        d.reopen();
        impair_same_disk_append(&d, ev, "reopen");
    }
    let p = d.p();
    let r2 = match p.recover("e2", MIN, None) {
        Ok(Recovery::Reentered(r)) => r,
        other => panic!("e2 must be proven absent by original key, then reentered once: {other:?}"),
    };
    ev.note(
        "fx09",
        json!({ "key": "e2", "chain": ["Storage", "reopen", "absent", "reentered"] }),
    );
    assert_eq!(p.receipt("e0"), Ok(Some(r0.clone())));
    assert_eq!(p.receipt("e1"), Ok(Some(r1.clone())));
    let r4 = p
        .append("e4", MIN, None)
        .expect("next valid request commits");
    drop(p);
    if !logs_first {
        assert!(
            d.h().impaired,
            "business recovery does not clear log impairment"
        );
        assert!(
            !witness_real_probe_below_h(&d, ev, "business_first_below_h") && d.h().impaired,
            "probe refused while still below H"
        );
        assert!(d.t().limits(real_ok), "restore real limits");
        let p0 = d.h().probes;
        assert!(
            witness_real_probe(&d, ev, "business_first_recover", true),
            "recover on real disk"
        );
        assert!(
            !d.h().impaired && d.h().probes == p0 + 1 && d.t().flush(),
            "recovered on real disk"
        );
    }
    let e5_body = "evidence-after-recovery-body";
    let r5 = d
        .p()
        .append("e5", e5_body, None)
        .unwrap_or_else(|e| panic!("business append e5: {e:?}"));
    assert!(
        d.t().flush() && !d.h().impaired,
        "fresh continuous log range"
    );
    observer(&d, ev);
    d.close();
    let after = catalog(&d.dir).expect("catalog");
    preserved(&before, &after, false);
    assert!(proven_gaps(&d.dir) > g0, "observation loss kept as a gap");
    d.reopen();
    for (k, r) in [
        ("e0", r0),
        ("e1", r1),
        ("e2", r2),
        ("e4", r4),
        ("e5", r5.clone()),
    ] {
        assert_eq!(d.p().receipt(k), Ok(Some(r)), "receipt {k} after reopen");
    }
    let e5_page = d
        .p()
        .read(&r5.source_id, 0, e5_body.len() + 16)
        .expect("read e5 body after reopen");
    assert_eq!(
        e5_page.bytes,
        e5_body.as_bytes(),
        "e5 actual body bytes after reopen"
    );
    assert!(
        e5_page.done && e5_page.next.is_none(),
        "e5 body read completes"
    );
    ev.note(
        "post_recovery_read",
        json!({
            "key": "e5",
            "tx_seq": r5.tx_seq,
            "event_seq": r5.event_seq,
            "bytes_len": e5_page.bytes.len(),
            "body_matches": true,
            "after_reopen": true,
        }),
    );
    assert_eq!(
        d.p().receipt("e3"),
        Ok(None),
        "the stopped attempt left no effect"
    );
}

// ------------------------------------------------------------------- rows

macro_rules! rows {
    ($runner:ident: $($name:ident)*) => {$(
        #[test]
        fn $name() {
            run(stringify!($name), |ev| $runner(stringify!($name), ev))
        }
    )*};
}

rows!(evidence:
    evidence_logs_first_c_normal_wp04
    evidence_business_first_c_normal_wp04
    evidence_logs_first_c_fixture_wp04
    evidence_business_first_c_fixture_wp04
);

rows!(c05:
    fx_32_free_space_c05_open_above_l_preflight_c_normal_wp04
    fx_32_free_space_c05_open_equal_l_preflight_c_normal_wp04
    fx_32_free_space_c05_open_below_l_preflight_c_normal_wp04
    fx_32_free_space_c05_open_budget_short_preflight_c_normal_wp04
    fx_32_free_space_c05_open_sample_failed_preflight_c_normal_wp04
    fx_32_free_space_c05_append_above_l_preflight_c_normal_wp04
    fx_32_free_space_c05_append_equal_l_preflight_c_normal_wp04
    fx_32_free_space_c05_append_below_l_preflight_c_normal_wp04
    fx_32_free_space_c05_append_budget_short_preflight_c_normal_wp04
    fx_32_free_space_c05_append_sample_failed_preflight_c_normal_wp04
    fx_32_free_space_c05_gap_above_l_preflight_c_normal_wp04
    fx_32_free_space_c05_gap_equal_l_preflight_c_normal_wp04
    fx_32_free_space_c05_gap_below_l_preflight_c_normal_wp04
    fx_32_free_space_c05_gap_budget_short_preflight_c_normal_wp04
    fx_32_free_space_c05_gap_sample_failed_preflight_c_normal_wp04
    fx_32_free_space_c05_seal_above_l_preflight_c_normal_wp04
    fx_32_free_space_c05_seal_equal_l_preflight_c_normal_wp04
    fx_32_free_space_c05_seal_below_l_preflight_c_normal_wp04
    fx_32_free_space_c05_seal_budget_short_preflight_c_normal_wp04
    fx_32_free_space_c05_seal_sample_failed_preflight_c_normal_wp04
    fx_32_free_space_c05_dir_sync_above_l_preflight_c_normal_wp04
    fx_32_free_space_c05_dir_sync_equal_l_preflight_c_normal_wp04
    fx_32_free_space_c05_dir_sync_below_l_preflight_c_normal_wp04
    fx_32_free_space_c05_dir_sync_budget_short_preflight_c_normal_wp04
    fx_32_free_space_c05_dir_sync_sample_failed_preflight_c_normal_wp04
    fx_32_free_space_c05_open_above_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_open_equal_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_open_below_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_open_budget_short_preflight_c_fixture_wp04
    fx_32_free_space_c05_open_sample_failed_preflight_c_fixture_wp04
    fx_32_free_space_c05_append_above_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_append_equal_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_append_below_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_append_budget_short_preflight_c_fixture_wp04
    fx_32_free_space_c05_append_sample_failed_preflight_c_fixture_wp04
    fx_32_free_space_c05_gap_above_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_gap_equal_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_gap_below_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_gap_budget_short_preflight_c_fixture_wp04
    fx_32_free_space_c05_gap_sample_failed_preflight_c_fixture_wp04
    fx_32_free_space_c05_seal_above_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_seal_equal_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_seal_below_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_seal_budget_short_preflight_c_fixture_wp04
    fx_32_free_space_c05_seal_sample_failed_preflight_c_fixture_wp04
    fx_32_free_space_c05_dir_sync_above_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_dir_sync_equal_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_dir_sync_below_l_preflight_c_fixture_wp04
    fx_32_free_space_c05_dir_sync_budget_short_preflight_c_fixture_wp04
    fx_32_free_space_c05_dir_sync_sample_failed_preflight_c_fixture_wp04
);

rows!(c06:
    fx_33_budget_race_c06_probe_at_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_below_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_above_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_failed_guard_at_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_failed_guard_below_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_failed_guard_above_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_probe_error_at_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_probe_error_above_h_none_c_normal_wp04
    fx_33_budget_race_c06_probe_at_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_below_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_above_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_failed_guard_at_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_failed_guard_below_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_failed_guard_above_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_probe_error_at_h_none_c_fixture_wp04
    fx_33_budget_race_c06_probe_probe_error_above_h_none_c_fixture_wp04
);

rows!(c32:
    fx_13_sink_failure_c32_enqueue_available_none_c_normal_wp04
    fx_13_sink_failure_c32_enqueue_queue_full_none_c_normal_wp04
    fx_13_sink_failure_c32_enqueue_slow_reader_none_c_normal_wp04
    fx_13_sink_failure_c32_enqueue_unwritable_none_c_normal_wp04
    fx_13_sink_failure_c32_enqueue_gap_report_failed_none_c_normal_wp04
    fx_13_sink_failure_c32_enqueue_available_none_c_fixture_wp04
    fx_13_sink_failure_c32_enqueue_queue_full_none_c_fixture_wp04
    fx_13_sink_failure_c32_enqueue_slow_reader_none_c_fixture_wp04
    fx_13_sink_failure_c32_enqueue_unwritable_none_c_fixture_wp04
    fx_13_sink_failure_c32_enqueue_gap_report_failed_none_c_fixture_wp04
);

rows!(c33:
    fx_33_budget_race_c33_preflight_budget_plus_one_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_exact_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_exact_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_exact_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_exact_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_exact_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_rounding_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_rounding_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_rounding_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_rounding_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_rounding_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_race_after_check_open_c_normal_wp04
    fx_33_budget_race_c33_preflight_race_after_check_append_c_normal_wp04
    fx_33_budget_race_c33_preflight_race_after_check_gap_c_normal_wp04
    fx_33_budget_race_c33_preflight_race_after_check_seal_c_normal_wp04
    fx_33_budget_race_c33_preflight_race_after_check_dir_sync_c_normal_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_plus_one_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_exact_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_exact_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_exact_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_exact_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_exact_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_equal_l_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_budget_short_below_l_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_rounding_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_rounding_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_rounding_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_rounding_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_rounding_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_sample_unavailable_dir_sync_c_fixture_wp04
    fx_33_budget_race_c33_preflight_race_after_check_open_c_fixture_wp04
    fx_33_budget_race_c33_preflight_race_after_check_append_c_fixture_wp04
    fx_33_budget_race_c33_preflight_race_after_check_gap_c_fixture_wp04
    fx_33_budget_race_c33_preflight_race_after_check_seal_c_fixture_wp04
    fx_33_budget_race_c33_preflight_race_after_check_dir_sync_c_fixture_wp04
);

rows!(c36:
    fx_29_correlated_loss_c36_alert_first_none_c_normal_wp04
    fx_29_correlated_loss_c36_alert_repeated_none_c_normal_wp04
    fx_29_correlated_loss_c36_alert_after_interval_none_c_normal_wp04
    fx_29_correlated_loss_c36_alert_first_none_c_fixture_wp04
    fx_29_correlated_loss_c36_alert_repeated_none_c_fixture_wp04
    fx_29_correlated_loss_c36_alert_after_interval_none_c_fixture_wp04
);
