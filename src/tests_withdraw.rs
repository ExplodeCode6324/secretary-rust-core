//! WP04 withdrawal, coupled revision and race cases (cases.en.md §3, §6; WP04-A
//! a12–a15, a17; WP04-B b16–b17).
//!
//! Every #[test] is one frozen case named by its CSV name. Only a13 adds the
//! concrete suffix required by WP04-A a13 (`_route`, `_target`, `_revision`,
//! `_body`, `_set`) to its template name; the template is kept in family_row.
//! b17 runs the production withdrawal in a SIGKILLed child (this same test,
//! `--exact`) and continues in the parent after a cold open. Business state is
//! prepared and observed only through production entries; no SQL is touched.
//! Credentials stay in a 0600 file beside each domain and never reach evidence.
//!
//! Not here: a12 `canonical_equivalent` (no canonicalization rule is frozen for
//! append or withdraw) and a12 `newer_current_rev` (needs a second update of a
//! withdrawn, hence terminal, source; deferred by WP04-A a12).

use crate::log::{Author, Entry, Filter, Span, Stream};
use crate::queue::{Config, Lane, Queue, Ticket};
use crate::tests::support::{
    Attempt, ChildCtx, Meta, bytes_eq, libtest_name, pages_union, run_child_and_kill, sample,
    sigma_diff, write_secret,
};
use crate::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Barrier, Condvar, Mutex, mpsc};
use std::time::Duration;

const C: &str = "c";
const U0: &str = "u0";
const C_U: &str = "c_u";
const C2: &str = "c2";
const K: &str = "k";
const W: &str = "w";
const W2: &str = "w2";
const FIX: &str = "w_fix";
const REASON: &str = "owner asked to withdraw s";
const REASON2: &str = "a different reason";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
const RECEIPT: &str = "after_receipt";
/// Status deltas (tx_head, event_head, events, receipts, sources).
const WITHDRAWAL: [i128; 5] = [1, 1, 1, 1, 0];
const APPEND: [i128; 5] = [1, 1, 1, 1, 1];

/// One frozen case. Inside a SIGKILL child spawned for this test it runs the
/// production withdrawal instead of the body.
macro_rules! case {
    ($name:ident, $path:literal, $row:expr, |$att:ident| $body:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
                return child_withdraw(ctx);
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
fn secret_path(dir: &Path) -> PathBuf {
    dir.with_extension("fixture.json")
}
fn receipt_path(dir: &Path) -> PathBuf {
    dir.with_extension("receipt.json")
}
fn auth<'s>(store: &'s Store, token: &str) -> Handle<'s> {
    store.authenticate(token).unwrap()
}

fn eq<T: PartialEq + std::fmt::Debug>(what: &str, got: T, want: T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: got {got:?}, want {want:?}"))
    }
}

fn deltas(b: &Status, a: &Status) -> [i128; 5] {
    let d = |x: u64, y: u64| y as i128 - x as i128;
    [
        d(b.tx_head, a.tx_head),
        d(b.event_head, a.event_head),
        d(b.events, a.events),
        d(b.receipts, a.receipts),
        d(b.sources, a.sources),
    ]
}

fn status(att: &Attempt, store: &Store, at: &str) -> Status {
    let s = store.status().unwrap();
    att.note("sigma", json!({ "at": at, "status": v(&s) }));
    s
}

fn grew(att: &Attempt, id: &str, b: &Status, a: &Status, want: [i128; 5]) {
    att.check(
        id,
        eq(
            "tx, event head, events, receipts, sources",
            deltas(b, a),
            want,
        ),
    );
}

/// Σ now must equal `before`, except for `except`. Returns Σ now.
fn unchanged(att: &Attempt, id: &str, store: &Store, before: &Status, except: &[&str]) -> Status {
    let now = status(att, store, id);
    att.check(id, sigma_diff(&v(before), &v(&now), except));
    now
}

/// Credentials, the withdrawal admin token and s. Child processes read it.
#[derive(Serialize, Deserialize)]
struct Fixture {
    creds: Credentials,
    w1: String,
    src: SourceId,
}

struct Dom {
    dir: PathBuf,
    store: Store,
    fx: Fixture,
    r0: Receipt,
    u_src: SourceId,
    s0: Status,
}

/// Fresh domain: p appends (c, T, X) as s and preloads u. g issues w1 and,
/// if `grant`, gives w1 the object right on s.
fn setup(att: &Attempt, grant: bool) -> Dom {
    let dir = att.fresh_dir("domain");
    let (store, creds) = Store::create(&dir).unwrap();
    let (r0, u_src, w1) = {
        let p = auth(&store, &creds.p);
        let r0 = p.append(C, t(), x()).unwrap();
        let u_src = p.append(U0, u(), None).unwrap().source_id;
        let g = auth(&store, &creds.g);
        let w1 = g.issue_withdrawer().unwrap();
        if grant {
            g.set_withdraw(&w1, &r0.source_id, true).unwrap();
        }
        (r0, u_src, w1)
    };
    let fx = Fixture {
        creds,
        w1,
        src: r0.source_id.clone(),
    };
    write_secret(&secret_path(&dir), &serde_json::to_vec(&fx).unwrap());
    let s0 = status(att, &store, "setup");
    Dom {
        dir,
        store,
        fx,
        r0,
        u_src,
        s0,
    }
}

/// Records commit boundaries (FX-08) and probe sites for one window.
struct Watch {
    bounds: Rc<RefCell<Vec<(String, String)>>>,
    sites: Rc<RefCell<Vec<&'static str>>>,
}

impl Watch {
    fn install() -> Watch {
        let bounds: Rc<RefCell<Vec<(String, String)>>> = Rc::default();
        let sites: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let (b, s) = (bounds.clone(), sites.clone());
        probe::on_boundary(move |stage, key| b.borrow_mut().push((stage.into(), key.into())));
        probe::observe(move |site| s.borrow_mut().push(site));
        Watch { bounds, sites }
    }

    /// Drains the window into evidence; the commit boundaries must equal `want`.
    fn expect(&self, att: &Attempt, op: &str, want: &[(&str, &str)]) {
        let got = std::mem::take(&mut *self.bounds.borrow_mut());
        let sites = std::mem::take(&mut *self.sites.borrow_mut());
        att.note(
            "fx08",
            json!({ "op": op, "boundaries": got, "sites": sites }),
        );
        let got: Vec<(&str, &str)> = got.iter().map(|(s, k)| (s.as_str(), k.as_str())).collect();
        att.check(
            &format!("fx08_{op}"),
            eq("commit boundaries", got, want.to_vec()),
        );
    }
}

fn committed(key: &str) -> [(&str, &str); 2] {
    [(BEFORE, key), (AFTER, key)]
}

/// Receipt linkage: key, optional target, lowercase-hex digest, tx and event
/// inside (b, a].
fn receipt_in(
    att: &Attempt,
    id: &str,
    r: &Receipt,
    key: &str,
    src: Option<&SourceId>,
    b: &Status,
    a: &Status,
) {
    att.note("receipt", json!({ "at": id, "receipt": r }));
    let hex = r.intent_digest.len() == 64
        && r.intent_digest
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'));
    att.check(
        &format!("{id}_receipt"),
        eq(
            "key, target, hex digest, tx, event",
            (
                r.command_id.as_str(),
                src.is_none_or(|s| *s == r.source_id),
                hex,
                b.tx_head < r.tx_seq && r.tx_seq <= a.tx_head,
                b.event_head < r.event_seq && r.event_seq <= a.event_head,
            ),
            (key, true, true, true, true),
        ),
    );
}

/// Pages from offset 0 following next until done; the union must equal `want`.
fn text_is(h: &Handle<'_>, src: &SourceId, want: &[u8]) -> Result<(), String> {
    let (mut tiles, mut off) = (Vec::new(), 0);
    for _ in 0..=want.len() {
        let p = h
            .read(src, off, 256)
            .map_err(|e| format!("read at {off}: {e:?}"))?;
        let (done, next) = (p.done, p.next);
        tiles.push((p.start as u64, p.bytes));
        match next {
            _ if done => return pages_union(&tiles, want),
            Some(n) if n > off => off = n,
            other => return Err(format!("non-advancing next {other:?} at {off}")),
        }
    }
    Err("paging did not terminate".into())
}

fn denied_body(h: &Handle<'_>, src: &SourceId) -> Result<(), String> {
    let d = Some(Error::Denied);
    eq(
        "read, attachment, read_binary",
        (
            h.read(src, 0, 256).err(),
            h.attachment(src).err(),
            h.read_binary(src, 0, 256).err(),
        ),
        (d, d, d),
    )
}

/// A refused command: the expected error, no commit boundary, Σ unchanged.
fn refused(
    att: &Attempt,
    id: &str,
    store: &Store,
    before: &Status,
    w: &Watch,
    res: Result<Receipt, Error>,
    want: Error,
) -> Status {
    att.check(id, eq("result", res.map(|r| r.tx_seq), Err(want)));
    w.expect(att, id, &[]);
    unchanged(att, &format!("{id}_no_effect"), store, before, &[])
}

/// One new withdrawal of `src` by `h` under `key`: exactly one tx, event and
/// receipt, no new source, grant revision unchanged, and its own lookup.
fn withdraw_once(
    att: &Attempt,
    id: &str,
    store: &Store,
    h: &Handle<'_>,
    key: &str,
    src: &SourceId,
) -> Receipt {
    let b = store.status().unwrap();
    let w = Watch::install();
    let r = h
        .withdraw(key, src, 1, REASON)
        .unwrap_or_else(|e| att.fail(id, &format!("withdraw: {e:?}")));
    let a = status(att, store, id);
    w.expect(att, id, &committed(key));
    grew(att, &format!("{id}_one_withdrawal"), &b, &a, WITHDRAWAL);
    att.check(
        &format!("{id}_grant_revision"),
        eq("grant revision", a.grant_revision, b.grant_revision),
    );
    receipt_in(att, id, &r, key, Some(src), &b, &a);
    att.check(
        &format!("{id}_lookup"),
        eq(
            "withdraw_receipt",
            h.withdraw_receipt(key),
            Ok(Some(r.clone())),
        ),
    );
    r
}

/// Terminal s: status only for c, no body for p or q, and a read re-grant
/// reinstates nothing. Only the grant revision may move.
fn terminal(att: &Attempt, store: &Store, fx: &Fixture) {
    let src = &fx.src;
    let before = store.status().unwrap();
    let (p, q) = (auth(store, &fx.creds.p), auth(store, &fx.creds.q));
    att.check(
        "terminal_status_only",
        eq(
            "p receipt(c), p replay(c)",
            (p.receipt(C).err(), p.append(C, t(), x()).err()),
            (Some(Error::Withdrawn), Some(Error::Withdrawn)),
        ),
    );
    att.check("terminal_p_body_denied", denied_body(&p, src));
    att.check("terminal_q_body_denied", denied_body(&q, src));
    let g = auth(store, &fx.creds.g);
    let (off, on) = (g.set_read(src, false), g.set_read(src, true));
    att.note(
        "regrant",
        json!({ "revoke": format!("{off:?}"), "restore": format!("{on:?}") }),
    );
    let fresh = auth(store, &fx.creds.p);
    att.check(
        "terminal_regrant_no_reinstate",
        denied_body(&fresh, src)
            .and_then(|()| eq("receipt(c)", fresh.receipt(C).err(), Some(Error::Withdrawn))),
    );
    unchanged(
        att,
        "terminal_no_effect",
        store,
        &before,
        &["grant_revision"],
    );
}

/// Unrelated progress (u still reads) and new lawful work under c_u.
fn progress(att: &Attempt, store: &Store, fx: &Fixture, u_src: &SourceId) -> Receipt {
    let p = auth(store, &fx.creds.p);
    att.check("u_still_reads", text_is(&p, u_src, u().as_bytes()));
    let b = store.status().unwrap();
    let r = p.append(C_U, u(), None).unwrap();
    let a = status(att, store, "next_work");
    grew(att, "next_work_one_commit", &b, &a, APPEND);
    receipt_in(att, "next_work", &r, C_U, None, &b, &a);
    att.check(
        "next_work_new_source",
        eq(
            "distinct from s and u",
            r.source_id != fx.src && r.source_id != *u_src,
            true,
        ),
    );
    att.check("next_work_reads", text_is(&p, &r.source_id, u().as_bytes()));
    r
}

// ---------------------------------------------------------------------- b16

/// A refused command on an Available s; s stays readable with its receipt.
fn b16_refused(
    att: &Attempt,
    d: &Dom,
    id: &str,
    want: Error,
    attempt: impl FnOnce() -> Result<Receipt, Error>,
) {
    let before = d.store.status().unwrap();
    let w = Watch::install();
    refused(att, id, &d.store, &before, &w, attempt(), want);
    let p = auth(&d.store, &d.fx.creds.p);
    att.check(
        &format!("{id}_still_available"),
        text_is(&p, &d.fx.src, &sample().t)
            .and_then(|()| eq("receipt(c)", p.receipt(C), Ok(Some(d.r0.clone())))),
    );
}

/// Repair: the valid admin withdrawal then succeeds exactly once.
fn repair(att: &Attempt, d: &Dom) {
    let w1 = auth(&d.store, &d.fx.w1);
    withdraw_once(att, "repair", &d.store, &w1, FIX, &d.fx.src);
    terminal(att, &d.store, &d.fx);
}

case!(
    t06_05_policy_each_page_b16_log_withdraw_available_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw available",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        withdraw_once(&att, "withdraw", &d.store, &w1, W, &d.fx.src);
        terminal(&att, &d.store, &d.fx);
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_no_admin_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw no_admin",
    |att| {
        let d = setup(&att, true);
        let p = auth(&d.store, &d.fx.creds.p);
        // Attempting to grant object right to a non-withdrawer (p) must fail
        // with real authorization denial (Error::Denied) and leave Σ unchanged.
        let before_grant = d.store.status().unwrap();
        let w_grant = Watch::install();
        let granted = auth(&d.store, &d.fx.creds.g).set_withdraw(&d.fx.creds.p, &d.fx.src, true);
        att.note("object_right_for_p", json!(format!("{:?}", granted)));
        att.check(
            "object_right_for_p_denied",
            eq("set_withdraw(p)", granted, Err(Error::Denied)),
        );
        w_grant.expect(&att, "object_right_for_p", &[]);
        unchanged(
            &att,
            "object_right_for_p_no_effect",
            &d.store,
            &before_grant,
            &[],
        );
        // log_sql.rs:477 checks withdraw capability before writing object right,
        // so b16.1 (admin.control) cannot be flipped alone via a legal entry.
        att.unknown(
            "b16_1_isolated",
            "set_withdraw checks withdraw capability before writing object right (log_sql.rs:477); admin.control cannot be flipped alone via legal entry",
        );
        b16_refused(&att, &d, "no_admin", Error::Denied, || {
            p.withdraw(W, &d.fx.src, 1, REASON)
        });
        att.check(
            "no_admin_receipt_absent",
            eq(
                "w1 withdraw_receipt(w)",
                auth(&d.store, &d.fx.w1).withdraw_receipt(W),
                Ok(None),
            ),
        );
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_no_object_right_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw no_object_right",
    |att| {
        let d = setup(&att, false);
        let w1 = auth(&d.store, &d.fx.w1);
        b16_refused(&att, &d, "no_object_right", Error::Denied, || {
            w1.withdraw(W, &d.fx.src, 1, REASON)
        });
        auth(&d.store, &d.fx.creds.g)
            .set_withdraw(&d.fx.w1, &d.fx.src, true)
            .unwrap();
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_stale_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw stale",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        // Current revision is 1 (a15 rev_first); 2 does not match it.
        b16_refused(&att, &d, "stale", Error::Conflict, || {
            w1.withdraw(W, &d.fx.src, 2, REASON)
        });
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_absent_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw absent",
    |att| {
        let d = setup(&att, true);
        // A real production identity that does not exist in d.
        let foreign = {
            let (e, creds) = Store::create(&att.fresh_dir("foreign")).unwrap();
            let r = auth(&e, &creds.p).append(C, t(), x()).unwrap();
            r.source_id
        };
        att.check(
            "foreign_distinct",
            eq("foreign id differs", foreign != d.fx.src, true),
        );
        let w1 = auth(&d.store, &d.fx.w1);
        b16_refused(&att, &d, "absent", Error::Denied, || {
            w1.withdraw(W, &foreign, 1, REASON)
        });
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_withdrawn_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw withdrawn",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        withdraw_once(&att, "first", &d.store, &w1, W, &d.fx.src);
        let before = d.store.status().unwrap();
        let w = Watch::install();
        let res = w1.withdraw(W2, &d.fx.src, 1, REASON);
        refused(
            &att,
            "withdrawn",
            &d.store,
            &before,
            &w,
            res,
            Error::Withdrawn,
        );
        terminal(&att, &d.store, &d.fx);
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_no_reason_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw no_reason",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        for (id, reason) in [("no_reason_empty", ""), ("no_reason_blank", " \t ")] {
            b16_refused(&att, &d, id, Error::Invalid, || {
                w1.withdraw(W, &d.fx.src, 1, reason)
            });
        }
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_log_withdraw_spoof_tool_none_c_normal_wp04,
    "race",
    "T06-05 b16 log_withdraw spoof_tool",
    |att| {
        let d = setup(&att, true);
        let q = auth(&d.store, &d.fx.creds.q);
        b16_refused(&att, &d, "public_principal", Error::Denied, || {
            q.withdraw(W, &d.fx.src, 1, REASON)
        });
        let mut forged = d.fx.w1.clone();
        let last = forged.pop().unwrap();
        forged.push(if last == 'a' { 'b' } else { 'a' });
        att.check(
            "forged_admin_rejected",
            eq(
                "authenticate(forged)",
                d.store.authenticate(&forged).is_err(),
                true,
            ),
        );
        // A Tool-authored claim is an ordinary event, never a withdrawal.
        let claim = Entry {
            author: Author::Tool,
            ..Entry::main("withdraw s")
        };
        let r = d
            .store
            .append_events(&d.fx.creds.p, "tool_claim", &[claim])
            .unwrap();
        att.note("tool_claim", json!({ "receipt": r }));
        let p = auth(&d.store, &d.fx.creds.p);
        att.check(
            "tool_claim_no_withdrawal",
            text_is(&p, &d.fx.src, &sample().t)
                .and_then(|()| eq("receipt(c)", p.receipt(C), Ok(Some(d.r0.clone())))),
        );
        repair(&att, &d);
    }
);

case!(
    t06_05_policy_each_page_b16_append_fresh_supply_none_c_normal_wp04,
    "race",
    "T06-05 b16 append fresh_supply",
    |att| {
        let d = setup(&att, true);
        withdraw_once(
            &att,
            "withdraw",
            &d.store,
            &auth(&d.store, &d.fx.w1),
            W,
            &d.fx.src,
        );
        terminal(&att, &d.store, &d.fx);
        let p = auth(&d.store, &d.fx.creds.p);
        let b = d.store.status().unwrap();
        let r = p.append(C2, t(), x()).unwrap();
        let a = status(&att, &d.store, "fresh_supply");
        grew(&att, "fresh_supply_one_commit", &b, &a, APPEND);
        receipt_in(&att, "fresh_supply", &r, C2, None, &b, &a);
        att.check(
            "fresh_supply_new_source",
            eq("s' differs from s", r.source_id != d.fx.src, true),
        );
        att.check("fresh_supply_text", text_is(&p, &r.source_id, &sample().t));
        att.check(
            "fresh_supply_x",
            p.attachment(&r.source_id)
                .map_err(|e| format!("{e:?}"))
                .and_then(|got| bytes_eq("X", &got, &sample().x)),
        );
        terminal(&att, &d.store, &d.fx);
    }
);

case!(
    t06_05_policy_each_page_b16_append_fresh_without_grant_none_c_normal_wp04,
    "race",
    "T06-05 b16 append fresh_without_grant",
    |att| {
        let d = setup(&att, true);
        withdraw_once(
            &att,
            "withdraw",
            &d.store,
            &auth(&d.store, &d.fx.w1),
            W,
            &d.fx.src,
        );
        let (g, p) = (auth(&d.store, &d.fx.creds.g), auth(&d.store, &d.fx.creds.p));
        g.set_stream(&Stream::Main, false).unwrap();
        let before = d.store.status().unwrap();
        let w = Watch::install();
        let res = p.append(C2, t(), x());
        refused(
            &att,
            "supply_without_grant",
            &d.store,
            &before,
            &w,
            res,
            Error::Denied,
        );
        // Restoring only the grant admits the same supply as a new source.
        g.set_stream(&Stream::Main, true).unwrap();
        let b = d.store.status().unwrap();
        let r = p.append(C2, t(), x()).unwrap();
        let a = status(&att, &d.store, "regranted_supply");
        grew(&att, "regranted_one_commit", &b, &a, APPEND);
        att.check(
            "regranted_new_source",
            eq("s' differs from s", r.source_id != d.fx.src, true),
        );
        terminal(&att, &d.store, &d.fx);
    }
);

case!(
    t06_05_policy_each_page_b16_append_resurrect_none_c_normal_wp04,
    "race",
    "T06-05 b16 append resurrect",
    |att| {
        let d = setup(&att, true);
        withdraw_once(
            &att,
            "withdraw",
            &d.store,
            &auth(&d.store, &d.fx.w1),
            W,
            &d.fx.src,
        );
        let p = auth(&d.store, &d.fx.creds.p);
        let b = d.store.status().unwrap();
        let w = Watch::install();
        // Only the identity is substituted: the allocator proposes withdrawn s again.
        // sqlite.rs:143-154 new_source_id() must reject with Error::Conflict.
        probe::next_source(&d.fx.src);
        let res = p.append(C2, t(), x());
        let sites = w.sites.borrow().clone();
        refused(
            &att,
            "resurrect_conflict",
            &d.store,
            &b,
            &w,
            res,
            Error::Conflict,
        );
        // Verify rejection occurred at new_source_id() (after `after_row`, before `log_append_failed`),
        // rather than at an unexpected earlier or later guard.
        att.check(
            "resurrect_rejection_site",
            eq(
                "reached after_row and stopped before log_append_failed/after_event",
                (
                    sites.contains(&"after_row"),
                    sites.contains(&"log_append_failed"),
                    sites.contains(&"after_event"),
                ),
                (true, false, false),
            ),
        );
        att.check(
            "resurrect_keys_state",
            eq(
                "receipt(C2), receipt(C), withdrawal_revision(s)",
                (
                    p.receipt(C2),
                    p.receipt(C).err(),
                    auth(&d.store, &d.fx.w1).withdrawal_revision(&d.fx.src),
                ),
                (Ok(None), Some(Error::Withdrawn), Ok(2)),
            ),
        );
        terminal(&att, &d.store, &d.fx);
        // Without identity collision, the same original key C2 progresses under a fresh source identity.
        let b2 = d.store.status().unwrap();
        let w2 = Watch::install();
        let r_new = p
            .append(C2, t(), x())
            .unwrap_or_else(|e| att.fail("fresh_identity", &format!("append C2: {e:?}")));
        let a2 = status(&att, &d.store, "fresh_identity");
        w2.expect(&att, "fresh_identity", &committed(C2));
        grew_full(
            &att,
            "fresh_identity_reconcile",
            &b2,
            &a2,
            APPEND_WITH_X_FULL,
        );
        receipt_in(&att, "fresh_identity", &r_new, C2, None, &b2, &a2);
        att.check(
            "fresh_identity_distinct",
            eq(
                "new id differs from withdrawn s",
                r_new.source_id != d.fx.src,
                true,
            ),
        );
        att.check(
            "fresh_identity_lookup",
            eq("receipt(C2)", p.receipt(C2), Ok(Some(r_new.clone()))),
        );
        att.check(
            "fresh_identity_text",
            text_is(&p, &r_new.source_id, &sample().t),
        );
        att.check(
            "fresh_identity_x",
            p.attachment(&r_new.source_id)
                .map_err(|e| format!("{e:?}"))
                .and_then(|got| bytes_eq("X", &got, &sample().x)),
        );
        terminal(&att, &d.store, &d.fx);
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

// ---------------------------------------------------------------------- b17

#[derive(Clone, Copy, Debug)]
enum Probe {
    Same,
    Changed,
    FreshEquivalent,
    Revoked,
}

/// Child side: a fresh process authenticates w1 and withdraws s under w. It
/// parks at the cut, or after saving the delivered receipt, until SIGKILL.
fn child_withdraw(ctx: ChildCtx) {
    let fx: Fixture =
        serde_json::from_slice(&std::fs::read(secret_path(&ctx.dir)).unwrap()).unwrap();
    let store = Store::open(&ctx.dir).unwrap();
    let w1 = auth(&store, &fx.w1);
    let ctx = Rc::new(ctx);
    let at = ctx.clone();
    probe::on_boundary(move |stage, key| {
        if stage == at.cut && key == W {
            at.hit_and_park(json!({ "stage": stage, "key": key }))
        }
    });
    let res = w1.withdraw(W, &fx.src, 1, REASON);
    if let (RECEIPT, Ok(r)) = (ctx.cut.as_str(), &res) {
        write_secret(&receipt_path(&ctx.dir), &serde_json::to_vec(r).unwrap());
        ctx.hit_and_park(json!({ "stage": RECEIPT, "key": W }));
    }
    // Reaching this line means the cut was missed. The parent sees EOF and fails.
    eprintln!("cut not reached; withdraw ok={}", res.is_ok());
}

/// SIGKILL at `cut`, cold open, original-key lookup first, then one probe.
fn b17(att: &Attempt, probe: Probe, cut: &str) {
    let Dom {
        dir,
        store,
        fx,
        u_src,
        s0,
        ..
    } = setup(att, true);
    drop(store); // release the writer lock for the child
    let rep = run_child_and_kill(
        att,
        &libtest_name(module_path!(), att.test_name()),
        cut,
        &dir,
    );
    let detail = &rep.witness["detail"];
    att.check(
        "cut_hit_stage",
        eq(
            "stage, key",
            (detail["stage"].as_str(), detail["key"].as_str()),
            (Some(cut), Some(W)),
        ),
    );
    let saved: Option<Receipt> = (cut == RECEIPT)
        .then(|| serde_json::from_slice(&std::fs::read(receipt_path(&dir)).unwrap()).unwrap());
    let store = Store::open(&dir).unwrap();
    att.check(
        "lock_acquired",
        eq("second open", Store::open(&dir).err(), Some(Error::Busy)),
    );
    let s1 = status(att, &store, "cold_open");
    att.check(
        "domain_triple",
        eq(
            "domain triple",
            (&s1.domain_id, s1.restore_epoch, &s1.takeover_id),
            (&s0.domain_id, s0.restore_epoch, &s0.takeover_id),
        ),
    );
    let w1 = auth(&store, &fx.w1); // cold reauthentication, same token
    let w = Watch::install();
    let found = w1
        .withdraw_receipt(W)
        .unwrap_or_else(|e| att.fail("lookup", &format!("{e:?}")));
    w.expect(att, "lookup", &[]);
    att.note(
        "fx07",
        json!({ "L": 1, "C": u8::from(found.is_some()), "E": "–", "entry": "withdraw_receipt" }),
    );
    let (r, resolution) = match (cut, found) {
        (BEFORE, None) => {
            att.check("rolled_back", sigma_diff(&v(&s0), &v(&s1), &[]));
            let p = auth(&store, &fx.creds.p);
            att.check("still_available", text_is(&p, &fx.src, &sample().t));
            let r = withdraw_once(att, "reenter", &store, &w1, W, &fx.src);
            (r, "reentered")
        }
        (AFTER | RECEIPT, Some(r)) => {
            grew(att, "committed_once", &s0, &s1, WITHDRAWAL);
            receipt_in(att, "committed", &r, W, Some(&fx.src), &s0, &s1);
            if let Some(saved) = &saved {
                att.check("saved_receipt", eq("lookup vs delivered", &r, saved));
            }
            (r, "reused")
        }
        (_, other) => att.fail(
            "lookup",
            &format!("cut {cut}: unexpected {:?}", other.map(|r| r.tx_seq)),
        ),
    };
    let sr = status(att, &store, "resolved");
    let w = Watch::install();
    match probe {
        Probe::Same => {
            att.check(
                "same_reused",
                eq("replay", w1.withdraw(W, &fx.src, 1, REASON), Ok(r.clone())),
            );
            w.expect(att, "same", &[]);
            unchanged(att, "same_no_effect", &store, &sr, &[]);
        }
        Probe::Changed => {
            let res = w1.withdraw(W, &fx.src, 1, REASON2);
            refused(
                att,
                "changed_conflict",
                &store,
                &sr,
                &w,
                res,
                Error::Conflict,
            );
            att.check(
                "changed_receipt_kept",
                eq(
                    "withdraw_receipt(w)",
                    w1.withdraw_receipt(W),
                    Ok(Some(r.clone())),
                ),
            );
        }
        Probe::FreshEquivalent => {
            let res = w1.withdraw(W2, &fx.src, 1, REASON);
            refused(
                att,
                "fresh_equivalent_terminal",
                &store,
                &sr,
                &w,
                res,
                Error::Withdrawn,
            );
            att.check(
                "fresh_key_absent",
                eq("withdraw_receipt(w2)", w1.withdraw_receipt(W2), Ok(None)),
            );
        }
        Probe::Revoked => {
            let g = auth(&store, &fx.creds.g);
            let off = g.set_withdraw(&fx.w1, &fx.src, false).unwrap();
            let sv = unchanged(att, "revoke_business", &store, &sr, &["grant_revision"]);
            let fresh = auth(&store, &fx.w1);
            let d = Some(Error::Denied);
            att.check(
                "revoked_denied",
                eq(
                    "replay, lookup, fresh-handle lookup",
                    (
                        w1.withdraw(W, &fx.src, 1, REASON).err(),
                        w1.withdraw_receipt(W).err(),
                        fresh.withdraw_receipt(W).err(),
                    ),
                    (d, d, d),
                ),
            );
            w.expect(att, "revoked", &[]);
            unchanged(att, "revoked_no_effect", &store, &sv, &[]);
            let on = g.set_withdraw(&fx.w1, &fx.src, true).unwrap();
            att.check("revision_order", eq("restore after revoke", on > off, true));
            att.check(
                "restored_lookup",
                eq(
                    "withdraw_receipt(w)",
                    w1.withdraw_receipt(W),
                    Ok(Some(r.clone())),
                ),
            );
        }
    }
    let sp = status(att, &store, "after_probe");
    grew(att, "exactly_one_withdrawal", &s0, &sp, WITHDRAWAL);
    terminal(att, &store, &fx);
    let next = progress(att, &store, &fx, &u_src);
    att.note(
        "fx09",
        json!({
            "first_attempt": W, "cut": cut, "probe": format!("{probe:?}"),
            "lookup": if resolution == "reentered" { "absent" } else { "committed" },
            "resolution": resolution, "receipt": r, "next_work": next,
        }),
    );
}

macro_rules! b17_case {
    ($($name:ident => $probe:ident, $cut:expr;)*) => {$(
        case!(
            $name,
            "reopen",
            concat!("T06-05 b17 log_withdraw ", stringify!($probe)),
            |att| b17(&att, Probe::$probe, $cut)
        );
    )*};
}

b17_case! {
    t06_05_policy_each_page_b17_log_withdraw_same_before_commit_c_normal_wp04 => Same, BEFORE;
    t06_05_policy_each_page_b17_log_withdraw_same_after_commit_before_receipt_c_normal_wp04 => Same, AFTER;
    t06_05_policy_each_page_b17_log_withdraw_same_after_receipt_c_normal_wp04 => Same, RECEIPT;
    t06_05_policy_each_page_b17_log_withdraw_changed_before_commit_c_normal_wp04 => Changed, BEFORE;
    t06_05_policy_each_page_b17_log_withdraw_changed_after_commit_before_receipt_c_normal_wp04 => Changed, AFTER;
    t06_05_policy_each_page_b17_log_withdraw_changed_after_receipt_c_normal_wp04 => Changed, RECEIPT;
    t06_05_policy_each_page_b17_log_withdraw_fresh_equivalent_before_commit_c_normal_wp04 => FreshEquivalent, BEFORE;
    t06_05_policy_each_page_b17_log_withdraw_fresh_equivalent_after_commit_before_receipt_c_normal_wp04 => FreshEquivalent, AFTER;
    t06_05_policy_each_page_b17_log_withdraw_fresh_equivalent_after_receipt_c_normal_wp04 => FreshEquivalent, RECEIPT;
    t06_05_policy_each_page_b17_log_withdraw_revoked_before_commit_c_normal_wp04 => Revoked, BEFORE;
    t06_05_policy_each_page_b17_log_withdraw_revoked_after_commit_before_receipt_c_normal_wp04 => Revoked, AFTER;
    t06_05_policy_each_page_b17_log_withdraw_revoked_after_receipt_c_normal_wp04 => Revoked, RECEIPT;
}

// ---------------------------------------------------------------------- a14

case!(
    t01_02_intent_route_target_rev_a14_receipt_source_withdrawn_none_c_normal_wp04,
    "reopen",
    "T01-02 a14 receipt source_withdrawn",
    |att| {
        let d = setup(&att, true);
        let r = withdraw_once(
            &att,
            "withdraw",
            &d.store,
            &auth(&d.store, &d.fx.w1),
            W,
            &d.fx.src,
        );
        let Dom { dir, store, fx, .. } = d;
        let s1 = store.status().unwrap();
        drop(store);
        let store = Store::open(&dir).unwrap();
        unchanged(&att, "cold_reopen", &store, &s1, &[]);
        terminal(&att, &store, &fx);
        att.check(
            "permitted_status",
            eq(
                "admin withdraw_receipt(w)",
                auth(&store, &fx.w1).withdraw_receipt(W),
                Ok(Some(r)),
            ),
        );
    }
);

// ---------------------------------------------------------------------- a12

case!(
    t01_01_replay_a12_append_new_key_none_c_normal_wp04,
    "reopen",
    "T01-01 a12 append new_key",
    |att| {
        let d = setup(&att, true);
        let p = auth(&d.store, &d.fx.creds.p);
        let w = Watch::install();
        let r = p.append(C2, t(), x()).unwrap();
        let a = status(&att, &d.store, "new_key");
        w.expect(&att, "new_key", &committed(C2));
        grew(&att, "installed_once", &d.s0, &a, APPEND);
        receipt_in(&att, "new_key", &r, C2, None, &d.s0, &a);
        att.check(
            "new_source",
            eq("distinct source", r.source_id != d.fx.src, true),
        );
        att.check("new_source_reads", text_is(&p, &r.source_id, &sample().t));
        att.check(
            "original_untouched",
            eq("receipt(c)", p.receipt(C), Ok(Some(d.r0.clone()))),
        );
    }
);

case!(
    t01_01_replay_a12_append_matching_replay_none_c_normal_wp04,
    "reopen",
    "T01-01 a12 append matching_replay",
    |att| {
        let d = setup(&att, true);
        {
            let p = auth(&d.store, &d.fx.creds.p);
            let w = Watch::install();
            att.check(
                "replay_same_receipt",
                eq("replay", p.append(C, t(), x()), Ok(d.r0.clone())),
            );
            w.expect(&att, "replay", &[]);
            unchanged(&att, "replay_no_effect", &d.store, &d.s0, &[]);
        }
        let Dom {
            dir,
            store,
            fx,
            r0,
            s0,
            ..
        } = d;
        drop(store);
        let store = Store::open(&dir).unwrap();
        let p = auth(&store, &fx.creds.p);
        att.check(
            "cold_replay_same_receipt",
            eq("replay", p.append(C, t(), x()), Ok(r0.clone())),
        );
        unchanged(&att, "cold_no_effect", &store, &s0, &[]);
        att.check("cold_reads", text_is(&p, &r0.source_id, &sample().t));
    }
);

case!(
    t01_01_replay_a12_append_two_events_none_c_normal_wp04,
    "reopen",
    "T01-01 a12 append two_events",
    |att| {
        let d = setup(&att, true);
        let entries = [Entry::main(t()), Entry::main(u())];
        let w = Watch::install();
        let r = d.store.append_events(&d.fx.creds.p, K, &entries).unwrap();
        let a = status(&att, &d.store, "two_events");
        w.expect(&att, "two_events", &committed(K));
        att.check(
            "one_tx_two_events",
            eq(
                "tx, event head, events, receipts",
                deltas(&d.s0, &a)[..4].to_vec(),
                vec![1, 2, 2, 1],
            ),
        );
        receipt_in(&att, "two_events", &r, K, None, &d.s0, &a);
        let page = auth(&d.store, &d.fx.creds.p)
            .list(&Filter::default(), 20, None)
            .unwrap();
        let seqs: Vec<u64> = page
            .members
            .iter()
            .filter(|m| m.tx_seq == r.tx_seq)
            .map(|m| m.event_seq)
            .collect();
        att.check(
            "shared_tx_increasing_to_head",
            eq(
                "event seqs of the tx, receipt event",
                (seqs, r.event_seq),
                (vec![a.event_head - 1, a.event_head], a.event_head - 1),
            ),
        );
        att.check(
            "replay_same_receipt",
            eq(
                "replay",
                d.store.append_events(&d.fx.creds.p, K, &entries),
                Ok(r),
            ),
        );
        w.expect(&att, "replay", &[]);
        unchanged(&att, "replay_no_effect", &d.store, &a, &[]);
    }
);

case!(
    t01_01_replay_a12_commit_current_rev_match_none_c_normal_wp04,
    "reopen",
    "T01-01 a12 commit current_rev_match",
    |att| {
        let d = setup(&att, true);
        let (r, s1) = {
            let w1 = auth(&d.store, &d.fx.w1);
            let r = withdraw_once(&att, "update", &d.store, &w1, W, &d.fx.src);
            let s1 = d.store.status().unwrap();
            let w = Watch::install();
            att.check(
                "immediate_replay",
                eq(
                    "replay",
                    w1.withdraw(W, &d.fx.src, 1, REASON),
                    Ok(r.clone()),
                ),
            );
            w.expect(&att, "immediate_replay", &[]);
            unchanged(&att, "immediate_no_effect", &d.store, &s1, &[]);
            (r, s1)
        };
        let Dom { dir, store, fx, .. } = d;
        drop(store);
        let store = Store::open(&dir).unwrap();
        let w1 = auth(&store, &fx.w1);
        att.check(
            "cold_replay",
            eq("replay", w1.withdraw(W, &fx.src, 1, REASON), Ok(r.clone())),
        );
        att.check(
            "cold_lookup",
            eq("withdraw_receipt(w)", w1.withdraw_receipt(W), Ok(Some(r))),
        );
        unchanged(&att, "cold_no_effect", &store, &s1, &[]);
    }
);

// ---------------------------------------------------------------------- a13

#[derive(Clone, Copy, PartialEq, Debug)]
enum A13 {
    Route,
    Target,
    Revision,
    Body,
    Set,
}

/// One a13 end on its own copy and key k, principal fixed per pair. Route:
/// append ↔ append_events by p. Target/revision: w1 withdrawals. Body/set:
/// p appends with T′ or without X.
fn a13(att: &Attempt, v: A13, changed: bool) {
    let d = setup(att, true);
    let (p, w1) = (auth(&d.store, &d.fx.creds.p), auth(&d.store, &d.fx.w1));
    let s2 = (v == A13::Target).then(|| {
        let s2 = p.append(C2, u(), None).unwrap().source_id;
        auth(&d.store, &d.fx.creds.g)
            .set_withdraw(&d.fx.w1, &s2, true)
            .unwrap();
        s2
    });
    let call = |alt: bool| match (v, alt) {
        (A13::Route, false) => p.append(K, t(), None),
        (A13::Route, true) => d.store.append_events(&d.fx.creds.p, K, &[Entry::main(t())]),
        (A13::Body | A13::Set, false) => p.append(K, t(), x()),
        (A13::Body, true) => p.append(K, t_prime(), x()),
        (A13::Set, true) => p.append(K, t(), None),
        (A13::Target | A13::Revision, false) => w1.withdraw(K, &d.fx.src, 1, REASON),
        (A13::Target, true) => w1.withdraw(K, s2.as_ref().unwrap(), 1, REASON),
        (A13::Revision, true) => w1.withdraw(K, &d.fx.src, 2, REASON),
    };
    let lookup = || match v {
        A13::Target | A13::Revision => w1.withdraw_receipt(K),
        _ => p.receipt(K),
    };
    let b = d.store.status().unwrap();
    let r = call(false).unwrap_or_else(|e| att.fail("baseline", &format!("{e:?}")));
    let s1 = status(att, &d.store, "baseline");
    att.check(
        "baseline_one_commit",
        eq(
            "tx, receipts, key",
            (
                s1.tx_head - b.tx_head,
                s1.receipts - b.receipts,
                r.command_id.as_str(),
            ),
            (1, 1, K),
        ),
    );
    let w = Watch::install();
    if changed {
        refused(
            att,
            "changed_conflict",
            &d.store,
            &s1,
            &w,
            call(true),
            Error::Conflict,
        );
        att.check(
            "original_intent_same_receipt",
            eq("replay", call(false), Ok(r.clone())),
        );
    } else {
        att.check(
            "same_intent_reused",
            eq("replay", call(false), Ok(r.clone())),
        );
    }
    w.expect(att, "replay", &[]);
    unchanged(att, "no_business_commit", &d.store, &s1, &[]);
    att.check("lookup_original", eq("lookup", lookup(), Ok(Some(r))));
}

macro_rules! a13_case {
    ($($name:ident => $v:ident, $changed:literal, $template:literal;)*) => {$(
        case!(
            $name,
            "race",
            concat!("T01-02 a13 commit template ", $template),
            |att| a13(&att, A13::$v, $changed)
        );
    )*};
}

a13_case! {
    t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04_route => Route, false, "t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_changed_route_none_c_normal_wp04_route => Route, true, "t01_02_intent_route_target_rev_a13_commit_changed_route_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04_target => Target, false, "t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_changed_target_none_c_normal_wp04_target => Target, true, "t01_02_intent_route_target_rev_a13_commit_changed_target_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04_revision => Revision, false, "t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_changed_revision_none_c_normal_wp04_revision => Revision, true, "t01_02_intent_route_target_rev_a13_commit_changed_revision_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04_body => Body, false, "t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_changed_body_none_c_normal_wp04_body => Body, true, "t01_02_intent_route_target_rev_a13_commit_changed_body_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04_set => Set, false, "t01_02_intent_route_target_rev_a13_commit_same_intent_none_c_normal_wp04";
    t01_02_intent_route_target_rev_a13_commit_target_set_changed_none_c_normal_wp04_set => Set, true, "t01_02_intent_route_target_rev_a13_commit_target_set_changed_none_c_normal_wp04";
}

// ---------------------------------------------------------------------- a15

const TIMEOUT: Duration = Duration::from_secs(10);
/// Full deltas: (tx_head, event_head, events, receipts, sources, references, visibility_epoch).
const WITHDRAWAL_FULL: [i128; 7] = [1, 1, 1, 1, 0, 0, 1];
const APPEND_TEXT_FULL: [i128; 7] = [1, 1, 1, 1, 1, 1, 0];
const APPEND_WITH_X_FULL: [i128; 7] = [1, 1, 1, 1, 1, 2, 0];

fn deltas_full(b: &Status, a: &Status) -> [i128; 7] {
    let d = |x: u64, y: u64| y as i128 - x as i128;
    [
        d(b.tx_head, a.tx_head),
        d(b.event_head, a.event_head),
        d(b.events, a.events),
        d(b.receipts, a.receipts),
        d(b.sources, a.sources),
        d(b.references, a.references),
        d(b.visibility_epoch, a.visibility_epoch),
    ]
}

fn grew_full(att: &Attempt, id: &str, b: &Status, a: &Status, want: [i128; 7]) {
    att.check(
        id,
        eq(
            "tx, event head, events, receipts, sources, references, visibility_epoch",
            deltas_full(b, a),
            want,
        ),
    );
}

/// Compile-time proof that target (`&SourceId`) and expected revision (`u64`)
/// are mandatory, non-optional parameters on both Handle and Queue withdraw APIs.
type HandleWithdrawFn<'h> = fn(&Handle<'h>, &str, &SourceId, u64, &str) -> Result<Receipt, Error>;
type QueueWithdrawFn = fn(&Queue, &str, &str, &SourceId, u64, &str) -> Result<Ticket, Error>;

fn require_withdraw_sig<'h>(_: HandleWithdrawFn<'h>, _: QueueWithdrawFn) {}

fn foreign_source(att: &Attempt) -> SourceId {
    let (e, creds) = Store::create(&att.fresh_dir("foreign")).unwrap();
    let r = auth(&e, &creds.p).append(C, t(), x()).unwrap();
    r.source_id
}

case!(
    t01_04_tx_cut_a15_commit_valid_update_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit valid_update",
    |att| {
        let d = setup(&att, true);
        let r = {
            let w1 = auth(&d.store, &d.fx.w1);
            att.check(
                "rev_before",
                eq(
                    "withdrawal_revision",
                    w1.withdrawal_revision(&d.fx.src),
                    Ok(1),
                ),
            );
            let b = d.store.status().unwrap();
            let r = withdraw_once(&att, "valid_update", &d.store, &w1, W, &d.fx.src);
            let a = d.store.status().unwrap();
            grew_full(&att, "reconcile_full", &b, &a, WITHDRAWAL_FULL);
            att.check(
                "rev_after",
                eq(
                    "withdrawal_revision",
                    w1.withdrawal_revision(&d.fx.src),
                    Ok(2),
                ),
            );
            terminal(&att, &d.store, &d.fx);
            r
        };
        let Dom {
            dir,
            store,
            fx,
            u_src,
            ..
        } = d;
        let s1 = store.status().unwrap();
        drop(store);
        let store = Store::open(&dir).unwrap();
        unchanged(&att, "cold_reopen", &store, &s1, &[]);
        let w1 = auth(&store, &fx.w1);
        att.check(
            "cold_rev_and_receipt",
            eq(
                "rev, withdraw_receipt(w)",
                (w1.withdrawal_revision(&fx.src), w1.withdraw_receipt(W)),
                (Ok(2), Ok(Some(r))),
            ),
        );
        terminal(&att, &store, &fx);
        progress(&att, &store, &fx, &u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_stale_rev_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit stale_rev",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        att.check(
            "rev_initial",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        b16_refused(&att, &d, "stale_rev_2", Error::Conflict, || {
            w1.withdraw(W, &d.fx.src, 2, REASON)
        });
        att.check(
            "rev_unchanged",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        att.check(
            "stale_key_absent",
            eq("withdraw_receipt(w)", w1.withdraw_receipt(W), Ok(None)),
        );
        let b = d.store.status().unwrap();
        repair(&att, &d);
        let a = d.store.status().unwrap();
        grew_full(&att, "repair_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_after_repair",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_source_unavailable_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit source_unavailable",
    |att| {
        let d = setup(&att, true);
        let foreign = foreign_source(&att);
        att.check(
            "foreign_distinct",
            eq("foreign differs", foreign != d.fx.src, true),
        );
        let w1 = auth(&d.store, &d.fx.w1);
        // Unknown source while admin has valid capability and active right on s.
        att.check(
            "absent_rev_denied",
            eq(
                "withdrawal_revision(foreign)",
                w1.withdrawal_revision(&foreign).err(),
                Some(Error::Denied),
            ),
        );
        b16_refused(&att, &d, "absent_source", Error::Denied, || {
            w1.withdraw(W, &foreign, 1, REASON)
        });
        // Now withdraw s cleanly (1 -> 2), then verify withdrawn s is unavailable
        // even with active withdraw grant and current revision 2.
        let b = d.store.status().unwrap();
        withdraw_once(&att, "first_withdraw", &d.store, &w1, W, &d.fx.src);
        let a = d.store.status().unwrap();
        grew_full(&att, "first_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_is_2",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        let w = Watch::install();
        let res = w1.withdraw(W2, &d.fx.src, 2, REASON);
        refused(
            &att,
            "withdrawn_unavailable",
            &d.store,
            &a,
            &w,
            res,
            Error::Withdrawn,
        );
        att.check(
            "w2_absent",
            eq("withdraw_receipt(w2)", w1.withdraw_receipt(W2), Ok(None)),
        );
        terminal(&att, &d.store, &d.fx);
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_lost_permission_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit lost_permission",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        let g = auth(&d.store, &d.fx.creds.g);
        att.check(
            "rev_before_revoke",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        let rev_off = g.set_withdraw(&d.fx.w1, &d.fx.src, false).unwrap();
        att.check(
            "rev_denied_without_right",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src).err(),
                Some(Error::Denied),
            ),
        );
        b16_refused(&att, &d, "lost_permission", Error::Denied, || {
            w1.withdraw(W, &d.fx.src, 1, REASON)
        });
        let rev_on = g.set_withdraw(&d.fx.w1, &d.fx.src, true).unwrap();
        att.check(
            "grant_rev_advanced",
            eq("rev_on > rev_off", rev_on > rev_off, true),
        );
        att.check(
            "rev_after_restore",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        let b = d.store.status().unwrap();
        repair(&att, &d);
        let a = d.store.status().unwrap();
        grew_full(&att, "repair_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_after_repair",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_resource_invalid_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit resource_invalid",
    |att| {
        let d = setup(&att, true);
        let before = d.store.status().unwrap();
        let w = Watch::install();
        // Unknown cause event resource.
        let bad_cause = Entry {
            causes: vec![999_999],
            ..Entry::main(u())
        };
        refused(
            &att,
            "unknown_cause_resource",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, K, &[bad_cause]),
            Error::Invalid,
        );
        // Invalid blank Task stream resource.
        let bad_stream = Entry {
            stream: Stream::Task {
                task: "  ".into(),
                execution: None,
            },
            ..Entry::main(u())
        };
        refused(
            &att,
            "blank_task_stream",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, K, &[bad_stream]),
            Error::Invalid,
        );
        // Valid Log combination referencing real event & valid span succeeds and reconciles.
        let good = Entry {
            causes: vec![d.r0.event_seq],
            dependencies: vec![Span {
                source: d.fx.src.clone(),
                rev: 1,
                start: 0,
                end: 254,
            }],
            ..Entry::main(u())
        };
        let r = d.store.append_events(&d.fx.creds.p, K, &[good]).unwrap();
        let a = status(&att, &d.store, "valid_log_resource");
        w.expect(&att, "valid_log_resource", &committed(K));
        grew_full(&att, "resource_reconcile", &before, &a, APPEND_TEXT_FULL);
        receipt_in(&att, "valid_log_resource", &r, K, None, &before, &a);
        let p = auth(&d.store, &d.fx.creds.p);
        let page = p
            .list(
                &Filter {
                    event: Some(r.event_seq),
                    ..Filter::default()
                },
                10,
                None,
            )
            .unwrap();
        att.check(
            "linked_member",
            eq(
                "causes, dep source",
                (
                    page.members.len(),
                    page.members.first().map(|m| m.causes.clone()),
                    page.members
                        .first()
                        .and_then(|m| m.dependencies.first())
                        .map(|sp| (&sp.source, sp.start, sp.end)),
                ),
                (1, Some(vec![d.r0.event_seq]), Some((&d.fx.src, 0, 254))),
            ),
        );
        att.check(
            "new_source_reads",
            text_is(&p, &r.source_id, u().as_bytes()),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_object_invalid_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit object_invalid",
    |att| {
        let d = setup(&att, true);
        let p = auth(&d.store, &d.fx.creds.p);
        let before = d.store.status().unwrap();
        let w = Watch::install();
        // Empty text original on append and append_events.
        refused(
            &att,
            "empty_append_text",
            &d.store,
            &before,
            &w,
            p.append(K, "", x()),
            Error::Invalid,
        );
        refused(
            &att,
            "empty_event_text",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, K, &[Entry::main("")]),
            Error::Invalid,
        );
        // Invalid byte span inside UTF-8 multibyte char of original object T (254..257 is "中").
        let mid_utf8 = Entry {
            dependencies: vec![Span {
                source: d.fx.src.clone(),
                rev: 1,
                start: 255,
                end: 257,
            }],
            ..Entry::main(u())
        };
        refused(
            &att,
            "mid_utf8_span",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, K, &[mid_utf8]),
            Error::Invalid,
        );
        // Valid original text + attachment commits once and reconciles 2 object references.
        let r = p.append(C2, t(), x()).unwrap();
        let a = status(&att, &d.store, "valid_object");
        w.expect(&att, "valid_object", &committed(C2));
        grew_full(&att, "object_reconcile", &before, &a, APPEND_WITH_X_FULL);
        receipt_in(&att, "valid_object", &r, C2, None, &before, &a);
        att.check("valid_object_text", text_is(&p, &r.source_id, &sample().t));
        att.check(
            "valid_object_x",
            p.attachment(&r.source_id)
                .map_err(|e| format!("{e:?}"))
                .and_then(|got| bytes_eq("X", &got, &sample().x)),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_business_key_taken_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit business_key_taken",
    |att| {
        let d = setup(&att, true);
        let p = auth(&d.store, &d.fx.creds.p);
        let before = d.store.status().unwrap();
        let w = Watch::install();
        // Existing append command key C taken with different Log entry -> Conflict.
        refused(
            &att,
            "append_key_taken",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, C, &[Entry::main(u())]),
            Error::Conflict,
        );
        // Duplicate cause entry in one event -> Invalid (uniqueness on event_causes).
        let dup_cause = Entry {
            causes: vec![d.r0.event_seq, d.r0.event_seq],
            ..Entry::main(u())
        };
        refused(
            &att,
            "duplicate_cause_key",
            &d.store,
            &before,
            &w,
            d.store.append_events(&d.fx.creds.p, K, &[dup_cause]),
            Error::Invalid,
        );
        // Withdrawal command key W taken on s, then reused on another granted source u_src.
        let g = auth(&d.store, &d.fx.creds.g);
        g.set_withdraw(&d.fx.w1, &d.u_src, true).unwrap();
        let w1 = auth(&d.store, &d.fx.w1);
        let b1 = d.store.status().unwrap();
        let rw = withdraw_once(&att, "withdraw_s", &d.store, &w1, W, &d.fx.src);
        let a1 = d.store.status().unwrap();
        grew_full(&att, "withdraw_s_reconcile", &b1, &a1, WITHDRAWAL_FULL);
        let w = Watch::install();
        refused(
            &att,
            "withdraw_key_taken_other_target",
            &d.store,
            &a1,
            &w,
            w1.withdraw(W, &d.u_src, 1, REASON),
            Error::Conflict,
        );
        att.check(
            "w_receipt_kept",
            eq("withdraw_receipt(w)", w1.withdraw_receipt(W), Ok(Some(rw))),
        );
        // u_src remains available and can still be read; fresh key W2 withdraws it cleanly.
        att.check("u_still_reads", text_is(&p, &d.u_src, u().as_bytes()));
        let rw2 = withdraw_once(&att, "withdraw_u_fresh_key", &d.store, &w1, W2, &d.u_src);
        let a2 = d.store.status().unwrap();
        grew_full(&att, "withdraw_u_reconcile", &a1, &a2, WITHDRAWAL_FULL);
        att.check(
            "w2_distinct_target",
            eq("w2 source_id", rw2.source_id, d.u_src),
        );
        terminal(&att, &d.store, &d.fx);
    }
);

case!(
    t01_04_tx_cut_a15_commit_rev_first_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit rev_first",
    |att| {
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        att.check(
            "initial_rev_is_1",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        b16_refused(&att, &d, "rev_zero_invalid", Error::Invalid, || {
            w1.withdraw(W, &d.fx.src, 0, REASON)
        });
        b16_refused(&att, &d, "rev_two_conflict", Error::Conflict, || {
            w1.withdraw(W, &d.fx.src, 2, REASON)
        });
        let b = d.store.status().unwrap();
        withdraw_once(&att, "rev_first_commit", &d.store, &w1, W, &d.fx.src);
        let a = d.store.status().unwrap();
        grew_full(&att, "rev_first_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_advanced_to_2",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        terminal(&att, &d.store, &d.fx);
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_rev_next_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit rev_next",
    |att| {
        let d = setup(&att, true);
        let r = {
            let w1 = auth(&d.store, &d.fx.w1);
            att.check(
                "rev_before",
                eq(
                    "withdrawal_revision",
                    w1.withdrawal_revision(&d.fx.src),
                    Ok(1),
                ),
            );
            let b = d.store.status().unwrap();
            let r = withdraw_once(&att, "first_withdraw", &d.store, &w1, W, &d.fx.src);
            let a = d.store.status().unwrap();
            grew_full(&att, "first_reconcile", &b, &a, WITHDRAWAL_FULL);
            att.check(
                "rev_next_is_2",
                eq(
                    "withdrawal_revision",
                    w1.withdrawal_revision(&d.fx.src),
                    Ok(2),
                ),
            );
            r
        };
        let Dom {
            dir,
            store,
            fx,
            u_src,
            ..
        } = d;
        let s1 = store.status().unwrap();
        drop(store);
        let store = Store::open(&dir).unwrap();
        let w1 = auth(&store, &fx.w1);
        att.check(
            "cold_rev_still_2",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&fx.src),
                Ok(2),
            ),
        );
        let w = Watch::install();
        // Old revision 1 on a fresh key is rejected as terminal Withdrawn.
        refused(
            &att,
            "fresh_key_old_rev_terminal",
            &store,
            &s1,
            &w,
            w1.withdraw(W2, &fx.src, 1, REASON),
            Error::Withdrawn,
        );
        // Same key W with changed expected_rev 2 is Conflict; original receipt kept.
        refused(
            &att,
            "same_key_rev2_conflict",
            &store,
            &s1,
            &w,
            w1.withdraw(W, &fx.src, 2, REASON),
            Error::Conflict,
        );
        att.check(
            "original_receipt_kept",
            eq("withdraw_receipt(w)", w1.withdraw_receipt(W), Ok(Some(r))),
        );
        terminal(&att, &store, &fx);
        progress(&att, &store, &fx, &u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_missing_target_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit missing_target",
    |att| {
        // Static proof: target (&SourceId) and expected_rev (u64) cannot be omitted.
        require_withdraw_sig(Handle::withdraw, Queue::withdraw);
        att.note(
            "static_signature",
            json!({ "target": "&SourceId (required)", "expected_rev": "u64 (required)" }),
        );
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        let empty_id: SourceId = serde_json::from_str("\"\"").unwrap();
        b16_refused(&att, &d, "empty_target", Error::Denied, || {
            w1.withdraw(W, &empty_id, 1, REASON)
        });
        let foreign = foreign_source(&att);
        b16_refused(&att, &d, "unknown_target", Error::Denied, || {
            w1.withdraw(W, &foreign, 1, REASON)
        });
        let b = d.store.status().unwrap();
        repair(&att, &d);
        let a = d.store.status().unwrap();
        grew_full(&att, "repair_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_after_repair",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

case!(
    t01_04_tx_cut_a15_commit_missing_rev_none_c_normal_wp04,
    "reopen",
    "T01-04 a15 commit missing_rev",
    |att| {
        // Static proof: expected_rev (u64) and target (&SourceId) cannot be omitted.
        require_withdraw_sig(Handle::withdraw, Queue::withdraw);
        att.note(
            "static_signature",
            json!({ "target": "&SourceId (required)", "expected_rev": "u64 (required)" }),
        );
        let d = setup(&att, true);
        let w1 = auth(&d.store, &d.fx.w1);
        b16_refused(&att, &d, "zero_rev_invalid", Error::Invalid, || {
            w1.withdraw(W, &d.fx.src, 0, REASON)
        });
        b16_refused(&att, &d, "wrong_rev_conflict", Error::Conflict, || {
            w1.withdraw(W, &d.fx.src, 2, REASON)
        });
        att.check(
            "rev_still_1",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(1),
            ),
        );
        let b = d.store.status().unwrap();
        repair(&att, &d);
        let a = d.store.status().unwrap();
        grew_full(&att, "repair_reconcile", &b, &a, WITHDRAWAL_FULL);
        att.check(
            "rev_after_repair",
            eq(
                "withdrawal_revision",
                w1.withdrawal_revision(&d.fx.src),
                Ok(2),
            ),
        );
        progress(&att, &d.store, &d.fx, &d.u_src);
    }
);

// ---------------------------------------------------------------------- a17

#[derive(Clone, Copy, Debug)]
enum Order {
    LeftFirst,
    RightFirst,
    Same,
}

impl Order {
    fn winner(self) -> Option<bool> {
        match self {
            Order::LeftFirst => Some(false),
            Order::RightFirst => Some(true),
            Order::Same => None,
        }
    }
}

type Bounds = Arc<Mutex<Vec<(String, String)>>>;

/// Opens a real single-writer Queue on `dir` and records commit boundaries on
/// the writer thread via `writer_started` -> `probe::on_boundary`.
fn open_queue(dir: &Path) -> (Arc<Queue>, Bounds, Arc<Gate>) {
    let bounds: Bounds = Arc::default();
    let gate = Arc::new(Gate::default());
    let (rec, g) = (Arc::clone(&bounds), Arc::clone(&gate));
    let config = Config {
        hook: Some(Arc::new(move |point| match point {
            "writer_started" => {
                let b = Arc::clone(&rec);
                probe::on_boundary(move |stage, key| {
                    b.lock().unwrap().push((stage.into(), key.into()));
                });
            }
            "before_dispatch" => g.dispatch(),
            _ => {}
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(dir, config).unwrap());
    (q, bounds, gate)
}

/// Test-only dispatch gate on the Queue writer thread. When armed, the next
/// `before_dispatch` parks (outside any Queue control lock; Condvar wait
/// releases the gate mutex) until `release` or TIMEOUT. Counts all dispatches.
#[derive(Default)]
struct Gate {
    st: Mutex<GateState>,
    cv: Condvar,
}

#[derive(Default)]
struct GateState {
    armed: bool,
    parked: bool,
    released: bool,
    hits: usize,
}

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn dispatch(&self) {
        let mut s = self.lock();
        s.hits += 1;
        if !std::mem::take(&mut s.armed) {
            return;
        }
        s.parked = true;
        self.cv.notify_all();
        let (mut s, _) = self
            .cv
            .wait_timeout_while(s, TIMEOUT, |s| !s.released)
            .unwrap_or_else(|e| e.into_inner());
        s.parked = false;
        self.cv.notify_all();
    }
    fn arm(&self) {
        let mut s = self.lock();
        (s.armed, s.released) = (true, false);
    }
    fn wait_parked(&self) -> bool {
        let s = self.lock();
        let (s, _) = self
            .cv
            .wait_timeout_while(s, TIMEOUT, |s| !s.parked)
            .unwrap_or_else(|e| e.into_inner());
        s.parked
    }
    fn release(&self) {
        self.lock().released = true;
        self.cv.notify_all();
    }
    fn hits(&self) -> usize {
        self.lock().hits
    }
}

/// Releases the writer gate on every exit path, including panics.
struct ReleaseOnDrop<'g>(&'g Gate);
impl Drop for ReleaseOnDrop<'_> {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// An authorized reader of unrelated u whose real `Queue::read` is dispatched
/// first and parked at `before_dispatch` before either competing write.
struct ParkedRead {
    rx: mpsc::Receiver<Result<Page, Error>>,
    handle: std::thread::JoinHandle<()>,
    hits_at_park: usize,
}

fn park_read(att: &Attempt, q: &Arc<Queue>, gate: &Gate, tok: &str, src: &SourceId) -> ParkedRead {
    gate.arm();
    let (tx, rx) = mpsc::channel();
    let (q2, tok, src) = (Arc::clone(q), tok.to_owned(), src.clone());
    let handle = std::thread::spawn(move || {
        let _ = tx.send(q2.read(&tok, &src, 0, 4096, TIMEOUT));
    });
    if !gate.wait_parked() {
        gate.release();
        att.fail(
            "read_parked",
            "u read did not reach before_dispatch in time",
        );
    }
    ParkedRead {
        rx,
        handle,
        hits_at_park: gate.hits(),
    }
}

/// Called after both competing commands are admitted and before the writer
/// is unpaused: the parked u read is active, both writes queued; then the
/// read is released and must return u's bytes while both writes remain
/// pending (paused writer = bounded gate on next dispatch) and nothing commits.
fn finish_read(
    att: &Attempt,
    order: Order,
    q: &Queue,
    gate: &Gate,
    bounds: &Bounds,
    pr: ParkedRead,
) {
    let _guard = ReleaseOnDrop(gate);
    let pre = q.control();
    att.check(
        "overlap_read_active_writes_queued",
        eq(
            "depth, active, completed, commits",
            (
                pre.depth,
                pre.active,
                pre.completed,
                bounds.lock().unwrap().len(),
            ),
            (2, true, 0, 0),
        ),
    );
    gate.release();
    let got = pr.rx.recv_timeout(TIMEOUT);
    pr.handle.join().expect("reader thread");
    let page = match got {
        Ok(Ok(p)) => p,
        other => att.fail(
            "overlap_read",
            &format!("u read: {:?}", other.map(|r| r.err())),
        ),
    };
    let post = q.control();
    let commits = bounds.lock().unwrap().len();
    let hits = gate.hits();
    let matched = page.done
        && pages_union(&[(page.start as u64, page.bytes.clone())], u().as_bytes()).is_ok();
    att.note(
        "overlap_read_window",
        json!({
            "order": format!("{order:?}"),
            "reader": "p authorized Queue::read of unrelated u",
            "read_len": page.bytes.len(),
            "read_matches_u": matched,
            "before_release": { "depth": pre.depth, "pending_total": pre.pending_total, "active": pre.active, "completed": pre.completed },
            "after_read": { "depth": post.depth, "pending_total": post.pending_total, "active": post.active, "completed": post.completed },
            "dispatches_at_park": pr.hits_at_park,
            "dispatches_after_read": hits,
            "commit_boundaries": commits,
        }),
    );
    att.check(
        "overlap_read_bytes",
        if matched {
            Ok(())
        } else {
            Err(format!(
                "u read len {} done {}",
                page.bytes.len(),
                page.done
            ))
        },
    );
    att.check(
        "overlap_both_pending_no_commit",
        eq(
            "depth, pending_total, active, completed, dispatches, commits",
            (
                post.depth,
                post.pending_total,
                post.active,
                post.completed,
                hits,
                commits,
            ),
            (2, 2, false, 0, pr.hits_at_park, 0),
        ),
    );
}

/// Runs two competing Queue admissions without any proxy global serialization
/// lock: `LeftFirst` and `RightFirst` pause the Queue writer, admit both into
/// the real Queue FIFO in the chosen order, then unpause; `Same` pauses the
/// Queue writer, releases two threads from a Barrier to race Queue admission
/// concurrently, verifies both are queued (depth 2, none active/completed)
/// before unpausing, and records receipt-return order separately from commit
/// order.
fn pair_queue(
    att: &Attempt,
    q: &Arc<Queue>,
    order: Order,
    submit: impl Fn(&Queue, bool) -> Result<Ticket, Error> + Sync,
    mid: impl FnOnce(),
) -> ([Result<Receipt, Error>; 2], Vec<&'static str>) {
    let name = |side: bool| if side { "right" } else { "left" };
    match order {
        Order::LeftFirst => {
            q.pause(true);
            let tl = submit(q, false).unwrap();
            let tr = submit(q, true).unwrap();
            mid();
            att.check("both_admitted", eq("queue depth", q.control().depth, 2));
            q.pause(false);
            let l = tl.wait(TIMEOUT);
            let r = tr.wait(TIMEOUT);
            ([l, r], vec!["left", "right"])
        }
        Order::RightFirst => {
            q.pause(true);
            let tr = submit(q, true).unwrap();
            let tl = submit(q, false).unwrap();
            mid();
            att.check("both_admitted", eq("queue depth", q.control().depth, 2));
            q.pause(false);
            let r = tr.wait(TIMEOUT);
            let l = tl.wait(TIMEOUT);
            ([l, r], vec!["right", "left"])
        }
        Order::Same => {
            q.pause(true);
            let start_gate = Barrier::new(2);
            let admitted_gate = Barrier::new(3);
            let receipt_order = Mutex::new(Vec::new());
            let (submit, start_gate, admitted_gate, receipt_order_ref) =
                (&submit, &start_gate, &admitted_gate, &receipt_order);
            let mut overlap = None;
            let out = std::thread::scope(|s| {
                let go = |side: bool| {
                    let q_ref = Arc::clone(q);
                    s.spawn(move || {
                        start_gate.wait();
                        let ticket = submit(&q_ref, side);
                        admitted_gate.wait();
                        let out = ticket.and_then(|t| t.wait(TIMEOUT));
                        receipt_order_ref.lock().unwrap().push(name(side));
                        out
                    })
                };
                let (l, r) = (go(false), go(true));
                // Wait until both competing threads hold admitted Tickets while
                // the Queue writer is still paused (neither commit has begun).
                admitted_gate.wait();
                mid();
                let ctrl = q.control();
                overlap = Some((
                    ctrl.depth,
                    ctrl.pending_total,
                    ctrl.active,
                    ctrl.completed,
                    ctrl.pending,
                ));
                q.pause(false);
                [l.join().unwrap(), r.join().unwrap()]
            });
            let (depth, pending_total, active, completed, pending) = overlap.unwrap();
            att.note(
                "queue_overlap",
                json!({
                    "order": "Same",
                    "depth": depth,
                    "pending_total": pending_total,
                    "active": active,
                    "completed": completed,
                    "pending_digests": pending,
                }),
            );
            att.check(
                "both_admitted_before_commit",
                eq(
                    "queue depth, pending_total, active, completed",
                    (depth, pending_total, active, completed),
                    (2, 2, false, 0),
                ),
            );
            (out, receipt_order.into_inner().unwrap())
        }
    }
}

/// Exactly one side succeeded: (winning receipt, winner side, loser error).
/// `commit_witness` is the side independently witnessed as the actual commit
/// (from the writer commit boundary or cold-reopened persisted state), never
/// derived from `res` itself.
fn one_winner(
    att: &Attempt,
    order: Order,
    commit_witness: bool,
    [l, r]: [Result<Receipt, Error>; 2],
) -> (Receipt, bool, Error) {
    let (win, side, lose) = match (l, r) {
        (Ok(w), Err(e)) => (w, false, e),
        (Err(e), Ok(w)) => (w, true, e),
        (l, r) => att.fail(
            "one_winner",
            &format!(
                "left {:?}, right {:?}",
                l.map(|r| r.tx_seq),
                r.map(|r| r.tx_seq)
            ),
        ),
    };
    if let Some(expected) = order.winner() {
        att.check(
            "commit_witness_matches_order",
            eq(
                "committed side vs admission order",
                commit_witness,
                expected,
            ),
        );
    }
    att.check(
        "commit_order_decides",
        eq("winner side vs commit witness", side, commit_witness),
    );
    (win, side, lose)
}

fn race_note(
    att: &Attempt,
    order: Order,
    res: &[Result<Receipt, Error>; 2],
    receipt_order: &[&str],
    bounds: &[(String, String)],
) {
    let tx = |r: &Result<Receipt, Error>| format!("{:?}", r.as_ref().map(|r| r.tx_seq));
    att.note(
        "race",
        json!({
            "order": format!("{order:?}"),
            "left": tx(&res[0]),
            "right": tx(&res[1]),
            "receipt_order": receipt_order,
            "commit_boundaries": bounds,
        }),
    );
}

/// Same key k admitted through Arc<Queue>; right carries T′ if `diff`.
fn a17_append(att: &Attempt, order: Order, diff: bool) {
    let Dom {
        dir,
        store,
        fx,
        u_src,
        s0,
        ..
    } = setup(att, true);
    drop(store);
    let (q, bounds, gate) = open_queue(&dir);
    let text = |side: bool| if diff && side { t_prime() } else { t() };
    let tok = fx.creds.p.as_str();
    let pr = park_read(att, &q, &gate, tok, &u_src);
    let (res, arrived) = pair_queue(
        att,
        &q,
        order,
        |q, side| q.submit(Lane::Normal, tok, K, text(side), x()),
        || finish_read(att, order, &q, &gate, &bounds, pr),
    );
    let committed_bounds = std::mem::take(&mut *bounds.lock().unwrap());
    race_note(att, order, &res, &arrived, &committed_bounds);
    let got_bounds: Vec<(&str, &str)> = committed_bounds
        .iter()
        .map(|(s, k)| (s.as_str(), k.as_str()))
        .collect();
    att.check(
        "single_commit_boundary",
        eq("commit boundaries", got_bounds, committed(K).to_vec()),
    );
    let a = q.probe(TIMEOUT).unwrap();
    att.note("sigma", json!({ "at": "raced", "status": v(&a) }));
    grew_full(att, "installed_once", &s0, &a, APPEND_WITH_X_FULL);
    q.stop(TIMEOUT).unwrap();
    drop(q);

    // Cold reopen and re-authenticate.
    let store = Store::open(&dir).unwrap();
    unchanged(att, "cold_reopen", &store, &a, &[]);
    let p = auth(&store, tok);
    let r = p
        .receipt(K)
        .unwrap()
        .unwrap_or_else(|| att.fail("lookup", "k has no receipt"));
    att.check("first_commit", eq("winner tx", r.tx_seq, s0.tx_head + 1));
    let body = if diff {
        let commit_witness = if text_is(&p, &r.source_id, &sample().t).is_ok() {
            false
        } else if text_is(&p, &r.source_id, &sample().t_prime).is_ok() {
            true
        } else {
            att.fail(
                "commit_witness",
                "persisted text for k matches neither left (T) nor right (T')",
            )
        };
        let (win, side, lose) = one_winner(att, order, commit_witness, res);
        att.check(
            "loser_conflict_winner_visible",
            eq("loser, winner", (lose, &win), (Error::Conflict, &r)),
        );
        text(side)
    } else {
        att.check(
            "both_reuse_one_receipt",
            eq("results", res, [Ok(r.clone()), Ok(r.clone())]),
        );
        t()
    };
    att.check("winner_text", text_is(&p, &r.source_id, body.as_bytes()));
    att.check(
        "q_denied",
        denied_body(&auth(&store, &fx.creds.q), &r.source_id),
    );
    progress(att, &store, &fx, &u_src);
}

/// Distinct keys from w1 and w2 admitted through Arc<Queue>, both authorized
/// on s at revision 1. Verifies single withdrawal + single visibility_epoch
/// increment, cold re-auth lookup of both keys, terminal s, and fresh granted
/// same-bytes supply.
fn a17_withdraw(att: &Attempt, order: Order) {
    let d = setup(att, true);
    let w2 = {
        let g = auth(&d.store, &d.fx.creds.g);
        let w2 = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w2, &d.fx.src, true).unwrap();
        w2
    };
    att.check(
        "initial_revs",
        eq(
            "w1, w2 withdrawal_revision",
            (
                auth(&d.store, &d.fx.w1).withdrawal_revision(&d.fx.src),
                auth(&d.store, &w2).withdrawal_revision(&d.fx.src),
            ),
            (Ok(1), Ok(1)),
        ),
    );
    let s0 = status(att, &d.store, "both_admins");
    let Dom {
        dir,
        store,
        fx,
        u_src,
        ..
    } = d;
    drop(store);

    let (q, bounds, gate) = open_queue(&dir);
    let (tokens, keys, reasons) = ([fx.w1.as_str(), w2.as_str()], [W, W2], [REASON, REASON2]);
    let src = &fx.src;
    let pr = park_read(att, &q, &gate, &fx.creds.p, &u_src);
    let (res, receipt_order) = pair_queue(
        att,
        &q,
        order,
        |q, side| {
            let i = usize::from(side);
            q.withdraw(tokens[i], keys[i], src, 1, reasons[i])
        },
        || finish_read(att, order, &q, &gate, &bounds, pr),
    );
    let committed_bounds = std::mem::take(&mut *bounds.lock().unwrap());
    race_note(att, order, &res, &receipt_order, &committed_bounds);
    let got_bounds: Vec<(&str, &str)> = committed_bounds
        .iter()
        .map(|(s, k)| (s.as_str(), k.as_str()))
        .collect();
    let commit_witness = if got_bounds.as_slice() == &committed(keys[0])[..] {
        false
    } else if got_bounds.as_slice() == &committed(keys[1])[..] {
        true
    } else {
        att.fail(
            "commit_witness",
            &format!("unexpected commit boundaries: {got_bounds:?}"),
        )
    };
    let (win, side, lose) = one_winner(att, order, commit_witness, res);
    let (wi, li) = (usize::from(side), usize::from(!side));
    att.check(
        "commit_order_matches_winner",
        eq(
            "commit boundaries",
            got_bounds,
            committed(keys[wi]).to_vec(),
        ),
    );
    let a = q.probe(TIMEOUT).unwrap();
    att.note("sigma", json!({ "at": "raced", "status": v(&a) }));
    grew_full(
        att,
        "withdrawn_once_and_vis_epoch",
        &s0,
        &a,
        WITHDRAWAL_FULL,
    );
    receipt_in(att, "winner", &win, keys[wi], Some(src), &s0, &a);
    att.check(
        "first_commit_loser_terminal",
        eq(
            "winner tx, loser",
            (win.tx_seq, lose),
            (s0.tx_head + 1, Error::Withdrawn),
        ),
    );
    q.stop(TIMEOUT).unwrap();
    drop(q);

    // Cold reopen and re-authenticate both admins; inspect both withdrawal keys.
    let store = Store::open(&dir).unwrap();
    unchanged(att, "cold_reopen", &store, &a, &[]);
    let (w_win, w_lose) = (auth(&store, tokens[wi]), auth(&store, tokens[li]));
    att.check(
        "cold_lookups",
        eq(
            "winner, loser withdraw_receipt",
            (
                w_win.withdraw_receipt(keys[wi]),
                w_lose.withdraw_receipt(keys[li]),
            ),
            (Ok(Some(win.clone())), Ok(None)),
        ),
    );
    att.check(
        "cold_revs_advanced",
        eq(
            "winner, loser withdrawal_revision",
            (
                w_win.withdrawal_revision(src),
                w_lose.withdrawal_revision(src),
            ),
            (Ok(2), Ok(2)),
        ),
    );
    terminal(att, &store, &fx);

    // Post-withdrawal new grant + same-bytes new source under fresh key C2.
    let (g, p) = (auth(&store, &fx.creds.g), auth(&store, &fx.creds.p));
    g.set_stream(&Stream::Main, false).unwrap();
    let s_nogrant = store.status().unwrap();
    let w = Watch::install();
    refused(
        att,
        "fresh_without_grant_denied",
        &store,
        &s_nogrant,
        &w,
        p.append(C2, t(), x()),
        Error::Denied,
    );
    g.set_stream(&Stream::Main, true).unwrap();
    let s_granted = store.status().unwrap();
    let r_new = p.append(C2, t(), x()).unwrap();
    let s_new = status(att, &store, "fresh_same_bytes");
    grew_full(
        att,
        "fresh_same_bytes_reconcile",
        &s_granted,
        &s_new,
        APPEND_WITH_X_FULL,
    );
    att.check(
        "fresh_source_distinct",
        eq(
            "new source differs from withdrawn s",
            r_new.source_id != fx.src,
            true,
        ),
    );
    att.check(
        "fresh_source_reads",
        text_is(&p, &r_new.source_id, &sample().t),
    );
    att.check(
        "fresh_source_x",
        p.attachment(&r_new.source_id)
            .map_err(|e| format!("{e:?}"))
            .and_then(|got| bytes_eq("X", &got, &sample().x)),
    );
    drop(store);

    // Final cold reopen: verify both append keys (C withdrawn, C2 available) and
    // both withdrawal keys (winner present, loser absent).
    let store = Store::open(&dir).unwrap();
    let p = auth(&store, &fx.creds.p);
    att.check(
        "cold_both_append_keys",
        eq(
            "receipt(C), receipt(C2)",
            (p.receipt(C).err(), p.receipt(C2)),
            (Some(Error::Withdrawn), Ok(Some(r_new.clone()))),
        ),
    );
    att.check(
        "cold_both_withdraw_keys",
        eq(
            "winner, loser withdraw_receipt",
            (
                auth(&store, tokens[wi]).withdraw_receipt(keys[wi]),
                auth(&store, tokens[li]).withdraw_receipt(keys[li]),
            ),
            (Ok(Some(win)), Ok(None)),
        ),
    );
    att.check(
        "cold_new_source_reads",
        text_is(&p, &r_new.source_id, &sample().t),
    );
    terminal(att, &store, &fx);
    progress(att, &store, &fx, &u_src);
}

case!(
    t01_02_intent_route_target_rev_a17_append_same_payload_left_first_c_normal_wp04,
    "race",
    "T01-02 a17 append same_payload left_first",
    |att| a17_append(&att, Order::LeftFirst, false)
);
case!(
    t01_02_intent_route_target_rev_a17_append_same_payload_right_first_c_normal_wp04,
    "race",
    "T01-02 a17 append same_payload right_first",
    |att| a17_append(&att, Order::RightFirst, false)
);
case!(
    t01_02_intent_route_target_rev_a17_append_same_payload_same_revision_c_normal_wp04,
    "race",
    "T01-02 a17 append same_payload same_revision",
    |att| a17_append(&att, Order::Same, false)
);
case!(
    t01_02_intent_route_target_rev_a17_append_different_payload_left_first_c_normal_wp04,
    "race",
    "T01-02 a17 append different_payload left_first",
    |att| a17_append(&att, Order::LeftFirst, true)
);
case!(
    t01_02_intent_route_target_rev_a17_append_different_payload_right_first_c_normal_wp04,
    "race",
    "T01-02 a17 append different_payload right_first",
    |att| a17_append(&att, Order::RightFirst, true)
);
case!(
    t01_02_intent_route_target_rev_a17_append_different_payload_same_revision_c_normal_wp04,
    "race",
    "T01-02 a17 append different_payload same_revision",
    |att| a17_append(&att, Order::Same, true)
);
case!(
    t01_02_intent_route_target_rev_a17_log_withdraw_distinct_keys_left_first_c_normal_wp04,
    "race",
    "T01-02 a17 log_withdraw distinct_keys left_first",
    |att| a17_withdraw(&att, Order::LeftFirst)
);
case!(
    t01_02_intent_route_target_rev_a17_log_withdraw_distinct_keys_right_first_c_normal_wp04,
    "race",
    "T01-02 a17 log_withdraw distinct_keys right_first",
    |att| a17_withdraw(&att, Order::RightFirst)
);
case!(
    t01_02_intent_route_target_rev_a17_log_withdraw_distinct_keys_same_revision_c_normal_wp04,
    "race",
    "T01-02 a17 log_withdraw distinct_keys same_revision",
    |att| a17_withdraw(&att, Order::Same)
);
