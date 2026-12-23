//! WP04 external client integration test (issue #12).
//! Whitespace-only correlation in `append_events` must be rejected `Invalid`
//! with no observable side effect, using public API only.
use secretary_rust_core::log::{Entry, Filter, ListPage};
use secretary_rust_core::{Error, Handle, Receipt, Status, Store};

struct Fx {
    store: Store,
    _ws: tempfile::TempDir,
    p: String,
}

fn fx() -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp04-supp07-blank-")
        .tempdir()
        .expect("private workspace");
    let (store, creds) = Store::create(&ws.path().join("d")).expect("create");
    Fx {
        _ws: ws,
        store,
        p: creds.p,
    }
}

fn entry(text: &str, correlation: Option<&str>) -> Entry {
    Entry {
        text: text.into(),
        correlation: correlation.map(Into::into),
        ..Entry::default()
    }
}

fn all(h: &Handle<'_>) -> ListPage {
    let page = h.list(&Filter::default(), 100, None).expect("list");
    assert!(page.done && page.next.is_none(), "single page expected");
    page
}

fn member_corr(page: &ListPage, r: &Receipt) -> String {
    let m: Vec<_> = page
        .members
        .iter()
        .filter(|m| m.event_seq == r.event_seq)
        .collect();
    assert_eq!(m.len(), 1, "exactly one visible member per receipt");
    assert_eq!(m[0].source, r.source_id);
    assert_eq!(m[0].tx_seq, r.tx_seq);
    m[0].correlation.clone()
}

fn read_text(h: &Handle<'_>, r: &Receipt, want: &str) {
    let page = h.read(&r.source_id, 0, 4096).expect("read");
    assert_eq!(page.bytes, want.as_bytes());
    assert!(page.done);
}

const BLANKS: &[&str] = &[
    "",
    " ",
    "   ",
    "\t",
    "\n",
    " \t\r\n ",
    "\u{3000}",
    "\u{a0}\u{2003}",
];

fn assert_rejected_no_effect(f: &Fx, h: &Handle<'_>, key: &str, entries: &[Entry], label: &str) {
    let before: Status = f.store.status().unwrap();
    let page_before = all(h);
    assert_eq!(h.receipt(key).unwrap(), None, "{label}: key fresh");
    assert_eq!(
        f.store.append_events(&f.p, key, entries).err(),
        Some(Error::Invalid),
        "{label}: Invalid"
    );
    // Repeat: still Invalid (not Conflict / not a replay of something stored).
    assert_eq!(
        f.store.append_events(&f.p, key, entries).err(),
        Some(Error::Invalid),
        "{label}: Invalid again"
    );
    assert_eq!(
        f.store.status().unwrap(),
        before,
        "{label}: status unchanged"
    );
    assert_eq!(h.receipt(key).unwrap(), None, "{label}: no receipt");
    let page_after = all(h);
    assert_eq!(page_after, page_before, "{label}: visible page unchanged");
    assert!(
        page_after
            .members
            .iter()
            .all(|m| !m.correlation.trim().is_empty()),
        "{label}: no blank-correlated member"
    );
}

#[test]
fn blank_correlation_rejected_without_side_effect() {
    let f = fx();
    let h = f.store.authenticate(&f.p).unwrap();

    // Controls: absent (generated) and allowed opaque labels.
    let r_absent = f
        .store
        .append_events(&f.p, "c_absent", &[entry("ctl-absent", None)])
        .unwrap();
    let padded = "  padded label  ";
    let r_padded = f
        .store
        .append_events(&f.p, "c_padded", &[entry("ctl-padded", Some(padded))])
        .unwrap();
    // Opaque label whose text equals the event text and an issued SourceId.
    let r_eqtext = f
        .store
        .append_events(&f.p, "c_eqtext", &[entry("same-text", Some("same-text"))])
        .unwrap();
    // SourceId's inner field is crate-private; recover its text via Debug.
    let dbg = format!("{:?}", r_absent.source_id);
    let sid_label = dbg
        .strip_prefix("SourceId(\"")
        .and_then(|s| s.strip_suffix("\")"))
        .expect("SourceId debug shape")
        .to_owned();
    assert!(!sid_label.is_empty() && !sid_label.contains('"'));
    let r_sid = f
        .store
        .append_events(&f.p, "c_sid", &[entry("ctl-sid", Some(&sid_label))])
        .unwrap();
    assert_ne!(
        r_sid.source_id, r_absent.source_id,
        "label does not alias source"
    );

    let p0 = all(&h);
    let gen_corr = member_corr(&p0, &r_absent);
    assert!(!gen_corr.trim().is_empty(), "absent -> generated non-blank");
    assert_eq!(
        member_corr(&p0, &r_padded),
        padded,
        "padded stored verbatim"
    );
    assert_eq!(member_corr(&p0, &r_eqtext), "same-text");
    assert_eq!(member_corr(&p0, &r_sid), sid_label);

    // Blank variants, single entry and mixed batches (no partial commit).
    for (i, b) in BLANKS.iter().enumerate() {
        assert_rejected_no_effect(
            &f,
            &h,
            &format!("bad_{i}"),
            &[entry("x", Some(b))],
            "single",
        );
        assert_rejected_no_effect(
            &f,
            &h,
            &format!("bad_mix_{i}"),
            &[
                entry("ok-first", Some("fine")),
                entry("y", Some(b)),
                entry("ok-last", None),
            ],
            "mixed",
        );
    }
    // A blank on a key already committed is still Invalid, receipt intact.
    let s = f.store.status().unwrap();
    assert_eq!(
        f.store
            .append_events(&f.p, "c_padded", &[entry("ctl-padded", Some(" "))])
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(f.store.status().unwrap(), s);
    assert_eq!(h.receipt("c_padded").unwrap().as_ref(), Some(&r_padded));

    // Blank filter selects nothing (rejection or empty).
    match h.list(
        &Filter {
            correlation: Some("   ".into()),
            ..Filter::default()
        },
        10,
        None,
    ) {
        Ok(p) => assert!(p.members.is_empty()),
        Err(e) => assert_eq!(e, Error::Invalid),
    }

    // Originals still readable, receipts verified, fresh page equal to p0.
    for (k, r, t) in [
        ("c_absent", &r_absent, "ctl-absent"),
        ("c_padded", &r_padded, "ctl-padded"),
        ("c_eqtext", &r_eqtext, "same-text"),
        ("c_sid", &r_sid, "ctl-sid"),
    ] {
        h.verify_receipt(k, r).unwrap();
        read_text(&h, r, t);
    }
    let h2 = f.store.authenticate(&f.p).unwrap();
    assert_eq!(all(&h2), p0, "fresh handle sees identical page");

    // Stable replay of controls: same receipt, no state change.
    let s = f.store.status().unwrap();
    assert_eq!(
        f.store
            .append_events(&f.p, "c_padded", &[entry("ctl-padded", Some(padded))])
            .unwrap(),
        r_padded
    );
    assert_eq!(
        f.store
            .append_events(&f.p, "c_absent", &[entry("ctl-absent", None)])
            .unwrap(),
        r_absent
    );
    assert_eq!(f.store.status().unwrap(), s);
    assert_eq!(
        member_corr(&all(&h2), &r_absent),
        gen_corr,
        "generated corr stable"
    );

    // Later valid writes progress, including on a key that previously failed.
    let r_after = f
        .store
        .append_events(&f.p, "bad_0", &[entry("now-valid", Some("x"))])
        .expect("failed key was not consumed");
    let s2 = f.store.status().unwrap();
    assert_eq!(s2.tx_head, s.tx_head + 1);
    assert_eq!(s2.event_head, s.event_head + 1);
    assert_eq!(s2.events, s.events + 1);
    assert_eq!(s2.receipts, s.receipts + 1);
    let r_next = f
        .store
        .append_events(&f.p, "after", &[entry("after", Some("after-corr"))])
        .unwrap();
    assert!(r_next.event_seq > r_after.event_seq);
    let p_end = all(&h2);
    assert_eq!(p_end.members.len(), p0.members.len() + 2);
    assert_eq!(member_corr(&p_end, &r_after), "x");
    assert_eq!(member_corr(&p_end, &r_next), "after-corr");
    read_text(&h2, &r_after, "now-valid");
    assert!(
        p_end
            .members
            .iter()
            .all(|m| !m.correlation.trim().is_empty())
    );
    let filt = h2
        .list(
            &Filter {
                correlation: Some(padded.into()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert_eq!(
        filt.members.iter().map(|m| m.event_seq).collect::<Vec<_>>(),
        vec![r_padded.event_seq]
    );
}
