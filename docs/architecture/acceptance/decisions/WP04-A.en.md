# WP04-A · Store decisions and recovery

[WP04](WP04.en.md) · [中文](WP04-A.zh-CN.md) · [CSV](WP04-A.csv)

**NOT_TESTED.** 39 / 109 / 280 groups / planned local condition pairs / individual runs. Includes 7 / 15 pairs / runs for optional parts (a31–a32). The first demonstration uses a22 `after_commit_before_receipt` + `same` followed by a20 original-key lookup, a14 visibility checks and B’s b01 readback.

At v7 `c6eac53` use the line numbers after [P](../../system/persistence.en.md) (persistence), [R](../../system/recovery.en.md) (recovery), [F](../../contracts/fields-store.en.md) (fields) and [L](../../modules/log.en.md) (Log). Case inputs come from [T01](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/foundation.en.md) lines 13–19, 22, 24–25 and [FX-03](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/fixture.en.md) line 13 at that revision.

- Use separate local test directories, real domain decisions, SQLite WAL with FULL sync, CAS and cold process restarts. Only the host prepares initial state and faults. In d, p can write and read s, q lacks access and u is independently readable. Under c append 254 ASCII bytes, 中 and 343 ASCII bytes (600 bytes) plus a 1 MiB attachment. Also prepare a distinct same-content source, a dependent source and an independent domain. a21 requires current fixture isolation and distinct submitter and observer identities.
- Join CSV by row. Lowercase the first nine fields, replace hyphens with underscores and join fields with underscores. Each heading gives the observation site reached by the real caller. The line below gives a control ↔ each individual change, then + alternatives, then condition pairs / runs. Keep every other applicable prerequisite valid. Each listed fault independently blocks the stated outcome or selects the opposite branch. For an OR, turn on just one blocker from none. Additional schedules, outcomes and boundaries do not inflate pair counts.
- Preserve the first fault. Compare before, after and cold-open lock, pointer, domain triple, effective settings, grants, revisions, tx and event heads, notification order, receipts, object lengths, digests and reverse edges. Read and rejection must never change business state or refresh activity. Verify u still reads, or use process diagnostics and another healthy domain on global failure. Repair and repeat a real authorized operation. For a terminal state use fresh lawful work. No new dispatch during write loss or uncertainty. Always isolate uncertain connections, query original evidence and forbid replacement keys. No reentry without proven noncommit and no pending effect.
- P13–32 owner checks, async result locators and a18 follow-ups apply only as real owners arrive. WP04 has no external effect to vary in a20. P48–54 and T01-09 are covered separately, as are observation, fixture proof and individual field mutations. WP05 adds actual wire, metering, permission and both send histories, WP06 adds Main claims and disposition, WP07 adds service-free export and offline restore, WP15 completes takeover checks (P60–67). P72–74 conversion and activation cuts await the first actual upgrade. No credit for absent paths.
- Count decision-site witnesses, not measured code coverage. Where observations are coupled, compare the nearest legal inputs. Truncation changes both length and digest. Isolate length using only bad declared metadata and digest with equal-size replacement. A missing file, absent digest or failed earlier guard prevents deeper checks. Distinguish blocked checks from false. Use the next valid control to reach them. Test read/backup faults on isolated copies only.

## Decision locations

Store owns admission and durable state. The host composes owner decisions and Log owns source state. Use the references below in both directions. Headings and explanatory definitions with no choice add no condition.

| Clause | Group and decision |
|---|---|
| P7,11–12,36–37,71,73 · R9,21–22,26,28 · F9–11,17–18 | a01–a09 opening, lock, rejection before write and stop. a10, a16 owner and identity. a17–a20 serialization, failure and reopening |
| P39–40,65,67 · R38–39 · F19–20,24,26 | a11–a15 authentication, first use, replay, conflict and current access. a17–a22 races, unknown outcomes and cuts |
| P38,40,44,46 · R11 · F21,42–45 | a23–a26 publication. a27–a32 verified read, repair and closure. a33–a34 collection |
| P58–61 · R21,26 · F22,24 | a35–a39 consistent snapshot, complete manifest, publication and offline guard |

For interrupted and competing paths, compare to the uninterrupted controls a12, a13, a15, a18, a23 and a38. A cut changes timing. It does not introduce another copy of the decision under test.

## Open, own and stop

### a01 · T01-10 · `open` · P36–37,65 R21 F17–18

`init` ↔ `known_missing_db` · + `normal_restart`, `distinct_domain` · 1 / 4

Only a fresh domain may initialize. A missing known database cannot initialize. Restore a verified copy offline. Normal restart retains domain, epoch and takeover identity. A second fresh domain gets a distinct takeover identity. Check both initial heads at 0 and recover the original receipt on restart.

### a02 · T01-10 · `open` · P37 R21

`local_locked` ↔ `network_location`, `second_writer` · + `stale_pid`, `stale_lockfile` · 2 / 5

Require a local directory and actual exclusive ownership. Exercise the network classification guard without writing on a network share. Stale PID or lock file alone cannot prove ownership. A second writer fails while the first appends. Retry only after the owner exits and the lock is acquired.

### a03 · T01-10 · `open` · P37,71,73 R21 F18

`verified_pointer` ↔ `ambiguous_pointer`, `wrong_directory`, `wrong_version`, `absent_completion`, `unknown_formats` · + `newer_inactive_timestamp` · 5 / 7

Require an unambiguous pointer, matching directory and version, verified initialization proof and known formats. Keep a newer inactive copy offline. Block writes on any defect. Inspect publication evidence and reopen only the verified selection. Keep writes, timers and dispatch disabled until read-only checks pass.

### a04 · T01-10 · `open` · P37,71 R21 F17–18

`supported` ↔ `schema_unknown`, `object_unknown`, `checkpoint_unknown`, `writer_floor_unknown` · + `schema_incompatible`, `object_incompatible`, `checkpoint_incompatible`, `writer_floor_above`, `writer_floor_equal`, `writer_floor_below` · 4 / 11

Vary schema, object, checkpoint or writer floor alone, requiring support for each. Test the floor one below, equal and one above the writer version. With otherwise compatible formats only the higher floor blocks writing. Unknown or incompatible formats forbid initialization, downgrade and repair. Restore a supported binary, validate closure and retrieve the old receipt. If the current version is 1, zero tests invalid Pos only. Defer a positive lower floor.

### a05 · T01-10 · `open` · P71 R21

`diagnostics_supported` ↔ `diagnostics_unsupported` · 1 / 2

Use an incompatible marker in both runs. Permit only safe read-only diagnostics if decodable, otherwise refuse to open. Verify database and originals unchanged before reopening with a supported version.

### a06 · T01-10 · `open` · P37 R21–22 F17

`validated` ↔ `domain_mismatch`, `profile_mismatch`, `wrong_restore_epoch`, `bad_db`, `invalid_wal`, `missing_key_table` · + `stale_derived_cache` · 6 / 8

Start independent diagnostics first. After lock, pointer and format checks, validate domain, profile, restore epoch, database, WAL and key tables. On failure allow only verified reads. Ignore stale derived copies. Check startup stages, SQLite checks and database identity. Restore authority and withdrawals and revalidate.

### a07 · T01-10 · `open` · P37 R21

`durable` ↔ `wal_unavailable`, `foreign_keys_unavailable`, `full_sync_unavailable` · + `full_flush_supported`, `full_flush_unsupported` · 3 / 6

Verify effective WAL, foreign keys and FULL synchronization. Make one setting unavailable at a time. Do not certify durable writes. Recover the configuration and verify with a real receipt. Record platform support for full disk flush separately and check activation where supported.

### a08 · T01-04 · `append` · P11–12,37 R9,28

`held` ↔ `lost_before_write`, `stopping` · + `lost_after_commit`, `closed` · 2 / 5

Require actual ownership and an open accepting writer. Stopping closes new work, and a closed handle cannot write. Stop writes and alert on lock loss. A preceding committed receipt survives. Reacquire and reconcile by original key before proceeding.

### a09 · T01-04 · `stop` · R9,28 P37

`drained` ↔ `pending_write` · + `deadline_before`, `deadline_equal`, `deadline_after`, `forced_exit` · 1 / 6

Hold the writer at its last commit. After stopping, verify closed admission, available receipt lookup and lock retention until writes cease. At the configured deadline minus one tick, exactly at it, plus one tick and forced exit, inspect saved positions, pending work or missing evidence. Timeout proves no outcome. Reopen and check by original key.

## Admission, conflicts and recovery

### a10 · T01-01 · `append` · P7,11–12,36,39 F9–11,19,42 L43

`host_decided` ↔ `untrusted_caller`, `invalid_source`, `missing_object`, `owner_reject` · + `client_connection`, `adapter_connection`, `mixed_id_type`, `forged_changeset`, `nonowner_connection` · 4 / 10

Require host composition, valid sources, published objects and approving owners. Roll back the group if any owner rejects. Verify at the type boundary that clients and adapters cannot get write connections or construct a ChangeSet. Resubmit corrected input and inspect the full associations. Separately reject mixed ID types, forged decisions and non-owner write access. Inspect opaque random allocation, type separation and persistent uniqueness. A collision-free sample alone cannot demonstrate randomness.

### a11 · T01-02 · `append` · P39,67 R38 F17,19,24,26

`bound` ↔ `principal_spoof`, `domain_mismatch`, `wrong_epoch`, `wrong_takeover` · + `same_number_other_principal`, `same_number_other_domain` · 4 / 7

With a committed receipt, tamper with claimed caller, domain, epoch or takeover identity. Deny without disclosure and resync stale branches. In separate valid runs use a different authorized principal or domain with a fresh source and the same command number. Verify independent receipts. Restore the binding to inspect the original receipt identity. Query same-number receipts with the correct live grants and verify domain separation.

### a12 · T01-01 · `append` / `commit` · P39 F17,19–20,26 L35–36,43

`new_key` ↔ `matching_replay` · + `canonical_equivalent`, `newer_current_rev`, `two_events`, `current_rev_match` · 1 / 6

Look up the key first inside BEGIN IMMEDIATE. Install on a miss, reuse on a matching hit including equivalent canonical payloads, checking the prior receipt even if the target has advanced. Check command, digest, tx_seq, outcome, subjects and follow-ups of one receipt. Two events share a tx, increase in sequence and end at the event head. Reopen and verify every byte by source. Start both key cases from the same committed state. Change only the command ID with identical repeatable append intent, production-assigned identities and no uniqueness bar on a new command. For the commit variants current_rev_match and newer_current_rev replay the same update receipt immediately after commit and again after another update. A withdrawn source stays terminal. If no repeatedly mutable object exists in WP04, keep the latter case pending for the first such consumer. Lookup precedes fresh checks and replay advances neither head. WP04 owns the repeated-update gap. Revisit it under #5 at the WP06 and WP07 T01-01 handoffs. Keep it open without a legal entry. Do not fabricate an object.

### a13 · T01-02 · `commit` · P39 F19–20,26

`same_intent` ↔ `changed_route`, `changed_target`, `changed_revision`, `changed_body` · + `target_set_changed` · 4 / 6

Reach original-key comparison in Store.commit via host commands. Instantiate same_intent with the corresponding valid baseline for each pair. Use log.withdraw with target and revision for changed_target and changed_revision, updating equivalent bindings together. Use append for changed_body and target_set_changed, changing content and affected targets separately. Use another legal command for changed_route. Keep the principal and committed key fixed. Each change must give Conflict without a new business commit. Restore original intent and fetch the same receipt. If changing route requires different arguments or multiple differences exercise one digest comparison, retain the nearest legal requests. Four conflicts cannot establish four independent source conditions. Suffix both concrete variants of a13.1–4 with `_route`, `_target`, `_revision` and `_body` respectively. Use `_set` for the target_set_changed control. Retain template and concrete names. Give each pair its own copy and key. Keep the same authorized principal within each pair. Withdrawal requires admin.control and source rights. For cross-entry comparisons verify that the same principal can legitimately initiate both operations. Otherwise leave the pair uncovered.

### a14 · T01-02 · `receipt` · P39 F20,24,26

`visible` ↔ `read_revoked` · + `source_withdrawn` · 1 / 3

Look up a committed key. Never return restricted content after read revocation or source withdrawal. Restore temporary access and reread under the original identity. For withdrawn material only permitted status remains available.

### a15 · T01-04 · `commit` · P36,39 F9,19,26,43

`valid_update` ↔ `stale_rev`, `source_unavailable`, `lost_permission`, `resource_invalid`, `object_invalid`, `business_key_taken` · + `rev_first`, `rev_next`, `missing_target`, `missing_rev` · 6 / 11

Use a fresh withdrawal command for an existing source and valid Log changes where the other guards apply. At the relevant entry vary revision, source, permission, resource, object or business uniqueness alone. Stale revision yields Conflict. Other failures reject with no partial events. Check initial revision 1 with rev_first and advancement on the first successful withdrawal with rev_next. Reread after rejection. Correct and retry withdrawal only while Available. Once withdrawn check terminal state only. Keep repeated updates separate per a12. Also reject missing target and missing expected revision on update.

### a16 · T01-04 · `append` · P36,39 F9,26,42 L36,43,45

`absent` ↔ `already_available` · + `already_withdrawn`, `same_bytes_new_source` · 1 / 4

Create only under an absent proposed source identity. Inject an allocator collision with an available or withdrawn identity and verify no overwrite or reuse. A fresh identity can store identical bytes with separate grants and history.

### a17 · T01-02 · `append` / `log_withdraw` · P37,39 F19,26

`same_payload` · + `different_payload`, `distinct_keys` · 0 / 9

Cuts or schedules · `left_first`, `right_first`, `same_revision`

Two requests with the same key and payload install once. A different payload under the same key loses to the first commit with Conflict. For distinct keys use competing withdrawals of the same source revision. Only one succeeds. Run A first, B first and concurrent on one revision per group. Inspect winning receipt and initial revision. Check the single writer queue and short read snapshots. Use commit order independently of response arrival.

### a18 · T01-04 · `commit` · P7,11–12,39 F26 L35,43

`complete` · + `rollback` · 0 / 7

Cuts or schedules · `after_row`, `after_business_key`, `after_event`, `after_edge`, `after_followup`, `after_receipt_write`

Inject failures after each domain row, business key, event, reference, follow-up and receipt write inside a real transaction. Concurrent readers see only prior state before commit. Rollback exposes no partial transaction or success notification. Use a follow-up cut only when a real consumer exists. Reconcile, then complete with the original key. On success the event head matches the last actual event and confirmation and notification follow COMMIT.

### a19 · T01-04 · `commit` · P11–12,37,39 R9

`writable` ↔ `db_write_failed`, `log_append_failed` · + `delayed_object_publish`, `delayed_reader` · 2 / 5

Fail authoritative writes or business Log append persistently. Stop acceptance and acknowledgements and alert independently. In separate runs delay file publication or consumer reads and inspect transaction boundaries for external waits. After restoring write capability verify database, originals and original key. Inspect the transaction for waits on models, transfers or child processes. Inject their delays once those dependencies exist.

### a20 · T01-05 · `receipt` · P38–40 R9,22,39 F26

`proven_absent` ↔ `proven_committed` · + `lookup_unavailable`, `empty_queue`, `commit_visible_lookup_failed`, `rollback_lookup_failed` · 1 / 6

Withhold commit return, isolate the old connection and retain publication protection. Reenter by the original key only with proven absence and no unresolved effect. A commit returns its prior receipt. Failed lookup or an empty queue alone leaves status unresolved until a fresh check succeeds. Fail the first lookup separately after an actual commit or rollback. Use a database unavailable for reopen for the first lookup failure. Drop just the lookup response in the final two.

## Interruptions and replay

### a21 · FX-03 · `receipt` · F20,26 P39–40

`same` · + `changed` · 0 / 4

Cuts or schedules · `before_commit`, `after_commit_before_receipt`

Disconnect before commit with confirmed rollback or immediately after commit before receipt delivery. Only look up the original key while unsure. If absent complete the original command first. With a known commit replay identical or changed content. Reuse or Conflict respectively. Verify one acceptance and one event.

### a22 · T01-01 · `append` · F19–20,26 P39–40 R9

`same` · + `changed`, `fresh_equivalent`, `revoked` · 0 / 12

Cuts or schedules · `before_commit`, `after_commit_before_receipt`, `after_receipt`

Cross the three crash points and four probes below. Reconcile the original key first. Check events, receipts, source identities and actual reads after reopening. Use a fresh key only for a separate request in isolation.

| Cut | After cold reopen | Before probing |
|---|---|---|
| `before_commit` | 0 receipts, 0 events and no visible source for c | Only after proving absence, complete c with its original payload once |
| `after_commit_before_receipt` | 1 receipt and event, response lost | Recover c, no new acceptance |
| `after_receipt` | 1 receipt and event, response delivered | Compare with saved receipt |

Each cut uses four separate copies. `same` retrieves the original receipt. `changed` changes one body byte and gets Conflict. `fresh_equivalent` uses a distinct input and source identity with identical bytes under an independent key. Expect one new receipt and event with the original unaffected. `revoked` removes p’s read grant before replay and must reveal no restricted bytes. Check original content through a currently authorized identity and deny q on every path.

## Publication, reading and offline collection

### a23 · T01-03 · `append` · P38,40 F21,42 L43

`published` · + `crash` · 0 / 10

Cuts or schedules · `temp_mid_write`, `before_file_sync`, `after_file_sync`, `before_publish`, `after_publish`, `before_directory_sync`, `after_directory_sync`, `before_parent_sync`, `after_parent_sync`

Use the large attachment. Before business commit interrupt a private temporary write on the same filesystem, then either side of file sync, atomic publication, object directory sync and new parent directory sync separately. Reopen without visible acceptance or sources from orphans. Once noncommit is proven reenter under the same key and verify a single reverse edge. The uninterrupted control publishes in order and commits. Read every byte under the original identity.

### a24 · T01-03 · `append` · P38 F21,42

`safe_path` ↔ `cross_device`, `public_temp`, `symlink`, `nonregular`, `outside_root` · + `linked_parent` · 5 / 7

Require a private temporary file on the same filesystem, no links, a regular file and a contained path for digest-based publication. Change filesystem, expose the temporary object, substitute a symlink or directory, escape the root or link a parent. Verify no outside I/O or incorrect reference. Repair the layout and resubmit.

### a25 · T01-03 · `append` · P38–39 F21

`synced` ↔ `file_sync_failure`, `no_replace_failure`, `directory_sync_failure`, `parent_sync_failure` · + `short_write` · 4 / 6

Fail file sync, no-replace publication, directory sync and new parent sync separately. Also inject a short write with persistent failure. Check publication order against commit and absence of installed references on failure. Repair persistent write loss and reconcile before reentry.

### a26 · T01-03 · `append` · P38,46 F21

`existing_verified` ↔ `existing_bad_length`, `existing_bad_bytes` · + `missing_before_publish`, `race_existing_valid`, `race_existing_bad` · 2 / 6

For existing objects verify length and SHA-256. Corrupt length or content separately. Also try a fresh publication and races where a peer publishes valid or invalid bytes after inspection. Accept only verified existing bytes or a valid new publication. Never overwrite an existing path. Repair under original identity and reverify references. Verify read-only access after publication and no mutation of existing files.

### a27 · T01-06 · `log_read` · P38 R11 L47 F21,45

`verified` ↔ `missing`, `wrong_length`, `wrong_digest`, `symlink`, `nonregular`, `outside_root` · + `bare_digest`, `withdrawn`, `shared_unauthorized`, `truncated` · 6 / 11

Read a 1 MiB original through an authorized source. Missing bytes yield MissingObject, bad declared length, truncation, same-length substitution or links yield CorruptObject. Reject abnormal type or path. Give limited locators only to authorized readers. Deny bare digests, withdrawal and grants only for another same-content source. Preserve domain state, verify independent reads and alerts and continue with repair below.

### a28 · T01-06 · `log_read` · P7,46 R11 L47 F21

`repaired` ↔ `new_identity`, `stale_grant`, `page_unreadable` · + `summary_only`, `index_copy_only`, `similar_bytes` · 3 / 7

Restore the original identity from backup, verify length and digest and recheck current rights and actual reads. Summaries, index copies and similar bytes cannot restore access. Keep damaged material unavailable until authorized repair and successful readback. Verify original ID, page range and digest.

### a29 · T01-12 · `store_read` · P38,44,46 F21

`whole` ↔ `whole_reencoded` · + `changed_template`, `shared_bytes`, `backup_copy`, `cold_reopen`, `collect_shared`, `collect_unshared` · 1 / 8

Freeze byte ranges A and B as logical AB. Reencoding with a new template and substituting different bytes must fail. Merely changing templates, adding a sharing source, reading a backup and cold reopening must reproduce AB. Check original ObjectRef, role, format, version, logical length, digest, incremental unique bytes per category and reopen time. Collect offline with one remaining reference, then separately with an unreferenced orphan subject to a34. Use the fixed 600-byte text for A and the attachment for B. Record distinct added bytes separately for text, attachments, manifests and other dependencies.

### a30 · T01-13 · `store_read` · P44,46 F21–22

`whole_verified` ↔ `original_missing`, `whole_length_bad`, `whole_digest_bad` · + `missing_reverse_edge` · 3 / 5

Before reading a whole object, remove the original or corrupt logical length or digest separately. Withhold unchecked bytes and complete backup certification. Separately remove a reverse edge and check failure to certify closure, then rebuild and recheck it. Repair grants no rights.

### a31 · T01-13 · `store_read` · P44,46 F21–22

`parts_verified` ↔ `missing_manifest`, `missing_part`, `wrong_order`, `part_length_bad`, `part_digest_bad`, `whole_length_bad`, `whole_digest_bad` · + `missing_nested_part`, `last_part_bad` · 7 / 10

Only with chunking. Split AB into different unequal parts. Check manifest, parts, order and whole. Fail one check at a time and also remove a transitive part or corrupt the tail. No reference commit, prefix delivery or full backup certification before validation of all originals, manifest and dependencies. Locate reverse edges, repair and compare to whole-object readback.

### a32 · T01-12 · `store_read` · P40,44,46 F21

`same_logical_ref` · + `shared_part`, `retained_read`, `changed_template`, `cold_decode` · 0 / 5

Only with chunking. Share B between two logical objects. Collect offline after dropping a reference and separately try collection under a read pin. B must remain. Change template or decode cold while using the existing ObjectRef. Callers need no part enumeration. Record the same metrics as for whole objects.

### a33 · T01-03 · `collect` · P38,40,46,58

`offline_idle` ↔ `writer_active`, `publication_active`, `backup_active`, `reader_active` · + `uncertain_commit` · 4 / 6

Use offline orphans only. A writer, publication, backup or reader separately blocks collection. Unclear commit retains publication protection. Verify objects untouched and mark only after reconciling and releasing each blocker.

### a34 · T01-03 · `collect` · P40,46

`rescan_clear` ↔ `missing_reference_table`, `ambiguous_graph`, `direct_ref`, `retained_period`, `not_quarantined`, `not_rescanned`, `reference_on_rescan` · + `indirect_ref`, `shared_ref`, `retention_before`, `retention_equal`, `retention_after` · 7 / 13

Delete only with a complete trusted graph, no references, outside retention and still unreferenced after quarantine and rescan. Vary table presence, graph certainty, direct references, active retention, quarantine, rescan and new references on rescan. Also test indirect and shared references. Save both sets and dispositions. After repairing gaps rescan and delete only genuine orphans. Retain one tick before expiry. At equality use the declared interval. One tick later recheck other guards. Retain on ambiguity.

## Consistent backup and offline checks

### a35 · T01-07 · `backup` · P58 F22

`online_copy` ↔ `pin_failed`, `collector_not_paused`, `copy_failed` · + `append_before`, `append_during`, `append_after` · 3 / 7

Pause collection, pin objects and use SQLite online backup. Failure of any step precludes a completion marker. Append before, during and after copying. Never copy just a live database. Take domain, epoch, takeover ID, schema, transaction and event heads from the completed copy. Include or exclude the concurrent transaction in full. Recheck all committed sources in a new backup. Commits before the copy snapshot must appear and commits after it must be absent.

### a36 · T01-07 · `backup` · P58–60 F22

`complete` ↔ `db_integrity_error`, `foreign_key_error`, `missing_object`, `bad_digest`, `bad_length`, `absent_reverse_edge`, `offline_sample_failed` · + `missing_history`, `missing_withdrawn_ref`, `dangling_dependency` · 7 / 11

Traverse current, historical, withdrawn and derived references from the copy. Require database integrity, foreign keys, all objects, individual digests and lengths, reverse locators and offline sample reads. Damage copies only. Verify gaps by digest, source and record ID. Keep the last good backup and rerun all checks after repair.

### a37 · T01-07 · `backup` · P59–60 F22

`usable_manifest` ↔ `database_digest_missing`, `database_digest_wrong`, `format_missing`, `decoder_version_missing`, `settings_missing`, `missing_list_absent` · + `credentials_marker`, `decoder_missing`, `format_notes_missing` · 6 / 10

Inspect the manifest and offline package. Require a present and matching database digest, format, decoder version, required nonsecret settings and explicit missing list. Also remove the decoder or format notes. Each omission fails package acceptance. A synthetic credential marker must stay out and only authorized readers may access originals. Correct and repeat offline checks.

### a38 · T01-07 · `backup` · P58–59 F22

`published` · + `crash`, `sync_failed` · 0 / 6

Cuts or schedules · `before_backup_sync`, `after_backup_sync`, `before_manifest_publish`, `after_manifest_publish`, `backup_sync`

Run backup sync failure and each publication cut separately. Unproven sync or incomplete publication cannot replace the previous complete copy. Success exposes a whole new backup. Reopen the backup directory independently, verify every visible completion marker and reference and repeat after failure. Only the previous backup qualifies before marker publication. The new backup must qualify after durable marker publication.

### a39 · T01-07 · `backup` · P60–61,65,67 R21,26 F22,24

`verified_offline` ↔ `unconfirmed_withdrawals`, `lost_access` · + `explicit_gap`, `tampered_after_copy`, `attempted_write`, `attempted_timer`, `attempted_dispatch` · 2 / 8

Check read-only reopening of the backup copy only. Restricted export requires current rights and known subsequent withdrawals. Custodial inspection only if newer withdrawals cannot be excluded. Deny unauthorized reads. For known gaps with verified rights allow only independently verified portions. Catch post-copy changes on recheck. No write or runtime permit. Repair, verify and reread. Check timers and dispatch stay disabled separately. Recheck database integrity, foreign keys, digests, references and each length in an empty isolated directory. WP07 still owns full service-free export.
