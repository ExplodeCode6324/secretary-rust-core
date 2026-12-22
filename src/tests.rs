//! WP04 first demonstration D0–D5 (docs/fix/2026-12-22-issue12-wp04/cases.en.md §2).
//!
//! Each #[test] here is exactly one frozen case, named by its CSV name (D0
//! has no CSV row). Every variant runs on its own fresh domain. Interruption
//! cases run the production append in a child process (this same test,
//! `--exact`). The cfg(test) probe parks the child at the cut, and the parent
//! SIGKILLs it and checks for signal 9. All later steps run in the parent, a
//! new process that opens the domain cold.
//!
//! Credentials are kept in a 0600 file beside each domain and are never written
//! to evidence, traces or messages. Business state is set up and observed only
//! through production entries; no SQL is touched.

mod support;

use crate::{Credentials, Error, Handle, Page, Receipt, Recovery, SourceId, Status, Store, probe};
use serde::Serialize;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use support::{
    Attempt, ChildCtx, HAN, Meta, T_LEN, bytes_eq, libtest_name, pages_union, run_child_and_kill,
    sample, sha256_hex, sigma_diff, write_secret,
};

const C: &str = "c";
const C_U: &str = "c_u";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
/// Status deltas (tx_head, event_head, events, receipts, sources, references)
/// for one append with text plus X, and for text only.
const ONE_WITH_X: [i128; 6] = [1, 1, 1, 1, 1, 2];
const ONE_TEXT: [i128; 6] = [1, 1, 1, 1, 1, 1];

/// One frozen case. If this process is a SIGKILL child spawned for this test,
/// it runs the production append instead of the body.
macro_rules! case {
    ($name:ident, $path:literal, $row:literal, |$att:ident| $body:block) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return child_append(ctx);
            }
            let $att = Attempt::new(
                N,
                Meta {
                    path: $path,
                    variant: N,
                    family_row: $row,
                    profile: "normal",
                },
            );
            $att.guard(|| $body);
        }
    };
}

// ------------------------------------------------------------------ fixture

fn t() -> &'static str {
    std::str::from_utf8(&sample().t).unwrap()
}
fn t_prime() -> &'static str {
    std::str::from_utf8(&sample().t_prime).unwrap()
}
fn u() -> &'static str {
    std::str::from_utf8(&sample().u).unwrap()
}
fn x() -> Option<&'static [u8]> {
    Some(&sample().x)
}
fn v<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).unwrap()
}
fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}

fn eq<T: PartialEq + std::fmt::Debug>(what: &str, got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn deltas(b: &Status, a: &Status) -> [i128; 6] {
    let d = |x: u64, y: u64| y as i128 - x as i128;
    [
        d(b.tx_head, a.tx_head),
        d(b.event_head, a.event_head),
        d(b.events, a.events),
        d(b.receipts, a.receipts),
        d(b.sources, a.sources),
        d(b.references, a.references),
    ]
}

fn triple(s: &Status) -> (&str, u64, &str) {
    (&s.domain_id, s.restore_epoch, &s.takeover_id)
}

/// a07 effective settings. full_fsync is recorded in Σ, not asserted.
fn settings(s: &Status) -> Result<(), String> {
    eq(
        "wal, foreign_keys, synchronous",
        (s.wal, s.foreign_keys, s.synchronous),
        (true, true, 2),
    )
}

/// Σ now must equal `before`, except for the keys in `except`. Returns Σ now.
fn unchanged(att: &Attempt, id: &str, store: &Store, before: &Status, except: &[&str]) -> Status {
    let now = store.status().unwrap();
    att.note("sigma", json!({ "at": id, "status": v(&now) }));
    att.check(id, sigma_diff(&v(before), &v(&now), except));
    now
}

/// N2: production create sets up p, g and q in one step. Credentials go to a
/// private file outside the domain and the evidence tree.
fn create(att: &Attempt) -> (PathBuf, Store, Credentials, Status) {
    let dir = att.fresh_dir("domain");
    let (store, creds) = Store::create(&dir).unwrap();
    write_secret(&creds_path(&dir), &serde_json::to_vec(&creds).unwrap());
    let s0 = store.status().unwrap();
    att.note("sigma", json!({ "at": "created", "status": v(&s0) }));
    att.check("a07_settings", settings(&s0));
    (dir, store, creds, s0)
}

/// Child side of D1–D3: a fresh process opens the domain, authenticates p and
/// appends (c, T, X). The probe parks it at `ctx.cut` until it is SIGKILLed.
fn child_append(ctx: ChildCtx) {
    let creds: Credentials =
        serde_json::from_slice(&std::fs::read(creds_path(&ctx.dir)).unwrap()).unwrap();
    let store = Store::open(&ctx.dir).unwrap();
    let p = store.authenticate(&creds.p).unwrap();
    probe::observe(move |site| {
        if site == ctx.cut {
            ctx.hit_and_park(json!({ "site": site, "key": C }))
        }
    });
    let r = p.append(C, t(), x());
    // Reaching this line means the cut was missed. The parent sees EOF and fails.
    eprintln!("cut not reached; append ok={}", r.is_ok());
}

/// Fresh domain, a SIGKILLed child append at `cut`, then a cold open in this
/// process. A second open must be Busy (the lock is really held) and the
/// domain triple must be unchanged. Returns (store, creds, Σ before, Σ after).
fn reopened(att: &Attempt, cut: &str) -> (Store, Credentials, Status, Status) {
    let (dir, store, creds, s0) = create(att);
    drop(store); // release the writer lock for the child
    let rep = run_child_and_kill(
        att,
        &libtest_name(module_path!(), att.test_name()),
        cut,
        &dir,
    );
    att.check(
        "cut_hit_site",
        eq(
            "cut-hit site",
            rep.witness["detail"]["site"].as_str(),
            Some(cut),
        ),
    );
    let store = Store::open(&dir).unwrap();
    let busy = Store::open(&dir).err().map(|e| matches!(e, Error::Busy));
    att.check(
        "lock_acquired",
        eq("second concurrent open is Busy", busy, Some(true)),
    );
    let s1 = store.status().unwrap();
    att.note("sigma", json!({ "at": "cold_open", "status": v(&s1) }));
    att.check(
        "domain_triple",
        eq("domain triple", triple(&s1), triple(&s0)),
    );
    att.check("a07_settings_reopen", settings(&s1));
    (store, creds, s0, s1)
}

/// FX observation: records every probe site reached on this thread, in order.
struct Trace(Rc<RefCell<Vec<&'static str>>>);

impl Trace {
    fn install() -> Trace {
        let t = Rc::new(RefCell::new(Vec::new()));
        let c = t.clone();
        probe::observe(move |s| c.borrow_mut().push(s));
        Trace(t)
    }

    /// Drains the sites since the last call into evidence. Checks that each
    /// site in `must` appears and none in `never` does.
    fn expect(&self, att: &Attempt, op: &str, must: &[&str], never: &[&str]) -> Vec<&'static str> {
        let s = std::mem::take(&mut *self.0.borrow_mut());
        att.note("fx", json!({ "op": op, "sites": s }));
        let has = |w: &str| s.contains(&w);
        let missing: Vec<&str> = must.iter().copied().filter(|m| !has(m)).collect();
        let bad: Vec<&str> = never.iter().copied().filter(|n| has(n)).collect();
        let ok = missing.is_empty() && bad.is_empty();
        att.check(
            &format!("fx_{op}"),
            if ok {
                Ok(())
            } else {
                Err(format!("{s:?}: missing {missing:?}, forbidden {bad:?}"))
            },
        );
        s
    }
}

/// The FX-07 record from the sites production actually evaluated. Values that
/// were not evaluated stay "–". E is a WP04 constraint (no external effect),
/// never observed.
fn fx07(att: &Attempt, sites: &[&str]) {
    let lost = sites.contains(&"lookup_lost");
    let c = if lost {
        json!("–")
    } else if sites.contains(&"committed") {
        json!(1)
    } else if sites.contains(&"absent") {
        json!(0)
    } else {
        json!("–")
    };
    att.note(
        "fx07",
        json!({ "L": if lost { 0 } else { 1 }, "C": c, "E": "–", "order": sites }),
    );
}

/// Receipt linkage: the key, a lowercase-hex intent digest, and tx/event seqs
/// inside the single transaction between `b` and `a`.
fn receipt_ok(att: &Attempt, r: &Receipt, key: &str, b: &Status, a: &Status) {
    let hex = r.intent_digest.len() == 64
        && r.intent_digest
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
    let tx = b.tx_head < r.tx_seq && r.tx_seq <= a.tx_head;
    let ev = b.event_head < r.event_seq && r.event_seq <= a.event_head;
    att.note("receipt", json!({ "key": key, "receipt": r }));
    att.check(
        "receipt_linkage",
        eq(
            "command_id, hex digest, tx, event",
            (r.command_id.as_str(), hex, tx, ev),
            (key, true, true, true),
        ),
    );
}

/// Follows `next` from offset 0 until `done`. Stops early on a non-advancing
/// next, which `union_ok` then reports.
fn read_all(h: &Handle<'_>, src: &SourceId, limit: usize) -> Result<Vec<Page>, Error> {
    let (mut pages, mut off) = (Vec::new(), 0);
    for _ in 0..=T_LEN {
        let p = h.read(src, off, limit)?;
        let (done, next) = (p.done, p.next);
        pages.push(p);
        match next {
            Some(n) if !done && n > off => off = n,
            _ => break,
        }
    }
    Ok(pages)
}

/// §8 item 3: next equals end until done; done excludes next; each page
/// carries the object's total length and digest; the union equals `want`.
fn union_ok(pages: &[Page], want: &[u8]) -> Result<(), String> {
    if !pages.last().is_some_and(|p| p.done) {
        return Err("paging never reached done".into());
    }
    let digest = sha256_hex(want);
    for p in pages {
        let bad = p.done == p.next.is_some()
            || p.next.is_some_and(|n| n != p.end)
            || p.end.checked_sub(p.start) != Some(p.bytes.len())
            || p.length != want.len()
            || p.digest != digest;
        if bad {
            return Err(format!(
                "bad page [{},{}) next={:?} done={} length={}",
                p.start, p.end, p.next, p.done, p.length
            ));
        }
    }
    let tiles: Vec<(u64, &[u8])> = pages
        .iter()
        .map(|p| (p.start as u64, p.bytes.as_slice()))
        .collect();
    pages_union(&tiles, want)
}

/// b01 head_256: [0,254), [254,510), [510,600), then at most one empty
/// terminal page at 600.
fn t_pages_ok(pages: &[Page]) -> Result<(), String> {
    union_ok(pages, &sample().t)?;
    let spans: Vec<(usize, usize)> = pages
        .iter()
        .filter(|p| !p.bytes.is_empty())
        .map(|p| (p.start, p.end))
        .collect();
    eq("page spans", spans, vec![(0, 254), (254, 510), (510, 600)])?;
    let empty: Vec<(usize, usize)> = pages
        .iter()
        .filter(|p| p.bytes.is_empty())
        .map(|p| (p.start, p.end))
        .collect();
    if empty.is_empty() || empty == [(600, 600)] {
        Ok(())
    } else {
        Err(format!("unexpected empty pages {empty:?}"))
    }
}

/// b01 min_3: offset 254 with limit 3 returns exactly "中" as [254,257).
fn min_3(h: &Handle<'_>, src: &SourceId) -> Result<(), String> {
    let p = h.read(src, 254, 3).map_err(|e| format!("{e:?}"))?;
    eq(
        "span, length",
        (p.start, p.end, p.length),
        (254, 257, T_LEN),
    )?;
    bytes_eq("[254,257)", &p.bytes, &HAN)
}

/// b01 short_2: offset 254 with limit 2 is Capacity(3) with no bytes.
fn short_2(h: &Handle<'_>, src: &SourceId) -> Result<(), String> {
    match h.read(src, 254, 2) {
        Err(Error::Capacity(3)) => Ok(()),
        other => Err(format!(
            "expected Capacity(3), got {:?}",
            other.map(|p| (p.start, p.end))
        )),
    }
}

/// Authorized readback: T by paging from offset 0 (no cursor), and X in full.
fn readback(att: &Attempt, id: &str, h: &Handle<'_>, src: &SourceId) {
    let pages = read_all(h, src, 256).unwrap_or_else(|e| att.fail(id, &format!("read: {e:?}")));
    att.check(&format!("{id}_t_pages"), t_pages_ok(&pages));
    let got = h
        .attachment(src)
        .unwrap_or_else(|e| att.fail(id, &format!("attachment: {e:?}")));
    att.check(&format!("{id}_x"), bytes_eq("X", &got, &sample().x));
}

/// Current access withheld: read, attachment and the lookup of c are all Denied.
fn denied(h: &Handle<'_>, src: &SourceId) -> Result<(), String> {
    match (
        h.read(src, 0, 256).err(),
        h.attachment(src).err(),
        h.receipt(C).err(),
    ) {
        (Some(Error::Denied), Some(Error::Denied), Some(Error::Denied)) => Ok(()),
        other => Err(format!(
            "expected Denied for read, attachment, lookup; got {other:?}"
        )),
    }
}

/// g changes p's read grant. Only the grant revision advances; it equals the
/// returned value and moves forward. Returns (revision, Σ after).
fn set_grant(
    att: &Attempt,
    id: &str,
    store: &Store,
    g: &Handle<'_>,
    src: &SourceId,
    allow: bool,
    before: &Status,
) -> (u64, Status) {
    let rev = g.set_read(src, allow).unwrap();
    let s = unchanged(
        att,
        &format!("{id}_business"),
        store,
        before,
        &["grant_revision"],
    );
    att.check(
        &format!("{id}_revision"),
        eq(
            "revision advanced, equals returned",
            (s.grant_revision > before.grant_revision, s.grant_revision),
            (true, rev),
        ),
    );
    (rev, s)
}

/// Reconciles c after the lost response. recover must reuse the committed
/// receipt with no new effect.
fn reuse_c(att: &Attempt, store: &Store, p: &Handle<'_>, s1: &Status) -> Receipt {
    match p.recover(C, t(), x()).unwrap() {
        Recovery::Reused(r) => {
            unchanged(att, "reconcile_no_effect", store, s1, &[]);
            r
        }
        other => att.fail("reconcile_c", &format!("expected Reused, got {other:?}")),
    }
}

// ---------------------------------------------------------------------- D0

case!(
    d0_empty_domain_no_fault_control,
    "reopen",
    "D0 healthy control (no CSV row)",
    |att| {
        let tr = Trace::install();
        let (_dir, store, creds, s0) = create(&att);
        let p = store.authenticate(&creds.p).unwrap();
        let r0 = p.append(C, t(), x()).unwrap();
        tr.expect(
            &att,
            "append",
            &["before_commit", "after_commit_before_receipt"],
            &["conflict"],
        );
        let s1 = store.status().unwrap();
        att.check(
            "one_tx_one_event",
            eq("deltas", deltas(&s0, &s1), ONE_WITH_X),
        );
        att.check(
            "domain_triple",
            eq("domain triple", triple(&s1), triple(&s0)),
        );
        receipt_ok(&att, &r0, C, &s0, &s1);
        readback(&att, "readback", &p, &r0.source_id);
        unchanged(&att, "reads_pure", &store, &s1, &[]);
    }
);

// ---------------------------------------------------------------------- D1

case!(
    t01_01_replay_a22_append_same_after_commit_before_receipt_c_normal_wp04,
    "reopen",
    "T01-01 a22 append same after_commit_before_receipt",
    |att| {
        // 1–2: commit, SIGKILL before the receipt, cold open in a new process.
        let (store, creds, s0, s1) = reopened(&att, AFTER);
        att.check(
            "step2_one_commit",
            eq("deltas", deltas(&s0, &s1), ONE_WITH_X),
        );
        let tr = Trace::install();
        // 3: Handle borrows this Store, so no authority from before the kill survives.
        let p = store.authenticate(&creds.p).unwrap();
        // 4: original-key lookup, then a same replay; no head moves.
        let r = p
            .receipt(C)
            .unwrap()
            .unwrap_or_else(|| att.fail("step4_lookup", "c has no receipt"));
        receipt_ok(&att, &r, C, &s0, &s1);
        let again = p.append(C, t(), x()).unwrap();
        att.check("step4_replay_same_receipt", eq("replay", &again, &r));
        unchanged(&att, "step4_no_head_move", &store, &s1, &[]);
        tr.expect(&att, "step4", &["replay"], &["conflict"]);
        // 5: readback.
        att.check("step5_min_3", min_3(&p, &r.source_id));
        att.check("step5_short_2", short_2(&p, &r.source_id));
        readback(&att, "step5", &p, &r.source_id);
        let s5 = unchanged(&att, "step5_reads_pure", &store, &s1, &[]);
        tr.expect(&att, "step5", &["visible", "page", "capacity"], &["denied"]);
        // 6: q gets nothing.
        let q = store.authenticate(&creds.q).unwrap();
        att.check("step6_q_denied", denied(&q, &r.source_id));
        unchanged(&att, "step6_sigma", &store, &s5, &[]);
        tr.expect(&att, "step6", &["denied"], &["visible"]);
        // 7: temporary loss. Σ after revocation, before any lookup.
        let g = store.authenticate(&creds.g).unwrap();
        let (rev1, s7) = set_grant(&att, "step7_revoke", &store, &g, &r.source_id, false, &s5);
        let fresh = store.authenticate(&creds.p).unwrap();
        att.check("step7_existing_denied", denied(&p, &r.source_id));
        att.check("step7_fresh_denied", denied(&fresh, &r.source_id));
        unchanged(&att, "step7_sigma", &store, &s7, &[]);
        tr.expect(&att, "step7", &["denied"], &["visible"]);
        // 8: restore. Reread from offset 0 without a cursor on both handles.
        let (rev2, s8) = set_grant(&att, "step8_restore", &store, &g, &r.source_id, true, &s7);
        att.check("step8_rev_order", eq("rev2 > rev1", rev2 > rev1, true));
        let fresh = store.authenticate(&creds.p).unwrap();
        for (id, h) in [("step8_existing", &p), ("step8_fresh", &fresh)] {
            readback(&att, id, h, &r.source_id);
            att.check(
                &format!("{id}_lookup"),
                eq("lookup", h.receipt(C).unwrap(), Some(r.clone())),
            );
        }
        unchanged(&att, "step8_reads_pure", &store, &s8, &[]);
        tr.expect(&att, "step8", &["visible"], &["denied"]);
        // 9: next write under c_u.
        let ru = p.append(C_U, u(), None).unwrap();
        let s9 = store.status().unwrap();
        att.note("sigma", json!({ "at": "step9", "status": v(&s9) }));
        att.check("step9_one_commit", eq("deltas", deltas(&s8, &s9), ONE_TEXT));
        receipt_ok(&att, &ru, C_U, &s8, &s9);
        att.check(
            "step9_new_source",
            eq("u source differs from s", ru.source_id != r.source_id, true),
        );
        let pu = read_all(&p, &ru.source_id, 256).unwrap();
        att.check("step9_u_readback", union_ok(&pu, u().as_bytes()));
        att.check(
            "step9_c_unchanged",
            eq("c lookup", p.receipt(C).unwrap(), Some(r.clone())),
        );
        att.check(
            "final_receipts",
            eq(
                "receipts since creation (c, c_u)",
                s9.receipts - s0.receipts,
                2,
            ),
        );
        tr.expect(&att, "step9", &[], &["conflict"]);
    }
);

// ---------------------------------------------------------------------- D2

case!(
    t01_01_replay_a22_append_changed_after_commit_before_receipt_c_normal_wp04,
    "reopen",
    "T01-01 a22 append changed after_commit_before_receipt",
    |att| {
        let (store, creds, s0, s1) = reopened(&att, AFTER);
        att.check("one_commit", eq("deltas", deltas(&s0, &s1), ONE_WITH_X));
        let tr = Trace::install();
        let p = store.authenticate(&creds.p).unwrap();
        let r = reuse_c(&att, &store, &p, &s1);
        receipt_ok(&att, &r, C, &s0, &s1);
        tr.expect(
            &att,
            "reconcile",
            &["committed", "reused"],
            &["absent", "reenter", "denied"],
        );
        let res = p.append(C, t_prime(), x());
        att.check(
            "changed_conflict",
            match res {
                Err(Error::Conflict) => Ok(()),
                other => Err(format!(
                    "expected Conflict, got {:?}",
                    other.map(|r| r.tx_seq)
                )),
            },
        );
        tr.expect(&att, "changed", &["conflict"], &["reenter"]);
        unchanged(&att, "changed_no_effect", &store, &s1, &[]);
        readback(&att, "s_still_t", &p, &r.source_id);
        att.check(
            "receipt_unchanged",
            eq("lookup", p.receipt(C).unwrap(), Some(r)),
        );
    }
);

case!(
    t01_01_replay_a22_append_revoked_after_commit_before_receipt_c_normal_wp04,
    "reopen",
    "T01-01 a22 append revoked after_commit_before_receipt",
    |att| {
        let (store, creds, s0, s1) = reopened(&att, AFTER);
        att.check("one_commit", eq("deltas", deltas(&s0, &s1), ONE_WITH_X));
        let tr = Trace::install();
        let p = store.authenticate(&creds.p).unwrap();
        let r = reuse_c(&att, &store, &p, &s1);
        receipt_ok(&att, &r, C, &s0, &s1);
        // Authorized reconciliation, while p still has access, is its own trace
        // window, so the revoked window below holds only post-revocation sites.
        tr.expect(
            &att,
            "reconcile",
            &["committed", "reused"],
            &["absent", "reenter", "denied"],
        );
        let g = store.authenticate(&creds.g).unwrap();
        let (_, srev) = set_grant(&att, "revoke", &store, &g, &r.source_id, false, &s1);
        let res = p.append(C, t(), x());
        att.check(
            "revoked_replay_denied",
            match res {
                Err(Error::Denied) => Ok(()),
                other => Err(format!(
                    "expected Denied, got {:?}",
                    other.map(|r| r.tx_seq)
                )),
            },
        );
        att.check("revoked_withheld", denied(&p, &r.source_id));
        unchanged(&att, "revoked_no_effect", &store, &srev, &[]);
        tr.expect(&att, "revoked", &["denied"], &["visible", "reenter"]);
        let (_, s2) = set_grant(&att, "restore", &store, &g, &r.source_id, true, &srev);
        att.check(
            "restored_lookup",
            eq("lookup", p.receipt(C).unwrap(), Some(r.clone())),
        );
        readback(&att, "restored", &p, &r.source_id);
        unchanged(&att, "restored_reads_pure", &store, &s2, &[]);
    }
);

case!(
    t01_01_replay_a22_append_same_before_commit_c_normal_wp04,
    "reopen",
    "T01-01 a22 append same before_commit",
    |att| {
        let (store, creds, s0, s1) = reopened(&att, BEFORE);
        // Includes sources and references, so orphan CAS bytes are not listed.
        att.check("rolled_back", sigma_diff(&v(&s0), &v(&s1), &[]));
        let tr = Trace::install();
        let p = store.authenticate(&creds.p).unwrap();
        att.check("lookup_absent", eq("lookup", p.receipt(C).unwrap(), None));
        unchanged(&att, "lookup_pure", &store, &s1, &[]);
        let r = p.append(C, t(), x()).unwrap();
        let s2 = store.status().unwrap();
        att.note("sigma", json!({ "at": "completed", "status": v(&s2) }));
        att.check("one_commit", eq("deltas", deltas(&s1, &s2), ONE_WITH_X));
        receipt_ok(&att, &r, C, &s1, &s2);
        let again = p.append(C, t(), x()).unwrap();
        att.check("replay_same_receipt", eq("replay", &again, &r));
        unchanged(&att, "replay_no_effect", &store, &s2, &[]);
        tr.expect(&att, "complete_then_replay", &["replay"], &["conflict"]);
        readback(&att, "readback", &p, &r.source_id);
    }
);

// ---------------------------------------------------------------------- D3

case!(
    t01_05_commit_unknown_a20_receipt_proven_committed_none_c_normal_wp04,
    "rollback",
    "T01-05 a20 receipt proven_committed",
    |att| {
        let (store, creds, s0, s1) = reopened(&att, AFTER);
        let tr = Trace::install();
        let p = store.authenticate(&creds.p).unwrap();
        let r = reuse_c(&att, &store, &p, &s1);
        let sites = tr.expect(
            &att,
            "recover",
            &["committed", "reused"],
            &["absent", "reenter", "lookup_lost"],
        );
        fx07(&att, &sites);
        receipt_ok(&att, &r, C, &s0, &s1);
        att.check(
            "lookup_matches",
            eq("lookup", p.receipt(C).unwrap(), Some(r)),
        );
    }
);

case!(
    t01_05_commit_unknown_a20_receipt_proven_absent_none_c_normal_wp04,
    "rollback",
    "T01-05 a20 receipt proven_absent",
    |att| {
        let (store, creds, s0, s1) = reopened(&att, BEFORE);
        // The cut alone proves nothing. Absence comes from the lookup in recover.
        att.check("no_effect_before_lookup", sigma_diff(&v(&s0), &v(&s1), &[]));
        let tr = Trace::install();
        let p = store.authenticate(&creds.p).unwrap();
        let r = match p.recover(C, t(), x()).unwrap() {
            Recovery::Reentered(r) => r,
            other => att.fail("recover", &format!("expected Reentered, got {other:?}")),
        };
        let sites = tr.expect(
            &att,
            "recover",
            &["absent", "reenter"],
            &["committed", "reused", "lookup_lost"],
        );
        fx07(&att, &sites);
        let s2 = store.status().unwrap();
        att.note("sigma", json!({ "at": "reentered", "status": v(&s2) }));
        att.check("one_reentry", eq("deltas", deltas(&s1, &s2), ONE_WITH_X));
        receipt_ok(&att, &r, C, &s1, &s2);
        let r2 = reuse_c(&att, &store, &p, &s2);
        att.check("second_recover_reuses", eq("receipt", &r2, &r));
        readback(&att, "readback", &p, &r.source_id);
    }
);

/// D3 lost-lookup variants: the first lookup response is dropped. That gives
/// UNKNOWN with no write, retry, reentry or new key. A fresh recover then
/// decides the case.
fn lost_lookup(att: &Attempt, cut: &str) {
    let (store, creds, s0, s1) = reopened(att, cut);
    let tr = Trace::install();
    let p = store.authenticate(&creds.p).unwrap();
    probe::drop_next_lookup();
    let first = p.recover(C, t(), x()).unwrap();
    att.check("first_unknown", eq("recover", &first, &Recovery::Unknown));
    let sites = tr.expect(
        att,
        "recover_lost",
        &["lookup_lost"],
        &["committed", "absent", "reused", "reenter"],
    );
    fx07(att, &sites);
    att.check(
        "no_retry",
        eq(
            "lookup_lost count",
            sites.iter().filter(|s| **s == "lookup_lost").count(),
            1,
        ),
    );
    unchanged(att, "unknown_no_effect", &store, &s1, &[]);
    let second = p.recover(C, t(), x()).unwrap();
    let s2 = store.status().unwrap();
    att.note("sigma", json!({ "at": "resolved", "status": v(&s2) }));
    let (r, must, never) = match (cut, second) {
        (AFTER, Recovery::Reused(r)) => {
            att.check(
                "resolved_reuse_no_effect",
                sigma_diff(&v(&s1), &v(&s2), &[]),
            );
            receipt_ok(att, &r, C, &s0, &s1);
            (r, ["committed", "reused"], ["absent", "reenter"])
        }
        (BEFORE, Recovery::Reentered(r)) => {
            att.check("rolled_back", sigma_diff(&v(&s0), &v(&s1), &[]));
            att.check("one_reentry", eq("deltas", deltas(&s1, &s2), ONE_WITH_X));
            receipt_ok(att, &r, C, &s1, &s2);
            (r, ["absent", "reenter"], ["committed", "reused"])
        }
        (_, other) => att.fail("resolve", &format!("cut {cut}: unexpected {other:?}")),
    };
    let sites = tr.expect(att, "recover_fresh", &must, &never);
    fx07(att, &sites);
    let r3 = reuse_c(att, &store, &p, &s2);
    att.check("exactly_one_result", eq("receipt", &r3, &r));
    readback(att, "readback", &p, &r.source_id);
}

case!(
    t01_05_commit_unknown_a20_receipt_commit_visible_lookup_failed_none_c_normal_wp04,
    "rollback",
    "T01-05 a20 receipt commit_visible_lookup_failed",
    |att| { lost_lookup(&att, AFTER) }
);

case!(
    t01_05_commit_unknown_a20_receipt_rollback_lookup_failed_none_c_normal_wp04,
    "rollback",
    "T01-05 a20 receipt rollback_lookup_failed",
    |att| { lost_lookup(&att, BEFORE) }
);

// ---------------------------------------------------------------------- D4

/// a14.1: the same committed receipt, p and s; only p's read grant differs.
/// N1: the grant state and revision survive a cold reopen. Restoring the grant
/// brings back the original receipt and bytes. No end produces a command effect.
fn current_access(att: &Attempt, revoke: bool) {
    let (dir, store, creds, s0) = create(att);
    let r = store
        .authenticate(&creds.p)
        .unwrap()
        .append(C, t(), x())
        .unwrap();
    let s1 = store.status().unwrap();
    att.check(
        "setup_one_commit",
        eq("deltas", deltas(&s0, &s1), ONE_WITH_X),
    );
    receipt_ok(att, &r, C, &s0, &s1);
    let s2 = if revoke {
        let g = store.authenticate(&creds.g).unwrap();
        set_grant(att, "revoke", &store, &g, &r.source_id, false, &s1).1
    } else {
        s1.clone()
    };
    drop(store);
    let store = Store::open(&dir).unwrap();
    let s3 = unchanged(att, "n1_cold_reopen_keeps_grant", &store, &s2, &[]);
    let tr = Trace::install();
    let p = store.authenticate(&creds.p).unwrap();
    if revoke {
        att.check("read_revoked_withheld", denied(&p, &r.source_id));
        tr.expect(att, "read_revoked", &["denied"], &["visible"]);
    } else {
        att.check(
            "visible_receipt",
            eq("lookup", p.receipt(C).unwrap(), Some(r.clone())),
        );
        readback(att, "visible", &p, &r.source_id);
        tr.expect(att, "visible", &["visible"], &["denied"]);
    }
    let s4 = unchanged(att, "no_command_effect", &store, &s3, &[]);
    if revoke {
        let g = store.authenticate(&creds.g).unwrap();
        set_grant(att, "restore", &store, &g, &r.source_id, true, &s4);
    }
    let fresh = store.authenticate(&creds.p).unwrap();
    att.check(
        "original_receipt_returns",
        eq("lookup", fresh.receipt(C).unwrap(), Some(r.clone())),
    );
    readback(att, "original_bytes_return", &fresh, &r.source_id);
    unchanged(
        att,
        "business_unchanged_since_commit",
        &store,
        &s1,
        &["grant_revision"],
    );
}

case!(
    t01_02_intent_route_target_rev_a14_receipt_visible_none_c_normal_wp04,
    "reopen",
    "T01-02 a14 receipt visible",
    |att| { current_access(&att, false) }
);

case!(
    t01_02_intent_route_target_rev_a14_receipt_read_revoked_none_c_normal_wp04,
    "reopen",
    "T01-02 a14 receipt read_revoked",
    |att| { current_access(&att, true) }
);

// ---------------------------------------------------------------------- D5

/// One fresh copy per b01 probe: commit (c, T, X), run `probe` as p, check
/// that it is read-only, and check the expected FX sites.
fn offsets(
    att: &Attempt,
    must: &[&str],
    probe_fn: impl FnOnce(&Handle<'_>, &SourceId) -> Result<(), String>,
) {
    let (_dir, store, creds, _) = create(att);
    let p = store.authenticate(&creds.p).unwrap();
    let src = p.append(C, t(), x()).unwrap().source_id;
    let s = store.status().unwrap();
    let tr = Trace::install();
    att.check("probe", probe_fn(&p, &src));
    tr.expect(att, "read", must, &["denied"]);
    unchanged(att, "read_only", &store, &s, &[]);
}

case!(
    t06_01_utf8_offsets_b01_log_read_min_3_none_c_normal_wp04,
    "reopen",
    "T06-01 b01 log_read min_3",
    |att| { offsets(&att, &["page"], min_3) }
);

case!(
    t06_01_utf8_offsets_b01_log_read_short_2_none_c_normal_wp04,
    "reopen",
    "T06-01 b01 log_read short_2",
    |att| { offsets(&att, &["capacity"], short_2) }
);

case!(
    t06_01_utf8_offsets_b01_log_read_head_256_none_c_normal_wp04,
    "reopen",
    "T06-01 b01 log_read head_256",
    |att| {
        offsets(&att, &["page"], |h, src| {
            t_pages_ok(&read_all(h, src, 256).map_err(|e| format!("{e:?}"))?)
        })
    }
);

case!(
    t06_01_utf8_offsets_b01_log_read_eof_600_none_c_normal_wp04,
    "reopen",
    "T06-01 b01 log_read eof_600",
    |att| {
        offsets(&att, &[], |h, src| {
            let p = h.read(src, 600, 3).map_err(|e| format!("{e:?}"))?;
            eq(
                "empty terminal page",
                (p.bytes.len(), p.start, p.end, p.done, p.next),
                (0, 600, 600, true, None),
            )
        })
    }
);

case!(
    t06_01_utf8_offsets_b01_log_read_past_601_none_c_normal_wp04,
    "reopen",
    "T06-01 b01 log_read past_601",
    |att| {
        offsets(&att, &[], |h, src| match h.read(src, 601, 3) {
            Err(Error::Range) => Ok(()),
            other => Err(format!(
                "expected Range, got {:?}",
                other.map(|p| (p.start, p.end))
            )),
        })
    }
);
