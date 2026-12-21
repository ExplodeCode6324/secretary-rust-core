# Faults, clients and observable guarantees

[Architecture](README.en.md) · [中文](acceptance.zh-CN.md) · [Audit](../audit/README.en.md) · [Scenarios T01–T14][wp3]

## What pauses on failure

Supervisor consumes time-bounded probes, progress and real failures on a separate control path. It publishes `(state, epoch, observed_at, valid_until, reason, affected, next_probe)` per component and scope. Serialize transitions and Context eviction commits by epoch in the same process. Restart changes the process generation. Health determines usable capabilities and cannot alter outcomes, quotas or capacity.

- Only explicit configuration produces Disabled. Enabling, startup or snapshot expiry gives Unknown. A passing initial probe with no unresolved fault permits Healthy. Hard errors, exhausted retries or no progress within the configured deadline give Degraded. Show isolated correctable errors and advancing lag separately.
- Persist fault markers with causes when possible. After restart repeat recovery checks if clearance is unproven. Passing a post-repair probe enters Recovering. Return to Healthy after checking the damaged function and advancing at least one batch if backlogged. Relapse yields Degraded. Forced eviction requires the [memory chapter](memory.en.md) health conditions.
- Group diagnostics by component, subject, error class and epoch. Keep first failure, latest time, count and later causes. Show impact, fallback, next action and recovery. Emit sanitized storage errors to stderr and independent process status with timeouts even if both database and semantic services hang. Label process-only evidence when persistence fails.

| Fault and basis | Pause and remaining work | Recovery owner and evidence |
|---|---|---|
| Lost writes or unclear commit A01 | Stop acceptance, confirmation and new dispatch. Existing effects may continue. Preserve verified reads and process status | Store restores exclusivity, verifies database and originals and looks up receipts. Action reconciles dispatched work individually |
| Original or readback failure A06 B04 | No forced eviction or removal of affected sources. Other groups remain eligible for safe eviction. Pause dependent requests | Log restores from backup and checks access, digest and real pages for the affected ID |
| Model, network or configuration B01 B02a B02b B09 B11 | Pause the step. Distinguish quota, rejection, uncertain send and incompatibility. Keep other turns and manual controls | Call reuses success or retries within bounds after proof of nonacceptance. Verify or explicitly abandon uncertainty, preserving unknown cost. Settings repairs version issues |
| World, board or maintenance B05 B05a | Use only verifiable versions. Omit invalid views and disable forced eviction on failure. Main uses Log, Ledger and domains | Owners rebuild decisions into current state or fill gaps and recheck versions and sources before publication |
| Index failure A04 A06 | Suspend indexed recall and forced eviction. Keep direct reads, conversation and safe eviction | Index catches up idempotently from committed watermark or switches to verified generation |
| Unknown effect B06 | Block duplicates, conflicting writes and dependent settlement. Allow queries, unrelated timers and Main | Action checks before and after state, trusted receipts or evidence in the same session for none, partial or full effect |
| Unknown process A07 B08 | Keep leases even with known effects. Allow observation and control | Action verifies liveness or stop by launch identity. Execution reconciles the session. Release after all related risks clear |

**N13 · Scope / Execution (A03, B06, B08, extending T07, T09).** On permanent contact loss list verification history, unresolved targets and holds through the administrative interface. Reject stale or unauthorized discontinuation. Restart after Master confirms Discontinued. Check that task closure is possible, original effect remains unknown, resending with a different key fails and work on an independent root completes. After late proof clears risk verify Scope lifts the fence without repeating the original action. See [runtime](runtime.en.md).

## Minimum client contract

The local process serves authenticated, versioned requests and an event stream. Version one uses length-prefixed UTF-8 JSON over a restricted local socket. TUI, automation and benchmark share application entry points. If the socket fails the launcher still reads stderr, exit cause and version. The domain owner grants administrative rights and separate read-only observer rights. No public listener.

| Entry | Request and visible result |
|---|---|
| Lifecycle | Launch with isolated domain and settings. status returns version, domain, restore epoch, ready capabilities and faults. stop quiesces work and returns outstanding items. Check status after restart |
| command / receipt | Protocol version, domain, command_id, intent, target and applicable expected_rev. Return acceptance, ID, revision, tx_seq or explicit rejection. Query timeouts by original key. Unacknowledged input remains a local draft |
| snapshot / sync | Consistent snapshot and transaction watermark. Resume by domain, restore epoch, principal, grant filter and watermark. Apply whole transactions and ignore duplicates. Invalidate and resnapshot oversized transactions. Clear affected caches and resync on gaps, forks or changed access |
| log.list / log.read / evidence.list | Follow [history paging](storage.en.md). Pin evidence revision and membership, include count, range, page digest, full set digest and end marker. Distinguish projection omissions, gaps, withdrawals and unknowns. Do not certify incomplete proof. Display bounds never cap evidence |
| diagnose | Trace health, capacity, outcome, pending actions, native continuation, attempts and first cause by correlation ID. Reads never trigger maintenance, refresh business activity or disclose secrets |

Preserve continuous Main conversation, streaming previews, original pages, settings, instructions, per-object continuation, verification and approval. Keep TUI input, history and nonmodal fault bar visible. Distinguish queued, claimed, preview, published and unresolved. Add delegation, catalog, evidence, replies, steering and cancellation with tasks, then wakes, missed occurrences and notifications with scheduling and provenance, corrections and retractions with semantic features. Show why capabilities are disabled. Replace session-wide resume with object-specific continuation. Defer images, outbound push, research tools and full graphical clients. No promise of old command spelling, wire compatibility or migration.

## Stronger guarantees and acceptance assertions

IDs are for [WP03][wp3]. Each row names the basis, protection observable under fault and actual progress required after recovery. All are specifications awaiting verification.

| ID · Owner · Basis | Protection assertion | Proof of continued work |
|---|---|---|
| N01 Store / Log · A01 T01 | Power cuts across CAS publication, commit and receipt leave no dangling acceptance or duplicate command | Reopen to one result by key and export by source offline after repair |
| N02 Call / Settings · A05 B02a T02 | Crash after saved success and switch. No resend or stale grant | Reuse old reply and execute once under current rights. New turn uses new version. Failed application keeps prior version |
| N03 Context · A06 B04 X02 T03 | After two real evictions hang semantic services. Keep safe eviction and block forced steps even on mixed paths | On cold restart the model enumerates and pages both originals without search. Match to actual later requests. Restore forced eligibility only with health |
| N04 Maintenance · B05 B05a T04 | Invalid IDs, quotations or structure leave view intact. Bound retries, keep tuning and chat | Fill only gaps and publish once. Separate publication, request adoption and answer time |
| N05 Context / Provider · P02 T05 T06 | Huge inputs and tool results preserve protocol without unchanged loops | After resizing or segmentation match sent body to estimate input and resume pages without gaps after restart |
| N06 Action · A03 B06 T07 | Lose receipt after write. Fence unknown effects without resend and verify successive overwrites per revision | Unrelated due task advances. Release after effect and process checks and handle remaining scope |
| N07 Execution · A07 B07 B08 T08 T09 | Acceptance, pending approval and lost contact never imply completion. Unsupported control cannot succeed | Settle against objective after native or manual evidence. Find full history from Main after uninstall |
| N08 Schedule / Main · A01 A03 T10 T14 | Duplicate triggers and restart cause no duplicate effective dispatch. TIMER lacks Master rights | Advance after missed-trigger decision and observe acceptance, display and read separately |
| N09 Ledger / World · A04 X03 X05 T11 | Commitments survive board loss. Stale snapshots cannot revive superseded facts or closed tasks | After rebuild read corrected fact by effective time, settle obligation on evidence and publish report |
| N10 Call / Log · B03 B05b T12 | Concurrent changes across 19, 20 and 21 items cannot mix versions. Missing interim usage preserves final values | Fetch complete revision or explicitly resync. Version late statistics without resend |
| N11 Supervisor / Index · P04 P05 T13 | Backlog cannot starve Main. Stable polling creates no business events | Observe waits and resources. Resume contiguous progress without duplicate commits |
| N12 Main / Call · B01 B02b B11 P03 | With quota 20 yield at 21. Separately test uncertain sends. Neither loses claim | Answer unrelated inputs. Resume original step with renewed quota. Investigate unknown requests first. Separate first fault from later refusals |

## Measurement boundary

Core links raw evidence by input, role, turn, call, attempt, tool and execution. Record requested and returned identity, stable prefix length, budget and estimate, sent digest, first frame and completion times, waits and local time, call and retry counts, tool round trips, stop reason and available input, output, cache, reasoning and cost. Distinguish observed values including zero, absent, unsupported, conflicting and unresolved. Keep hidden external bytes and precise steering adoption unknown. Exclude originals, paths and credentials from public telemetry.

[Independent benchmark][bench] observes normal inputs and read-only evidence. It owns isolation proof, frozen datasets and candidates, run and judge identities, grading and denominators. Separate ingestion, answers, Task, maintenance, executor and judge. Count completion, observability, valid evidence, adjudicability and scores separately. Gaps affect only dependent judgments. Separate host refusals, transport, parsing and judge issues from B09, B10, X01 and X04. Following P01–P05 report service waits, cost, cold start, CPU, RSS, commit tail latency, checkpoints and incremental bytes. For semantic benefit fix Rust revision, model, budget, tools, permissions, input order and direct read paths. Toggle only semantic capabilities. Report shared adjudicable cases, missing observations and counterexamples. Seal different candidates and later LongMemEval results separately.

[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[bench]: https://github.com/ExplodeCode6324/secretary-benchmark
