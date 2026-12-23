//! WP04 external client integration test (issue #12).
//! Negative structural checks of the public `log::verify_pages` against a real,
//! authorized multi-page listing. Each malformed variant differs from an
//! accepted near-boundary control in one aspect and is resealed (coverage,
//! gaps, page digests, set digest) so rejection cannot come from a stale
//! coverage/digest short-circuit in `verify_layout`.
use secretary_rust_core::log::{
    Entry, Filter, ListPage, Member, Projection, ProjectionState, Span, list_digest, verify_pages,
};
use secretary_rust_core::{Error, Handle, Status, Store};
use sha2::{Digest, Sha256};

struct Fx {
    store: Store,
    _ws: tempfile::TempDir,
    p: String,
}

fn fx() -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp04-supp07-page-")
        .tempdir()
        .expect("private workspace");
    let (store, creds) = Store::create(&ws.path().join("d")).expect("create");
    Fx {
        _ws: ws,
        store,
        p: creds.p,
    }
}

fn hexs(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Independent set encoding: SHA-256 over u64-BE length + JSON of each member.
fn digest_of(members: &[Member]) -> String {
    let mut h = Sha256::new();
    for m in members {
        let b = serde_json::to_vec(m).unwrap();
        h.update((b.len() as u64).to_be_bytes());
        h.update(&b);
    }
    hexs(&h.finalize())
}

fn flat(pages: &[ListPage]) -> Vec<Member> {
    pages
        .iter()
        .flat_map(|p| p.members.iter().cloned())
        .collect()
}

/// Mirrors the documented page shape: coverage = addressable full ranges of
/// non-gap members, gaps = Gap/Unavailable projections (inferred from paging.rs).
fn reseal(pages: &mut [ListPage]) {
    let set = digest_of(&flat(pages));
    for page in pages.iter_mut() {
        page.coverage.clear();
        page.gaps.clear();
        for m in &page.members {
            if matches!(
                m.projection.as_ref().map(|p| &p.state),
                Some(ProjectionState::Gap | ProjectionState::Unavailable(_))
            ) {
                page.gaps.push(m.source.clone());
            } else {
                page.coverage.push(Span {
                    source: m.source.clone(),
                    rev: 1,
                    start: 0,
                    end: m.length,
                });
            }
        }
        page.page_digest = digest_of(&page.members);
        page.set_digest = set.clone();
    }
}

fn list_all(h: &Handle<'_>, limit: usize) -> Vec<ListPage> {
    let f = Filter::default();
    let mut out = vec![h.list(&f, limit, None).expect("list")];
    while let Some(c) = out.last().unwrap().next.clone() {
        out.push(h.list(&f, limit, Some(&c)).expect("list next"));
        assert!(out.len() < 16, "paging terminates");
    }
    out
}

/// Apply `f` to all members (flattened across pages), reseal, return.
fn variant(base: &[ListPage], f: impl FnOnce(&mut Vec<&mut Member>)) -> Vec<ListPage> {
    let mut pages = base.to_vec();
    {
        let mut ms: Vec<&mut Member> = pages
            .iter_mut()
            .flat_map(|p| p.members.iter_mut())
            .collect();
        f(&mut ms);
    }
    reseal(&mut pages);
    pages
}

fn assert_sealed(pages: &[ListPage], label: &str) {
    let set = digest_of(&flat(pages));
    for p in pages {
        assert_eq!(
            p.page_digest,
            digest_of(&p.members),
            "{label}: fresh page digest"
        );
        assert_eq!(
            p.page_digest,
            list_digest(&p.members),
            "{label}: product page digest agrees"
        );
        assert_eq!(p.set_digest, set, "{label}: fresh set digest");
    }
}

fn accept(pages: &[ListPage], label: &str) {
    assert_sealed(pages, label);
    assert_eq!(
        verify_pages(pages),
        Ok(()),
        "{label}: control must be accepted"
    );
}

fn reject(pages: &[ListPage], control: &[ListPage], label: &str) {
    assert_sealed(pages, label);
    assert_ne!(flat(pages), flat(control), "{label}: mutation applied");
    assert_eq!(
        verify_pages(pages),
        Err(Error::ResyncRequired),
        "{label}: must be rejected"
    );
    // No hidden state: the control still passes afterwards.
    assert_eq!(
        verify_pages(control),
        Ok(()),
        "{label}: control after reject"
    );
}

const BIG: usize = i64::MAX as usize;

#[test]
fn verify_pages_rejects_malformed_members_after_reseal() {
    const {
        assert!(
            usize::BITS >= 64,
            "test requires 64-bit usize for i64::MAX+1"
        );
    }
    let over = BIG.checked_add(1).expect("i64::MAX+1 fits usize");

    let f = fx();
    let h = f.store.authenticate(&f.p).unwrap();
    let entries: Vec<Entry> = ["pg-a", "pg-bb", "pg-ccc", "pg-dddd"]
        .iter()
        .map(|t| Entry::main(*t))
        .collect();
    let r = f
        .store
        .append_events(&f.p, "page07", &entries)
        .expect("append");
    let status0: Status = f.store.status().unwrap();

    // Real authorized listing in two pages.
    let orig = list_all(&h, 2);
    assert_eq!(orig.len(), 2, "two pages");
    let all0 = flat(&orig);
    assert_eq!(all0.len(), 4);
    assert_eq!(
        all0[0].source, r.source_id,
        "first member is primary receipt source"
    );
    assert_eq!(
        orig[0].set_digest,
        digest_of(&all0),
        "product set digest = independent encoding"
    );
    for p in &orig {
        assert_eq!(p.page_digest, digest_of(&p.members));
    }
    assert_eq!(verify_pages(&orig), Ok(()), "real pages valid");
    // Our reseal is a no-op on real pages (mirrors product coverage/gaps).
    let mut same = orig.clone();
    reseal(&mut same);
    assert_eq!(same, orig, "reseal reproduces real page shape");

    // Base control with a valid dependency (member 3 -> member 0 source).
    let src0 = all0[0].source.clone();
    let control = variant(&orig, |ms| {
        ms[3].dependencies = vec![Span {
            source: src0.clone(),
            rev: 1,
            start: 0,
            end: 1,
        }];
    });
    accept(&control, "base control");

    // --- length: documented predicate 0 < length <= i64::MAX.
    accept(&variant(&control, |ms| ms[2].length = 1), "length 1");
    accept(
        &variant(&control, |ms| ms[2].length = BIG),
        "length i64::MAX",
    );
    reject(
        &variant(&control, |ms| ms[2].length = 0),
        &control,
        "length 0",
    );
    reject(
        &variant(&control, |ms| ms[2].length = over),
        &control,
        "length i64::MAX+1",
    );
    reject(
        &variant(&control, |ms| ms[2].length = usize::MAX),
        &control,
        "length usize::MAX",
    );

    // --- duplicate source across two members (same page and across pages).
    let s0 = all0[0].source.clone();
    reject(
        &variant(&control, |ms| ms[1].source = s0.clone()),
        &control,
        "dup source same page",
    );
    let s1 = all0[1].source.clone();
    reject(
        &variant(&control, |ms| ms[2].source = s1.clone()),
        &control,
        "dup source across pages",
    );

    // --- dependency end bound: start < end <= i64::MAX.
    accept(
        &variant(&control, |ms| ms[3].dependencies[0].end = BIG),
        "dep end i64::MAX",
    );
    reject(
        &variant(&control, |ms| ms[3].dependencies[0].end = over),
        &control,
        "dep end i64::MAX+1",
    );
    reject(
        &variant(&control, |ms| ms[3].dependencies[0].end = usize::MAX),
        &control,
        "dep end usize::MAX",
    );

    // --- session must be an issued id: canonical lowercase hyphenated UUID v4.
    // Applied to every member so session continuity is not what fails.
    let set_session = |s: &str| {
        let s = s.to_owned();
        variant(&control, move |ms| {
            ms.iter_mut().for_each(|m| m.session = s.clone())
        })
    };
    let alt_v4 = "3f2b8c1e-9a4d-4e6f-8b7a-1c2d3e4f5a6b";
    assert_ne!(all0[0].session, alt_v4);
    accept(&set_session(alt_v4), "alt canonical v4 session");
    let up = all0[0].session.to_uppercase();
    assert_ne!(up, all0[0].session, "uppercase changes session");
    for (s, label) in [
        (
            "6ba7b810-9dad-11d1-80b4-00c04fd430c8".to_owned(),
            "session v1",
        ),
        (
            "3f2b8c1e-9a4d-7e6f-8b7a-1c2d3e4f5a6b".to_owned(),
            "session v7",
        ),
        (
            "00000000-0000-0000-0000-000000000000".to_owned(),
            "session nil",
        ),
        (up, "session uppercase v4"),
        (alt_v4.replace('-', ""), "session simple v4"),
        (format!("{{{alt_v4}}}"), "session braced v4"),
        (format!("urn:uuid:{alt_v4}"), "session urn v4"),
        (String::new(), "session empty"),
    ] {
        reject(&set_session(&s), &control, label);
    }
    // Mixed sessions (each individually valid) are also rejected.
    reject(
        &variant(&control, |ms| ms[3].session = alt_v4.into()),
        &control,
        "session discontinuity",
    );

    // --- projection (public type): group non-blank; Forced/Unavailable reason non-blank.
    let proj = |group: &str, state: ProjectionState| {
        let p = Projection {
            group: group.into(),
            state,
        };
        variant(&control, move |ms| ms[1].projection = Some(p))
    };
    accept(&proj("g", ProjectionState::Present), "projection present");
    accept(
        &proj("g", ProjectionState::Forced("why".into())),
        "projection forced",
    );
    let gap_ok = proj("g", ProjectionState::Unavailable("why".into()));
    assert_eq!(gap_ok[0].gaps.len(), 1, "unavailable member listed as gap");
    accept(&gap_ok, "projection unavailable");
    reject(
        &proj("", ProjectionState::Present),
        &control,
        "projection empty group",
    );
    reject(
        &proj(" \t", ProjectionState::Present),
        &control,
        "projection blank group",
    );
    reject(
        &proj("g", ProjectionState::Forced(" ".into())),
        &control,
        "projection blank forced",
    );
    reject(
        &proj("g", ProjectionState::Unavailable("".into())),
        &control,
        "projection blank unavailable",
    );

    // --- no state change; fresh retrieval reproduces the original pages.
    assert_eq!(f.store.status().unwrap(), status0, "status unchanged");
    assert_eq!(list_all(&h, 2), orig, "same handle re-list identical");
    let h2 = f.store.authenticate(&f.p).unwrap();
    let fresh = list_all(&h2, 2);
    assert_eq!(flat(&fresh), all0, "fresh handle same members");
    assert_eq!(fresh[0].set_digest, orig[0].set_digest);
    assert_eq!(verify_pages(&fresh), Ok(()), "fresh pages valid");
    assert_eq!(verify_pages(&orig), Ok(()), "original still valid");
}
