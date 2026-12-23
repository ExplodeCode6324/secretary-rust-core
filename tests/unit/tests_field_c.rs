//! WP04-fields F3: f088–f124 (Grant, Detail, TraceView, TraceIdentity).
//!
//! Each test uses its own disposable domain and production entries:
//! `Trace::grant`, `Trace::permits`, `Handle::fixture_receipt`, `Store::evidence`,
//! `Trace::decode_detail` and `trace::verify_pages`.
//!
//! Type arguments (one per property; these are not executed variants):
//! - Grant wire shape (f088–f093 null, wrong_type, overflow, fraction, negative,
//!   unknown_enum): `Grant` and `Capability` in `src/trace/view.rs` derive no
//!   `Deserialize`, so no wire value can become a grant. `Trace::grant` is the trusted
//!   constructor, and it registers the whole grant by connection. Fields are public, so
//!   in-process forgeries (including a legal `Capability` that was never issued) are
//!   tested at runtime through `permits`. This argument stops holding if a Deserialize
//!   impl, a decode path or another registry insert is added.
//! - Server view shape (f112–f124 null, wrong_type, overflow, plus server-private
//!   revision, visibility, bounds and identity map): `EvidencePage`, `Projected` and
//!   `CoverageState` are Serialize-only. `View` is `pub(super)` and is only built by
//!   `Store::evidence`. Clients supply only the filter and cursor strings, and those
//!   are tested. This argument stops holding if any of these types gains Deserialize
//!   or a client can supply a `View`.
//! - Unavailable in WP04 (NOT_TESTED, never PASS): f090 sessionless or anonymous
//!   observer (blank session is always refused; nearest control is f090 `on_missing`);
//!   f106 `parents: []` (Event holds only optional `parent`/`predecessor`); f108
//!   arbitrary subspan list (Event holds the whole source and revision); f111
//!   `Detail.output` until WP05 (see `f111_constraint_output_unavailable_until_wp05`).

use crate::log::{Entry, Span};
use crate::trace::{
    Capability, CoverageState, EvidencePage, Grant, Isolation, Trace, entries, verify_pages,
};
use crate::{Credentials, Error, Handle, SourceId, Status, Store};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::Arc;

const TEXT: &str = "wp04-f3 field test source payload 0123456789";
const KEY: &str = "f3-key";
const UNUSED: &str = "f3-unused";
const SESS: &str = "f3-session";
const SCOPE: &str = "main";

fn isolation(revision: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: u64::MAX,
        revision,
    }
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-f3-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("disposable test directory")
}

struct Env {
    store: Store,
    creds: Credentials,
    root: PathBuf,
    _ws: tempfile::TempDir,
}

impl Env {
    fn fixture(label: &str) -> Self {
        let ws = workspace();
        let root = ws.path().join(label);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .expect("domain dir");
        let (store, creds) = Store::create(&root).expect("create domain");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.with_extension("creds.json"))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("creds file");
        store
            .trace()
            .configure(Some(isolation(1)))
            .expect("enable fixture");
        Self {
            store,
            creds,
            root,
            _ws: ws,
        }
    }

    fn t(&self) -> &Trace {
        self.store.trace()
    }
    fn p(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.p).unwrap()
    }
    fn g(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.g).unwrap()
    }
    fn q(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.q).unwrap()
    }
    fn status(&self) -> Status {
        self.store.status().unwrap()
    }
    fn principal(&self, token: &str) -> String {
        self.store
            .authenticate(token)
            .unwrap()
            .binding()
            .unwrap()
            .principal
    }
    fn grant(&self, token: &str, session: &str, scope: &str, cap: Capability) -> Grant {
        self.t()
            .grant(&self.principal(token), session, scope, cap)
            .expect("grant")
    }
    fn observer(&self) -> Grant {
        self.grant(&self.creds.p, SESS, SCOPE, Capability::Observe)
    }
    fn speaker(&self) -> Grant {
        self.grant(&self.creds.p, SESS, SCOPE, Capability::Speak)
    }
    fn reopen(self) -> Self {
        let Self {
            store,
            creds,
            root,
            _ws,
        } = self;
        drop(store);
        let store = Store::open(&root).expect("cold reopen");
        store
            .trace()
            .configure(Some(isolation(1)))
            .expect("reconfigure fixture");
        Self {
            store,
            creds,
            root,
            _ws,
        }
    }
}

fn tamper(s: &str) -> String {
    let mut out = s.to_owned();
    let ch = out.pop().expect("non-empty");
    out.push(if ch == '0' { '1' } else { '0' });
    out
}

fn collect_view(
    store: &Store,
    g: &Grant,
    filter: &str,
    limit: usize,
) -> Result<Vec<EvidencePage>, Error> {
    let mut pages = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = store.evidence(g, filter, cursor.as_deref(), limit)?;
        assert!(pages.len() < 4096, "evidence view did not terminate");
        cursor = page.next.clone();
        pages.push(page);
        if cursor.is_none() {
            return Ok(pages);
        }
    }
}

fn withdraw_source(e: &Env, src: &SourceId, key: &str) {
    let g = e.g();
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, src, true).unwrap();
    e.store
        .authenticate(&w_tok)
        .unwrap()
        .withdraw(key, src, 1, "f3 withdrawal")
        .unwrap();
}

fn assert_progress(n: &str, e: &Env, key: &str) {
    let before = e.status();
    let r = e
        .p()
        .append(key, "unrelated progress after refusal", None)
        .unwrap();
    let after = e.status();
    assert_eq!(
        after.tx_head,
        before.tx_head + 1,
        "{n}: unrelated progress tx_head"
    );
    assert_eq!(
        e.p().receipt(key).unwrap(),
        Some(r),
        "{n}: unrelated receipt"
    );
}

/// Capture real fixture frames from `trace::entries` after flushing.
fn real_frames(e: &Env) -> Vec<Value> {
    assert!(e.t().flush(), "flush trace");
    entries(&e.root).expect("read trace entries")
}

/// Find a real emitted fixture frame matching (operation, stage) that passes `decode_detail`.
fn find_frame(e: &Env, op: &str, stage: &str) -> Value {
    let frames = real_frames(e);
    frames
        .into_iter()
        .find(|f| {
            f["operation"] == op
                && f["stage"] == stage
                && f["fixture"] == json!(true)
                && e.t()
                    .decode_detail(&serde_json::to_vec(f).unwrap())
                    .ok()
                    .flatten()
                    .is_some()
        })
        .unwrap_or_else(|| panic!("missing real fixture frame for ({op}, {stage})"))
}

fn decode_val(t: &Trace, v: &Value) -> Result<bool, Error> {
    let bytes = serde_json::to_vec(v).unwrap();
    t.decode_detail(&bytes).map(|opt| opt.is_some())
}

/// Expected `decode_val` outcome: decodes, or is rejected as `Invalid`.
fn expect(ok: bool) -> Result<bool, Error> {
    if ok { Ok(true) } else { Err(Error::Invalid) }
}

/// Copy of `frame` with one field set (`Some`) or removed (`None`), at the top
/// level or inside the `domain` identity object.
fn with_field(frame: &Value, in_domain: bool, field: &str, value: Option<Value>) -> Value {
    let mut out = frame.clone();
    let obj: &mut Map<String, Value> = if in_domain {
        out["domain"].as_object_mut().unwrap()
    } else {
        out.as_object_mut().unwrap()
    };
    match value {
        None => obj.remove(field),
        Some(v) => obj.insert(field.into(), v),
    };
    out
}

/// Decodes the raw frame text with the integer `field` replaced by 2^64.
fn decode_overflow(t: &Trace, frame: &Value, field: &str, current: u64) -> Result<bool, Error> {
    let raw = serde_json::to_string(frame).unwrap();
    let needle = format!("\"{field}\":{current}");
    assert!(raw.contains(&needle), "overflow target {needle} present");
    let raw = raw.replace(&needle, &format!("\"{field}\":18446744073709551616"));
    t.decode_detail(raw.as_bytes()).map(|o| o.is_some())
}

macro_rules! cases {
    ($driver:ident: $($name:ident ($($arg:literal),*);)+) => {$(
        #[test]
        fn $name() {
            $driver(stringify!($name) $(, $arg)*)
        }
    )+};
}

// ============================================================================
// f088–f093: Grant (typed Rust struct + live enforcement)
// ============================================================================

fn f088_grant_principal(n: &str, variant: &str) {
    let e = Env::fixture("f088");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let valid_spk = e.speaker();
    let valid_obs = e.observer();
    assert_eq!(
        p.fixture_receipt(&valid_spk, KEY),
        Ok(Some(r.clone())),
        "{n}: control speak"
    );
    assert!(
        verify_pages(&collect_view(&e.store, &valid_obs, "", 32).unwrap()),
        "{n}: control observe"
    );
    let before = e.status();

    match variant {
        "valid" => {
            assert!(
                e.t().permits(&valid_spk, Capability::Speak),
                "{n}: permits speak"
            );
            assert!(
                e.t().permits(&valid_obs, Capability::Observe),
                "{n}: permits observe"
            );
        }
        "missing" => {
            assert_eq!(
                e.t().grant("", SESS, SCOPE, Capability::Speak),
                Err(Error::Denied),
                "{n}: empty principal"
            );
            assert_eq!(
                e.t().grant("   ", SESS, SCOPE, Capability::Observe),
                Err(Error::Denied),
                "{n}: blank principal"
            );
            let mut m = valid_spk.clone();
            m.principal.clear();
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: mutated empty principal"
            );
            assert_eq!(
                p.fixture_receipt(&m, KEY),
                Err(Error::Denied),
                "{n}: receipt with empty principal"
            );
        }
        "wrong_ref_type" => {
            // Host labels are opaque: a SourceId-shaped principal is issued verbatim
            // (no existence/category inference), but it is not the actor, so use
            // never grants p's receipt or evidence rows.
            let g_src = e
                .t()
                .grant(&r.source_id.0, SESS, SCOPE, Capability::Speak)
                .expect("opaque principal issuance");
            assert_eq!(
                g_src.principal.as_bytes(),
                r.source_id.0.as_bytes(),
                "{n}: principal stored byte-equal"
            );
            assert!(
                e.t().permits(&g_src, Capability::Speak),
                "{n}: first issue is a live grant, not tamper"
            );
            // Post-issuance tamper of a legitimate grant to the same text is rejected.
            let mut tampered = valid_spk.clone();
            tampered.principal = r.source_id.0.clone();
            assert!(
                !e.t().permits(&tampered, Capability::Speak),
                "{n}: tampered principal"
            );
            assert_eq!(
                p.fixture_receipt(&tampered, KEY),
                Err(Error::Denied),
                "{n}: tampered principal receipt"
            );
            assert_eq!(
                p.fixture_receipt(&g_src, KEY),
                Err(Error::Denied),
                "{n}: source_id principal cannot speak for p"
            );
            let g_obs = e
                .t()
                .grant(&r.source_id.0, SESS, SCOPE, Capability::Observe)
                .unwrap();
            let pages = collect_view(&e.store, &g_obs, "", 32).unwrap();
            assert!(
                pages.iter().all(|pg| pg.rows.is_empty()),
                "{n}: source_id principal sees no rows"
            );
            assert!(
                !verify_pages(&pages),
                "{n}: restricted non-owner view cannot certify"
            );
        }
        "cross_domain" => {
            let other = Env::fixture("f088-foreign");
            let g_foreign = other.speaker();
            assert!(
                !e.t().permits(&g_foreign, Capability::Speak),
                "{n}: foreign grant rejected"
            );
            assert_eq!(
                p.fixture_receipt(&g_foreign, KEY),
                Err(Error::Denied),
                "{n}: foreign speak denied"
            );
            let g_obs_foreign = other.observer();
            assert_eq!(
                e.store.evidence(&g_obs_foreign, "", None, 16).err(),
                Some(Error::Denied),
                "{n}: foreign observe denied"
            );
        }
        "missing_ref" => {
            let mut m = valid_spk.clone();
            m.principal = "00000000-0000-4000-8000-000000000099".into();
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: unknown principal"
            );
            assert_eq!(
                p.fixture_receipt(&m, KEY),
                Err(Error::Denied),
                "{n}: unknown principal speak"
            );
            let gq = e.grant(&e.creds.q, SESS, SCOPE, Capability::Speak);
            assert_eq!(
                e.q().fixture_receipt(&gq, KEY),
                Err(Error::Denied),
                "{n}: q cannot read p receipt"
            );
            assert_eq!(
                p.fixture_receipt(&gq, KEY),
                Err(Error::Denied),
                "{n}: p cannot use q grant"
            );
        }
        "wrong_version_for_fixed_ref" => {
            let mut m = valid_spk.clone();
            m.connection = tamper(&m.connection);
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: altered connection"
            );
            assert_eq!(
                p.fixture_receipt(&m, KEY),
                Err(Error::Denied),
                "{n}: altered connection denied"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: business state unchanged");
    assert_eq!(
        p.fixture_receipt(&valid_spk, KEY),
        Ok(Some(r)),
        "{n}: intact control still works"
    );
    assert_progress(n, &e, "f088-next");
}

cases! { f088_grant_principal:
    fx_19_capability_separation_f088_grant_valid_none_c_fixture_wp04("valid");
    fx_19_capability_separation_f088_grant_missing_none_c_fixture_wp04("missing");
    fx_19_capability_separation_f088_grant_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_19_capability_separation_f088_grant_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_19_capability_separation_f088_grant_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_19_capability_separation_f088_grant_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

fn f089_grant_domain(n: &str, variant: &str) {
    let e = Env::fixture("f089");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let valid = e.speaker();
    let obs = e.observer();
    assert_eq!(
        valid.domain,
        e.status().domain_id,
        "{n}: domain matches status"
    );
    let before = e.status();

    let mut mutated = valid.clone();
    let mut mutated_obs = obs.clone();
    match variant {
        "valid" => {
            assert_eq!(p.fixture_receipt(&valid, KEY), Ok(Some(r.clone())), "{n}");
            assert!(
                verify_pages(&collect_view(&e.store, &obs, "", 32).unwrap()),
                "{n}"
            );
        }
        "missing" => {
            mutated.domain.clear();
            mutated_obs.domain.clear();
        }
        "wrong_id_type" => {
            mutated.domain = r.source_id.0.clone();
            mutated_obs.domain = r.source_id.0.clone();
        }
        "foreign_binding" => {
            let other = Env::fixture("f089-other");
            mutated.domain = other.status().domain_id;
            mutated_obs.domain = other.status().domain_id;
        }
        "forged_binding" => {
            mutated.domain = tamper(&mutated.domain);
            mutated_obs.domain = tamper(&mutated_obs.domain);
        }
        other => unreachable!("{other}"),
    }
    if variant != "valid" {
        assert!(
            !e.t().permits(&mutated, Capability::Speak),
            "{n}: mutated speak rejected"
        );
        assert_eq!(
            p.fixture_receipt(&mutated, KEY),
            Err(Error::Denied),
            "{n}: speak denied"
        );
        assert!(
            !e.t().permits(&mutated_obs, Capability::Observe),
            "{n}: mutated observe rejected"
        );
        assert_eq!(
            e.store.evidence(&mutated_obs, "", None, 16).err(),
            Some(Error::Denied),
            "{n}: observe denied"
        );
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_eq!(
        p.fixture_receipt(&valid, KEY),
        Ok(Some(r)),
        "{n}: control intact"
    );
    assert_progress(n, &e, "f089-next");
}

cases! { f089_grant_domain:
    fx_19_capability_separation_f089_grant_valid_none_c_fixture_wp04("valid");
    fx_19_capability_separation_f089_grant_missing_none_c_fixture_wp04("missing");
    fx_19_capability_separation_f089_grant_wrong_id_type_none_c_fixture_wp04("wrong_id_type");
    fx_19_capability_separation_f089_grant_foreign_binding_none_c_fixture_wp04("foreign_binding");
    fx_19_capability_separation_f089_grant_forged_binding_none_c_fixture_wp04("forged_binding");
}

fn f090_grant_session(n: &str, variant: &str) {
    let e = Env::fixture("f090");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let valid = e.speaker();
    let obs = e.observer();
    let before = e.status();

    match variant {
        "on_valid" => {
            assert_eq!(valid.session, SESS, "{n}: session preserved");
            assert_eq!(
                p.fixture_receipt(&valid, KEY),
                Ok(Some(r.clone())),
                "{n}: speak valid"
            );
            assert!(
                verify_pages(&collect_view(&e.store, &obs, "", 32).unwrap()),
                "{n}: observe valid"
            );
        }
        "on_missing" => {
            // Also the nearest control for the unavailable sessionless observer:
            // WP04 has no anonymous grant route, so a blank session is always refused.
            let who = e.principal(&e.creds.p);
            for blank in ["", "   "] {
                for cap in [Capability::Speak, Capability::Observe] {
                    assert_eq!(
                        e.t().grant(&who, blank, SCOPE, cap),
                        Err(Error::Denied),
                        "{n}: blank session {blank:?} for {cap:?}"
                    );
                }
            }
            let mut m = valid.clone();
            m.session.clear();
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: cleared session"
            );
            assert_eq!(p.fixture_receipt(&m, KEY), Err(Error::Denied), "{n}");
        }
        "wrong_id_type" => {
            // Fresh issuance: SourceId-shaped text is an opaque host session label.
            let fresh = &r.source_id.0;
            let who = e.principal(&e.creds.p);
            let g_spk = e
                .t()
                .grant(&who, fresh, SCOPE, Capability::Speak)
                .expect("opaque session issuance");
            let g_obs = e
                .t()
                .grant(&who, fresh, SCOPE, Capability::Observe)
                .expect("opaque session observe issuance");
            assert_eq!(
                g_spk.session.as_bytes(),
                fresh.as_bytes(),
                "{n}: byte-equal"
            );
            assert_ne!(g_spk.connection, valid.connection, "{n}: distinct issuance");
            // Allowed consumer per policy: bound principal, main scope.
            assert_eq!(
                p.fixture_receipt(&g_spk, KEY),
                Ok(Some(r.clone())),
                "{n}: fresh session speak"
            );
            assert!(
                verify_pages(&collect_view(&e.store, &g_obs, "", 32).unwrap()),
                "{n}: fresh session observe"
            );
            // Session possession is not authority: another principal holding the
            // grant, or its own grant on the same session, cannot read p's receipt.
            assert_eq!(
                e.q().fixture_receipt(&g_spk, KEY),
                Err(Error::Denied),
                "{n}: q holding p grant"
            );
            let gq = e.grant(&e.creds.q, fresh, SCOPE, Capability::Speak);
            assert_eq!(
                p.fixture_receipt(&gq, KEY),
                Err(Error::Denied),
                "{n}: p using q grant on same session"
            );
            assert_ne!(
                e.q().fixture_receipt(&gq, KEY),
                Ok(Some(r.clone())),
                "{n}: q never sees p receipt"
            );
            // Post-issuance tamper: legitimate grant rewritten to the fresh session.
            let mut m = valid.clone();
            m.session = fresh.clone();
            assert!(!e.t().permits(&m, Capability::Speak), "{n}: tamper");
            assert_eq!(
                p.fixture_receipt(&m, KEY),
                Err(Error::Denied),
                "{n}: tamper"
            );
            // Forged grant: same fields, never issued connection.
            let mut forged = g_spk.clone();
            forged.connection = tamper(&forged.connection);
            assert!(!e.t().permits(&forged, Capability::Speak), "{n}: forged");
            assert_eq!(
                p.fixture_receipt(&forged, KEY),
                Err(Error::Denied),
                "{n}: forged"
            );
            let mut forged_obs = g_obs.clone();
            forged_obs.connection = tamper(&forged_obs.connection);
            assert_eq!(
                e.store.evidence(&forged_obs, "", None, 16).err(),
                Some(Error::Denied),
                "{n}: forged observe"
            );
            // Unchanged legitimate use still works; retraction then denies.
            assert_eq!(p.fixture_receipt(&g_spk, KEY), Ok(Some(r.clone())), "{n}");
            e.t().retract(&g_spk);
            assert_eq!(
                p.fixture_receipt(&g_spk, KEY),
                Err(Error::Denied),
                "{n}: retracted"
            );
        }
        "foreign_binding" | "forged_binding" => {
            let mut m = valid.clone();
            m.session = match variant {
                "foreign_binding" => "foreign-session-2".into(),
                _ => tamper(&m.session),
            };
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: mutated session"
            );
            assert_eq!(p.fixture_receipt(&m, KEY), Err(Error::Denied), "{n}");
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_eq!(
        p.fixture_receipt(&valid, KEY),
        Ok(Some(r)),
        "{n}: control intact"
    );
    assert_progress(n, &e, "f090-next");
}

cases! { f090_grant_session:
    fx_19_capability_separation_f090_grant_on_valid_none_c_fixture_wp04("on_valid");
    fx_19_capability_separation_f090_grant_on_missing_none_c_fixture_wp04("on_missing");
    fx_19_capability_separation_f090_grant_wrong_id_type_none_c_fixture_wp04("wrong_id_type");
    fx_19_capability_separation_f090_grant_foreign_binding_none_c_fixture_wp04("foreign_binding");
    fx_19_capability_separation_f090_grant_forged_binding_none_c_fixture_wp04("forged_binding");
}

fn f091_grant_capability(n: &str, variant: &str) {
    let e = Env::fixture("f091");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let before = e.status();
    let all = [
        Capability::Speak,
        Capability::Observe,
        Capability::Output,
        Capability::Admin,
    ];
    match variant {
        "valid" => {
            for cap in all {
                let g = e.grant(&e.creds.p, SESS, SCOPE, cap);
                for check in all {
                    assert_eq!(
                        e.t().permits(&g, check),
                        cap == check,
                        "{n}: {cap:?} vs {check:?}"
                    );
                }
                assert_eq!(
                    p.fixture_receipt(&g, KEY),
                    if cap == Capability::Speak {
                        Ok(Some(r.clone()))
                    } else {
                        Err(Error::Denied)
                    },
                    "{n}: speak gate for {cap:?}"
                );
                assert_eq!(
                    e.store.evidence(&g, "", None, 16).is_ok(),
                    cap == Capability::Observe,
                    "{n}: observe gate for {cap:?}"
                );
            }
        }
        "self_asserted_right" => {
            let g_obs = e.observer();
            for forged_cap in [Capability::Speak, Capability::Output, Capability::Admin] {
                let mut forged = g_obs.clone();
                forged.capability = forged_cap;
                for check in all {
                    assert!(
                        !e.t().permits(&forged, check),
                        "{n}: forged {forged_cap:?} must not permit {check:?}"
                    );
                }
                assert_eq!(
                    p.fixture_receipt(&forged, KEY),
                    Err(Error::Denied),
                    "{n}: forged speak denied"
                );
                assert_eq!(
                    e.store.evidence(&forged, "", None, 16).err(),
                    Some(Error::Denied),
                    "{n}: forged observe denied"
                );
            }
            assert!(
                verify_pages(&collect_view(&e.store, &g_obs, "", 32).unwrap()),
                "{n}: original grant intact"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_progress(n, &e, "f091-next");
}

cases! { f091_grant_capability:
    fx_19_capability_separation_f091_grant_valid_none_c_fixture_wp04("valid");
    fx_19_capability_separation_f091_grant_self_asserted_right_none_c_fixture_wp04("self_asserted_right");
}

fn f092_grant_scope(n: &str, variant: &str) {
    let e = Env::fixture("f092");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let valid_spk = e.speaker();
    let valid_obs = e.observer();
    let before = e.status();

    match variant {
        "valid" => {
            assert_eq!(valid_spk.scope, SCOPE, "{n}");
            assert_eq!(
                p.fixture_receipt(&valid_spk, KEY),
                Ok(Some(r.clone())),
                "{n}"
            );
            assert!(
                verify_pages(&collect_view(&e.store, &valid_obs, "", 32).unwrap()),
                "{n}"
            );
        }
        "missing" => {
            let who = e.principal(&e.creds.p);
            assert_eq!(
                e.t().grant(&who, SESS, "", Capability::Observe),
                Err(Error::Denied),
                "{n}: empty scope"
            );
            assert_eq!(
                e.t().grant(&who, SESS, "   ", Capability::Speak),
                Err(Error::Denied),
                "{n}: blank scope"
            );
            let mut m = valid_obs.clone();
            m.scope.clear();
            assert_eq!(
                e.store.evidence(&m, "", None, 16).err(),
                Some(Error::Denied),
                "{n}"
            );
        }
        "wrong_ref_type" => {
            // Opaque non-main labels: SourceId-shaped text (the roster regression), a
            // foreign-domain name, an unknown scope and a versioned `main`. Each is
            // issued verbatim and live (first issue, not tamper); only use outside
            // `main` is refused.
            for bad_scope in [
                r.source_id.0.as_str(),
                "foreign-domain",
                "nonexistent-scope",
                "main:v2",
            ] {
                let g_spk = e.grant(&e.creds.p, SESS, bad_scope, Capability::Speak);
                let g_obs = e.grant(&e.creds.p, SESS, bad_scope, Capability::Observe);
                assert_eq!(
                    g_spk.scope.as_bytes(),
                    bad_scope.as_bytes(),
                    "{n}: {bad_scope} verbatim"
                );
                assert!(
                    e.t().permits(&g_spk, Capability::Speak),
                    "{n}: {bad_scope} live issue"
                );
                let mut tampered = valid_obs.clone();
                tampered.scope = bad_scope.into();
                assert_eq!(
                    e.store.evidence(&tampered, "", None, 16).err(),
                    Some(Error::Denied),
                    "{n}: {bad_scope} post-issuance scope tamper"
                );
                assert_eq!(
                    p.fixture_receipt(&g_spk, KEY),
                    Err(Error::Denied),
                    "{n}: {bad_scope} speak outside main"
                );
                assert_eq!(
                    e.store.evidence(&g_obs, "", None, 16).err(),
                    Some(Error::Denied),
                    "{n}: {bad_scope} observe outside main"
                );
            }
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_eq!(
        p.fixture_receipt(&valid_spk, KEY),
        Ok(Some(r)),
        "{n}: control intact"
    );
    assert_progress(n, &e, "f092-next");
}

cases! { f092_grant_scope:
    fx_19_capability_separation_f092_grant_valid_none_c_fixture_wp04("valid");
    fx_19_capability_separation_f092_grant_missing_none_c_fixture_wp04("missing");
    fx_19_capability_separation_f092_grant_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
}

fn f093_grant_revision(n: &str, variant: &str) {
    let e = Env::fixture("f093");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let g1 = e.speaker();
    assert_eq!(g1.revision, 1, "{n}: first grant rev == 1");
    let g2 = e.speaker();
    assert_eq!(g2.revision, 2, "{n}: second grant rev == 2");
    let before = e.status();

    match variant {
        "valid" => {
            assert_eq!(p.fixture_receipt(&g2, KEY), Ok(Some(r.clone())), "{n}");
        }
        "below_min" | "min" | "min_plus_one" | "interior" | "max_minus_one" | "max" => {
            // Mutate g2 (live revision 2) to each boundary value; only live rev 2 matches.
            let val: u64 = match variant {
                "below_min" => 0,
                "min" => 1,
                "min_plus_one" => 3,
                "interior" => 42,
                "max_minus_one" => u64::MAX - 1,
                _ => u64::MAX,
            };
            let mut m = g2.clone();
            m.revision = val;
            assert!(
                !e.t().permits(&m, Capability::Speak),
                "{n}: forged rev {val}"
            );
            assert_eq!(
                p.fixture_receipt(&m, KEY),
                Err(Error::Denied),
                "{n}: forged rev {val} denied"
            );
        }
        "incompatible_binding" => {
            e.t().retract(&g1);
            assert!(
                !e.t().permits(&g1, Capability::Speak),
                "{n}: retracted rev 1 denied"
            );
            assert_eq!(
                p.fixture_receipt(&g1, KEY),
                Err(Error::Denied),
                "{n}: retracted rev 1 receipt"
            );
            let mut stale = g2.clone();
            stale.revision = g1.revision;
            assert_eq!(
                p.fixture_receipt(&stale, KEY),
                Err(Error::Denied),
                "{n}: stale rev on g2 denied"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_eq!(
        p.fixture_receipt(&g2, KEY),
        Ok(Some(r)),
        "{n}: live control intact"
    );
    assert_progress(n, &e, "f093-next");
}

cases! { f093_grant_revision:
    fx_19_capability_separation_f093_grant_valid_none_c_fixture_wp04("valid");
    fx_19_capability_separation_f093_grant_below_min_none_c_fixture_wp04("below_min");
    fx_19_capability_separation_f093_grant_min_none_c_fixture_wp04("min");
    fx_19_capability_separation_f093_grant_min_plus_one_none_c_fixture_wp04("min_plus_one");
    fx_19_capability_separation_f093_grant_interior_none_c_fixture_wp04("interior");
    fx_19_capability_separation_f093_grant_max_minus_one_none_c_fixture_wp04("max_minus_one");
    fx_19_capability_separation_f093_grant_max_none_c_fixture_wp04("max");
    fx_19_capability_separation_f093_grant_incompatible_binding_none_c_fixture_wp04("incompatible_binding");
}

// ============================================================================
// f094–f110: Detail (real fixture frames + production Trace::decode_detail)
// ============================================================================

fn f094_f096_f097_detail_id(n: &str, field: &str, variant: &str) {
    let e = Env::fixture("f094-id");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    e.p().read(&r.source_id, 0, 16).unwrap();
    // Keyed and unkeyed frames carry the same identity; mutate both (`read.end`
    // carried the former f122 boot_id decode variants). Raw frames are untyped JSON:
    // `decode_detail` validates these fields at runtime; no type guarantees them.
    let frames = [
        find_frame(&e, "append", "transaction"),
        find_frame(&e, "read", "end"),
    ];
    for f in &frames {
        assert_eq!(decode_val(e.t(), f), Ok(true), "{n}: valid control frame");
    }
    let before = e.status();
    let in_domain = field != "boot_id";
    let own = if in_domain {
        &frames[0]["domain"][field]
    } else {
        &frames[0][field]
    };
    let own = own.as_str().expect("identity is text").to_owned();
    let bad: Vec<Option<Value>> = match variant {
        "valid" => Vec::new(),
        "missing" => vec![None],
        "null" => vec![Some(Value::Null)],
        "wrong_type" => vec![Some(json!(12345))],
        "wrong_id_type" => {
            // Well-formed identities of other types, and a non-UUID string.
            let other_type = if field == "domain_id" {
                e.t().boot().to_owned()
            } else {
                before.domain_id.clone()
            };
            vec![
                Some(json!(r.source_id.0)),
                Some(json!(other_type)),
                Some(json!("not-a-uuid")),
            ]
        }
        "foreign_binding" => {
            let other = Env::fixture("f094-foreign");
            let v = match field {
                "domain_id" => other.status().domain_id,
                "takeover_id" => other.status().takeover_id,
                _ => other.t().boot().to_owned(),
            };
            vec![Some(json!(v))]
        }
        "forged_binding" => vec![
            Some(json!("00000000-0000-4000-8000-000000000001")),
            Some(json!(tamper(&own))),
        ],
        other => unreachable!("{other}"),
    };
    for value in bad {
        for f in &frames {
            assert_eq!(
                decode_val(e.t(), &with_field(f, in_domain, field, value.clone())),
                Err(Error::Invalid),
                "{n}: {field}:{variant} {value:?} on {} must reject",
                f["operation"]
            );
        }
    }
    for f in &frames {
        assert_eq!(
            decode_val(e.t(), f),
            Ok(true),
            "{n}: intact control still decodes"
        );
    }
    assert_eq!(e.status(), before, "{n}: business unchanged");
    assert_progress(n, &e, "f094-next");
}

cases! { f094_f096_f097_detail_id:
    fx_21_dependency_closure_f094_detail_valid_none_c_fixture_wp04("domain_id", "valid");
    fx_21_dependency_closure_f094_detail_missing_none_c_fixture_wp04("domain_id", "missing");
    fx_21_dependency_closure_f094_detail_null_none_c_fixture_wp04("domain_id", "null");
    fx_21_dependency_closure_f094_detail_wrong_type_none_c_fixture_wp04("domain_id", "wrong_type");
    fx_21_dependency_closure_f094_detail_wrong_id_type_none_c_fixture_wp04("domain_id", "wrong_id_type");
    fx_21_dependency_closure_f094_detail_foreign_binding_none_c_fixture_wp04("domain_id", "foreign_binding");
    fx_21_dependency_closure_f094_detail_forged_binding_none_c_fixture_wp04("domain_id", "forged_binding");
    fx_21_dependency_closure_f096_detail_valid_none_c_fixture_wp04("takeover_id", "valid");
    fx_21_dependency_closure_f096_detail_missing_none_c_fixture_wp04("takeover_id", "missing");
    fx_21_dependency_closure_f096_detail_null_none_c_fixture_wp04("takeover_id", "null");
    fx_21_dependency_closure_f096_detail_wrong_type_none_c_fixture_wp04("takeover_id", "wrong_type");
    fx_21_dependency_closure_f096_detail_wrong_id_type_none_c_fixture_wp04("takeover_id", "wrong_id_type");
    fx_21_dependency_closure_f096_detail_foreign_binding_none_c_fixture_wp04("takeover_id", "foreign_binding");
    fx_21_dependency_closure_f096_detail_forged_binding_none_c_fixture_wp04("takeover_id", "forged_binding");
    fx_21_dependency_closure_f097_detail_valid_none_c_fixture_wp04("boot_id", "valid");
    fx_21_dependency_closure_f097_detail_missing_none_c_fixture_wp04("boot_id", "missing");
    fx_21_dependency_closure_f097_detail_null_none_c_fixture_wp04("boot_id", "null");
    fx_21_dependency_closure_f097_detail_wrong_type_none_c_fixture_wp04("boot_id", "wrong_type");
    fx_21_dependency_closure_f097_detail_wrong_id_type_none_c_fixture_wp04("boot_id", "wrong_id_type");
    fx_21_dependency_closure_f097_detail_foreign_binding_none_c_fixture_wp04("boot_id", "foreign_binding");
    fx_21_dependency_closure_f097_detail_forged_binding_none_c_fixture_wp04("boot_id", "forged_binding");
}

fn f095_detail_restore_epoch(n: &str, variant: &str) {
    let e = Env::fixture("f095");
    e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control");
    let live = base["domain"]["restore_epoch"].as_u64().unwrap();
    assert_eq!(live, 0, "{n}: fresh domain restore_epoch");
    let before = e.status();

    // Only the live epoch decodes. `valid` is also the min boundary (0), and
    // `min_plus_one` (1) is also the incompatible (other epoch) binding.
    let (got, ok) = if variant == "overflow" {
        (decode_overflow(e.t(), &base, "restore_epoch", live), false)
    } else {
        let (value, ok) = match variant {
            "valid" => (Some(json!(0u64)), true),
            "missing" => (None, false),
            "null" => (Some(Value::Null), false),
            "wrong_type" => (Some(json!("0")), false),
            "below_min" => (Some(json!(-1)), false),
            "min_plus_one" => (Some(json!(1u64)), false),
            "interior" => (Some(json!(42u64)), false),
            "max_minus_one" => (Some(json!(u64::MAX - 1)), false),
            "max" => (Some(json!(u64::MAX)), false),
            "fraction" => (Some(json!(1.5)), false),
            other => unreachable!("{other}"),
        };
        let m = with_field(&base, true, "restore_epoch", value);
        (decode_val(e.t(), &m), ok)
    };
    assert_eq!(got, expect(ok), "{n}: {variant}");
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control intact");
    assert_eq!(e.status(), before, "{n}");
}

cases! { f095_detail_restore_epoch:
    fx_21_dependency_closure_f095_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f095_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f095_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f095_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f095_detail_below_min_none_c_fixture_wp04("below_min");
    fx_21_dependency_closure_f095_detail_min_plus_one_none_c_fixture_wp04("min_plus_one");
    fx_21_dependency_closure_f095_detail_interior_none_c_fixture_wp04("interior");
    fx_21_dependency_closure_f095_detail_max_minus_one_none_c_fixture_wp04("max_minus_one");
    fx_21_dependency_closure_f095_detail_max_none_c_fixture_wp04("max");
    fx_21_dependency_closure_f095_detail_overflow_none_c_fixture_wp04("overflow");
    fx_21_dependency_closure_f095_detail_fraction_none_c_fixture_wp04("fraction");
}

fn f098_detail_seq(n: &str, variant: &str) {
    let e = Env::fixture("f098");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    e.p().read(&r.source_id, 0, 16).unwrap();
    // Keyed and unkeyed frames share the sequence check (`read.end` carried the
    // former f123 detail_seq decode variants). Any positive u64 decodes; 0 is reserved.
    let frames = [
        find_frame(&e, "append", "transaction"),
        find_frame(&e, "read", "end"),
    ];
    let before = e.status();
    for f in &frames {
        assert_eq!(decode_val(e.t(), f), Ok(true), "{n}: control");
        let live = f["detail_seq"].as_u64().unwrap();
        let (got, ok) = if variant == "overflow" {
            (decode_overflow(e.t(), f, "detail_seq", live), false)
        } else {
            let (value, ok) = match variant {
                "valid" => (Some(json!(live)), true),
                "missing" => (None, false),
                "null" => (Some(Value::Null), false),
                "wrong_type" => (Some(json!("1")), false),
                "below_min" => (Some(json!(-1)), false),
                "min" => (Some(json!(0u64)), false),
                "min_plus_one" => (Some(json!(1u64)), true),
                "interior" => (Some(json!(42u64)), true),
                "max_minus_one" => (Some(json!(u64::MAX - 1)), true),
                "max" => (Some(json!(u64::MAX)), true),
                "fraction" => (Some(json!(1.5)), false),
                other => unreachable!("{other}"),
            };
            let m = with_field(f, false, "detail_seq", value);
            (decode_val(e.t(), &m), ok)
        };
        assert_eq!(
            got,
            expect(ok),
            "{n}: {variant} on {}.{}",
            f["operation"],
            f["stage"]
        );
    }
    // Live emitted frames must have strictly increasing positive detail_seq.
    let seqs: Vec<u64> = real_frames(&e)
        .iter()
        .filter_map(|f| f["detail_seq"].as_u64())
        .collect();
    assert!(
        seqs.iter().all(|&s| s > 0) && seqs.windows(2).all(|w| w[0] < w[1]),
        "{n}: live seq strictly increasing"
    );
    assert_eq!(e.status(), before, "{n}");
}

cases! { f098_detail_seq:
    fx_21_dependency_closure_f098_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f098_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f098_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f098_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f098_detail_below_min_none_c_fixture_wp04("below_min");
    fx_21_dependency_closure_f098_detail_min_none_c_fixture_wp04("min");
    fx_21_dependency_closure_f098_detail_min_plus_one_none_c_fixture_wp04("min_plus_one");
    fx_21_dependency_closure_f098_detail_interior_none_c_fixture_wp04("interior");
    fx_21_dependency_closure_f098_detail_max_minus_one_none_c_fixture_wp04("max_minus_one");
    fx_21_dependency_closure_f098_detail_max_none_c_fixture_wp04("max");
    fx_21_dependency_closure_f098_detail_overflow_none_c_fixture_wp04("overflow");
    fx_21_dependency_closure_f098_detail_fraction_none_c_fixture_wp04("fraction");
}

fn f099_detail_schema_version(n: &str, variant: &str) {
    let e = Env::fixture("f099");
    e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();

    // Only schema version 1 decodes. `valid` is also the min boundary, and
    // `min_plus_one` (2) is also the incompatible version.
    let (value, ok) = match variant {
        "valid" => (Some(json!(1u32)), true),
        "missing" => (None, false),
        "null" => (Some(Value::Null), false),
        "wrong_type" => (Some(json!("1")), false),
        "below_min" => (Some(json!(0u32)), false),
        "min_plus_one" => (Some(json!(2u32)), false),
        "interior" => (Some(json!(7u32)), false),
        "max_minus_one" => (Some(json!(u32::MAX - 1)), false),
        "max" => (Some(json!(u32::MAX)), false),
        "overflow" => (Some(json!(u64::from(u32::MAX) + 1)), false),
        "fraction" => (Some(json!(1.5)), false),
        "negative" => (Some(json!(-1)), false),
        other => unreachable!("{other}"),
    };
    let m = with_field(&base, false, "schema_version", value);
    assert_eq!(decode_val(e.t(), &m), expect(ok), "{n}: {variant}");
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control");
    assert_eq!(e.status(), before, "{n}");
}

cases! { f099_detail_schema_version:
    fx_21_dependency_closure_f099_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f099_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f099_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f099_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f099_detail_below_min_none_c_fixture_wp04("below_min");
    fx_21_dependency_closure_f099_detail_min_plus_one_none_c_fixture_wp04("min_plus_one");
    fx_21_dependency_closure_f099_detail_interior_none_c_fixture_wp04("interior");
    fx_21_dependency_closure_f099_detail_max_minus_one_none_c_fixture_wp04("max_minus_one");
    fx_21_dependency_closure_f099_detail_max_none_c_fixture_wp04("max");
    fx_21_dependency_closure_f099_detail_overflow_none_c_fixture_wp04("overflow");
    fx_21_dependency_closure_f099_detail_fraction_none_c_fixture_wp04("fraction");
    fx_21_dependency_closure_f099_detail_negative_none_c_fixture_wp04("negative");
}

fn f100_f101_f102_detail_enum(n: &str, field: &str, variant: &str) {
    let e = Env::fixture("f100-enum");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    e.g().set_read(&r.source_id, true).unwrap();
    e.p().list(&crate::log::Filter::default(), 8, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();

    if variant == "valid" {
        match field {
            "module" => {
                // Verify all three real modules: store, grant, log.
                for (op, stage, mod_name) in [
                    ("append", "transaction", "store"),
                    ("set_read", "end", "grant"),
                    ("log_list", "end", "log"),
                ] {
                    let f = find_frame(&e, op, stage);
                    assert_eq!(f["module"], json!(mod_name), "{n}: {op} module");
                    assert_eq!(decode_val(e.t(), &f), Ok(true), "{n}: {mod_name} decodes");
                }
            }
            "operation" => {
                let ready = e.t().ready();
                for (op, stage) in [
                    ("append", "transaction"),
                    ("set_read", "end"),
                    ("log_list", "end"),
                    ("lifecycle", "ready"),
                ] {
                    assert!(
                        ready.operations.iter().any(|o| o == op),
                        "{n}: {op} in ready.operations"
                    );
                    let f = find_frame(&e, op, stage);
                    assert_eq!(decode_val(e.t(), &f), Ok(true), "{n}: {op} decodes");
                }
            }
            "stage" => {
                for (op, stage) in [
                    ("append", "start"),
                    ("append", "transaction"),
                    ("append", "end"),
                    ("lifecycle", "ready"),
                ] {
                    let f = find_frame(&e, op, stage);
                    assert_eq!(decode_val(e.t(), &f), Ok(true), "{n}: stage {stage}");
                }
            }
            _ => unreachable!(),
        }
        assert_eq!(e.status(), before, "{n}");
        return;
    }

    let bad = match variant {
        "missing" => vec![None],
        "null" => vec![Some(Value::Null)],
        "wrong_type" => vec![Some(json!(99))],
        "unknown_enum" => {
            // `gap` is a distinct record, not an Event stage. A known module that
            // does not match the operation is rejected too.
            let unknown = match field {
                "module" => "provider",
                "operation" => "model_invoke",
                _ => "gap",
            };
            let mut v = vec![Some(json!(unknown))];
            if field == "module" {
                v.push(Some(json!("grant")));
            }
            v
        }
        other => unreachable!("{other}"),
    };
    for value in bad {
        assert_eq!(
            decode_val(e.t(), &with_field(&base, false, field, value.clone())),
            Err(Error::Invalid),
            "{n}: {field}={value:?}"
        );
    }
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control intact");
    assert_eq!(e.status(), before, "{n}");
}

cases! { f100_f101_f102_detail_enum:
    fx_21_dependency_closure_f100_detail_valid_none_c_fixture_wp04("module", "valid");
    fx_21_dependency_closure_f100_detail_missing_none_c_fixture_wp04("module", "missing");
    fx_21_dependency_closure_f100_detail_null_none_c_fixture_wp04("module", "null");
    fx_21_dependency_closure_f100_detail_wrong_type_none_c_fixture_wp04("module", "wrong_type");
    fx_21_dependency_closure_f100_detail_unknown_enum_none_c_fixture_wp04("module", "unknown_enum");
    fx_21_dependency_closure_f101_detail_valid_none_c_fixture_wp04("operation", "valid");
    fx_21_dependency_closure_f101_detail_missing_none_c_fixture_wp04("operation", "missing");
    fx_21_dependency_closure_f101_detail_null_none_c_fixture_wp04("operation", "null");
    fx_21_dependency_closure_f101_detail_wrong_type_none_c_fixture_wp04("operation", "wrong_type");
    fx_21_dependency_closure_f101_detail_unknown_enum_none_c_fixture_wp04("operation", "unknown_enum");
    fx_21_dependency_closure_f102_detail_valid_none_c_fixture_wp04("stage", "valid");
    fx_21_dependency_closure_f102_detail_missing_none_c_fixture_wp04("stage", "missing");
    fx_21_dependency_closure_f102_detail_null_none_c_fixture_wp04("stage", "null");
    fx_21_dependency_closure_f102_detail_wrong_type_none_c_fixture_wp04("stage", "wrong_type");
    fx_21_dependency_closure_f102_detail_unknown_enum_none_c_fixture_wp04("stage", "unknown_enum");
}

fn f103_detail_observed_at(n: &str, variant: &str) {
    let e = Env::fixture("f103");
    e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();
    let bad = match variant {
        "valid" => {
            assert!(
                base["observed_at"].as_u64().unwrap() > 0,
                "{n}: real unix ms"
            );
            Vec::new()
        }
        "missing" => vec![None],
        "null" => vec![Some(Value::Null)],
        "wrong_type" => vec![Some(json!("2026-12-22T00:00:00.000Z"))],
        // Neither a negative number nor free text is an instant.
        "no_instant" => vec![Some(json!(-1)), Some(json!("not-an-instant"))],
        other => unreachable!("{other}"),
    };
    for value in bad {
        assert_eq!(
            decode_val(
                e.t(),
                &with_field(&base, false, "observed_at", value.clone())
            ),
            Err(Error::Invalid),
            "{n}: observed_at={value:?}"
        );
    }
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control");
    assert_eq!(e.status(), before, "{n}");
}

cases! { f103_detail_observed_at:
    fx_21_dependency_closure_f103_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f103_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f103_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f103_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f103_detail_no_instant_none_c_fixture_wp04("no_instant");
}

fn f104_detail_elapsed_ms(n: &str, variant: &str) {
    let e = Env::fixture("f104");
    e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();
    let with_pair = |us: u64, ms: u64| {
        let m = with_field(&base, false, "elapsed_us", Some(json!(us)));
        with_field(&m, false, "elapsed_ms", Some(json!(ms)))
    };

    match variant {
        "valid" => {
            let us = base["elapsed_us"].as_u64().unwrap();
            let ms = base["elapsed_ms"].as_u64().unwrap();
            assert_eq!(ms, us / 1_000, "{n}: correspondence");
            assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}");
        }
        "overflow" => {
            let live = base["elapsed_ms"].as_u64().unwrap();
            assert_eq!(
                decode_overflow(e.t(), &base, "elapsed_ms", live),
                Err(Error::Invalid),
                "{n}: overflow"
            );
        }
        "missing" | "null" | "wrong_type" | "below_min" | "fraction" => {
            let value = match variant {
                "missing" => None,
                "null" => Some(Value::Null),
                "wrong_type" => Some(json!("0")),
                "below_min" => Some(json!(-1)),
                _ => Some(json!(0.5)),
            };
            let m = with_field(&base, false, "elapsed_ms", value);
            assert_eq!(decode_val(e.t(), &m), Err(Error::Invalid), "{n}");
        }
        "min" | "min_plus_one" | "interior" | "max_minus_one" | "max" => {
            // Representable when elapsed_us matches; rejected when it does not.
            let max_corresp = u64::MAX / 1_000;
            let ms: u64 = match variant {
                "min" => 0,
                "min_plus_one" => 1,
                "interior" => 42,
                "max_minus_one" => max_corresp - 1,
                _ => max_corresp,
            };
            let mismatched_us = if ms == 0 { 2_000 } else { 0 };
            assert_eq!(
                decode_val(e.t(), &with_pair(mismatched_us, ms)),
                Err(Error::Invalid),
                "{n}: mismatched elapsed_us rejects"
            );
            assert_eq!(
                decode_val(e.t(), &with_pair(ms * 1_000, ms)),
                Ok(true),
                "{n}: matching elapsed_us decodes"
            );
            if variant == "max" {
                // u64::MAX cannot equal elapsed_us / 1_000 for any u64 elapsed_us.
                assert_eq!(
                    decode_val(e.t(), &with_pair(u64::MAX, u64::MAX)),
                    Err(Error::Invalid),
                    "{n}: u64::MAX breaks correspondence"
                );
            }
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f104_detail_elapsed_ms:
    fx_21_dependency_closure_f104_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f104_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f104_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f104_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f104_detail_below_min_none_c_fixture_wp04("below_min");
    fx_21_dependency_closure_f104_detail_min_none_c_fixture_wp04("min");
    fx_21_dependency_closure_f104_detail_min_plus_one_none_c_fixture_wp04("min_plus_one");
    fx_21_dependency_closure_f104_detail_interior_none_c_fixture_wp04("interior");
    fx_21_dependency_closure_f104_detail_max_minus_one_none_c_fixture_wp04("max_minus_one");
    fx_21_dependency_closure_f104_detail_max_none_c_fixture_wp04("max");
    fx_21_dependency_closure_f104_detail_overflow_none_c_fixture_wp04("overflow");
    fx_21_dependency_closure_f104_detail_fraction_none_c_fixture_wp04("fraction");
}

/// Keyed operations (`append`, `append_events`, `receipt`, `recover`, `withdraw`,
/// `withdraw_receipt`) require a lowercase 64-hex digest; unkeyed operations require
/// `correlation_id == attempt_id`.
fn f105_detail_correlation(n: &str, variant: &str) {
    let e = Env::fixture("f105");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();
    let reject = |frame: &Value, value: Option<Value>, what: &str| {
        assert_eq!(
            decode_val(e.t(), &with_field(frame, false, "correlation_id", value)),
            Err(Error::Invalid),
            "{n}: {what}"
        );
    };
    match variant {
        "valid" => {
            assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}");
            let obs = e.observer();
            let v1 = collect_view(&e.store, &obs, "append", 32).unwrap();
            let v2 = collect_view(&e.store, &obs, "append", 32).unwrap();
            let raw_corr = base["correlation_id"].as_str().unwrap();
            assert!(
                !serde_json::to_string(&v1).unwrap().contains(raw_corr),
                "{n}: raw correlation_id hidden"
            );
            assert_ne!(
                v1[0].rows[0].correlation, v2[0].rows[0].correlation,
                "{n}: opaque per view"
            );
        }
        "missing" => reject(&base, None, "missing"),
        "null" => reject(&base, Some(Value::Null), "null"),
        "wrong_type" => reject(&base, Some(json!(42)), "wrong_type"),
        "wrong_id_type" => {
            assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: keyed control");
            for bad in [
                r.source_id.0.clone(),
                e.status().domain_id,
                "not-uuid-or-digest".to_owned(),
                "A".repeat(64),
            ] {
                reject(&base, Some(json!(bad)), &format!("keyed rejects {bad}"));
            }
            e.p().read(&r.source_id, 0, 16).unwrap();
            let read_frame = find_frame(&e, "read", "end");
            assert_eq!(
                decode_val(e.t(), &read_frame),
                Ok(true),
                "{n}: unkeyed control"
            );
            for bad in [
                r.source_id.0.clone(),
                base["attempt_id"].as_str().unwrap().to_owned(),
            ] {
                reject(
                    &read_frame,
                    Some(json!(bad)),
                    &format!("unkeyed rejects {bad}"),
                );
            }
            assert_eq!(
                decode_val(e.t(), &base),
                Ok(true),
                "{n}: keyed control intact"
            );
            assert_eq!(
                decode_val(e.t(), &read_frame),
                Ok(true),
                "{n}: unkeyed control intact"
            );
        }
        "foreign_binding" => {
            let other = Env::fixture("f105-other");
            other.p().append(KEY, TEXT, None).unwrap();
            let other_frame = find_frame(&other, "append", "transaction");
            // A foreign 64-hex digest passes the shape check only; it proves no binding
            // or authorization, and live evidence stays isolated to its own domain.
            let m = with_field(
                &base,
                false,
                "correlation_id",
                Some(other_frame["correlation_id"].clone()),
            );
            assert_eq!(decode_val(e.t(), &m), Ok(true), "{n}: shape only");
            assert_eq!(
                e.store.evidence(&other.observer(), "", None, 16).err(),
                Some(Error::Denied),
                "{n}: no cross-domain elevation"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f105_detail_correlation:
    fx_21_dependency_closure_f105_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f105_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f105_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f105_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f105_detail_wrong_id_type_none_c_fixture_wp04("wrong_id_type");
    fx_21_dependency_closure_f105_detail_foreign_binding_none_c_fixture_wp04("foreign_binding");
}

fn f106_detail_parents(n: &str, variant: &str) {
    let e = Env::fixture("f106");
    let p = e.p();
    p.append(KEY, TEXT, None).unwrap();
    // recover nests receipt (setting parent) and repeating KEY sets predecessor.
    p.recover(KEY, TEXT, None).unwrap();
    let nested = find_frame(&e, "receipt", "start");
    assert!(
        nested["parent"].as_str().is_some(),
        "{n}: real nested frame has parent"
    );
    let before = e.status();

    let mut m = nested.clone();
    let obj = m.as_object_mut().unwrap();
    match variant {
        "valid" => {
            assert_eq!(
                decode_val(e.t(), &nested),
                Ok(true),
                "{n}: parent frame decodes"
            );
            let pages = collect_view(&e.store, &e.observer(), "", 64).unwrap();
            assert!(verify_pages(&pages), "{n}: view certifies");
            assert!(
                pages
                    .iter()
                    .flat_map(|pg| &pg.rows)
                    .any(|row| row.parent.is_some()),
                "{n}: authorized parent projected"
            );
        }
        "missing" => {
            // Option<String> in Event: omitting parent normalizes to None (root attempt).
            obj.remove("parent");
            assert_eq!(
                decode_val(e.t(), &m),
                Ok(true),
                "{n}: omitted Option<String> -> None"
            );
        }
        "null" => {
            obj.insert("parent".into(), Value::Null);
            assert_eq!(
                decode_val(e.t(), &m),
                Ok(true),
                "{n}: null Option<String> -> None"
            );
        }
        "wrong_type" => {
            let mut arr = nested.clone();
            arr.as_object_mut()
                .unwrap()
                .insert("parent".into(), json!(["not-an-option-string"]));
            assert_eq!(
                decode_val(e.t(), &arr),
                Err(Error::Invalid),
                "{n}: array rejected for Option<String>"
            );
            let mut num = nested.clone();
            num.as_object_mut()
                .unwrap()
                .insert("parent".into(), json!(123));
            assert_eq!(
                decode_val(e.t(), &num),
                Err(Error::Invalid),
                "{n}: int rejected"
            );
        }
        "bad_element" => {
            let mut bad_uuid = nested.clone();
            bad_uuid
                .as_object_mut()
                .unwrap()
                .insert("parent".into(), json!("not-a-uuid"));
            assert_eq!(
                decode_val(e.t(), &bad_uuid),
                Err(Error::Invalid),
                "{n}: non-uuid parent"
            );
            // Self-parent is rejected.
            let mut self_parent = nested.clone();
            let self_id = self_parent["attempt_id"].clone();
            self_parent
                .as_object_mut()
                .unwrap()
                .insert("parent".into(), self_id);
            assert_eq!(
                decode_val(e.t(), &self_parent),
                Err(Error::Invalid),
                "{n}: self-parent rejected"
            );
        }
        "cross_domain_member" | "dangling_member" => {
            // Unlinked / unauthorized parent attempt is never projected in live view.
            let pages = collect_view(&e.store, &e.observer(), "receipt", 64).unwrap();
            // Filtering to "receipt" excludes the "recover" parent attempt from `allowed`,
            // so projected `parent` is suppressed (None) rather than dangling.
            assert!(
                pages
                    .iter()
                    .flat_map(|pg| &pg.rows)
                    .all(|row| row.parent.is_none()),
                "{n}: unincluded parent not projected"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f106_detail_parents:
    fx_21_dependency_closure_f106_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f106_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f106_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f106_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f106_detail_bad_element_none_c_fixture_wp04("bad_element");
    fx_21_dependency_closure_f106_detail_cross_domain_member_none_c_fixture_wp04("cross_domain_member");
    fx_21_dependency_closure_f106_detail_dangling_member_none_c_fixture_wp04("dangling_member");
}

#[test]
fn f106_constraint_root_operation_without_parent_or_predecessor() {
    // A root append frame carries neither parent nor predecessor, decodes, and
    // projects None for both. This is not f106 `parents: []`: Event has no parents
    // array, so that case stays unavailable (see module docs).
    let e = Env::fixture("f106-root");
    e.p().append(KEY, TEXT, None).unwrap();
    let root = find_frame(&e, "append", "transaction");
    assert!(root["parent"].is_null(), "root append has no parent");
    assert!(
        root["predecessor"].is_null(),
        "root append has no predecessor"
    );
    assert_eq!(decode_val(e.t(), &root), Ok(true), "root frame decodes");
    let pages = collect_view(&e.store, &e.observer(), "append", 32).unwrap();
    assert!(
        verify_pages(&pages) && !pages[0].rows.is_empty(),
        "root view certifies"
    );
    assert!(
        pages[0]
            .rows
            .iter()
            .all(|row| row.parent.is_none() && row.predecessor.is_none()),
        "root operation projects parent=None and predecessor=None"
    );
}

fn f107_detail_scope(n: &str, variant: &str) {
    let e = Env::fixture("f107");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    let base = find_frame(&e, "append", "transaction");
    let before = e.status();

    if variant == "valid" {
        assert_eq!(base["scope"], json!(SCOPE), "{n}");
        assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}");
        assert_eq!(e.status(), before, "{n}");
        return;
    }
    // Only the fixed scope `main` decodes.
    let value = match variant {
        "missing" => None,
        "null" => Some(Value::Null),
        "wrong_type" => Some(json!(1)),
        "wrong_ref_type" => Some(json!(r.source_id.0)),
        "cross_domain" => Some(json!("foreign")),
        "missing_ref" => Some(json!("")),
        "wrong_version_for_fixed_ref" => Some(json!("main:v2")),
        "self_asserted_right" => Some(json!("admin")),
        other => unreachable!("{other}"),
    };
    let m = with_field(&base, false, "scope", value);
    assert_eq!(decode_val(e.t(), &m), Err(Error::Invalid), "{n}: {variant}");
    assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}: control intact");
    assert_eq!(e.status(), before, "{n}");
}

cases! { f107_detail_scope:
    fx_21_dependency_closure_f107_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f107_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f107_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f107_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f107_detail_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_21_dependency_closure_f107_detail_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_21_dependency_closure_f107_detail_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_21_dependency_closure_f107_detail_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
    fx_21_dependency_closure_f107_detail_self_asserted_right_none_c_fixture_wp04("self_asserted_right");
}

fn f108_detail_dependencies(n: &str, variant: &str) {
    let e = Env::fixture("f108");
    let p = e.p();
    let s1 = p.append(KEY, TEXT, None).unwrap().source_id;
    let dep_entry = Entry {
        dependencies: vec![Span {
            source: s1.clone(),
            rev: 1,
            start: 0,
            end: 8,
        }],
        ..Entry::main("f108 downstream")
    };
    let s2 = e
        .store
        .append_events(&e.creds.p, "f108-down", &[dep_entry])
        .unwrap()
        .source_id;
    p.read(&s2, 0, 16).unwrap();
    let base = find_frame(&e, "read", "end");
    assert_eq!(base["proof"], json!("source"), "{n}: source-bound control");
    let before = e.status();

    let mut m = base.clone();
    let obj = m.as_object_mut().unwrap();
    match variant {
        "valid" => {
            assert_eq!(decode_val(e.t(), &base), Ok(true), "{n}");
            let pages = collect_view(&e.store, &e.observer(), "read", 32).unwrap();
            assert!(
                verify_pages(&pages) && !pages[0].rows.is_empty(),
                "{n}: live dependency chain visible"
            );
        }
        "missing" => {
            obj.remove("source");
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: missing source on proof=source"
            );
        }
        "null" => {
            obj.insert("source".into(), Value::Null);
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: null source on proof=source"
            );
        }
        "wrong_type" => {
            obj.insert("source".into(), json!(123));
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: int source"
            );
            let mut m2 = base.clone();
            m2["revision"] = json!("1");
            assert_eq!(
                decode_val(e.t(), &m2),
                Err(Error::Invalid),
                "{n}: string revision"
            );
        }
        "empty" => {
            // Without source, proof="source" rejects; independent proof="no_source" requires receipt/end.
            obj.insert("source".into(), Value::Null);
            obj.insert("revision".into(), Value::Null);
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: empty source with proof=source"
            );
        }
        "bad_element" => {
            obj.insert("source".into(), json!("not-a-uuid"));
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: bad source uuid"
            );
            let mut m2 = base.clone();
            m2["revision"] = json!(2u64);
            assert_eq!(
                decode_val(e.t(), &m2),
                Err(Error::Invalid),
                "{n}: revision != 1"
            );
        }
        "cross_domain_member" => {
            let other = Env::fixture("f108-foreign");
            let alien = other.p().append(KEY, TEXT, None).unwrap().source_id;
            assert_eq!(
                p.read(&alien, 0, 16).err(),
                Some(Error::Denied),
                "{n}: alien read denied"
            );
            let pages = collect_view(&e.store, &e.observer(), "read", 64).unwrap();
            assert!(
                pages.iter().any(|pg| pg.gap) && !verify_pages(&pages),
                "{n}: alien attempt suppressed with gap"
            );
        }
        "dangling_member" => {
            // Revoking upstream s1 suppresses downstream s2's read attempt in evidence.
            e.g().set_read(&s1, false).unwrap();
            let pages = collect_view(&e.store, &e.observer(), "read", 64).unwrap();
            assert!(
                pages.iter().all(|pg| pg.rows.is_empty()),
                "{n}: revoked upstream hides dependent"
            );
            assert!(pages.iter().any(|pg| pg.gap), "{n}: gap indicated");
            e.g().set_read(&s1, true).unwrap();
            let restored = collect_view(&e.store, &e.observer(), "read", 64).unwrap();
            assert!(
                verify_pages(&restored) && !restored[0].rows.is_empty(),
                "{n}: restored"
            );
            return;
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f108_detail_dependencies:
    fx_21_dependency_closure_f108_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f108_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f108_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f108_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f108_detail_empty_none_c_fixture_wp04("empty");
    fx_21_dependency_closure_f108_detail_bad_element_none_c_fixture_wp04("bad_element");
    fx_21_dependency_closure_f108_detail_cross_domain_member_none_c_fixture_wp04("cross_domain_member");
    fx_21_dependency_closure_f108_detail_dangling_member_none_c_fixture_wp04("dangling_member");
}

fn f109_detail_provenance(n: &str, variant: &str) {
    let e = Env::fixture("f109");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    assert_eq!(p.receipt(UNUSED).unwrap(), None, "{n}: unused key miss");
    let src_frame = find_frame(&e, "append", "transaction");
    let ind_frame = find_frame(&e, "receipt", "end");
    let life_frame = find_frame(&e, "lifecycle", "ready");
    let before = e.status();

    let (frame, field, value) = match variant {
        "valid" => {
            assert_eq!(src_frame["proof"], json!("source"), "{n}");
            assert_eq!(ind_frame["proof"], json!("no_source"), "{n}");
            assert_eq!(life_frame["proof"], json!("lifecycle"), "{n}");
            for f in [&src_frame, &ind_frame, &life_frame] {
                assert_eq!(
                    decode_val(e.t(), f),
                    Ok(true),
                    "{n}: provenance arm decodes"
                );
            }
            // Independent receipt miss stays visible even after unrelated source revocation.
            e.g().set_read(&s, false).unwrap();
            let pages = collect_view(&e.store, &e.observer(), "receipt", 32).unwrap();
            assert!(
                verify_pages(&pages) && !pages[0].rows.is_empty(),
                "{n}: independent miss survives unrelated revoke"
            );
            e.g().set_read(&s, true).unwrap();
            return;
        }
        "missing" => (&src_frame, "proof", None),
        "null" => (&src_frame, "proof", Some(Value::Null)),
        "wrong_type" => (&src_frame, "proof", Some(json!(true))),
        "wrong_ref_type" => (&src_frame, "proof", Some(json!("redacted"))),
        "cross_domain" => (&src_frame, "proof", Some(json!("foreign"))),
        "missing_ref" => (&src_frame, "proof", Some(json!(""))),
        "wrong_version_for_fixed_ref" => {
            // `independent` must agree with the proof arm, in both directions.
            let m2 = with_field(&ind_frame, false, "independent", Some(json!(false)));
            assert_eq!(
                decode_val(e.t(), &m2),
                Err(Error::Invalid),
                "{n}: no_source+independent=false"
            );
            (&src_frame, "independent", Some(json!(true)))
        }
        other => unreachable!("{other}"),
    };
    let m = with_field(frame, false, field, value);
    assert_eq!(decode_val(e.t(), &m), Err(Error::Invalid), "{n}: {variant}");
    assert_eq!(
        decode_val(e.t(), &src_frame),
        Ok(true),
        "{n}: control intact"
    );
    assert_eq!(e.status(), before, "{n}");
}

cases! { f109_detail_provenance:
    fx_21_dependency_closure_f109_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f109_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f109_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f109_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f109_detail_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_21_dependency_closure_f109_detail_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_21_dependency_closure_f109_detail_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_21_dependency_closure_f109_detail_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

fn f110_detail_commit(n: &str, variant: &str) {
    let e = Env::fixture("f110");
    let r = e.p().append(KEY, TEXT, None).unwrap();
    let tx_frame = find_frame(&e, "append", "transaction");
    let start_frame = find_frame(&e, "append", "start");
    let before = e.status();

    let mut m = tx_frame.clone();
    let obj = m.as_object_mut().unwrap();
    match variant {
        "valid" => {
            assert_eq!(
                tx_frame["tx_seq"],
                json!(r.tx_seq),
                "{n}: tx_seq matches receipt"
            );
            assert_eq!(
                tx_frame["event_seq"],
                json!(r.event_seq),
                "{n}: event_seq matches receipt"
            );
            assert_eq!(decode_val(e.t(), &tx_frame), Ok(true), "{n}");
        }
        "missing" => {
            // Non-transaction stage allows omitted tx_seq/event_seq; transaction stage rejects it.
            let mut s = start_frame.clone();
            s.as_object_mut().unwrap().remove("tx_seq");
            s.as_object_mut().unwrap().remove("event_seq");
            assert_eq!(
                decode_val(e.t(), &s),
                Ok(true),
                "{n}: absent on non-tx stage"
            );
            obj.remove("tx_seq");
            obj.remove("event_seq");
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: absent on transaction stage"
            );
        }
        "null" => {
            obj.insert("tx_seq".into(), Value::Null);
            obj.insert("event_seq".into(), Value::Null);
            assert_eq!(
                decode_val(e.t(), &m),
                Err(Error::Invalid),
                "{n}: null on transaction stage"
            );
        }
        "wrong_type" => {
            obj.insert("tx_seq".into(), json!("1"));
            assert_eq!(decode_val(e.t(), &m), Err(Error::Invalid), "{n}");
        }
        "wrong_ref_type" | "missing_ref" | "wrong_version_for_fixed_ref" => {
            // Half-present pair or zero sequence is rejected.
            let (tx, ev) = match variant {
                "wrong_ref_type" => (json!(1u64), Value::Null),
                "missing_ref" => (Value::Null, json!(1u64)),
                _ => (json!(0u64), json!(0u64)),
            };
            obj.insert("tx_seq".into(), tx);
            obj.insert("event_seq".into(), ev);
            assert_eq!(decode_val(e.t(), &m), Err(Error::Invalid), "{n}: {variant}");
        }
        "cross_domain" => {
            // High tx_seq decodes syntactically, but is never a substitute for keyed p.receipt lookup.
            obj.insert("tx_seq".into(), json!(r.tx_seq + 999));
            obj.insert("event_seq".into(), json!(r.event_seq + 999));
            assert_eq!(decode_val(e.t(), &m), Ok(true), "{n}: shape_ok only");
            assert_eq!(
                e.p().receipt(KEY).unwrap(),
                Some(r),
                "{n}: authoritative receipt unchanged"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f110_detail_commit:
    fx_21_dependency_closure_f110_detail_valid_none_c_fixture_wp04("valid");
    fx_21_dependency_closure_f110_detail_missing_none_c_fixture_wp04("missing");
    fx_21_dependency_closure_f110_detail_null_none_c_fixture_wp04("null");
    fx_21_dependency_closure_f110_detail_wrong_type_none_c_fixture_wp04("wrong_type");
    fx_21_dependency_closure_f110_detail_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_21_dependency_closure_f110_detail_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_21_dependency_closure_f110_detail_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_21_dependency_closure_f110_detail_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

#[test]
fn f111_constraint_output_unavailable_until_wp05() {
    // Accounts for f111 (all 8 rows unavailable in WP04; never marked PASS).
    let e = Env::fixture("f111-constraint");
    assert!(
        !e.t().ready().output,
        "f111: Ready.output must be false in WP04"
    );
    e.p().append(KEY, TEXT, None).unwrap();
    let g_out = e.grant(&e.creds.p, SESS, SCOPE, Capability::Output);
    assert_eq!(
        e.store.evidence(&g_out, "", None, 16).err(),
        Some(Error::Denied),
        "f111: Output grant cannot observe"
    );
    assert_eq!(
        e.p().fixture_receipt(&g_out, KEY),
        Err(Error::Denied),
        "f111: Output grant cannot speak"
    );
    let frame = find_frame(&e, "append", "transaction");
    assert!(
        frame.get("output").is_none(),
        "f111: active append.transaction omits output"
    );
    assert_eq!(
        decode_val(e.t(), &frame),
        Ok(true),
        "f111: frame omitting output decodes Ok(true)"
    );
    for bad_out in [Value::Null, json!(123), json!("model-out")] {
        let mut with_out = frame.clone();
        with_out
            .as_object_mut()
            .unwrap()
            .insert("output".into(), bad_out);
        assert_eq!(
            decode_val(e.t(), &with_out),
            Err(Error::Invalid),
            "f111: unknown output field denied by Event"
        );
    }
}

// ============================================================================
// f112–f120: TraceView & f122–f124: TraceIdentity (f121 view id shares f112/f118)
// ============================================================================

fn seed_multi_page(e: &Env) -> (SourceId, Grant, EvidencePage, String) {
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    let go = e.observer();
    let p0 = e.store.evidence(&go, "read", None, 1).unwrap();
    let tok = p0.next.clone().expect("needs > 1 page");
    (s, go, p0, tok)
}

fn f112_view_id(n: &str, variant: &str) {
    let e = Env::fixture("f112");
    let (s, go, _p0, _tok) = seed_multi_page(&e);
    let pages = collect_view(&e.store, &go, "read", 1).unwrap();
    assert!(
        pages.len() >= 2 && verify_pages(&pages),
        "{n}: control view"
    );
    let before = e.status();

    let mut mutated = pages.clone();
    match variant {
        "valid" => {
            assert!(
                pages.iter().all(|pg| pg.view == pages[0].view),
                "{n}: consistent view id"
            );
            let fresh = collect_view(&e.store, &go, "read", 1).unwrap();
            assert_ne!(fresh[0].view, pages[0].view, "{n}: new view gets new id");
        }
        "missing" => {
            mutated[1].view.clear();
            assert!(!verify_pages(&mutated), "{n}: empty view rejected");
        }
        "wrong_id_type" => {
            for bad in [
                "not-a-uuid".to_owned(),
                s.0.clone(),
                e.status().domain_id,
                e.t().boot().to_owned(),
            ] {
                let mut m = pages.clone();
                m[1].view = bad;
                assert!(!verify_pages(&m), "{n}: wrong_id_type view rejected");
            }
        }
        "foreign_binding" => {
            let other = Env::fixture("f112-other");
            let (_s2, go2, _, _) = seed_multi_page(&other);
            let other_pages = collect_view(&other.store, &go2, "read", 1).unwrap();
            mutated[1].view = other_pages[0].view.clone();
            assert!(!verify_pages(&mutated), "{n}: foreign view id rejected");
        }
        "forged_binding" => {
            mutated[1].view = tamper(&mutated[1].view);
            assert!(!verify_pages(&mutated), "{n}: forged view id rejected");
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert!(verify_pages(&pages), "{n}: intact control");
}

cases! { f112_view_id:
    fx_15_revoked_view_f112_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f112_view_missing_none_c_fixture_wp04("missing");
    fx_15_revoked_view_f112_view_wrong_id_type_none_c_fixture_wp04("wrong_id_type");
    fx_15_revoked_view_f112_view_foreign_binding_none_c_fixture_wp04("foreign_binding");
    fx_15_revoked_view_f112_view_forged_binding_none_c_fixture_wp04("forged_binding");
}

fn f113_view_principal(n: &str, variant: &str) {
    let e = Env::fixture("f113");
    let (s, go, p0, tok) = seed_multi_page(&e);
    let before = e.status();
    match variant {
        "valid" => {
            let p1 = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            assert_eq!(p1.view, p0.view, "{n}");
        }
        "missing" => {
            let mut m = go.clone();
            m.principal.clear();
            assert_eq!(
                e.store.evidence(&m, "read", Some(&tok), 1).err(),
                Some(Error::Denied),
                "{n}"
            );
        }
        "wrong_ref_type" => {
            let g_src = e.t().grant(&s.0, SESS, SCOPE, Capability::Observe).unwrap();
            assert_eq!(
                e.store.evidence(&g_src, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}"
            );
        }
        "cross_domain" => {
            let other = Env::fixture("f113-other");
            let g_other = other.observer();
            assert_eq!(
                e.store.evidence(&g_other, "read", Some(&tok), 1).err(),
                Some(Error::Denied),
                "{n}"
            );
        }
        "missing_ref" => {
            // Also covers the self-asserted claim: q's own valid grant cannot
            // continue p's view.
            let gq = e.grant(&e.creds.q, SESS, SCOPE, Capability::Observe);
            assert_eq!(
                e.store.evidence(&gq, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: q cannot continue p view"
            );
        }
        "wrong_version_for_fixed_ref" => {
            let go2 = e.observer();
            assert_eq!(
                e.store.evidence(&go2, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: different grant connection"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert!(
        e.store.evidence(&go, "read", Some(&tok), 1).is_ok(),
        "{n}: intact control continues"
    );
}

cases! { f113_view_principal:
    fx_15_revoked_view_f113_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f113_view_missing_none_c_fixture_wp04("missing");
    fx_15_revoked_view_f113_view_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_15_revoked_view_f113_view_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_15_revoked_view_f113_view_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_15_revoked_view_f113_view_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

fn f114_view_grant_rev(n: &str, variant: &str) {
    let e = Env::fixture("f114");
    let (s, go, _p0, tok) = seed_multi_page(&e);
    let before = e.status();

    match variant {
        "valid" => {
            assert!(e.store.evidence(&go, "read", Some(&tok), 1).is_ok(), "{n}");
            assert_eq!(e.status(), before, "{n}");
        }
        "incompatible_binding" => {
            // Business grant revision change invalidates open view continuation.
            let gr0 = e.status().grant_revision;
            e.g().set_read(&s, false).unwrap();
            assert_eq!(
                e.status().grant_revision,
                gr0 + 1,
                "{n}: concrete grant_revision incremented by 1"
            );
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: read revoke invalidates"
            );
            e.g().set_read(&s, true).unwrap();
            let fresh = collect_view(&e.store, &go, "read", 1).unwrap();
            assert!(
                verify_pages(&fresh) && !fresh[0].rows.is_empty(),
                "{n}: fresh view after restore"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { f114_view_grant_rev:
    fx_15_revoked_view_f114_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f114_view_incompatible_binding_none_c_fixture_wp04("incompatible_binding");
}

fn f115_view_visibility_epoch(n: &str, variant: &str) {
    let e = Env::fixture("f115");
    let (s, go, _p0, tok) = seed_multi_page(&e);
    let epoch0 = e.status().visibility_epoch;
    match variant {
        "valid" => {
            assert!(e.store.evidence(&go, "read", Some(&tok), 1).is_ok(), "{n}");
            assert_eq!(e.status().visibility_epoch, epoch0, "{n}");
        }
        "foreign_binding" => {
            withdraw_source(&e, &s, "f115-w");
            assert_eq!(
                e.status().visibility_epoch,
                epoch0 + 1,
                "{n}: visibility_epoch advanced"
            );
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: stale visibility_epoch rejected"
            );
            let fresh = collect_view(&e.store, &go, "read", 16).unwrap();
            assert!(
                fresh.iter().all(|pg| pg.rows.is_empty()),
                "{n}: withdrawn source rows suppressed"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { f115_view_visibility_epoch:
    fx_15_revoked_view_f115_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f115_view_foreign_binding_none_c_fixture_wp04("foreign_binding");
}

fn f116_view_filter(n: &str, variant: &str) {
    let e = Env::fixture("f116");
    let (_s, go, _p0, tok) = seed_multi_page(&e);
    let before = e.status();
    match variant {
        "valid" => {
            let p1 = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            assert_eq!(p1.filter, "read", "{n}");
            assert!(
                verify_pages(&collect_view(&e.store, &go, "", 16).unwrap()),
                "{n}: empty filter valid"
            );
        }
        "wrong_length" => {
            let long_filter = "a".repeat(129);
            assert_eq!(
                e.store.evidence(&go, &long_filter, None, 16).err(),
                Some(Error::Invalid),
                "{n}: >128 bytes rejected"
            );
            assert_eq!(
                e.store.evidence(&go, "bad filter!", None, 16).err(),
                Some(Error::Invalid),
                "{n}: illegal chars rejected"
            );
        }
        "wrong_digest" => {
            let mut pages = collect_view(&e.store, &go, "read", 1).unwrap();
            pages[0].set_digest = tamper(&pages[0].set_digest);
            assert!(!verify_pages(&pages), "{n}: altered set_digest rejected");
        }
        "view_mismatch" => {
            assert_eq!(
                e.store.evidence(&go, "append", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: switched filter rejected"
            );
            assert_eq!(
                e.store.evidence(&go, "", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: cleared filter rejected"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert!(
        e.store.evidence(&go, "read", Some(&tok), 1).is_ok(),
        "{n}: intact control"
    );
}

cases! { f116_view_filter:
    fx_15_revoked_view_f116_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f116_view_wrong_length_none_c_fixture_wp04("wrong_length");
    fx_15_revoked_view_f116_view_wrong_digest_none_c_fixture_wp04("wrong_digest");
    fx_15_revoked_view_f116_view_view_mismatch_none_c_fixture_wp04("view_mismatch");
}

fn f117_view_bounds(n: &str, variant: &str) {
    let e = Env::fixture("f117");
    let (s, go, p0, tok) = seed_multi_page(&e);
    match variant {
        "valid" => {
            // Later reads/writes do not extend an already frozen view.
            e.p().read(&s, 0, 16).unwrap();
            let mut pages = vec![p0];
            let mut cur = Some(tok);
            while let Some(c) = cur {
                let pg = e.store.evidence(&go, "read", Some(&c), 1).unwrap();
                cur = pg.next.clone();
                pages.push(pg);
            }
            assert!(
                verify_pages(&pages),
                "{n}: frozen bounds intact despite later write"
            );
            let fresh = collect_view(&e.store, &go, "read", 16).unwrap();
            let frozen_count: usize = pages.iter().map(|pg| pg.rows.len()).sum();
            let fresh_count: usize = fresh.iter().map(|pg| pg.rows.len()).sum();
            assert!(fresh_count > frozen_count, "{n}: new view sees later read");
        }
        "wrong_version_for_fixed_ref" => {
            // Impairing the trace writer advances health generation and invalidates continuation.
            e.t()
                .control(Some(Arc::new(|point, _| crate::trace::Control {
                    fail_io: point == crate::trace::Point::Append,
                    ..Default::default()
                })));
            e.p().receipt(UNUSED).unwrap();
            assert!(!e.t().flush(), "{n}: writer impaired");
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: impaired bounds invalidated"
            );
            e.t().control(None);
            assert!(e.t().recover(), "{n}: recovered");
        }
        other => unreachable!("{other}"),
    }
}

cases! { f117_view_bounds:
    fx_15_revoked_view_f117_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f117_view_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

fn f118_view_position(n: &str, variant: &str) {
    let e = Env::fixture("f118");
    let (s, go, p0, tok) = seed_multi_page(&e);
    let before = e.status();
    match variant {
        "valid" => {
            let p1a = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            let p1b = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            assert_eq!(
                p1a.page_digest, p1b.page_digest,
                "{n}: same token replays same page"
            );
            assert_eq!(p1a.rows[0].id, p1b.rows[0].id, "{n}: stable row id");
        }
        "missing" => {
            assert_eq!(
                e.store.evidence(&go, "read", Some(""), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: empty token"
            );
        }
        "wrong_ref_type" => {
            // Passing a SourceId or view_id as a cursor token is rejected.
            assert_eq!(
                e.store.evidence(&go, "read", Some(&s.0), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: source_id as cursor"
            );
            assert_eq!(
                e.store.evidence(&go, "read", Some(&p0.view), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: view_id as cursor"
            );
        }
        "missing_ref" => {
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tamper(&tok)), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: nonexistent cursor token"
            );
        }
        "cross_domain" => {
            let other = Env::fixture("f118-other");
            let (_, _go2, _, tok2) = seed_multi_page(&other);
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok2), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: foreign token"
            );
        }
        "view_mismatch" => {
            let v2 = collect_view(&e.store, &go, "read", 1).unwrap();
            let p1 = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            assert!(
                !verify_pages(&[p0.clone(), v2[1].clone()]),
                "{n}: cross-view page splice rejected"
            );
            let mut bad = vec![p0, p1];
            bad[1].cursor = v2[0].next.clone();
            assert!(
                !verify_pages(&bad),
                "{n}: genuine cursor from another view rejected"
            );
        }
        "wrong_version_for_fixed_ref" => {
            let p1 = e.store.evidence(&go, "read", Some(&tok), 1).unwrap();
            let mut bad = vec![p0, p1];
            bad[1].cursor = Some(tamper(&tok));
            assert!(
                !verify_pages(&bad),
                "{n}: altered cursor version fails verify_pages"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert!(
        e.store.evidence(&go, "read", Some(&tok), 1).is_ok(),
        "{n}: control intact"
    );
}

cases! { f118_view_position:
    fx_15_revoked_view_f118_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f118_view_missing_none_c_fixture_wp04("missing");
    fx_15_revoked_view_f118_view_wrong_ref_type_none_c_fixture_wp04("wrong_ref_type");
    fx_15_revoked_view_f118_view_cross_domain_none_c_fixture_wp04("cross_domain");
    fx_15_revoked_view_f118_view_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_15_revoked_view_f118_view_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
    fx_15_revoked_view_f118_view_view_mismatch_none_c_fixture_wp04("view_mismatch");
}

fn f119_view_coverage(n: &str, variant: &str) {
    let e = Env::fixture("f119");
    let (_s, go, _p0, _tok) = seed_multi_page(&e);
    let pages = collect_view(&e.store, &go, "read", 1).unwrap();
    let before = e.status();

    match variant {
        "valid" => {
            assert!(
                pages
                    .iter()
                    .all(|pg| !pg.gap && pg.coverage == CoverageState::Complete),
                "{n}"
            );
            assert!(verify_pages(&pages), "{n}");
        }
        "missing_ref" => {
            let mut mutated = pages.clone();
            mutated[0].gap = true;
            assert!(!verify_pages(&mutated), "{n}: gap=true fails verify_pages");
        }
        "wrong_version_for_fixed_ref" => {
            let mut mutated = pages.clone();
            mutated[0].coverage = CoverageState::Restricted;
            assert!(
                !verify_pages(&mutated),
                "{n}: restricted coverage fails verify_pages"
            );
            e.t().restrict_coverage(&go).unwrap();
            let restricted = collect_view(&e.store, &go, "read", 16).unwrap();
            assert!(
                restricted
                    .iter()
                    .all(|pg| pg.gap && pg.coverage == CoverageState::Restricted),
                "{n}: live restrict_coverage"
            );
            assert!(
                !verify_pages(&restricted),
                "{n}: restricted view cannot certify"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f119_view_coverage:
    fx_15_revoked_view_f119_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f119_view_missing_ref_none_c_fixture_wp04("missing_ref");
    fx_15_revoked_view_f119_view_wrong_version_for_fixed_ref_none_c_fixture_wp04("wrong_version_for_fixed_ref");
}

fn f120_view_identity_map(n: &str, variant: &str) {
    let e = Env::fixture("f120");
    let (_s, go, _p0, tok) = seed_multi_page(&e);
    let pages1 = collect_view(&e.store, &go, "read", 1).unwrap();
    let ids1: HashSet<String> = pages1
        .iter()
        .flat_map(|pg| pg.rows.iter().map(|r| r.id.clone()))
        .collect();
    let before = e.status();

    match variant {
        "valid" => {
            assert!(verify_pages(&pages1) && !ids1.is_empty(), "{n}");
        }
        "missing_ref" => {
            // Single-view mapping eviction: drop only v_drop's mapping while v_keep continues.
            let p_drop0 = e.store.evidence(&go, "read", None, 1).unwrap();
            let tok_drop = p_drop0.next.clone().expect("v_drop needs > 1 page");
            let p_keep0 = e.store.evidence(&go, "read", None, 1).unwrap();
            let tok_keep = p_keep0.next.clone().expect("v_keep needs > 1 page");
            let ids_drop0: HashSet<String> = p_drop0.rows.iter().map(|r| r.id.clone()).collect();
            assert!(
                e.t().clear_mapping(&p_drop0.view),
                "{n}: first clear_mapping returns true"
            );
            assert!(
                !e.t().clear_mapping(&p_drop0.view),
                "{n}: second clear_mapping returns false"
            );
            assert!(
                !e.t().clear_mapping("00000000-0000-4000-8000-000000000000"),
                "{n}: unknown view returns false"
            );
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok_drop), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: evicted view cursor fails"
            );
            let mut keep_pages = vec![p_keep0];
            let mut cur = Some(tok_keep);
            while let Some(c) = cur {
                let pg = e.store.evidence(&go, "read", Some(&c), 1).unwrap();
                cur = pg.next.clone();
                keep_pages.push(pg);
            }
            assert!(
                verify_pages(&keep_pages),
                "{n}: unaffected view continues and certifies"
            );
            let v_new = collect_view(&e.store, &go, "read", 1).unwrap();
            let ids_new: HashSet<String> = v_new
                .iter()
                .flat_map(|pg| pg.rows.iter().map(|r| r.id.clone()))
                .collect();
            assert!(
                verify_pages(&v_new) && ids_drop0.is_disjoint(&ids_new),
                "{n}: fresh view has disjoint IDs from p_drop0"
            );

            // Keep existing clear_views() control.
            e.t().clear_views();
            assert_eq!(
                e.store.evidence(&go, "read", Some(&tok), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: cleared view map invalidates cursor"
            );
            let pages2 = collect_view(&e.store, &go, "read", 1).unwrap();
            let ids2: HashSet<String> = pages2
                .iter()
                .flat_map(|pg| pg.rows.iter().map(|r| r.id.clone()))
                .collect();
            assert!(
                verify_pages(&pages2) && ids1.is_disjoint(&ids2),
                "{n}: fresh view has disjoint projected IDs"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f120_view_identity_map:
    fx_15_revoked_view_f120_view_valid_none_c_fixture_wp04("valid");
    fx_15_revoked_view_f120_view_missing_ref_none_c_fixture_wp04("missing_ref");
}

fn f122_f123_f124_trace_identity(n: &str, row: &str, variant: &str) {
    let e = Env::fixture("f121-id");
    let (s, go, _p0, tok) = seed_multi_page(&e);
    let v1 = collect_view(&e.store, &go, "read", 1).unwrap();
    let v2 = collect_view(&e.store, &go, "read", 1).unwrap();
    assert!(
        v1.len() >= 2 && verify_pages(&v1) && verify_pages(&v2),
        "{n}: controls"
    );

    match (row, variant) {
        ("f122", "valid") => {
            let boot1 = e.t().boot().to_owned();
            let e2 = e.reopen();
            assert_ne!(e2.t().boot(), boot1, "{n}: cold reopen issues new boot_id");
            assert_eq!(
                e2.store.evidence(&go, "read", Some(&tok), 1).err(),
                Some(Error::Denied),
                "{n}: prior boot grant rejected"
            );
            assert_eq!(
                e2.store
                    .evidence(&e2.observer(), "read", Some(&tok), 1)
                    .err(),
                Some(Error::ResyncRequired),
                "{n}: prior boot cursor rejected"
            );
        }
        ("f123", "valid") => {
            let json_out = serde_json::to_string(&v1).unwrap();
            assert!(
                !json_out.contains("\"detail_seq\""),
                "{n}: internal detail_seq never exposed"
            );
            let seqs: Vec<u64> = real_frames(&e)
                .iter()
                .filter_map(|f| f["detail_seq"].as_u64())
                .collect();
            assert!(
                seqs.iter().all(|&s| s > 0)
                    && seqs.iter().collect::<HashSet<_>>().len() == seqs.len(),
                "{n}: unique positive internal detail_seq"
            );
        }
        ("f123", "view_mismatch") => {
            // Internal detail_seq cannot be used as a client cursor key.
            assert_eq!(
                e.store.evidence(&go, "read", Some("1"), 1).err(),
                Some(Error::ResyncRequired),
                "{n}: raw detail_seq cursor rejected"
            );
        }
        ("f124", "valid") => {
            let ids: Vec<&str> = v1
                .iter()
                .flat_map(|pg| pg.rows.iter().map(|r| r.id.as_str()))
                .collect();
            assert!(
                ids.iter().collect::<HashSet<_>>().len() == ids.len(),
                "{n}: unique Projected.id"
            );
            let again = e
                .store
                .evidence(&go, "read", v1[0].next.as_deref(), 1)
                .unwrap();
            assert_eq!(again.view, v1[1].view, "{n}: same view on replay");
            assert_eq!(
                again.rows[0].id, v1[1].rows[0].id,
                "{n}: stable id on same-view replay"
            );
            assert_eq!(
                again.page_digest, v1[1].page_digest,
                "{n}: same page_digest on replay"
            );
            assert_eq!(
                serde_json::to_value(&again.rows).unwrap(),
                serde_json::to_value(&v1[1].rows).unwrap(),
                "{n}: same rows on replay"
            );
            let ids1: HashSet<&str> = v1
                .iter()
                .flat_map(|pg| pg.rows.iter().map(|r| r.id.as_str()))
                .collect();
            let ids2: HashSet<&str> = v2
                .iter()
                .flat_map(|pg| pg.rows.iter().map(|r| r.id.as_str()))
                .collect();
            assert!(
                ids1.is_disjoint(&ids2),
                "{n}: independent views have disjoint Projected.id"
            );
            assert!(
                !verify_pages(&[v1[0].clone(), v2[1].clone()]),
                "{n}: independent views must not splice"
            );
        }
        ("f124", "wrong_id_type") => {
            for bad in ["bad-id".to_owned(), s.0.clone(), e.status().domain_id] {
                let mut mutated = v1.clone();
                mutated[1].rows[0].id = bad;
                assert!(
                    !verify_pages(&mutated),
                    "{n}: wrong_id_type Projected.id rejected"
                );
            }
        }
        ("f124", "missing") | ("f124", "foreign_binding") | ("f124", "forged_binding") => {
            let mut mutated = v1.clone();
            if variant == "forged_binding" {
                // Duplicate Projected.id across pages fails verify_pages.
                mutated[1].rows[0].id = mutated[0].rows[0].id.clone();
            } else {
                mutated[1].rows[0].id = match variant {
                    "missing" => String::new(),
                    _ => v2[0].rows[0].id.clone(),
                };
            }
            assert!(
                !verify_pages(&mutated),
                "{n}: tampered Projected.id rejected"
            );
        }
        other => unreachable!("{other:?}"),
    }
}

cases! { f122_f123_f124_trace_identity:
    fx_12_reconnect_epoch_f122_identity_valid_none_c_fixture_wp04("f122", "valid");
    fx_12_reconnect_epoch_f123_identity_valid_none_c_fixture_wp04("f123", "valid");
    fx_12_reconnect_epoch_f123_identity_view_mismatch_none_c_fixture_wp04("f123", "view_mismatch");
    fx_12_reconnect_epoch_f124_identity_valid_none_c_fixture_wp04("f124", "valid");
    fx_12_reconnect_epoch_f124_identity_missing_none_c_fixture_wp04("f124", "missing");
    fx_12_reconnect_epoch_f124_identity_wrong_id_type_none_c_fixture_wp04("f124", "wrong_id_type");
    fx_12_reconnect_epoch_f124_identity_foreign_binding_none_c_fixture_wp04("f124", "foreign_binding");
    fx_12_reconnect_epoch_f124_identity_forged_binding_none_c_fixture_wp04("f124", "forged_binding");
}

// ============================================================================
// Host field assignment: forged field names inside payload text
// ============================================================================

#[test]
fn host_assigns_trace_fields_forged_payload_text_has_no_effect() {
    // The host derives trace scope, module, domain, correlation and grants from the
    // authenticated call. Payload text that spells those fields must stay content:
    // it never enters a frame and cannot rebind or widen access.
    let e = Env::fixture("f3-forged-text");
    let marker = "wp04-forged-marker-5d1e";
    let forged_corr = "f".repeat(64);
    let text = json!({
        "marker": marker,
        "principal": e.principal(&e.creds.q),
        "session": "forged-session",
        "scope": "admin",
        "capability": "Admin",
        "domain_id": "00000000-0000-4000-8000-000000000001",
        "module": "grant",
        "operation": "set_read",
        "correlation_id": forged_corr,
    })
    .to_string();
    let r = e.p().append("f3-forged", &text, None).unwrap();
    assert_eq!(
        e.p().read(&r.source_id, 0, text.len()).unwrap().bytes,
        text.as_bytes(),
        "payload is stored verbatim as content"
    );

    let raw = serde_json::to_string(&real_frames(&e)).unwrap();
    assert!(!raw.contains(marker), "payload never enters trace frames");
    assert!(
        !raw.contains("forged-session"),
        "payload session not copied"
    );
    let tx = find_frame(&e, "append", "transaction");
    assert_eq!(tx["scope"], json!(SCOPE), "host scope");
    assert_eq!(tx["module"], json!("store"), "host module");
    assert_eq!(tx["operation"], json!("append"), "host operation");
    assert_eq!(
        tx["domain"]["domain_id"],
        json!(e.status().domain_id),
        "host domain"
    );
    assert_ne!(tx["correlation_id"], json!(forged_corr), "host correlation");
    // The checked frame is this operation's frame: it carries the receipt's bindings.
    assert_eq!(tx["source"], json!(r.source_id.0), "frame source = receipt");
    assert_eq!(tx["tx_seq"], json!(r.tx_seq), "frame tx_seq = receipt");
    assert_eq!(
        tx["event_seq"],
        json!(r.event_seq),
        "frame event_seq = receipt"
    );

    // Grants are exactly what the host issued; the text named q and Admin.
    let obs = e.observer();
    for cap in [Capability::Speak, Capability::Output, Capability::Admin] {
        assert!(!e.t().permits(&obs, cap), "observer gained no {cap:?}");
    }
    let pages = collect_view(&e.store, &obs, "append", 32).unwrap();
    assert!(verify_pages(&pages), "owner view certifies");
    let rows: Vec<_> = pages.iter().flat_map(|pg| &pg.rows).collect();
    // Non-vacuous: the only append so far is the forged-text one, so the owner view
    // must project its committed transaction row (source, commit and event bound).
    let tx_rows: Vec<_> = rows
        .iter()
        .filter(|row| row.operation == "append" && row.stage == "transaction")
        .collect();
    assert!(
        !tx_rows.is_empty(),
        "owner view projects the forged-text append transaction"
    );
    assert!(
        tx_rows
            .iter()
            .all(|row| row.source.is_some() && row.commit.is_some() && row.event.is_some()),
        "transaction row is bound to a source, commit and event"
    );
    assert!(
        rows.iter()
            .all(|row| row.scope == SCOPE && row.module == "store"),
        "projected rows keep host scope and module"
    );
    let gq = e.grant(&e.creds.q, SESS, SCOPE, Capability::Observe);
    assert!(
        collect_view(&e.store, &gq, "", 32)
            .unwrap()
            .iter()
            .flat_map(|pg| &pg.rows)
            .all(|row| row.operation != "append"),
        "q named in the text still sees none of p's appends"
    );
    let gq_spk = e.grant(&e.creds.q, SESS, SCOPE, Capability::Speak);
    assert_eq!(
        e.q().fixture_receipt(&gq_spk, "f3-forged"),
        Err(Error::Denied),
        "q cannot read p's receipt"
    );
    assert_progress("f3-forged-text", &e, "f3-forged-next");
}
