//! WP04 #12 package 4: windows reachable only through the approved
//! `cfg(test)` hooks (plan-testing, EXPECT frozen before writing).
//!
//! - 6741/6742 `Proof::read`: seal and rename between listing and open. Only
//!   `NotFound` on a listed `.open.trace` may retry the same-seq sealed name,
//!   and the retried volume must pass every chain and prefix check. Both reader
//!   entries (`freeze`, `evidence_bound`) each exercise both 6741 and 6742.
//! - 7720 writer finalization: a pending loss while the writer is healthy,
//!   followed directly by rotation or shutdown. Gap written vs. gap write failed.
//!
//! Hooks only park, rotate or damage disposable files. The decision stays in
//! the code under test. Waits are bounded and released on drop. Callbacks
//! capture test-owned state only, never `Shared`.
use super::*;

// ------------------------------------------------- 6741/6742 Proof::read

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum W {
    /// Allowed control: real seal and rename in the window.
    Ok,
    /// Non-NotFound open error on the listed open name (ELOOP).
    Symlink,
    /// NotFound on a listed name that is not `.open.trace`.
    MissingNonOpen,
    /// Retry target absent.
    MissingSealed,
    /// The remaining variants replace the retried sealed volume with one that
    /// is internally consistent except for the property named.
    Unsealed,
    Boot,
    Identity,
    Seq,
    Previous,
    Count,
    Prefix,
}
const WINDOW: [W; 11] = [
    W::Ok,
    W::Symlink,
    W::MissingNonOpen,
    W::MissingSealed,
    W::Unsealed,
    W::Boot,
    W::Identity,
    W::Seq,
    W::Previous,
    W::Count,
    W::Prefix,
];
impl W {
    fn retries(self) -> usize {
        usize::from(!matches!(self, W::Symlink | W::MissingNonOpen))
    }
}

#[derive(Default)]
struct WinLog {
    listed: Vec<String>,
    retries: Vec<String>,
    acted: bool,
    error: Option<String>,
}

fn file_name(c: &Case, s: &Segment) -> String {
    s.path
        .file_name()
        .and_then(|n| n.to_str())
        .must(c, "segment name")
        .to_owned()
}

/// Re-signs a sealed volume after the edit named by `v`. Header hash, frame checksums and
/// footer (count, digest, checksum) stay valid, so only the reader's
/// semantic checks can reject the result.
fn forge(path: &Path, v: W) -> Result<(), String> {
    let b = fs::read(path).map_err(|e| format!("read {e}"))?;
    if b.len() < HEADER + FOOTER || &b[b.len() - FOOTER..][..8] != b"SEND0001" {
        return Err("not a sealed volume".into());
    }
    let (mut head, mut frames, mut tail) = (
        b[..HEADER].to_vec(),
        b[HEADER..b.len() - FOOTER].to_vec(),
        b[b.len() - FOOTER..].to_vec(),
    );
    let first = match frames.get(..4) {
        Some(n) => u32::from_le_bytes(n.try_into().unwrap()) as usize,
        None => return Err("no frames".into()),
    };
    if !(OVERHEAD..=frames.len()).contains(&first) {
        return Err("first frame".into());
    }
    match v {
        W::Unsealed => return fs::write(path, &b[..b.len() - FOOTER]).map_err(|e| e.to_string()),
        W::Boot | W::Identity | W::Seq | W::Previous => {
            let end = head[8..HEADER - 32]
                .iter()
                .position(|x| *x == 0)
                .ok_or("header")?;
            let mut h: Value =
                serde_json::from_slice(&head[8..8 + end]).map_err(|e| e.to_string())?;
            let boot = format!("{}x", str_of(&h, "boot").ok_or("boot")?);
            let seq = h["seq"].as_u64().ok_or("seq")? + 1;
            match v {
                W::Boot => h["boot"] = Value::from(boot),
                W::Identity => h["identity"]["domain_id"] = Value::from("forged-domain"),
                W::Seq => h["seq"] = Value::from(seq),
                _ => h["previous"] = Value::from("0".repeat(64)),
            }
            let data = serde_json::to_vec(&h).map_err(|e| e.to_string())?;
            if data.len() + 8 > HEADER - 32 {
                return Err("header too long".into());
            }
            head = vec![0; HEADER];
            head[..8].copy_from_slice(b"SCTR0001");
            head[8..8 + data.len()].copy_from_slice(&data);
            let sum = Sha256::digest(&head[..HEADER - 32]);
            head[HEADER - 32..].copy_from_slice(&sum);
        }
        W::Count => {
            frames.truncate(first);
            let first_seq: [u8; 8] = tail[8..16].try_into().unwrap();
            tail[16..24].copy_from_slice(&first_seq);
            tail[24..32].copy_from_slice(&1u64.to_le_bytes());
        }
        W::Prefix => {
            let frame = &mut frames[..first];
            let key = br#""observed_at":"#;
            let at = frame
                .windows(key.len())
                .position(|w| w == key)
                .ok_or("observed_at")?
                + key.len();
            frame[at] = if frame[at] == b'9' {
                b'8'
            } else {
                frame[at] + 1
            };
            let sum = Sha256::digest(&frame[69..first - 32]);
            frame[37..69].copy_from_slice(&sum);
            rewrite_frame_checksum(frame);
        }
        _ => return Err(format!("{v:?} is not a forgery")),
    }
    let mut sha = Sha256::new();
    sha.update(&head);
    sha.update(&frames);
    tail[80..112].copy_from_slice(&sha.finalize());
    rewrite_footer_checksum(&mut tail);
    fs::write(path, [head, frames, tail].concat()).map_err(|e| e.to_string())
}

fn on_listed(trace: &Trace, obs: &Path, name: &str, v: W) -> Result<(), String> {
    let io = |e: io::Error| e.to_string();
    if v == W::MissingNonOpen {
        return fs::rename(obs.join(name), obs.join("moved-away")).map_err(io);
    }
    // Real writer seal and rename. The reader still holds its old listing.
    if !trace.rotate() {
        return Err("rotate in window".into());
    }
    if v == W::Symlink {
        symlink(name.replace(".open.", ".sealed."), obs.join(name)).map_err(io)?;
    }
    Ok(())
}

fn on_retry(obs: &Path, name: &str, v: W) -> Result<(), String> {
    match v {
        W::Ok => Ok(()),
        W::MissingSealed => {
            fs::rename(obs.join(name), obs.join("moved-away")).map_err(|e| e.to_string())
        }
        W::Symlink | W::MissingNonOpen => Err(format!("{v:?} must never retry")),
        _ => forge(&obs.join(name), v),
    }
}

/// One fresh fixture domain per variant: vol N-1 sealed, vol N open with
/// accepted frames. Arms the hook, runs one read on the chosen entry and
/// checks the verdict, retry attempts, cleared output and later progress.
fn window(c: &Case, v: W, continuation: bool) {
    let d = Dom::new(c);
    start(&d);
    d.append(&format!("win-{v:?}-{continuation}"));
    ensure!(c, d.t().flush(), "{v:?}: flush");
    let mine = d.mine();
    ensure!(
        c,
        mine.len() >= 2 && mine[mine.len() - 2].sealed && !mine[mine.len() - 1].sealed,
        "{v:?}: need sealed then open volume: {}",
        rows(&mine).join("\n")
    );
    let (prior, open) = (&mine[mine.len() - 2], &mine[mine.len() - 1]);
    let open_name = file_name(c, open);
    let sealed_name = format!("{:020}.{}.sealed.trace", open.seq, d.t().boot());
    ensure!(
        c,
        open_name.replace(".open.", ".sealed.") == sealed_name,
        "{v:?}: naming {open_name}"
    );
    let target = if v == W::MissingNonOpen {
        file_name(c, prior)
    } else {
        open_name.clone()
    };
    let who = d
        .store()
        .authenticate(&d.creds.p)
        .must(c, "auth p")
        .binding()
        .must(c, "binding")
        .principal;
    let g = d
        .t()
        .grant(&who, "s-window", "main", Capability::Observe)
        .must(c, "observe grant");
    // Continuation entry: the view and its pinned proof exist before arming.
    let first = continuation.then(|| d.store().evidence(&g, "", None, 1).must(c, "first page"));
    if let Some(p) = &first {
        ensure!(
            c,
            p.next.is_some() && !p.gap && p.coverage == CoverageState::Complete,
            "{v:?}: frozen control page {:?} gap={}",
            p.coverage,
            p.gap
        );
    }

    let log = Arc::new(Mutex::new(WinLog::default()));
    let (k, obs, armed) = (log.clone(), d.obs(), target.clone());
    d.t().on_proof_open(Some(Arc::new(
        move |trace: &Trace, stage: &'static str, name: &str| {
            let mut l = relock(&*k);
            let done = match stage {
                "listed" => {
                    l.listed.push(name.to_owned());
                    if name != armed || l.acted {
                        return;
                    }
                    l.acted = true;
                    drop(l);
                    on_listed(trace, &obs, name, v)
                }
                "retry" => {
                    l.retries.push(name.to_owned());
                    drop(l);
                    on_retry(&obs, name, v)
                }
                other => {
                    drop(l);
                    Err(format!("unknown stage {other}"))
                }
            };
            if let Err(e) = done {
                relock(&*k).error.get_or_insert(e);
            }
        },
    )));
    let cursor = first.as_ref().and_then(|p| p.next.clone());
    let result = d
        .store()
        .evidence(&g, "", cursor.as_deref(), if continuation { 1 } else { 64 });
    d.t().on_proof_open(None);

    let l = relock(&*log);
    ensure!(c, l.error.is_none(), "{v:?}: hook action {:?}", l.error);
    ensure!(
        c,
        l.acted && l.listed.iter().filter(|n| **n == target).count() == 1,
        "{v:?}: window not hit on {target}: {:?}",
        l.listed
    );
    // Forbidden fallback: retry attempts, not just the final verdict.
    let want = vec![sealed_name.clone(); v.retries()];
    ensure!(
        c,
        l.retries == want,
        "{v:?}: retries {:?} != {want:?}",
        l.retries
    );
    drop(l);

    let accepted = v == W::Ok;
    match (continuation, result) {
        // Initial `freeze` entry (6741 and 6742 both apply).
        (false, Ok(p)) if accepted => ensure!(
            c,
            !p.gap && p.coverage == CoverageState::Complete && !p.rows.is_empty(),
            "{v:?}: freeze retry rejected: gap={} {:?} rows={}",
            p.gap,
            p.coverage,
            p.rows.len()
        ),
        (false, Ok(p)) => ensure!(
            c,
            p.gap && p.coverage == CoverageState::Lost && p.rows.is_empty(),
            "{v:?}: freeze kept untrusted result: gap={} {:?} rows={}",
            p.gap,
            p.coverage,
            p.rows.len()
        ),
        // `evidence_bound` continuation entry (6741 and 6742 both apply).
        (true, Ok(p)) if accepted => {
            let f = first.as_ref().unwrap();
            ensure!(
                c,
                p.cursor == f.next && p.set_digest == f.set_digest && p.rows.len() == 1 && !p.gap,
                "{v:?}: continuation changed: rows={} gap={}",
                p.rows.len(),
                p.gap
            )
        }
        (true, Err(Error::ResyncRequired)) if !accepted => {}
        (_, r) => c.fail(&format!(
            "{v:?} continuation={continuation}: unexpected {:?}",
            r.map(|p| (p.gap, p.coverage, p.rows.len()))
        )),
    }
    if accepted {
        ensure!(
            c,
            d.obs().join(&sealed_name).is_file() && !d.obs().join(&open_name).exists(),
            "{v:?}: on-disk seal and rename not observed"
        );
    }
    // Unrelated progress: the writer and business path are unaffected.
    ensure!(
        c,
        d.t().mark() && d.t().flush(),
        "{v:?}: writer after reader verdict"
    );
    d.append(&format!("after-{v:?}-{continuation}"));
}

#[test]
fn trace_window_6741_6742_freeze_c_fixture_wp04() {
    let c = Case::new(
        "trace_window_6741_6742_freeze_c_fixture_wp04",
        Profile::Fixture,
        "6741_6742",
    );
    for v in WINDOW {
        window(&c, v, false);
    }
}

#[test]
fn trace_window_6741_6742_continuation_c_fixture_wp04() {
    let c = Case::new(
        "trace_window_6741_6742_continuation_c_fixture_wp04",
        Profile::Fixture,
        "6741_6742",
    );
    for v in WINDOW {
        window(&c, v, true);
    }
}

// ------------------------------------------------ 7720 final gap branch

#[derive(Default)]
struct Final {
    parked: bool,
    released: bool,
    final_gap: usize,
    before_finish: usize,
}

/// A failed assertion must not poison the gate and abort in `Drop`.
fn relock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Parks the worker once at `half_frame` (bounded). Counts `final_gap`,
/// the cut reached only inside the Rotate/Finish branch. `before_finish`
/// (Trace::drop, owner thread) releases the worker. Dropping also releases it.
struct FinalGate(Arc<(Mutex<Final>, Condvar)>);
impl FinalGate {
    fn install(t: &Trace) -> Self {
        let g = Arc::new((Mutex::new(Final::default()), Condvar::new()));
        let k = g.clone();
        t.cut(Some(Arc::new(move |stage: &'static str| {
            let (m, cv) = &*k;
            let mut st = relock(m);
            match stage {
                "half_frame" if !st.parked => {
                    st.parked = true;
                    cv.notify_all();
                    let _ = cv.wait_timeout_while(st, LIMIT, |s| !s.released);
                }
                "final_gap" => st.final_gap += 1,
                "before_finish" => {
                    st.before_finish += 1;
                    st.released = true;
                    cv.notify_all();
                }
                _ => {}
            }
        })));
        FinalGate(g)
    }
    fn wait(&self, c: &Case) {
        let (m, cv) = &*self.0;
        let parked = cv
            .wait_timeout_while(relock(m), LIMIT, |s| !s.parked)
            .is_ok_and(|(s, _)| s.parked);
        ensure!(c, parked, "worker never parked at half_frame");
    }
    fn release(&self) {
        let (m, cv) = &*self.0;
        relock(m).released = true;
        cv.notify_all();
    }
    fn hits(&self) -> (usize, usize) {
        let st = relock(&self.0.0);
        (st.final_gap, st.before_finish)
    }
}
impl Drop for FinalGate {
    fn drop(&mut self) {
        self.release();
    }
}

fn final_gap(c: &Case, finish: bool, fail: bool) {
    let label = format!("{}/{}", if finish { "finish" } else { "rotate" }, fail);
    let mut d = Dom::new(c);
    let sid = seg_id(&start(&d));
    let health = d.t().health_reader();
    let gap_checks = fail_at(d.t(), Point::Gap, usize::from(fail));
    let gate = FinalGate::install(d.t());
    ensure!(c, d.t().mark(), "{label}: frame to park on");
    gate.wait(c);
    // The real bounded queue. A flush barrier never consumes a pending loss.
    let cap = d.t().ready().queue;
    let mut filled = 0;
    while filled <= cap && d.t().try_queue_flush() {
        filled += 1;
    }
    ensure!(c, filled == cap, "{label}: queue filled {filled} of {cap}");
    let h0 = d.t().status();
    ensure!(
        c,
        h0.pending_loss == 0 && !h0.impaired,
        "{label}: before loss {h0:?}"
    );

    if finish {
        // Trace::drop posts `shutdown` into the full queue. It is rejected, and
        // the cut `before_finish` releases the worker before Finish is sent.
        d.shutdown();
    } else {
        ensure!(c, !d.t().mark(), "{label}: mark accepted while full");
        let h1 = d.t().status();
        ensure!(
            c,
            h1.pending_loss == 1 && !h1.impaired && h1.dropped == h0.dropped + 1,
            "{label}: pending loss {h1:?}"
        );
        gate.release();
        ensure!(c, d.t().rotate() != fail, "{label}: rotate verdict");
    }
    let h = health().must(c, "final health");
    let (hits, before_finish) = gate.hits();
    ensure!(
        c,
        hits == 1 && gap_checks.load(SeqCst) == 1 && before_finish == usize::from(finish),
        "{label}: final_gap {hits}, Point::Gap {}, before_finish {before_finish}",
        gap_checks.load(SeqCst)
    );
    if fail {
        ensure!(
            c,
            h.impaired
                && h.first_missing == Some(h.proven_tail + 1)
                && h.last_missing == h.first_missing
                && h.pending_loss == 2
                && h.dropped == h0.dropped + 2
                && h.sealed == h0.sealed,
            "{label}: failed gap not recorded as missing and impaired: {h:?}"
        );
    } else {
        ensure!(
            c,
            !h.impaired
                && h.pending_loss == 0
                && !h.pending_overflow
                && h.first_missing.is_none()
                && h.last_missing.is_none()
                && h.dropped == h0.dropped + 1
                && h.sealed == h0.sealed + 1,
            "{label}: gap not acknowledged: {h:?}"
        );
    }

    // Disk: the actual gap frame and seal, or an abandoned volume with no seal.
    let seg = d.seg(&sid);
    let raw = raw_frames(c, &d.root);
    let in_seg: Vec<&RawFrame> = raw.iter().filter(|f| f.seg == sid).collect();
    if fail {
        let later_seal = d.of_boot(&sid.0).iter().any(|s| s.sealed && s.seq >= sid.1);
        ensure!(
            c,
            !seg.sealed
                && !seg.active
                && seg.gap
                && !seg.complete
                && file_name(c, &seg).ends_with(".open.trace")
                && in_seg.iter().all(|f| !f.is_gap)
                && !later_seal,
            "{label}: clean or later seal after failed gap: {seg:?}"
        );
    } else {
        let last = in_seg.last().must(c, "frames in sealed volume");
        ensure!(c, last.is_gap, "{label}: last frame is not the gap");
        let seq = check_gap_frame(c, last, 1, true);
        let before = in_seg.len().checked_sub(2).map(|i| &in_seg[i].val);
        let prev_seq = before.and_then(|v| v.get("detail_seq")?.as_u64());
        ensure!(
            c,
            seq == h.proven_tail && prev_seq.map(|s| s + 1) == Some(seq),
            "{label}: gap seq {seq}, acknowledged {}, previous {prev_seq:?}",
            h.proven_tail
        );
        verify_footer_bytes(c, &raw, &seg, 1, true);
    }

    // Recovery and unrelated progress.
    if finish {
        d.reopen();
        let s = d.t().status();
        ensure!(
            c,
            s.previous_unconfirmed == fail,
            "{label}: previous_unconfirmed {}",
            s.previous_unconfirmed
        );
    } else {
        if fail {
            ensure!(
                c,
                d.t().recover() && !d.t().status().impaired,
                "{label}: recover"
            );
        }
        ensure!(
            c,
            d.t().mark() && d.t().flush() && d.t().rotate(),
            "{label}: clean rotation afterwards"
        );
        let after = d.seg(&sid);
        ensure!(
            c,
            after.sealed != fail && gate.hits().0 == 1,
            "{label}: later work changed the finalized volume or re-entered the branch: {after:?}"
        );
        d.t().control(None);
        d.t().cut(None);
    }
    d.append(&format!("after-7720-{}", label.replace('/', "-")));
}

#[test]
fn trace_window_7720_rotate_gap_written_c_normal_wp04() {
    let c = Case::new(
        "trace_window_7720_rotate_gap_written_c_normal_wp04",
        Profile::Normal,
        "7720",
    );
    final_gap(&c, false, false);
}

#[test]
fn trace_window_7720_rotate_gap_failed_c_normal_wp04() {
    let c = Case::new(
        "trace_window_7720_rotate_gap_failed_c_normal_wp04",
        Profile::Normal,
        "7720",
    );
    final_gap(&c, false, true);
}

#[test]
fn trace_window_7720_finish_gap_written_c_normal_wp04() {
    let c = Case::new(
        "trace_window_7720_finish_gap_written_c_normal_wp04",
        Profile::Normal,
        "7720",
    );
    final_gap(&c, true, false);
}

#[test]
fn trace_window_7720_finish_gap_failed_c_normal_wp04() {
    let c = Case::new(
        "trace_window_7720_finish_gap_failed_c_normal_wp04",
        Profile::Normal,
        "7720",
    );
    final_gap(&c, true, true);
}
