# WP04-B · Log, synchronization and storage diagnostics

[WP04](WP04.en.md) · [中文](WP04-B.zh-CN.md) · [CSV](WP04-B.csv)

**NOT_TESTED** · 39 / 253 / 427 groups / planned local condition pairs / individual runs. Start with b01, b07, the lost-receipt same-key b17 case and b22 with 21 items, then complete the register.

v7 `c6eac53` line references · [L log](../../modules/log.en.md) · [F fields-store](../../contracts/fields-store.en.md) · [P persistence](../../system/persistence.en.md) · [D diagnostics](../../contracts/diagnostics.en.md) · [R recovery](../../system/recovery.en.md) · [C client-api](../../contracts/client-api.en.md) · [M measurement](../../contracts/measurement.en.md). See [T01 and T06](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/foundation.en.md) lines 21, 94–98 and [T12 and T13](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/memory.en.md) lines 47–48, 51, 61.

- Use isolated directories, real local Rust entries, SQLite WAL, CAS and cold starts. In domain d, p can read and write s, q has no rights and u is independently readable. Under key c submit 254 ASCII bytes, the three-byte character “中” and 343 ASCII bytes for 600 bytes total plus a 1 MiB original. Add a foreign domain, another source with identical bytes and two derivative levels. Freeze transactions, events, manifests, revisions, bytes and digests. Damage isolated copies only.
- Join CSV on row. Lowercase the first nine columns, replace hyphens with underscores and join with underscores to name the test. Each group lists control ↔ each separate change, + additional boundaries or orderings, condition pairs / runs. Change one reachable precondition at the local decision and check entry or denial. Start conjunctions all true and blocking alternatives all false. Identify pairs by group and both endpoints, counting once across cuts. Short-circuited checks remain untested. Map final conditions, unreachable evidence and gaps to actual functions and collapse checks shared across entries at the same decision.
- Record first error, grants and source chain, result, event and transaction heads, receipt, revisions before and after, and reopened state. Rejections leave business state unchanged. Reads and diagnosis trigger no maintenance or activity refresh. Check u still reads. For domain outages verify independent diagnosis and another healthy domain. Exercise the real operation after repair and only new legal work after terminal states. On uncertainty look up the original key only. See [A](WP04-A.en.md) a22 for append cuts.
- Keep access valid while changing one cursor comparison. Scope mismatch, expiry, fork and tampering require ResyncRequired. Test lost access separately for Denied. Immutable sources cannot change version in place and signed fields cannot legitimately be edited raw. Compare independent legal views against mismatched conditions at the production validator and check whole-token rejection end to end. As changing length affects digest, vary declared length alone and change equal-length bytes for digest alone. Never count impossible combinations as proven independent flips.
- For b20–b23 sort authorized members at a fixed revision by stable key. Independently apply versioned canonical length-prefixed encoding and check interval union, order, total, page digest, set digest and termination. Compute digests independently for log.list and also compare returned values for evidence.list. Original damage blocks dependencies only. Write loss stops admission and new dispatch. Supervisor signals leave business outcomes unchanged.
- This stage covers production storage. Supply legal manifest and task bindings. Caches, exports, frames and slow readers exercise only local projection and release. Defer L57 search, L67 real request checkpoints, D19–22 non-storage fields and D26 combined failures to their modules. Verify approval and cropping in WP06, client in WP07, catalog joins and uninstall in WP08–09 and index and real upgrade later. b31 disablement applies only to optional components. b34 dual hang needs a connected semantic dependency. Unconnected cases remain NOT_TESTED.

### b01 · T06-01 · `log_read` · L51,56,65 F34,45

`min_3` ↔ `short_2`, `eof_600`, `mid_255` · `eof_600` ↔ `past_601` · `ascii_599` ↔ `zero_limit` · + `head_256`, `over_4`, `mid_256`, `binary_fragment` · 5 / 11

Ask for 256 from the start and get [0,254). From 254 request 3, 2 and 4 bytes for [254,257), Capacity(3) and [254,258). Use 3 for the EOF, past and mid controls too. Read one byte at 599, get an empty final page at 600, reject 601 and interior offsets 255/256. Reject zero limit. Check an authorized binary chunk separately. Resume at actual end and verify assembled bytes, format, total length and digest.

### b02 · T06-01 · `append` · L36,43 F33–34,42

`span_valid` ↔ `span_reversed`, `span_past_end`, `span_empty`, `source_missing`, `rev_wrong`, `source_cross_domain` · + `span_full` · 6 / 8

Attach [254,257) of s to a derivative. Reversal, endpoint 601, missing source, wrong content revision or foreign domain cannot establish a reference. Empty [254,254) is expressible but proves no body read. Full [0,600) is valid. Submit a valid range and verify provenance edge and provable coverage.

### b03 · T06-02 · `log_list` · L61,65 F36

`empty_next` ↔ `empty_stuck`, `empty_no_next` · `empty_done` ↔ `done_with_next` · `empty_stuck` ↔ `explicit_reread` · + `backwards`, `repeat_nonempty` · 4 / 8

On an empty page continue only with an advancing next. Repeating a position without new coverage gives NoProgress. Finish only with done and no next. Missing continuation, final page carrying next, reversal and repeats cannot count as complete. Explicit reread at the same position rechecks access and counts once in the union. After repair read from a valid position to completion.

### b04 · T06-03 · `log_list` · L55,59,61,63 F24,35,44

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `role`, `grant_rev`, `visibility_epoch`, `filter`, `upper`, `last_key`, `snapshot`, `expired`, `fork`, `tamper` · 14 / 15

Continue on a versioned manifest. Change one binding comparison at a time, then test expiry, fork and raw token tampering separately. See the opening cursor controls above. Reject invalid continuations. Rebuild a snapshot for the current principal and verify ordinals, rights and total from the start.

### b05 · T06-03 · `log_read` · L56,61,63 F24,35,45

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `role`, `grant_rev`, `visibility_epoch`, `filter`, `upper`, `last_key`, `source_id`, `content_rev`, `offset`, `expired`, `fork`, `tamper`, `body_snapshot` · 17 / 18

Continue at 254 with the base bindings. Separately change source, revision or next byte. Reject even identical bytes under a different source_id. After reauthorization read a legal range in a fresh query and compare to the original. Also change the snapshot reference for a manifest-bound body.

### b06 · T06-03 · `log_read` · L36,51,63 F21,33,45

`authorized` ↔ `own_path`, `digest_only`, `claimed_identity`, `wrong_role` · `separate_task_right` ↔ `borrowed_main_ref` · + `system_without_grant` · 5 / 8

Read by source through the host. Return no body for paths, bare digests, self-selected identity or unauthorized role. Compare an explicit task-scope grant with a Main reference alone. Remove the separate System grant as another case. Retrieve with a legitimate identity and authorized source. Denials leak no locator.

### b07 · T06-04 · `log_list` · L55,59,61,71 F35–36 P50,52

`after_20` ↔ `manifest_missing`, `version_lost`, `ordinal_as_offset` · `reopen_bound` ↔ `reopen_lost` · `pin_exact` ↔ `pin_capacity` · `pin_in_time` ↔ `pin_timeout` · + `append_22`, `rotate_trace`, `manifest_advanced` · 6 / 13

Pin 21 items. After 20 append item 22, rotate runtime logs or advance to a fresh manifest. The old page still yields only item 21. Only a new snapshot sees 22. Follow manifest ordinals, not byte offsets. Resume after restart only on a proven original version. Lost manifest or member revision requires resync. Initial pin timeout or excess size also yields ResyncRequired. Narrow and resnapshot. Use exact capacity and the last tick within the deadline as successful controls.

### b08 · T06-04 · `log_read` · L56,59,61,72 F35,45 P52

`page_boundary` ↔ `source_replaced`, `hidden_source` · + `before_page`, `after_page`, `old_manifest_fresh_grant`, `after_append` · 2 / 7

At boundary 254 crash before the next page or after its return. Verify the union of delivered intervals with no skipped bytes. A replacement source or lost grant blocks old continuation. With valid access and a valid old manifest, continue at the original revision. Otherwise take a fresh snapshot. Append between reads separately and verify unchanged original byte bound.

### b09 · T06-05 · `log_list` · L55,59,61,63 F35–36,44

`authorized` ↔ `lost_grant`, `withdrawn`, `unknown_dependency` · `allowed_gap` ↔ `hidden_gap` · + `hidden_member` · 4 / 7

Loss of access, withdrawal or unknown dependencies between pages must reveal no body, identity, digest or restricted counts. Expose gaps only when permitted. Adding a hidden member leaves the allowed total unchanged. Refetch a valid manifest and verify authorized membership, links and disclosable gaps.

### b10 · T06-05 · `log_read` · L47,59,63,65,72 F45 P52

`first` ↔ `first_denied` · `continuation` ↔ `continuation_denied`, `withdrawn`, `dependency_denied`, `dependency_unknown`, `transitive_withdrawn` · `reread` ↔ `reread_denied` · `continuation` ↔ `direct_race`, `upstream_race` · `cached_page_ok` ↔ `cached_page` · `cached_grant_ok` ↔ `cached_grant` · `historical_export_ok` ↔ `historical_export` · `derived_copy_ok` ↔ `derived_copy` · `stored_result_ok` ↔ `stored_result` · + `read_before_withdraw`, `withdraw_before_release` · 14 / 24

Revoke access on first read, continuation and explicit reread separately. On continuation vary withdrawal or upstream dependencies, including two-hop withdrawal and unknown validity. Withdraw after CAS read before release, then independently try cached page, cached grant, export and derivative. Lost access gives Denied. Hide unknown content. Withdrawal after release cannot recall earlier bytes and blocks future reads. Recheck with restored authority or a new source. Interrupt that release window for direct and transitive sources separately and try a stored tool payload. The ok controls retain authorization for the same payload.

### b11 · T12-05 · `append` · L9,12–26,35–36,43 F26,32–33,42 P7,11–12

`commit` ↔ `no_host`, `no_publish`, `invalid_identity`, `invalid_reference`, `owner_refusal`, `rewrite`, `source_reuse`, `event_reuse` · + `orphan_before_commit`, `lost_ack`, `two_events` · 8 / 12

Host commits mutation, events, references and receipt with creation as Available in one transaction. Reject the group for absent host, publication, identity, reference or owner agreement, in-place edits and source or event ID reuse. A crash after publication before commit leaves no visible orphan. Lookup by original key on lost acknowledgement. Two events share tx_seq and strictly increase event_seq within domain.

### b12 · T12-05 · `append` · L5,31–37 F32–34

`earlier` ↔ `absent`, `self`, `future`, `foreign`, `multi_stream` · `model` ↔ `quote_as_master` · + `master`, `timer`, `environment`, `tool`, `executor`, `shared_bytes` · 6 / 14

Use a prior same-domain cause in a single stream. Reject missing target, self, future, foreign and dual streams. Record identical text by Master, timer, environment, model, tool and executor. Check origin, author, role, digest, format, length and dependencies. Reject a model quotation promoted to Master. Withdraw one shared-byte source and test independent grants. A report proves the statement only.

### b13 · T06-05 · `log_read` · L47,72 F45 R11

`intact` ↔ `missing`, `link`, `short`, `long`, `bad_digest`, `same_bytes_other_source` · `missing` ↔ `missing_denied` · `bad_digest` ↔ `corrupt_denied` · 8 / 9

Removal yields MissingObject. A link, length ±1 or changed same-length bytes yields CorruptObject. Give a restricted locator only when authorized, otherwise Denied. A different identical-byte source cannot substitute. Inspect scoped Supervisor fault, suspended dependent reads and decisions, unchanged source state. Apply the next repair.

### b14 · T06-05 · `repair_read` · L47,72 R11 D8

`backup` ↔ `wrong_id`, `wrong_length`, `wrong_digest`, `no_access`, `no_actual_page`, `summary`, `index_copy`, `similar` · 8 / 9

Start with damaged s. Restore from a consistent backup under matching ID, length and digest, authorize again and read a real page before clearing this fault. Failing any check or substituting a summary, index or similar copy cannot clear it. Compare all 600 bytes page by page after repair.

### b15 · T06-05 · `append` · L44–45,63 F26,33,43

`correction` ↔ `old_event_missing`, `new_source_missing`, `inplace` · + `correction_first`, `withdraw_first`, `concurrent_correction_wins`, `concurrent_withdraw_wins` · 3 / 8

Correct by appending a reference to the old event and new source. Reject either missing reference or overwrite. Run both serial orders, then race at one revision with each committing first. Second writer rechecks actual revision, dependencies and grants, with Conflict on stale revision. Operations need not bump the same revision. Independent corrections may append, withdrawal stays final. Preserve restricted history without replay of old tools.

### b16 · T06-05 · `log_withdraw` / `append` · L9,43,45,63 F26,33,42–43 C17

`available` ↔ `no_admin`, `no_object_right`, `stale`, `absent`, `withdrawn`, `no_reason` · `fresh_supply` ↔ `fresh_without_grant`, `resurrect` · + `spoof_tool` · 8 / 11

Only admin.control plus object rights, reason, matching revision and Available permit a new command. Atomically record basis, source state and revision, invalidation event, visibility epoch and receipt. Stale gives Conflict. Absent identity, terminal state and tool impersonation cannot write. Resupply needs a new grant and source. History stays restricted and old identity terminal. After withdrawal use host append for fresh_supply with a new grant and identity, fresh_without_grant with only the grant removed and resurrect with only the old identity substituted. The original stays withdrawn in all three cases.

### b17 · T06-05 · `log_withdraw` · L45 F19–20,24,26,43 R22

`same` ↔ `changed`, `fresh_equivalent`, `revoked` · 3 / 12

Restart before commit, after commit before receipt, and after receipt. Lookup the original key first. Only on proven noncommit and no external effects complete once under that key. Other cuts already have one receipt. Then retrieve it unchanged, conflict on changed reason, reject a separate equivalent new command on terminal state, or withhold restricted body on lost access. Check exactly one withdrawal.

### b18 · T12-01 · `log_list` · L31–37,55,59,61 F32,44

`main` ↔ `session_miss` · `task` ↔ `task_miss` · `task_exec` ↔ `execution_miss` · `system` ↔ `system_denied` · `utc_lower` ↔ `utc_before` · `utc_last` ↔ `utc_upper` · `after_equal` ↔ `after_above` · `group` ↔ `unrelated` · `manifest` ↔ `mixed`, `wrong_manifest_role`, `wrong_session`, `wrong_residency` · `defaults` ↔ `zero_limit` · `manifest` ↔ `wrong_manifest_domain`, `wrong_execution` · + `native_clock` · 15 / 26

Default to authorized streams. Filter Main session, Task without execution, Task with execution and separately granted System. Exclude mismatched IDs. Of clock ticks a−1, a, b−1 and b only the middle two match [a,b), independent of native clock. Require sequence greater than after_seq. Group only matching correlations. Reject manifest mixed with filters, initial role, session or residency mismatch, and zero page limit. Mismatch manifest domain and execution separately.

### b19 · T12-01 · `log_list` · L55,59,67 F36,44

`ordinary` ↔ `manifest` · `gap` ↔ `reread_hidden` · + `pending`, `forced`, `unavailable`, `projection_missing` · 2 / 8

Check ordinary event and source IDs, roles, links, lengths, readable ranges and authorized totals. A manifest adds frozen groups, pending ranges, previous forced exit reasons, permitted gaps and unavailable markers. Conceal hidden gap identities. Separate absent projections. Reread never clears pending state.

### b20 · T12-01 · `log_list` · L55,61,71 F35–36 C12,15 P50,52 M23

`n20` ↔ `n21` · `n41` ↔ `revoke`, `snapshot_lost` · + `n0`, `n1`, `n19`, `add`, `remove`, `display_cap` · 3 / 11

With page size 20 verify totals 0, 1, 19, 20, 21 and 41. Finish at 20, leave 1 at 21 and 21 at 41. Pin 41 then add, omit a member from a new view, revoke rights or lose snapshot. Continue with original set only if provable and authorized. Deny lost access, resync lost version. Check full set even with display cap 1.

### b21 · T12-02 · `log_list` · L61,63 F35–36 C12 M23

`complete` ↔ `missing`, `repeat`, `reordered`, `empty`, `page_digest`, `set_digest`, `wrong_total`, `wrong_range`, `wrong_version`, `no_done`, `withdrawn`, `unknown` · 12 / 13

Against three valid pages of 41, remove, duplicate, swap page two with last, empty page two retaining claimed span, or change page digest, set digest, total, range or revision independently. Also drop final done, withdraw a source or make a required field unknown. Reject certification and preserve business outcome. Repair same version or fully refetch and verify watermark.

### b22 · T12-01 · `evidence_list` · L55,61,71 F35–36 C12,15 P50,52 M23

`n20` ↔ `n21` · `n41` ↔ `revoke`, `snapshot_lost` · + `n0`, `n1`, `n19`, `add`, `remove`, `display_cap` · 3 / 11

With page size 20 verify totals 0, 1, 19, 20, 21 and 41. Finish at 20, leave 1 at 21 and 21 at 41. Pin 41 then add, omit a member from a new view, revoke rights or lose snapshot. Continue with original set only if provable and authorized. Deny lost access, resync lost version. Check full set even with display cap 1.

### b23 · T12-02 · `evidence_list` · L61,63 F35–36 C12 M23

`complete` ↔ `missing`, `repeat`, `reordered`, `empty`, `page_digest`, `set_digest`, `wrong_total`, `wrong_range`, `wrong_version`, `no_done`, `withdrawn`, `unknown` · 12 / 13

Against three valid pages of 41, remove, duplicate, swap page two with last, empty page two retaining claimed span, or change page digest, set digest, total, range or revision independently. Also drop final done, withdraw a source or make a required field unknown. Reject certification and preserve business outcome. Repair same version or fully refetch and verify watermark.

### b24 · T12-05 · `log_list` · L35,61,71 F35 P50,52

`pin` ↔ `uncommitted`, `pin_lost` · + `append`, `event_not_ordinal`, `split_tx`, `restart` · 2 / 7

At size 20 pin 21 committed items. Uncommitted last gives 20 only. Ignore later additions above the bound and advance by noncontiguous event_seq. Events in one transaction can cross history pages. Continue on a proven reopened view, otherwise ResyncRequired.

### b25 · T12-05 · `log_read` · L56,63 F45 P52

`immutable` ↔ `reclaimable` · `reclaimable` ↔ `protection_lost` · `delayed_consumer` ↔ `revocation_in_wait` · + `slow_cas` · 3 / 6

Trace statement completion and transaction release before slow CAS or consumer wait. Verify a concurrent write commits. Pin reclaimable objects within limits first. Failed protection cannot deliver unverified bytes. Revoke during wait, deny in a fresh short read before delivery, then verify resumed reading and pin release.

### b26 · T01-09 · `snapshot` · C9–11,15 F24,46 P7,50

`before_commit` ↔ `after_commit` · `full` ↔ `restricted`, `wrong_domain`, `no_grant` · + `during_two_events` · 4 / 7

Disconnect at acceptance. Freeze projection and watermark during a two-event transaction. Include all or none. Inspect raw keys with full access, opaque watermarks, event and transaction IDs and references under restriction. Return nothing outside domain or grants. Check original receipt with current authority on reconnect.

### b27 · T01-09 · `sync` · L35 C10–11,15 F24,46

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `filter`, `grant`, `watermark`, `gap`, `fork`, `duplicate`, `partial` · `frame_exact` ↔ `oversized` · + `frame_minus`, `restricted` · 12 / 16

Resume from the snapshot. Reject stitching across domain, epoch, takeover, principal, filter, access or watermark mismatch, gap, fork or incomplete frame. Invalidate affected cache and resnapshot. Ignore duplicates. Fit encoded transactions one below and at frame limit. One over yields invalidation and resnapshot. Keep restricted projection opaque. Reconcile sequence to original receipt.

### b28 · T13-05 · `checkpoint` · D24 P52,54

`writes_stalled` ↔ `reads_only`, `advancing` · `busy_advancing` ↔ `busy_stalled` · + `single_short`, `overlap_short`, `long_consumer`, `size_only`, `success_only`, `generation_change`, `truncate` · 3 / 12

Throttle on sustained writes with no same-generation progress. Compare no write load, actual advancement, busy with and without progress. Under single and overlapping short reads inspect oldest reader age, backlog, actual checkpoint delta, busy reason and write receipts. Slow consumers hold no transaction. Size drop or successful call alone is insufficient. Rebaseline after generation change or truncation.

### b29 · T13-05 · `checkpoint` · D9,24 P54 R9

`deadline_still` ↔ `within_window`, `deadline_progress`, `write_failure` · + `late_progress`, `observer`, `list` · 3 / 7

From throttled state try new observer and list reads separately. Verify limits and drainage of existing short readers. Respect one bounded retry window without premature exhaustion. At expiry restore quotas on actual progress or alert independently and back off. Late recovery needs fresh progress. Stop writes and reconcile receipts on write failure.

### b30 · T13-05 · `status` · R9,21–22,25–28 C9 F48 D5,9

`reopen` ↔ `lock`, `pointer`, `format`, `wal`, `tables`, `known_missing`, `withdrawal_unloaded` · `stop_clean` ↔ `stop_timeout` · + `new_domain`, `upgrade`, `offline_restore`, `tail_missing` · 8 / 14

Bring up independent diagnostics first. Distinguish creation, restart, upgrade and offline restore. Fail lock, pointer, format, WAL and critical tables in order. Never recreate a known missing database. Permit proven reads only. Block dependent access until withdrawals load. Lost runtime volumes limit observation only. Check status version, domain, epoch, readiness and faults. Stop admission before reconciliation, release lock after writes cease and reopen unresolved cases on timeout.

### b31 · T13-05 · `supervisor` · D5,7–8

`disabled` ↔ `enabled` · `fresh` ↔ `expired` · `probe_ok` ↔ `probe_pending`, `prior_fault` · + `startup`, `restart` · 4 / 9

Explicitly switched-off optional component alone is Disabled. Enablement, startup and expiry give Unknown, restart changes process epoch. Check validity one tick before and after expiry. Only a first pass with no unresolved fault gives Healthy. Pending stays Unknown. Prior or unproven restarted faults need fault revalidation.

### b32 · T13-05 · `supervisor` · D5,7–9

`normal` ↔ `hard` · `retry_left` ↔ `retry_exhausted` · `deadline` ↔ `over_deadline` · `over_deadline` ↔ `progressing_lag` · `persisted` ↔ `volatile` · + `just_before`, `transient` · 5 / 11

Keep other triggers false. A hard error, bounded retries going from one left to exhausted, or stalled progress beyond deadline suffices for Degraded. One tick before and equality are not beyond. Separate moving lag and transient correctable errors. Persist marker with cause where possible, otherwise indicate process-only visibility.

### b33 · T13-05 · `supervisor` · D5,8–9 L47

`probe_pass` ↔ `probe_fail` · `backlog_one_advanced` ↔ `actual_failed`, `backlog_one_stalled` · `backlog_one_stalled` ↔ `backlog_zero` · `backlog_one_advanced` ↔ `relapse` · 5 / 7

Repair Degraded and enter Recovering only after a successful probe. Require a real successful page read and either no backlog or at least one batch advanced for Healthy. A failed read cannot clear. Relapse returns to Degraded. Check state, epoch, recovery event and damaged page, never infer clearance from probe alone.

### b34 · T13-05 · `diagnose` · C18 F48 D5,9–10,14,18,23–24 R9–10

`authorized` ↔ `denied`, `missing_field` · `duplicate` ↔ `component`, `object`, `category`, `epoch` · `authorized` ↔ `observation_failed`, `authority_failed`, `database_hung` · + `next_page`, `sample_lost`, `gap_unknown`, `both_hung` · 9 / 15

Page by authorized correlation and object. Inspect state, component, epoch, observation and expiry, first fault, impact, reason, alternatives, next probe and recovery entry. Explain missing fields and owner. Unknown free space or gaps stay unknown. Merge only identical component, object, category and epoch, preserving first, last, count and causes. Observation failure permits business writes, authoritative failure stops them. Hang database then both database and semantic dependency and require bounded sanitized stderr and independent status.

### b35 · T06-05 · `log_list` · L55,59,61,63 F44

`first` ↔ `first_denied`, `listed_withdrawal`, `hidden_unknown` · `reread` ↔ `reread_denied` · 4 / 6

Revoke for first listing and explicit relisting separately. Also withdraw or make a dependency unknown before the first listing. Deny lost access, show only permitted ranges and exclude hidden members from totals. Verify both remaining membership and an empty projection.

### b36 · T06-01 · `log_read` · L56,65 F45

`cap_exact` ↔ `cap_plus` · `format_allowed` ↔ `format_denied` · + `cap_minus` · 2 / 5

Use a sufficiently long authorized ASCII object. Request one below, at and one above the configured page cap. Deliver the first two in full and limit or reject the excess, recording the selected contract. Permit authorized binary chunks only in supported format.

### b37 · T12-05 · `evidence_list` · L61 C12 P50,52

`frozen` ↔ `version_unavailable`, `time_exceeded` · `pin_exact` ↔ `pin_excess` · + `latest_changed`, `order_changed`, `latest_deleted` · 3 / 8

Freeze object revision and ordered evidence. New-version edits, reorder or deletion cannot substitute current rows. Lost old revision, freeze timeout or excess capacity yields ResyncRequired. Within time the exact capacity fits. Narrow and fetch again.

### b38 · T13-05 · `diagnose` · D9,14,23–24 C18 F48

`complete` ↔ `no_free`, `no_low`, `no_high`, `no_batch`, `no_gap`, `no_reader_age`, `no_wal_pages`, `no_checkpointed`, `no_busy` · + `redaction` · 9 / 11

Remove free_bytes, low, high, batch_bytes, observation_gap, reader_age, wal_pages, checkpointed_pages or busy individually. Preserve cause, owning entry and all other provable fields. Check result, stderr and process status against a synthetic secret marker.

### b39 · T13-05 · `diagnose` · D5,9,14,18 C18 F48

`complete` ↔ `no_component`, `no_epoch`, `no_reason`, `no_first`, `no_affected`, `no_probe`, `no_observed`, `no_expiry`, `stale_cursor` · 9 / 10

Independently lose evidence of component, epoch, reason, first fault, affected scope, next probe, observation and expiry. Keep proven fields without inferring health or global success. Do not stitch an expired cursor. Refetch the current view.
