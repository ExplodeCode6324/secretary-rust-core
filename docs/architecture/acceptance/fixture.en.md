# FX · Non-invasive observation acceptance

[中文](fixture.zh-CN.md) · [Case rules](index.en.md) · [Observation contract](../contracts/fixture.en.md) · [First trial](trial.en.md)

**Finalized scope covers [WP04 storage and observation](decisions/WP04.en.md), [WP05 calls](decisions/WP05.en.md) and [WP06 trials](decisions/WP06.en.md).** Later entries follow the [schedule](routes.md). Product untested.

WP04 starts with grants, logs and reopen. WP05 adds actual calls. Capture evidence alongside the three WP06 trials. Connect the minimal external bridge at WP07 / M1 and extend per module through M2–M4. WP13 measures overhead and sustained operation. Hold the observation profile fixed for WP14 comparisons.

Start each row with an empty isolated domain, valid separate identities, fixed versions and an ordinary question with a known answer source. The host controls failure points such as power loss. The runner only submits questions and reads state and published output from [authorized logs](black-box.en.md). Test each listed value separately. Expand FX-07 through FX-09 per decision in each matrix row. Save test name, version, receipt, answer event, authorized ranges, coverage proof and first error per module, condition and variant.

| ID | Variation or fault | Protection | Recovery and evidence |
|---|---|---|---|
| FX-01 | Disabled, explicitly enabled, isolation unverified, changed profile on restart | Detail off by default. Reject unverified isolation. Split manifest changes | Reopen valid domain and check manifest, normal flow and log version |
| FX-02 | Submitter reads unrelated answer, observer submits, forged role, admin request | Deny each without business events or escalation | Use authorized entries again and verify scope |
| FX-03 | Disconnect around acceptance, retry same key with same or changed text | Original receipt or conflict, no new key while uncertain | Verify unique claim and disposition by original key |
| FX-04 | Concurrent equal text, refusal of first commitment, parked turn, later question answered first and restart | Separate independent inputs. Distinguish drafts from replies. Rejection ends only its turn | Trace each disposition by input and turn. Verify a unique answer for the independent query |
| FX-05 | Preview, tool result, notice, partial, final feedback, failure disposition, withdrawal | None substitutes for published reply | Classify disposition and collect authorized paged reply once |
| FX-06 | Reply commits before, exactly at or after cutoff, watermark unavailable | Include only commits in cutoff snapshot. Unknown if unverifiable | Record late events separately without intervention |
| FX-07 | Each guard true, false, unknown, short-circuited, inapplicable and multiple failures | Record actual evaluation only, preserving first failure and skipped terms | Repair one term and verify next decision and actual state |
| FX-08 | Interrupt preview, before commit, before receipt after commit and on rollback | Process detail cannot establish commit | Check reopened receipts, revisions and causes, replay without duplication |
| FX-09 | First failure, retry, reuse, unknown effect, new attempt after recovery | Preserve attempt chain, no effect inference from process exit | Check consumption, reconciliation and actual evidence per attempt |
| FX-10 | Enumerated only, read but unsent, sent without citation, stale citation, corrected use | Distinguish discovery, read, send, evidence of use and correctness | Match manifest, tool result, wire spans and answer sources |
| FX-11 | Reordered, empty, duplicate, missing, corrupt or refiltered pages | Verify set and cursor. Never splice versions | Resume continuous same-version pages or reacquire proof |
| FX-12 | Observer loss, unsealed restart, restore, repeated takeover | Keep transaction and detail positions distinct, never replay across takeovers | Deduplicate within lineage, snapshot new lineage and retain prior gaps |
| FX-13 | Full buffer, slow reader, unwritable sink, failed loss reporting | Continue business on observation-only loss. Unknown cannot imply zero | Check new continuous interval and dispatch stop on authoritative write failure |
| FX-14 | Remove proof of enablement, stage, grants, tail confirmation, interval integrity or known version individually | Any gap precludes zero. Keep independent conclusions | With all present verify zero and one separately. Effects require independent proof |
| FX-15 | Revoke between pages, withdraw source, replay stale cursor, reuse cache after export | Withhold body, derivatives, sequence and restricted counts. Invalidate proof | Refresh under current grants. Originals unchanged, unrelated scopes continue |
| FX-16 | Distinct synthetic sensitive markers in errors, requests, tool results and paths | No restricted values in detail, status, failure exits or exports | Verify allowed fields and object links without real credentials |
| FX-17 | Same revision controlled replay with profile off, on without reader, slow reader and polling | With fixed inputs and scheduling compare wire content, tools, quotas, approvals, usage heat, idle and reset | Normalize random IDs and timing and check event order. Report latency, resources and loss separately |
| FX-18 | Toggle observer during live trial with unrelated notices and task feedback | Disconnection cannot block answers. Reads cannot acknowledge, trigger maintenance or add model input | Reconnect and verify by original question. Add actual tasks after M1 and list untested stages |

## Output, grants and segment continuity

Run FX-23 through FX-31 in both normal and fixture. Pin length and digest for every sealed segment before faults and check each after recovery.

| ID | Variation or interruption | Protection | Recovery and evidence |
|---|---|---|---|
| FX-19 | Separate submit, observe, output and control grants. Cross-use and break isolation | Master input only in designated session. Contain tasks and require separate control grants | Verify M1-01 remains reachable. Deny escape, proxy approvals and ungranted output |
| FX-20 | Cross capture and grants. Interrupt partial frames, rejection, parse failure, adoption and publication | Require both and authorized sources. Always exclude hidden reasoning and sensitive markers | Separate attempts, tools, maintenance and final reply. Verify piece digests |
| FX-21 | Rollback or preview with dependencies, proven independence, missing proof or indirect withdrawal | Withhold unknown or restricted data. Hide skipped numbers, positions and counts | Deduplicate within a view on reconnect. Refresh changed grants. Never infer zero from incomplete proof |
| FX-22 | Oversized reply, multibyte boundaries, new version, duplicate page, missing middle or revoked access | Score only continuous complete bytes for a single reply revision | Refetch by answer identity without resubmission |
| FX-23 | Start, degrade, retry, recover and exit without readers. Fail terminal separately | Structured base events persist, terminal redacted and protocol clean | Check first and last errors and counts. No normal bodies. Check fixture conditions separately |
| FX-24 | Count headers, footers, checksums and escapes toward 16 MiB. End 1 byte below, exactly at or 1 byte over | First two fit. Rotate before overflow. Bound every segment | Resume across segments by correlation without duplication or loss |
| FX-25 | UTC rollover, date reversal, same-day restart, name collision and simultaneous overflow | Exclusive new identity with unchanged originals and no rotation loop | Check date, boot, order and verified previous segment reference |
| FX-26 | Encoded frame boundary at 64 KiB, simulated item above 1 GiB, missing piece or bad tail | Stream without whole-item staging. No completeness without ending record | Reorder and deduplicate, verify whole length and digest. Replay has no effects |
| FX-27 | Crash on open, partial frame, seal, sync or in-memory catalog refresh | No original overwrite, append or truncation. Mark unverified tails | Rebuild from headers and footers and resume in a new segment |
| FX-28 | Many days, growing totals, no reader, restart, changed configuration and withdrawal | No automatic deletion or overwrite by age, space, access or grants | Verify all originals and denied access to withdrawn content |
| FX-29 | Queue full, read-only, disk full, simultaneous store loss and failed independent status | Alert, mark gaps, retain originals and stop dispatch on store loss | Resume on new segment after manual space recovery. Certify continuous ranges only |
| FX-30 | Manually remove a middle segment, corrupt digest or catalog, invalidate cross-segment cursor | Refresh view or report UNKNOWN. Never infer zero or undo commits | After restoration recheck grants, continuity and cutoff |
| FX-31 | Fill exactly, then lose repeated writes. Span segments with gap details, overflow counts or fail to record | Fixed footer stays within 16 MiB. Unverifiable integrity stays unknown | On recovery write details as ordinary frames in a new segment. Verify previous length and digest |
| FX-32 | WP04 on a small isolated filesystem shared by logs, SQLite, WAL and CAS. Test F − W above, at and below L on open, append, gap and seal | Only above and within budget writes. Otherwise stop observation with originals unchanged. Show gap or unknown | Without competing writes publish minimum input CAS, commit and reopen its receipt. Compare original segments byte for byte |
| FX-33 | Exact budget, excess, sampling failure, full queue and competing exhaustion after checks | No writes on excess or failed sampling. Bound memory, avoid recursive disk reports and stop dispatch on authoritative loss | Free to below, at and above H with both outcomes of preflight and probe. Resume on a fresh segment only when eligible. Never invent data. Recheck authority separately |
| FX-34 | WP07 slow paged observer, sustained writes, overlapping short reads and revocation | No SQL held while waiting. Invalidate old tokens and prevent mixed revisions. Observe actual WAL progress and backlog | Throttle new reads and verify resumed checkpoint progress. Reacquire evidence and compare authorized sets to an independent reference |
