//! WP04 external black-box integration test (issue #12).
//! Durable reader-health marker (`reader.health`) validation and the damage
//! watch capacity path (`src/diagnostics.rs`: `Faults::read` and the watch),
//! exercised only through the public API on isolated temporary domains.
//!
//! The only on-disk mutations are: removing CAS objects of this test's own
//! fresh domains while closed (genuine missing-object faults), and rewriting
//! the per-domain `reader.health` marker of those disposable domains. No DB
//! file is touched.
use secretary_rust_core::diagnostics::{ObjectHealth, Report, State};
use secretary_rust_core::queue::{Config, Queue};
use secretary_rust_core::{Backup, Credentials, Error, Handle, SourceId, Store};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);
const DMG: &str = "health07-damaged-original-text";
const OK: &str = "health07-unaffected-original-text";

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn sid_text(s: &SourceId) -> String {
    let dbg = format!("{s:?}");
    dbg.strip_prefix("SourceId(\"")
        .and_then(|x| x.strip_suffix("\")"))
        .expect("SourceId debug shape")
        .to_owned()
}

/// External recomputation of the documented key: digest("{attachment}:{source}").
fn health_key(s: &SourceId) -> String {
    sha(format!("false:{}", sid_text(s)).as_bytes())
}

// Field order: `ws` last so every Store/Queue (locals declared after `fx`)
// is torn down before the TempDir is removed.
struct Fx {
    dir: PathBuf,
    creds: Credentials,
    bk: PathBuf,
    ws: tempfile::TempDir,
}

impl Fx {
    fn marker(&self) -> PathBuf {
        self.dir.join("reader.health")
    }
    fn obj(&self, text: &str) -> PathBuf {
        self.dir.join("objects").join(sha(text.as_bytes()))
    }
    fn open(&self) -> Store {
        Store::open(&self.dir).unwrap_or_else(|e| panic!("open: {e:?}"))
    }
    fn p<'s>(&self, s: &'s Store) -> Handle<'s> {
        s.authenticate(&self.creds.p).unwrap()
    }
    fn g<'s>(&self, s: &'s Store) -> Handle<'s> {
        s.authenticate(&self.creds.g).unwrap()
    }
    fn queue(&self) -> Queue {
        let cfg = Config {
            ttl: Duration::from_secs(30),
            ..Config::default()
        };
        Queue::open(&self.dir, cfg).unwrap_or_else(|e| panic!("Queue::open: {e:?}"))
    }
    fn backup(&self) -> Backup {
        Backup::open(&self.bk).unwrap()
    }
}

fn new_fx(tag: &str) -> (Fx, Store) {
    let ws = tempfile::Builder::new()
        .prefix(&format!("wp04-supp07-health-{tag}-"))
        .tempdir()
        .expect("private workspace");
    let dir = ws.path().join("d");
    let bk = ws.path().join("bk");
    let (store, creds) = Store::create(&dir).expect("create");
    (Fx { dir, creds, bk, ws }, store)
}

fn field<'a>(r: &'a Report, name: &str) -> Option<Option<&'a str>> {
    r.fields
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.value.as_deref())
}

fn no_secrets(n: &str, fx: &Fx, raw: &str, extra: &[&str]) {
    for s in [
        fx.creds.p.as_str(),
        fx.creds.g.as_str(),
        fx.creds.q.as_str(),
        DMG,
        OK,
    ]
    .iter()
    .chain(extra)
    {
        assert!(
            !raw.contains(s),
            "{n}: diagnostic output leaked a secret/content/marker key"
        );
    }
}

fn state(n: &str, r: Result<Option<ObjectHealth>, Error>) -> ObjectHealth {
    r.unwrap_or_else(|e| panic!("{n}: object_health err {e:?}"))
        .unwrap_or_else(|| panic!("{n}: object_health None"))
}

/// Outstanding fault still reported: Degraded while its sample is fresh,
/// Unknown once the direct Store's 10 s sample TTL lapses (bulk loops may
/// exceed it because each failure fsyncs the marker). Never Healthy / None.
fn outstanding(n: &str, i: usize, r: Result<Option<ObjectHealth>, Error>) {
    let oh = state(n, r);
    assert_eq!(oh.cause, "missing_object", "{n}: cause {i}");
    assert!(
        matches!(oh.health.state, State::Degraded | State::Unknown),
        "{n}: outstanding {i} reported {:?}",
        oh.health.state
    );
}

struct Genuine {
    fx: Fx,
    dmg: SourceId,
    ok: SourceId,
    key: String,
    original: Vec<u8>,
    marker: Value,
}

/// Fresh domain with a genuine `reader.health` produced by a real
/// MissingObject read; returns the original marker bytes (preserved).
fn genuine(tag: &str) -> Genuine {
    let n = tag;
    let (fx, store) = new_fx(tag);
    let (dmg, ok) = {
        let p = fx.p(&store);
        let d = p.append("k-dmg", DMG, None).unwrap();
        let o = p.append("k-ok", OK, None).unwrap();
        (d.source_id, o.source_id)
    };
    store.backup(&fx.bk).unwrap();
    drop(store);
    assert!(!fx.marker().exists(), "{n}: no marker before any fault");
    fs::remove_file(fx.obj(DMG)).unwrap();
    {
        let store = fx.open();
        let (p, g) = (fx.p(&store), fx.g(&store));
        assert_eq!(
            p.read(&dmg, 0, 64).err(),
            Some(Error::MissingObject),
            "{n}: genuine fault"
        );
        let oh = state(n, g.object_health(&dmg, false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Degraded),
            "{n}"
        );
        assert!(
            g.object_health(&ok, false).unwrap().is_none(),
            "{n}: ok clean"
        );
    }
    let original = fs::read(fx.marker()).expect("genuine marker written");
    let marker: Value = serde_json::from_slice(&original).expect("marker is JSON");
    let key = health_key(&dmg);
    let unresolved = marker["unresolved"].as_object().expect("unresolved map");
    assert_eq!(unresolved.len(), 1, "{n}: one unresolved");
    assert!(
        unresolved.contains_key(&key),
        "{n}: marker key = digest(false:source)"
    );
    assert_eq!(marker["gap"], json!(false), "{n}");
    // Reopen control: original marker restores Unknown with original cause.
    {
        let store = fx.open();
        let oh = state(n, fx.g(&store).object_health(&dmg, false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Unknown),
            "{n}"
        );
    }
    assert_eq!(
        fs::read(fx.marker()).unwrap(),
        original,
        "{n}: reopen does not rewrite marker"
    );
    Genuine {
        fx,
        dmg,
        ok,
        key,
        original,
        marker,
    }
}

fn plant(n: &str, g: &Genuine, v: &Value) -> Vec<u8> {
    let bytes = serde_json::to_vec(v).unwrap();
    assert!(bytes.len() < 65536, "{n}: planted marker within size limit");
    fs::write(g.fx.marker(), &bytes).unwrap();
    bytes
}

fn keys(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| sha(format!("health07-extra-{i}").as_bytes()))
        .collect()
}

/// Rejected marker: failure must surface as gap/Unknown, never as clean.
fn rejected_marker_case(tag: &str, mutate: impl Fn(&mut Value, &str) -> Vec<String>) {
    let n = tag;
    let g = genuine(tag);
    let fx = &g.fx;
    let mut v = g.marker.clone();
    let planted_keys = mutate(&mut v, &g.key);
    let planted = plant(n, &g, &v);
    let key_refs: Vec<&str> = planted_keys.iter().map(String::as_str).collect();

    {
        let store = fx.open();
        let (p, gh) = (fx.p(&store), fx.g(&store));
        assert_eq!(
            gh.object_health(&g.dmg, false).err(),
            Some(Error::Unknown),
            "{n}: dmg Unknown, not clean"
        );
        assert_eq!(
            gh.object_health(&g.ok, false).err(),
            Some(Error::Unknown),
            "{n}: gap => no false clean"
        );
        assert_eq!(
            gh.object_health(&g.dmg, true).err(),
            Some(Error::Unknown),
            "{n}: other role"
        );
        // Unaffected work continues.
        assert_eq!(
            p.read(&g.ok, 0, 64).unwrap().bytes,
            OK.as_bytes(),
            "{n}: ok readable"
        );
        let r = p.append("k-after", "health07-after", None).unwrap();
        assert_eq!(
            p.read(&r.source_id, 0, 64).unwrap().bytes,
            b"health07-after",
            "{n}"
        );
        // Damaged object still reported truthfully and re-registered.
        assert_eq!(
            p.read(&g.dmg, 0, 64).err(),
            Some(Error::MissingObject),
            "{n}: still missing"
        );
        let oh = state(n, gh.object_health(&g.dmg, false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Degraded),
            "{n}"
        );
        assert_eq!(
            gh.object_health(&g.ok, false).err(),
            Some(Error::Unknown),
            "{n}: gap sticky"
        );
    }
    assert_eq!(
        fs::read(fx.marker()).unwrap(),
        planted,
        "{n}: invalid marker not overwritten"
    );

    {
        let q = fx.queue();
        let rep = q.diagnose(&fx.creds.g, None, 128).unwrap();
        assert_eq!(
            field(&rep, "damage_gap"),
            Some(Some("true")),
            "{n}: gap reported"
        );
        assert_eq!(
            field(&rep, "damaged_objects"),
            Some(None),
            "{n}: count withheld under gap"
        );
        assert_eq!(
            field(&rep, "damage_marker"),
            Some(Some("process_only")),
            "{n}: not durable"
        );
        no_secrets(n, fx, &serde_json::to_string(&rep).unwrap(), &key_refs);
        assert_eq!(
            q.object_health(&fx.creds.g, &g.ok, false).err(),
            Some(Error::Unknown),
            "{n}: queue"
        );
        assert_eq!(
            q.object_health(&fx.creds.g, &g.dmg, false).err(),
            Some(Error::Unknown),
            "{n}: queue dmg"
        );
        q.stop(TIMEOUT).unwrap();
    }

    // Restore preserved original: valid control behaves normally again.
    fs::write(fx.marker(), &g.original).unwrap();
    {
        let store = fx.open();
        let (p, gh) = (fx.p(&store), fx.g(&store));
        let oh = state(n, gh.object_health(&g.dmg, false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Unknown),
            "{n}: restored"
        );
        assert!(
            gh.object_health(&g.ok, false).unwrap().is_none(),
            "{n}: ok clean again"
        );
        let bk = fx.backup();
        p.repair(&bk, &g.dmg, false).unwrap();
        assert_eq!(
            state(n, gh.object_health(&g.dmg, false)).health.state,
            State::Recovering,
            "{n}"
        );
        assert_eq!(
            p.read(&g.dmg, 0, 64).unwrap().bytes,
            DMG.as_bytes(),
            "{n}: reread"
        );
        assert_eq!(
            state(n, gh.object_health(&g.dmg, false)).health.state,
            State::Healthy,
            "{n}"
        );
    }
    {
        let store = fx.open();
        assert!(
            fx.g(&store).object_health(&g.dmg, false).unwrap().is_none(),
            "{n}: cleared"
        );
    }
}

#[test]
fn marker_over_limit_257_keys_reports_gap() {
    rejected_marker_case("over257", |v, orig| {
        let extra = keys(256);
        let m = v["unresolved"].as_object_mut().unwrap();
        for k in &extra {
            m.insert(k.clone(), json!(["Missing", false]));
        }
        assert_eq!(m.len(), 257);
        assert!(m.contains_key(orig));
        extra
    });
}

#[test]
fn marker_short_key_reports_gap() {
    rejected_marker_case("short", |v, orig| {
        let m = v["unresolved"].as_object_mut().unwrap();
        let val = m.remove(orig).unwrap();
        let short = orig[..63].to_owned();
        m.insert(short.clone(), val);
        vec![short]
    });
}

#[test]
fn marker_nonhex_64_key_reports_gap() {
    rejected_marker_case("nonhex", |v, orig| {
        let m = v["unresolved"].as_object_mut().unwrap();
        let val = m.remove(orig).unwrap();
        let bad = format!("z{}", &orig[1..]);
        assert_eq!(bad.len(), 64);
        m.insert(bad.clone(), val);
        vec![bad]
    });
}

/// Valid boundary control: exactly 256 legal lowercase keys is accepted.
#[test]
fn marker_exactly_256_keys_accepted_control() {
    let n = "exact256";
    let g = genuine(n);
    let fx = &g.fx;
    let mut v = g.marker.clone();
    let m = v["unresolved"].as_object_mut().unwrap();
    for k in keys(255) {
        m.insert(k, json!(["Missing", false]));
    }
    assert_eq!(m.len(), 256);
    plant(n, &g, &v);
    {
        let store = fx.open();
        let gh = fx.g(&store);
        let oh = state(n, gh.object_health(&g.dmg, false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Unknown),
            "{n}"
        );
        assert!(
            gh.object_health(&g.ok, false).unwrap().is_none(),
            "{n}: no gap"
        );
    }
    let q = fx.queue();
    let rep = q.diagnose(&fx.creds.g, None, 128).unwrap();
    assert_eq!(field(&rep, "damage_gap"), Some(Some("false")), "{n}");
    assert_eq!(field(&rep, "damaged_objects"), Some(Some("256")), "{n}");
    assert_eq!(
        field(&rep, "damage_marker"),
        Some(Some("persistent")),
        "{n}"
    );
    q.stop(TIMEOUT).unwrap();
}

/// Same key, uppercase hex spelling. Contract under test: an unresolved
/// durable fault must not be reported as clean (`Ok(None)`); acceptable
/// outcomes are the restored fault (Some) or Err(Unknown).
#[test]
fn marker_uppercase_same_key_must_not_conceal() {
    let n = "upper";
    let g = genuine(n);
    let fx = &g.fx;
    let mut v = g.marker.clone();
    let m = v["unresolved"].as_object_mut().unwrap();
    let val = m.remove(&g.key).unwrap();
    let upper = g.key.to_ascii_uppercase();
    assert_ne!(upper, g.key, "key has hex letters");
    m.insert(upper.clone(), val);
    plant(n, &g, &v);

    let (direct, ok_direct) = {
        let store = fx.open();
        let gh = fx.g(&store);
        (
            gh.object_health(&g.dmg, false),
            gh.object_health(&g.ok, false),
        )
    };
    let q = fx.queue();
    let rep = q.diagnose(&fx.creds.g, None, 128).unwrap();
    let queued = q.object_health(&fx.creds.g, &g.dmg, false);
    eprintln!(
        "{}",
        json!({
            "test": n,
            "direct_object_health": format!("{:?}", direct.as_ref().map(|o| o.as_ref().map(|h| (h.cause, h.health.state)))),
            "queue_object_health": format!("{:?}", queued.as_ref().map(|o| o.as_ref().map(|h| (h.cause, h.health.state)))),
            "ok_object_health_is_none": matches!(ok_direct, Ok(None)),
            "damaged_objects": field(&rep, "damaged_objects").flatten(),
            "damage_gap": field(&rep, "damage_gap").flatten(),
        })
    );
    no_secrets(n, fx, &serde_json::to_string(&rep).unwrap(), &[&upper]);
    q.stop(TIMEOUT).unwrap();
    drop(q);
    assert!(
        !matches!(direct, Ok(None)),
        "{n}: direct object_health concealed unresolved fault as clean"
    );
    assert!(
        !matches!(queued, Ok(None)),
        "{n}: queue object_health concealed unresolved fault as clean"
    );
}

/// Capacity: fill 256 real watches, 257th sets gap, retry of registered key,
/// no loss of earlier faults, eviction of a repaired watch, durable state.
#[test]
fn capacity_256_watches_then_257th_and_recovery() {
    let n = "capacity";
    let (fx, store) = new_fx(n);
    let texts: Vec<String> = (0..257)
        .map(|i| format!("health07-cap-{i:03}-payload"))
        .collect();
    let (srcs, ok) = {
        let p = fx.p(&store);
        let s: Vec<SourceId> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| p.append(&format!("k-cap-{i}"), t, None).unwrap().source_id)
            .collect();
        (s, p.append("k-ok", OK, None).unwrap().source_id)
    };
    store.backup(&fx.bk).unwrap();
    drop(store);
    for t in &texts {
        fs::remove_file(fx.obj(t)).unwrap();
    }
    let all_keys: Vec<String> = srcs.iter().map(health_key).collect();
    {
        let store = fx.open();
        let (p, g) = (fx.p(&store), fx.g(&store));
        for (i, s) in srcs.iter().take(256).enumerate() {
            assert_eq!(
                p.read(s, 0, 64).err(),
                Some(Error::MissingObject),
                "{n}: fill {i}"
            );
        }
        for (i, s) in srcs.iter().take(256).enumerate() {
            outstanding(n, i, g.object_health(s, false));
        }
        assert!(
            g.object_health(&ok, false).unwrap().is_none(),
            "{n}: ok clean at 256"
        );

        // 257th distinct fault: no room, all are outstanding -> gap.
        assert_eq!(
            p.read(&srcs[256], 0, 64).err(),
            Some(Error::MissingObject),
            "{n}: 257th truthful"
        );
        assert_eq!(
            g.object_health(&srcs[256], false).err(),
            Some(Error::Unknown),
            "{n}: 257th Unknown"
        );
        assert_eq!(
            g.object_health(&ok, false).err(),
            Some(Error::Unknown),
            "{n}: gap => no false clean"
        );
        for (i, s) in srcs.iter().take(256).enumerate() {
            outstanding(n, i, g.object_health(s, false));
        }
        // Retry of already registered key keeps working, nothing lost.
        assert_eq!(
            p.read(&srcs[0], 0, 64).err(),
            Some(Error::MissingObject),
            "{n}: retry"
        );
        assert_eq!(
            state(n, g.object_health(&srcs[0], false)).health.state,
            State::Degraded,
            "{n}"
        );
        outstanding(n, 255, g.object_health(&srcs[255], false));
        // Unaffected work.
        assert_eq!(
            p.read(&ok, 0, 64).unwrap().bytes,
            OK.as_bytes(),
            "{n}: ok readable"
        );

        // Lawful repair of #0 -> Recovering -> Healthy (frees one slot).
        let bk = fx.backup();
        p.repair(&bk, &srcs[0], false).unwrap();
        assert_eq!(
            state(n, g.object_health(&srcs[0], false)).health.state,
            State::Recovering,
            "{n}"
        );
        assert_eq!(
            p.read(&srcs[0], 0, 64).unwrap().bytes,
            texts[0].as_bytes(),
            "{n}: reread"
        );
        assert_eq!(
            state(n, g.object_health(&srcs[0], false)).health.state,
            State::Healthy,
            "{n}"
        );

        // 257th now evicts the healed watch, not an outstanding one.
        assert_eq!(
            p.read(&srcs[256], 0, 64).err(),
            Some(Error::MissingObject),
            "{n}"
        );
        let oh = state(n, g.object_health(&srcs[256], false));
        assert_eq!(
            (oh.cause, oh.health.state),
            ("missing_object", State::Degraded),
            "{n}: 257th registered"
        );
        for (i, s) in srcs.iter().enumerate().take(256).skip(1) {
            outstanding(n, i, g.object_health(s, false));
        }
        // Healed #0 evicted; gap remains set in-process -> Unknown, not clean.
        assert_eq!(
            g.object_health(&srcs[0], false).err(),
            Some(Error::Unknown),
            "{n}: evicted healed"
        );
        assert_eq!(
            p.read(&srcs[0], 0, 64).unwrap().bytes,
            texts[0].as_bytes(),
            "{n}: healed readable"
        );
    }
    // Durable marker: 256 outstanding (1..=256), gap recorded, #0 absent.
    let raw = fs::read(fx.marker()).unwrap();
    assert!(raw.len() < 65536, "{n}: marker size");
    let v: Value = serde_json::from_slice(&raw).unwrap();
    let m = v["unresolved"].as_object().unwrap();
    assert_eq!(m.len(), 256, "{n}: 256 unresolved persisted");
    assert_eq!(v["gap"], json!(true), "{n}: gap persisted");
    assert!(!m.contains_key(&all_keys[0]), "{n}: healed not persisted");
    assert!(
        all_keys[1..].iter().all(|k| m.contains_key(k)),
        "{n}: all outstanding persisted"
    );

    let q = fx.queue();
    let rep = q.diagnose(&fx.creds.g, None, 128).unwrap();
    assert_eq!(field(&rep, "damage_gap"), Some(Some("true")), "{n}");
    assert_eq!(
        field(&rep, "damaged_objects"),
        Some(None),
        "{n}: count withheld under gap"
    );
    assert_eq!(
        field(&rep, "damage_marker"),
        Some(Some("persistent")),
        "{n}"
    );
    let refs: Vec<&str> = all_keys.iter().map(String::as_str).collect();
    no_secrets(n, &fx, &serde_json::to_string(&rep).unwrap(), &refs);
    let oh = state(n, q.object_health(&fx.creds.g, &srcs[256], false));
    assert_eq!(
        (oh.cause, oh.health.state),
        ("missing_object", State::Unknown),
        "{n}: restored"
    );
    assert_eq!(
        q.object_health(&fx.creds.g, &ok, false).err(),
        Some(Error::Unknown),
        "{n}: gap restored"
    );
    q.stop(TIMEOUT).unwrap();
    drop(q);
    let _ = &fx.ws;
}
