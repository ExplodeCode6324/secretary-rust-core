//! WP06 #16 S1 storage tests: F3 (a18, E6), F4 (f029/f030, E7) and V2 (E17).
//!
//! Reference: docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md (§5.12, §5.13, §5.16).
//! All business state is built through production entries; offline SQLite reads
//! are read-only except when tampering isolated disposable backup copies in V2.

use super::fixture::*;
use crate::log::MAX_PAGE;
use crate::queue::{Config, Queue};
use crate::runtime::{Runtime, Yield};
use crate::{Backup, Error, Receipt, SourceId, Store, probe};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

const F3_STAGES: [&str; 6] = [
    "after_row",
    "after_event",
    "after_business_key",
    "after_edge",
    "after_followup",
    "after_receipt_write",
];

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn open_ro(db_path: &Path) -> Connection {
    let meta = fs::symlink_metadata(db_path).expect("stat SQLite file");
    assert!(
        meta.is_file(),
        "SQLite path must be a regular file, not a symlink"
    );
    let dir = db_path
        .parent()
        .expect("SQLite parent dir")
        .canonicalize()
        .expect("canonicalize SQLite parent dir");
    let real = dir.join(db_path.file_name().expect("SQLite file name"));
    let db = Connection::open_with_flags(
        real,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .expect("open SQLite read-only");
    db.pragma_update(None, "trusted_schema", false)
        .expect("disable trusted_schema");
    db.pragma_update(None, "query_only", true)
        .expect("enable query_only");
    db
}

fn table_count(db: &Connection, table: &str) -> u64 {
    let sql = format!("SELECT count(*) FROM {table}");
    db.query_row(&sql, [], |r| r.get(0))
        .unwrap_or_else(|e| panic!("count {table}: {e}"))
}

fn copy_tree(src: &Path, dst: &Path) {
    let meta = fs::symlink_metadata(src).expect("source metadata");
    if meta.is_dir() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(dst)
            .expect("mkdir");
        let mut names: Vec<_> = fs::read_dir(src)
            .expect("read dir")
            .map(|d| d.expect("dir entry").file_name())
            .collect();
        names.sort();
        for name in names {
            copy_tree(&src.join(&name), &dst.join(&name));
        }
    } else if meta.is_file() {
        fs::copy(src, dst).expect("copy file");
    } else {
        panic!("unexpected entry kind at {}", src.display());
    }
    fs::set_permissions(dst, fs::Permissions::from_mode(meta.mode() & 0o7777)).expect("chmod");
    File::open(dst)
        .and_then(|f| f.set_modified(meta.modified()?))
        .expect("set mtime");
}

fn rewrite_file(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).expect("metadata").permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("chmod rw");
    fs::write(path, bytes).expect("rewrite file");
    fs::set_permissions(path, mode).expect("restore mode");
}

fn snapshot_dir(repo: &Path) -> PathBuf {
    let name = fs::read_to_string(repo.join("current")).expect("read current pointer");
    repo.join(name.trim())
}

/// Runs a complete two-step Main turn (one `log_read` tool call on ordinal 0,
/// final answer on ordinal 1) through production entries and returns
/// `(accept_key, accept_receipt, output_key, output_receipt, owner)`.
fn run_complete_turn(d: &Domain, prefix: &str) -> (String, Receipt, String, Receipt, SourceId) {
    let q = open(&d.dir);
    let accept_key = format!("{prefix}-accept");
    let accept_receipt = accept(&q, d.token(), &d.source, prefix);
    let owner = accept_receipt.source_id.clone();
    let step0 = q
        .main_claim(
            d.token(),
            &format!("{prefix}-claim"),
            &owner,
            settings(&d.peer),
        )
        .expect("main_claim");
    let candidate = turn(&q, d.token(), &owner).candidate;

    d.peer.reply(tool("call_storage_1", &ref_args(&candidate)));
    d.peer.reply(answer(&format!("Verified: {}", d.text)));

    let rt = Runtime::new(&q, d.token());
    let step1 = match rt.advance(&step0, KEY.into()).expect("advance step 0") {
        Yield::Next(next) => next,
        other => panic!("expected Yield::Next after log_read, got {other:?}"),
    };
    assert_eq!(step1.ordinal, 1, "tool group must advance to ordinal 1");

    let resp_id = match rt.advance(&step1, KEY.into()).expect("advance step 1") {
        Yield::Output(id) => id,
        other => panic!("expected Yield::Output after final answer, got {other:?}"),
    };
    assert_eq!(d.peer.count(), 2, "two model steps transmitted");
    assert!(d.peer.authorized(), "loopback bearer verified");
    assert_eq!(d.peer.pending(), 0, "all scripted replies consumed");
    drop(rt);
    close(q);

    let output_key = step1.key(&format!("output/{resp_id}"));
    let store = Store::open(&d.dir).expect("reopen store after turn");
    let p = store.authenticate(d.token()).expect("authenticate owner");
    let output_receipt = p
        .receipt(&output_key)
        .expect("lookup output receipt")
        .expect("output receipt committed");
    let reloaded_accept = p
        .receipt(&accept_key)
        .expect("lookup accept receipt")
        .expect("accept receipt committed");
    assert_eq!(reloaded_accept, accept_receipt, "accept receipt persisted");
    drop(store);

    (
        accept_key,
        accept_receipt,
        output_key,
        output_receipt,
        owner,
    )
}

// ------------------------------------------------------------------ F3 (a18)

/// F3 (a18, E6): injecting a storage fault at each of the six in-transaction
/// write stages during `Queue::main_accept` rolls back cleanly with zero
/// partial visibility to concurrent readers, zero leaked followup/call/receipt/
/// dispatch, uninterrupted progress on healthy domain `e`, and exact recovery
/// via cold lookup then original-key re-entry.
#[test]
fn f3_storage_main_accept_tx_rollback_all_six_stages_c_normal_wp06() {
    bounded("f3_storage_main_accept_tx_rollback", || {
        for stage in F3_STAGES {
            let d = Domain::new();
            let e = Domain::new();
            let s0 = Store::snapshot(&d.dir).expect("baseline d snapshot");
            let e0 = Store::snapshot(&e.dir).expect("baseline e snapshot");
            let key = format!("f3-accept-{stage}");

            let observed: Arc<Mutex<Vec<&'static str>>> = Arc::default();
            let boundaries: Arc<Mutex<Vec<(&'static str, String)>>> = Arc::default();
            let (at_stage_tx, at_stage_rx) = mpsc::sync_channel::<()>(1);
            let (release_tx, release_rx) = mpsc::sync_channel::<()>(1);
            let at_stage_tx = Arc::new(Mutex::new(Some(at_stage_tx)));
            let release_rx = Arc::new(Mutex::new(Some(release_rx)));

            let obs_hook = Arc::clone(&observed);
            let bnd_hook = Arc::clone(&boundaries);
            let cfg = Config {
                hook: Some(Arc::new(move |point| {
                    if point == "writer_started" {
                        let obs = Arc::clone(&obs_hook);
                        let at_tx = Arc::clone(&at_stage_tx);
                        let rel_rx = Arc::clone(&release_rx);
                        probe::observe(move |s| {
                            obs.lock().unwrap().push(s);
                            if s == stage {
                                if let Some(tx) = at_tx.lock().unwrap().take() {
                                    let _ = tx.send(());
                                }
                                if let Some(rx) = rel_rx.lock().unwrap().take() {
                                    let _ = rx.recv_timeout(WAIT);
                                }
                            }
                        });
                        let bnd = Arc::clone(&bnd_hook);
                        probe::on_boundary(move |s, k| {
                            bnd.lock().unwrap().push((s, k.to_owned()));
                        });
                        probe::fail_next(stage);
                    }
                })),
                ..Config::default()
            };

            let q = Queue::open(&d.dir, cfg).expect("open queue with fault hook");

            // Concurrent reader verifies old-state visibility while the writer
            // is paused inside the uncommitted transaction at `stage`, and
            // healthy domain `e` keeps committing independently.
            let d_dir = d.dir.clone();
            let e_dir = e.dir.clone();
            let e_token = e.token().to_owned();
            let s0_reader = s0.clone();
            let stage_name = stage;
            let checker = thread::spawn(move || {
                at_stage_rx.recv_timeout(WAIT).unwrap_or_else(|err| {
                    panic!("{stage_name}: writer did not reach stage: {err}")
                });

                let mid = Store::snapshot(&d_dir).expect("concurrent snapshot during tx");
                assert_eq!(
                    mid, s0_reader,
                    "{stage_name}: uncommitted tx must not be visible to concurrent snapshot"
                );
                let ro = open_ro(&d_dir.join("core.sqlite3"));
                assert_eq!(
                    table_count(&ro, "turn_events"),
                    0,
                    "{stage_name}: no uncommitted turn_events visible"
                );
                assert_eq!(
                    table_count(&ro, "call_receipts"),
                    0,
                    "{stage_name}: no uncommitted call_receipts visible"
                );
                assert_eq!(
                    table_count(&ro, "receipts"),
                    s0_reader.receipts,
                    "{stage_name}: no uncommitted receipt visible"
                );
                drop(ro);

                // Healthy domain `e` progresses while `d` is paused/failing.
                let eq = open(&e_dir);
                let er = eq
                    .submit(
                        crate::queue::Lane::Normal,
                        &e_token,
                        &format!("e-during-{stage_name}"),
                        "healthy domain progress",
                        None,
                    )
                    .expect("e submit")
                    .wait(WAIT)
                    .expect("e commit");
                assert_eq!(er.tx_seq, e0.tx_head + 1, "{stage_name}: e advanced");
                close(eq);

                release_tx.send(()).expect("release writer");
            });

            let err = q
                .main_accept(d.token(), &key, INPUT, &d.source)
                .expect_err("injected fault must fail main_accept");
            checker.join().expect("concurrent checker thread");
            assert_eq!(err, Error::Storage, "{stage}: expected Storage error");

            assert!(
                observed.lock().unwrap().contains(&stage),
                "{stage}: target stage must have fired"
            );
            assert!(
                boundaries.lock().unwrap().is_empty(),
                "{stage}: commit boundaries must not fire on rollback: {:?}",
                *boundaries.lock().unwrap()
            );
            assert_eq!(
                d.peer.count(),
                0,
                "{stage}: no external dispatch on rollback"
            );
            assert_eq!(
                q.committed(d.token(), &key, WAIT),
                Ok(false),
                "{stage}: rolled-back key must not appear committed"
            );
            assert_eq!(
                q.stop(WAIT),
                Err(Error::Storage),
                "{stage}: writer retires with Storage after tx fault"
            );

            // Cold inspection: zero partial state, zero followup or call rows.
            let after_fail = Store::snapshot(&d.dir).expect("snapshot after rollback");
            assert_eq!(after_fail, s0, "{stage}: status unchanged after rollback");
            let ro = open_ro(&d.dir.join("core.sqlite3"));
            assert_eq!(
                table_count(&ro, "turn_events"),
                0,
                "{stage}: zero turn_events"
            );
            assert_eq!(
                table_count(&ro, "call_receipts"),
                0,
                "{stage}: zero call_receipts"
            );
            assert_eq!(table_count(&ro, "call_refs"), 0, "{stage}: zero call_refs");
            assert_eq!(
                table_count(&ro, "receipts"),
                s0.receipts,
                "{stage}: receipt count unchanged"
            );
            drop(ro);

            // Cold reopen: check original key first before any re-entry.
            let cold = Store::open(&d.dir).expect("cold reopen after rollback");
            assert_eq!(cold.status().expect("cold status"), s0);
            let p = cold.authenticate(d.token()).expect("authenticate owner");
            assert_eq!(
                p.receipt(&key).expect("lookup original key"),
                None,
                "{stage}: original key absent on cold reopen"
            );
            drop(cold);

            // Re-enter with the exact same original key and verify commit
            // boundaries fire once and the turn executes cleanly end-to-end.
            let commit_bounds: Arc<Mutex<Vec<(&'static str, String)>>> = Arc::default();
            let cb_hook = Arc::clone(&commit_bounds);
            let reopen_cfg = Config {
                hook: Some(Arc::new(move |point| {
                    if point == "writer_started" {
                        let b = Arc::clone(&cb_hook);
                        probe::on_boundary(move |s, k| {
                            b.lock().unwrap().push((s, k.to_owned()));
                        });
                    }
                })),
                ..Config::default()
            };
            let q2 = Queue::open(&d.dir, reopen_cfg).expect("reopen queue for recovery");
            let receipt = q2
                .main_accept(d.token(), &key, INPUT, &d.source)
                .expect("original key succeeds after rollback");
            assert_eq!(receipt.tx_seq, s0.tx_head + 1, "{stage}: tx_head + 1");
            assert_eq!(
                receipt.event_seq,
                s0.event_head + 1,
                "{stage}: event_head + 1"
            );
            assert_eq!(
                receipt.followups,
                vec![receipt.source_id.clone()],
                "{stage}: followup locator bound to owner"
            );
            assert_eq!(
                receipt.result, None,
                "{stage}: accept has no result locator"
            );
            assert_eq!(
                q2.committed(d.token(), &key, WAIT),
                Ok(true),
                "{stage}: committed after recovery"
            );
            {
                let b = commit_bounds.lock().unwrap();
                assert!(
                    b.contains(&("before_commit", key.clone()))
                        && b.contains(&("after_commit_before_receipt", key.clone())),
                    "{stage}: commit boundaries must fire on clean commit: {b:?}"
                );
            }

            // Replay with the same key is idempotent and does not advance heads.
            let replay = q2
                .main_accept(d.token(), &key, INPUT, &d.source)
                .expect("idempotent replay");
            assert_eq!(replay, receipt, "{stage}: replay returns exact receipt");

            // Claim and advance one full step to prove the recovered turn is live.
            let step0 = q2
                .main_claim(
                    d.token(),
                    &format!("f3-claim-{stage}"),
                    &receipt.source_id,
                    settings(&d.peer),
                )
                .expect("claim recovered turn");
            let candidate = turn(&q2, d.token(), &receipt.source_id).candidate;
            d.peer.reply(tool("call_f3_1", &ref_args(&candidate)));
            d.peer.reply(answer("Recovered OK"));
            let rt = Runtime::new(&q2, d.token());
            let step1 = match rt
                .advance(&step0, KEY.into())
                .expect("advance recovered step 0")
            {
                Yield::Next(next) => next,
                other => panic!("{stage}: expected Next, got {other:?}"),
            };
            assert!(
                matches!(
                    rt.advance(&step1, KEY.into())
                        .expect("advance recovered step 1"),
                    Yield::Output(_)
                ),
                "{stage}: recovered turn completes"
            );
            drop(rt);
            close(q2);

            let verify_store = Store::open(&d.dir).expect("open for verify_receipt");
            let vp = verify_store.authenticate(d.token()).expect("owner");
            vp.verify_receipt(&key, &receipt)
                .expect("verify_receipt on recovered accept");
            assert_eq!(
                vp.resolve_followup(&key, &receipt),
                Ok(receipt.source_id.clone()),
                "{stage}: resolve_followup after recovery"
            );
        }
    });
}

// ------------------------------------------------------------- F4 (f029/f030)

/// F4 (f029/f030, E7): single `Receipt` contract for sync append, async accept
/// (`followups`) and final output (`result`), schema decode rejections, sparse
/// locator resolution, dangling/cross-domain refusal without elevation or side
/// effects, and live grant revocation enforcement.
#[test]
fn f4_receipt_locators_schema_sparse_cross_domain_and_revoke_c_normal_wp06() {
    bounded("f4_receipt_locators_schema_sparse_cross_domain", || {
        let d = Domain::new();
        let foreign = Domain::new();
        let (accept_key, accept_receipt, output_key, output_receipt, owner) =
            run_complete_turn(&d, "f4-main");
        let (_, foreign_accept, _, foreign_output, foreign_owner) =
            run_complete_turn(&foreign, "f4-foreign");
        let foreign_status = Store::snapshot(&foreign.dir).expect("foreign status before");

        let store = Store::open(&d.dir).expect("open d");
        let p = store.authenticate(d.token()).expect("owner p");
        let q = store.authenticate(&d.creds.q).expect("unprivileged q");

        // 1. Single Receipt contract across sync append, async accept, and output.
        let sync_receipt = p
            .receipt("wp06-seed-original")
            .expect("lookup seed")
            .expect("seed receipt");
        assert!(sync_receipt.followups.is_empty());
        assert_eq!(sync_receipt.result, None);
        assert_eq!(sync_receipt.subjects, vec![d.source.clone()]);
        assert_eq!(accept_receipt.followups, vec![owner.clone()]);
        assert_eq!(accept_receipt.result, None);
        assert_eq!(accept_receipt.subjects, vec![owner.clone()]);
        assert!(output_receipt.followups.is_empty());
        assert_eq!(
            output_receipt.result,
            Some(output_receipt.source_id.clone())
        );
        assert_eq!(
            output_receipt.subjects,
            vec![output_receipt.source_id.clone()]
        );

        // Serialization contract: absent result omits key; present result is string.
        let accept_val = serde_json::to_value(&accept_receipt).expect("serialize accept");
        assert!(
            accept_val.get("result").is_none(),
            "None result must be omitted from JSON"
        );
        let output_val = serde_json::to_value(&output_receipt).expect("serialize output");
        assert_eq!(
            output_val["result"],
            json!(output_receipt.source_id.0),
            "Some result must serialize as SourceId string"
        );
        assert_eq!(
            serde_json::from_value::<Receipt>(accept_val.clone()).expect("roundtrip accept"),
            accept_receipt
        );
        assert_eq!(
            serde_json::from_value::<Receipt>(output_val.clone()).expect("roundtrip output"),
            output_receipt
        );
        p.verify_receipt("wp06-seed-original", &sync_receipt)
            .expect("verify sync receipt");
        p.verify_receipt(&accept_key, &accept_receipt)
            .expect("verify accept receipt");
        p.verify_receipt(&output_key, &output_receipt)
            .expect("verify output receipt");

        // 2. Decode rejections for followups (f030) and result (f029).
        let mut missing_followups = accept_val.clone();
        missing_followups
            .as_object_mut()
            .unwrap()
            .remove("followups");
        assert!(
            serde_json::from_value::<Receipt>(missing_followups).is_err(),
            "f030: missing followups must fail decode"
        );
        for (label, bad) in [
            ("followups=null", json!(null)),
            ("followups=string", json!("not-an-array")),
            ("followups=int", json!(42)),
            ("followups=bad_element_int", json!([123])),
            ("followups=bad_element_null", json!([null])),
        ] {
            let mut v = accept_val.clone();
            v["followups"] = bad;
            assert!(
                serde_json::from_value::<Receipt>(v).is_err(),
                "f030: {label} must fail decode"
            );
        }
        for (label, bad) in [
            ("result=null", json!(null)),
            ("result=int", json!(99)),
            ("result=array", json!([output_receipt.source_id.0])),
            ("result=object", json!({ "id": output_receipt.source_id.0 })),
        ] {
            let mut v = output_val.clone();
            v["result"] = bad;
            assert!(
                serde_json::from_value::<Receipt>(v).is_err(),
                "f029: {label} must fail decode"
            );
        }
        let mut unknown_field = accept_val.clone();
        unknown_field["unexpected_field"] = json!("x");
        assert!(
            serde_json::from_value::<Receipt>(unknown_field).is_err(),
            "deny_unknown_fields must reject extra receipt keys"
        );

        // 3. Sparse locator resolution and async_no_locator refusal.
        let mut no_locator = accept_receipt.clone();
        no_locator.followups.clear();
        no_locator.subjects.clear();
        no_locator.result = None;
        assert_eq!(
            p.resolve_followup(&accept_key, &no_locator),
            Err(Error::Conflict),
            "f030: async_no_locator must be rejected"
        );

        // followups-only sparse receipt resolves.
        let mut followups_only = accept_receipt.clone();
        followups_only.subjects.clear();
        followups_only.result = None;
        assert_eq!(
            p.resolve_followup(&accept_key, &followups_only),
            Ok(owner.clone()),
            "f030: sparse followups-only receipt resolves"
        );

        // subjects-only (empty followups) sparse receipt resolves.
        let mut subjects_only = accept_receipt.clone();
        subjects_only.followups.clear();
        subjects_only.result = None;
        assert_eq!(
            p.resolve_followup(&accept_key, &subjects_only),
            Ok(owner.clone()),
            "f030: sparse subjects-only receipt resolves"
        );

        // result-only sparse receipt resolves and validates CAS readability.
        let mut result_only = accept_receipt.clone();
        result_only.followups.clear();
        result_only.subjects.clear();
        result_only.result = Some(owner.clone());
        assert_eq!(
            p.resolve_followup(&accept_key, &result_only),
            Ok(owner.clone()),
            "f029/f030: sparse result-only receipt resolves"
        );

        // Non-async (sync append) receipt cannot be resolved as a followup.
        assert_eq!(
            p.resolve_followup("wp06-seed-original", &sync_receipt),
            Err(Error::Conflict),
            "sync receipt is not an async followup"
        );

        // 4. Dangling and cross-domain members rejected without elevation.
        let dangling = SourceId(uuid::Uuid::new_v4().to_string());
        for bad_id in [&dangling, &foreign_owner, &foreign_output.source_id] {
            let mut bad_followup = accept_receipt.clone();
            bad_followup.followups = vec![bad_id.clone()];
            assert_eq!(
                p.resolve_followup(&accept_key, &bad_followup),
                Err(Error::Conflict),
                "f030: dangling/cross-domain followup must fail"
            );
            assert_eq!(
                p.verify_receipt(&accept_key, &bad_followup),
                Err(Error::Conflict),
                "f030: verify_receipt rejects tampered followup"
            );

            let mut bad_accept_result = accept_receipt.clone();
            bad_accept_result.followups.clear();
            bad_accept_result.subjects.clear();
            bad_accept_result.result = Some(bad_id.clone());
            assert_eq!(
                p.resolve_followup(&accept_key, &bad_accept_result),
                Err(Error::Conflict),
                "f029: dangling/cross-domain result on accept must fail"
            );

            let mut bad_output_result = output_receipt.clone();
            bad_output_result.result = Some(bad_id.clone());
            assert_eq!(
                p.verify_receipt(&output_key, &bad_output_result),
                Err(Error::Conflict),
                "f029: verify_receipt rejects tampered output result"
            );
        }
        // Foreign domain receipt cannot be verified or resolved in domain `d`.
        assert_eq!(
            p.resolve_followup(&accept_key, &foreign_accept),
            Err(Error::Conflict)
        );
        assert_eq!(
            p.verify_receipt(&output_key, &foreign_output),
            Err(Error::Conflict)
        );
        // Unprivileged guest `q` is denied receipt lookup and gains no access.
        assert_eq!(
            q.resolve_followup(&accept_key, &accept_receipt),
            Err(Error::Denied)
        );
        assert_eq!(
            q.verify_receipt(&accept_key, &accept_receipt),
            Err(Error::Denied)
        );
        assert_eq!(
            q.verify_receipt(&output_key, &output_receipt),
            Err(Error::Denied)
        );
        assert_eq!(q.read(&owner, 0, MAX_PAGE), Err(Error::Denied));
        assert_eq!(
            q.read(&output_receipt.source_id, 0, MAX_PAGE),
            Err(Error::Denied)
        );
        assert_eq!(
            Store::snapshot(&foreign.dir).expect("foreign status after"),
            foreign_status,
            "foreign domain must remain completely untouched"
        );
        drop(store);

        // 5. Revoking grant on the bound source denies followup resolution and
        // receipt verification; re-granting restores both.
        set_read(&d.dir, &d.creds, &d.source, false);
        let store = Store::open(&d.dir).expect("reopen after revoke");
        let p = store.authenticate(d.token()).expect("owner");
        assert_eq!(
            p.resolve_followup(&accept_key, &accept_receipt),
            Err(Error::Denied),
            "revoked bound source must deny resolve_followup"
        );
        assert_eq!(
            p.verify_receipt(&accept_key, &accept_receipt),
            Err(Error::Denied),
            "revoked bound source must deny verify_receipt"
        );
        drop(store);

        set_read(&d.dir, &d.creds, &d.source, true);
        let store = Store::open(&d.dir).expect("reopen after restore");
        let p = store.authenticate(d.token()).expect("owner");
        assert_eq!(
            p.resolve_followup(&accept_key, &accept_receipt),
            Ok(owner),
            "restored grant allows resolve_followup again"
        );
        p.verify_receipt(&accept_key, &accept_receipt)
            .expect("restored grant allows verify_receipt again");
    });
}

/// F4 (f029, E7): `result` binding detects both `CorruptObject` and
/// `MissingObject` in CAS via both `Handle::resolve_followup` (result-only
/// locator) and `Handle::read` on a committed `Op::Output` receipt's `result`.
#[test]
fn f4_receipt_result_binding_missing_and_corrupt_object_c_normal_wp06() {
    bounded("f4_receipt_result_missing_and_corrupt", || {
        let d = Domain::new();
        let (accept_key, accept_receipt, output_key, output_receipt, owner) =
            run_complete_turn(&d, "f4-cas");

        let mut result_only = accept_receipt.clone();
        result_only.followups.clear();
        result_only.subjects.clear();
        result_only.result = Some(owner.clone());

        let out_id = output_receipt
            .result
            .clone()
            .expect("Op::Output receipt carries result");
        assert_eq!(out_id, output_receipt.source_id);

        let (owner_digest, out_digest) = {
            let store = Store::open(&d.dir).expect("open for digests");
            let p = store.authenticate(d.token()).expect("owner");
            let op = p.read(&owner, 0, MAX_PAGE).expect("read owner");
            let rp = p.read(&out_id, 0, MAX_PAGE).expect("read output");
            p.verify_receipt(&output_key, &output_receipt)
                .expect("verify output receipt");
            (op.digest, rp.digest)
        };
        let owner_obj = d.dir.join("objects").join(&owner_digest);
        let out_obj = d.dir.join("objects").join(&out_digest);
        let orig_owner = fs::read(&owner_obj).expect("read owner CAS");
        let orig_out = fs::read(&out_obj).expect("read output CAS");

        // Corrupt CAS bytes: both resolve_followup(result) and output read fail.
        let mut bad_owner = orig_owner.clone();
        bad_owner[0] ^= 0xff;
        rewrite_file(&owner_obj, &bad_owner);
        let mut bad_out = orig_out.clone();
        bad_out[0] ^= 0xff;
        rewrite_file(&out_obj, &bad_out);
        {
            let store = Store::open(&d.dir).expect("open with corrupt CAS");
            let p = store.authenticate(d.token()).expect("owner");
            assert_eq!(
                p.resolve_followup(&accept_key, &result_only),
                Err(Error::CorruptObject),
                "f029: corrupt CAS object must fail result resolution"
            );
            assert_eq!(
                p.read(&out_id, 0, MAX_PAGE),
                Err(Error::CorruptObject),
                "f029: corrupt output CAS object must fail read"
            );
        }

        // Missing CAS files: both resolve_followup(result) and output read fail.
        fs::set_permissions(&owner_obj, fs::Permissions::from_mode(0o600)).expect("chmod owner");
        fs::remove_file(&owner_obj).expect("remove owner CAS");
        fs::set_permissions(&out_obj, fs::Permissions::from_mode(0o600)).expect("chmod out");
        fs::remove_file(&out_obj).expect("remove output CAS");
        {
            let store = Store::open(&d.dir).expect("open with missing CAS");
            let p = store.authenticate(d.token()).expect("owner");
            assert_eq!(
                p.resolve_followup(&accept_key, &result_only),
                Err(Error::MissingObject),
                "f029: missing CAS object must fail result resolution"
            );
            assert_eq!(
                p.read(&out_id, 0, MAX_PAGE),
                Err(Error::MissingObject),
                "f029: missing output CAS object must fail read"
            );
        }
    });
}

// ------------------------------------------------------------------ V2 (E17)

/// V2 (E17): a production-built v3 domain with full multi-step `Runtime`
/// closure (`turn_events` and `call_receipts` with `ordinal = 0` and
/// `ordinal = 1`) exports a `whole-v3` backup whose isolated read-only copy
/// verifies cleanly (manifest, marker `3/3/1/3`, `user_version=3`, 16 strict
/// tables, `decoder.sql` with `step_ordinal >= 1`, single `Receipt` contract),
/// while isolated tampered copies (mutated `call_receipts.ordinal`, mutated
/// `turn_events.proof`, or broken `database_digest`) are refused without
/// touching the live domain or original backup.
#[test]
fn v2_storage_v3_roundtrip_isolated_backup_and_tamper_refused_c_normal_wp06() {
    bounded("v2_storage_v3_backup_and_tamper", || {
        let d = Domain::new();
        let (accept_key, accept_receipt, output_key, output_receipt, owner) =
            run_complete_turn(&d, "v2-flow");

        // Inspect live v3 marker (3/3/1/3) and take a real whole-v3 backup.
        let insp = Store::inspect(&d.dir).expect("Store::inspect v3");
        assert_eq!(
            (insp.writable_format, insp.schema_version, insp.writer_floor),
            (true, 3, 3),
            "live v3 inspection"
        );
        let active: Value =
            serde_json::from_slice(&fs::read(d.dir.join("active")).expect("read active"))
                .expect("active JSON");
        assert_eq!(
            (
                active["schema_version"].as_u64(),
                active["writer_floor"].as_u64(),
                active["object_version"].as_u64(),
                active["checkpoint_version"].as_u64(),
            ),
            (Some(3), Some(3), Some(1), Some(3)),
            "v3 marker versions must be 3/3/1/3"
        );

        let repo_ws = tempfile::Builder::new()
            .prefix("wp06-v2-repo-")
            .tempdir()
            .expect("repo workspace");
        let repo = repo_ws.path().join("repo");
        let (live_status, seed_receipt, expected_text_digest) = {
            let store = Store::open(&d.dir).expect("open live v3 store");
            let status = store.status().expect("live status");
            assert!(status.wal && status.foreign_keys, "WAL + FK active");
            let p = store.authenticate(d.token()).expect("owner");
            let seed_r = p
                .receipt("wp06-seed-original")
                .expect("seed lookup")
                .expect("seed receipt");
            p.verify_receipt("wp06-seed-original", &seed_r)
                .expect("verify seed");
            p.verify_receipt(&accept_key, &accept_receipt)
                .expect("verify accept");
            p.verify_receipt(&output_key, &output_receipt)
                .expect("verify output");
            assert_eq!(
                p.resolve_followup(&accept_key, &accept_receipt),
                Ok(owner.clone())
            );
            let page = p.read(&d.source, 0, MAX_PAGE).expect("read original");
            let b = store.backup(&repo).expect("capture whole-v3 backup");
            assert_eq!(b.manifest().format, "whole-v3");
            (status, seed_r, page.digest)
        };

        // Copy backup to an independent isolated directory and verify read-only.
        let iso_ws = tempfile::Builder::new()
            .prefix("wp06-v2-isolated-")
            .tempdir()
            .expect("isolated workspace");
        let detached = iso_ws.path().join("detached");
        copy_tree(&repo, &detached);
        let detached_snap = snapshot_dir(&detached);

        // Backup directory and snapshot cannot be opened as a live writable Store.
        assert_eq!(Store::open(&detached).err(), Some(Error::Domain));
        assert_eq!(Store::open(&detached_snap).err(), Some(Error::Domain));

        let backup = Backup::open(&detached).expect("Backup::open isolated whole-v3");
        let m = backup.manifest();
        assert_eq!(m.format, "whole-v3");
        assert_eq!(m.schema_version, 3);
        assert_eq!(m.decoder_version, 3);
        assert_eq!(m.settings, "normal/WAL/FULL/FK");
        assert!(
            m.complete && m.missing.is_empty(),
            "backup must be complete"
        );
        assert_eq!(m.domain_id, live_status.domain_id);
        assert_eq!(m.tx_head, live_status.tx_head);
        assert_eq!(m.event_head, live_status.event_head);

        // Read-only SQLite inspection of the isolated snapshot database.
        let ro = open_ro(&detached_snap.join("core.sqlite3"));
        let uv: i64 = ro
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version");
        assert_eq!(uv, 3, "snapshot user_version must be 3");
        let strict_tables: i64 = ro
            .query_row(
                "SELECT count(*) FROM pragma_table_list WHERE schema='main' AND type='table' AND strict",
                [],
                |r| r.get(0),
            )
            .expect("strict table count");
        assert_eq!(strict_tables, 16, "v3 schema has 16 strict tables");
        assert!(
            table_count(&ro, "turn_events") >= 5,
            "turn_events populated by accept/claim/register/settle/close/output"
        );

        let mut call_ordinals = BTreeSet::new();
        {
            let mut st = ro
                .prepare("SELECT DISTINCT ordinal FROM call_receipts")
                .expect("prepare ordinals");
            let mut rows = st.query([]).expect("query ordinals");
            while let Some(row) = rows.next().expect("row") {
                call_ordinals.insert(row.get::<_, u64>(0).expect("ordinal"));
            }
        }
        assert!(
            call_ordinals.contains(&0) && call_ordinals.contains(&1),
            "call_receipts must contain ordinal 0 and ordinal >= 1, got {call_ordinals:?}"
        );

        // Execute packaged decoder.sql and verify Call/CallSource step_ordinal >= 1.
        let decoder_sql =
            fs::read_to_string(detached_snap.join("decoder.sql")).expect("read decoder.sql");
        let mut decoded_call_ordinals = BTreeSet::new();
        let mut decoded_call_sources = BTreeSet::new();
        {
            let mut st = ro.prepare(&decoder_sql).expect("prepare decoder.sql");
            let mut rows = st.query([]).expect("query decoder.sql");
            while let Some(row) = rows.next().expect("decoder row") {
                let kind: String = row.get(2).expect("kind");
                let step_ordinal: Option<u64> = row.get(15).expect("step_ordinal");
                if kind == "Call" {
                    if let Some(ord) = step_ordinal {
                        decoded_call_ordinals.insert(ord);
                    }
                } else if kind == "CallSource" {
                    if let Some(up) = row.get::<_, Option<String>>(10).expect("upstream") {
                        decoded_call_sources.insert(up);
                    }
                }
            }
        }
        assert!(
            decoded_call_ordinals.contains(&0) && decoded_call_ordinals.contains(&1),
            "decoder.sql must emit Call rows for step_ordinal 0 and 1: {decoded_call_ordinals:?}"
        );
        assert!(
            decoded_call_sources.contains(&owner.0),
            "decoder.sql must emit CallSource for turn owner"
        );
        drop(ro);

        // Isolated CAS object matches original text bytes.
        let cas_bytes = fs::read(detached_snap.join("objects").join(&expected_text_digest))
            .expect("read isolated CAS original");
        assert_eq!(cas_bytes, d.text.as_bytes());
        assert_eq!(sha_hex(&cas_bytes), expected_text_digest);

        // Live grant check through isolated backup handle.
        {
            let store = Store::open(&d.dir).expect("reopen live store");
            let p = store.authenticate(d.token()).expect("owner");
            let q = store.authenticate(&d.creds.q).expect("guest");
            assert_eq!(
                p.read_backup(&backup, &d.source, false),
                Ok(d.text.as_bytes().to_vec())
            );
            assert_eq!(
                q.read_backup(&backup, &d.source, false),
                Err(Error::Denied),
                "backup confers no unguarded read grant"
            );
        }

        // Tamper 1: mutate call_receipts.ordinal on a disposable isolated copy
        // and update manifest database_digest so SQLite/proof validation catches it.
        let tamper_ord = iso_ws.path().join("tamper-ordinal");
        copy_tree(&repo, &tamper_ord);
        tamper_snapshot_sql(
            &tamper_ord,
            "UPDATE call_receipts SET ordinal = ordinal + 10 WHERE ordinal = 1",
        );
        assert_eq!(
            Backup::open(&tamper_ord).err(),
            Some(Error::Domain),
            "tampered call_receipts.ordinal must be refused"
        );

        // Tamper 2: mutate turn_events.proof on a disposable isolated copy with
        // updated database_digest.
        let tamper_turn = iso_ws.path().join("tamper-turn");
        copy_tree(&repo, &tamper_turn);
        tamper_snapshot_sql(
            &tamper_turn,
            "UPDATE turn_events SET proof = '0000000000000000000000000000000000000000000000000000000000000000' WHERE revision = 1",
        );
        assert_eq!(
            Backup::open(&tamper_turn).err(),
            Some(Error::Domain),
            "tampered turn_events row must be refused"
        );

        // Tamper 3: raw database byte flip without updating manifest digest.
        let tamper_digest = iso_ws.path().join("tamper-digest");
        copy_tree(&repo, &tamper_digest);
        let td_db = snapshot_dir(&tamper_digest).join("core.sqlite3");
        let mut db_bytes = fs::read(&td_db).expect("read db for flip");
        let last = db_bytes.len() - 1;
        db_bytes[last] ^= 0x01;
        rewrite_file(&td_db, &db_bytes);
        assert_eq!(
            Backup::open(&tamper_digest).err(),
            Some(Error::CorruptObject),
            "database digest mismatch must be refused as CorruptObject"
        );

        // Original backup repository and live domain remain intact and reopen.
        let orig_b = Backup::open(&repo).expect("original backup intact");
        assert_eq!(orig_b.manifest(), backup.manifest());
        let live = Store::open(&d.dir).expect("live domain intact");
        assert_eq!(live.status().expect("live status"), live_status);
        let p = live.authenticate(d.token()).expect("owner");
        p.verify_receipt("wp06-seed-original", &seed_receipt)
            .expect("seed receipt intact");
        p.verify_receipt(&accept_key, &accept_receipt)
            .expect("accept receipt intact");
        p.verify_receipt(&output_key, &output_receipt)
            .expect("output receipt intact");
    });
}

/// Applies `sql` to a disposable isolated backup copy's `core.sqlite3` and
/// updates `manifest.json`'s `database_digest` so `Backup::open` exercises
/// deep SQLite/proof validation rather than stopping at digest mismatch.
fn tamper_snapshot_sql(repo: &Path, sql: &str) {
    let snap = snapshot_dir(repo);
    let db_path = snap.join("core.sqlite3");
    let mode = fs::metadata(&db_path).expect("db metadata").permissions();
    fs::set_permissions(&db_path, fs::Permissions::from_mode(0o600)).expect("chmod db rw");
    {
        let conn = Connection::open(&db_path).expect("open disposable backup db");
        let changed = conn.execute(sql, []).expect("execute tamper sql");
        assert!(
            changed >= 1,
            "tamper SQL must modify at least one row: {sql}"
        );
    }
    fs::set_permissions(&db_path, mode).expect("restore db mode");

    let new_digest = sha_hex(&fs::read(&db_path).expect("read tampered db"));
    let manifest_path = snap.join("manifest.json");
    let mut m: Map<String, Value> =
        serde_json::from_slice(&fs::read(&manifest_path).expect("read manifest"))
            .expect("manifest object");
    m.insert("database_digest".into(), json!(new_digest));
    rewrite_file(
        &manifest_path,
        &serde_json::to_vec(&m).expect("serialize tampered manifest"),
    );
}
