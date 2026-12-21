# Memory, index and evidence cases

[Case rules](index.en.md) · [中文](memory.zh-CN.md) · [Measurement](../contracts/measurement.en.md)

## T04 · WP12 / M4 · N04 N14 N15 N20 N21 N22

Start with two independent topics and one consolidation depending on both. Apply relevant checks to each [Maintenance](../modules/maintenance.en.md) request type.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T04-01 | Single-segment malformed format, unknown ID, false quote, unauthorized field, conflict or oversize | Reject invalid delta as a unit. Preserve first fault and valid prior state. Other segments advance | Repair missing segment only. Consolidate once all prerequisites hold |
| T04-02 | Interrupt after response, around publication or handoff receipt | No resend of saved response. Separate publication, handoff, adoption and actual send | Check segment keys, pointers, coverage and domain receipts. Redeliver pending proposal idempotently |
| T04-03 | Missing required or optional material, smallest segment too large, revocation or correction before publish | Pause on required gaps. Optional gaps never count. No stale publication | Refreeze affected segments after repair. Settings and safe exit proceed independently |
| T04-04 | Two segments race for final shared allowance. Crash around dispatch or resegment | At most one effective debit. No refund for uncertain send or fresh allowance on split | Reconcile attempt. Authorize one successor after repair and resume gaps only |
| T04-05 | Expired grant, repeated failure, stagnant progress or retries exhausted | Bounded pause with diagnostics. No borrowing or restart reset | Reject non-Master, stale revision and missing repair basis. Observe progress after proper grant |
| T04-06 | Near attention date hide unlinked amendment on later page. Also sweep with empty view | Independent coverage both ways. Do not revive old conclusion before later checks | Repair page, restart, check late withdrawal and owner decision. Restoration creates no task |
| T04-07 | For reset remove maintenance, alignment, readback, grants, health or continuation capacity one by one | Each defers with old window usable. No forced fallback | Restore each. Check single switch per generation, reset cause and forced gaps in next request |
| T04-08 | Before, at or past idle threshold, input on either side of publish, rollback and repeated startup | Foreground wins. No reset on untrusted elapsed time. Routine feedback cannot restart timer | Check receipts by activity generation. One per interval, eligible again next generation |
| T04-09 | Split each of two sources in two. Publish one segment. In another inject malformed output, missing pages, pause, stale candidate or failed publication | Settle only the intersection of successful summary coverage and pending ranges. Independent segments proceed. Any visible pending range keeps the flag true | Repair and recheck. Last atomic settlement clears the flag. Missing pages still need originals. Keep prior forced facts and boot count |
| T04-10 | Try empty output, generic no-change, supplemental text, exclusions, unrelated summary, consolidation, alignment, restoration and index progress | None settles. For Summarize remove required intervals, sent mapping, source revision, grants or specific disposition evidence individually | Retain unproven ranges. After complete checks settle separately with Published and Omitted. The latter creates no empty summary |
| T04-11 | Summarize before forced eviction. Force the range again after freeze. Also try overlapping exits before freeze, different owners or revisions | Watermarks cannot skip forced ranges. Process only covered intersections within frozen checkpoints of matching owner and revision. Queue later exits separately | Old receipt replay cannot settle twice or offset new exits. Check each count, remaining fragment and fresh receipt |
| T04-12 | Interrupt at summary pointer, segment receipt, pending revision and commit acknowledgement. Race withdrawal, correction and access revocation | Commit all or none. Earlier invalidation bars stale settlement. Later invalidation disables derived results. Mark withdrawal unavailable separately | Check original receipt before resuming. Fading, repairs and restart never manufacture new forced exits |
| T04-13 | During reset reuse an old summary, defer after partial settlement, complete with unrelated pending segments or disable then reenable maintenance | Only fresh coverage settles matching ranges. Window swap adds no forced count. Deferral preserves independent successes. Disabling never implies success | Verify generation, reset reason, pending flag and boot count independently. Process backlog after reactivation |

## T11 · Work at WP06 → WP11 → M4 · N09 N17 N19 N21 N23

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T11-01 | Discussion, registration, acceptance, duplicate confirmation and unapproved draft separately | Background creates no obligation. Registration grants no dispatch. One acceptance per published promise | Drop derived segments and reopen. Locate protected work and remaining criteria from durable basis |
| T11-02 | Self-report, task success, partial delivery, missing report, unknown effect or all met | Only full satisfaction closes a promise including reporting | Complete proof. Replay adds nothing. Late snapshot cannot revive |
| T11-03 | Unauthorized cancellation, explicit Master release, stale reopen or fresh reopen | Only legal transitions. Release cannot stop tasks or clear unknowns | Inspect prior terminal, reopening revision and surviving quarantine |
| T11-04 | Cross thresholds for ordinary and protected work. Vary actual citation, injection, scans and restart | Count actual use once. Protected open items stay at least Minimal | Reactivate on verified relevance. Sweeps never extend lifetime |
| T11-05 | Duplicate ranges, lost relevance, budget reclaim, correction or withdrawal | Deduplicate excerpts. Hide invalid ranges immediately. Keep obligations and constraints | Read with current rights. Check actual assembled ranges and omission counts |
| T11-06 | Both validity endpoints, retroactive correction, prospective change, exclusive conflict or invalid evidence | Recorded time independent of validity. No bypass by prior version | Query both times. Rebuild from accepted decisions without new model judgment |
| T11-07 | Remove admissible policy, explicit source, scope, revision or conflict clearance singly | No automatic acceptance. Reject invalid evidence, otherwise pend or conflict as specified | Inspect decisions and dependents after evidence, review, rejection and compensation |
| T11-08 | Rename, deactivate, reactivate, rebind account or lose credential reference | No identity reuse or task reassignment. No restricted data via history, export or cache | Recheck decision and links, reprobe capability and cover T09-08 and T09-09 |
| T11-09 | Valid grants but summaries, index and World views unavailable together | Originals, Work and unrelated dialogue remain available. Mark semantic gaps | Check first valid publication, reassembly, correct use and outstanding work after recovery |

## T12 · WP04 → M1 → WP14 · N10

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T12-01 | 0, 1, 19, 20, 21 and multiple pages. Insert, remove or revoke between pages | Require stable snapshot and current grants together or resync | Verify total, membership, order, page and set digests. UI limits do not truncate export |
| T12-02 | Omitted, repeated, reordered, empty or digest-mismatched page | No incomplete proof certified. Business outcome remains intact | Refetch gaps or entire set. Verify boundary and permitted scope |
| T12-03 | Usage across first, middle and terminal frames with absent, zero, conflicting or unsupported fields | Missing fields preserve values. No cumulative double count or unknown as zero | Replay protocol frames. Check input, cache split, output, version and supplemental provenance |
| T12-04 | Missing model identity, changed revision, interruption, rerun or scoring failure | Keep denominators and first failures separate. No merging or resend for accounting | Report executed, observed, judgeable, passed and unknown separately |

## T13 · WP10 → WP12 → WP13 · N11 N15 N20

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T13-01 | Long unmet condition, repeated reads and diagnostics with growing event stream | Observations never refresh business activity, debit tool allowance or dispatch | Real change advances once. Inspect foreground queue latency |
| T13-02 | Progressing backlog, stalled past deadline, hard failure or probe success without readback | Distinguish lag and degradation. No forced crop during faults. Preserve direct read path | Verify functional probe, real reads and first advancing batch. Deduplicate faults. Full catch-up unnecessary |
| T13-03 | Index batch crash, coverage hole, swap race, old reader or pinned backup | No advance over holes or rollback. Retain pinned generations | Repair by batch key. Single swap per revision. Reclaim after release |
| T13-04 | Continuous background writes, single slot contention, fresh and ready prior turns | Preserve foreground, receipt and background opportunities. No model waits while locked | Check actual completions and oldest waits per batch. Report WAL, CAS growth and latency |
