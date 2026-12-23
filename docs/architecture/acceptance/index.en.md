# WP03 · Acceptance index for implementation issues

[中文](index.zh-CN.md) · [Architecture](../README.en.md) · [Trial](trial.en.md) · [Assertions](../contracts/invariants.en.md) · [Initial fields](../contracts/fields-store.en.md)

**WP04–15 product cases were NOT_TESTED when the schedule was finalized. See [round records](../../fix/README.md) for runs.** Based on [WP02 v7][v7] and [#5][wp3]. WP04 and WP05 issues exist. Publish WP06–15 in table order and track in [#2][queue] without claiming work. See [WP07–15 test assignments and shared rules](decisions/Series.en.md) and [first actual upgrade](decisions/Upgrade.en.md).

**From WP04, all work packages and subtables follow [Risk-based testing](../../../workflows/testing.md).** Check risks identified in [condition pairs](decisions/WP04-conditions.en.md). Separately verify [system paths](system-tests.en.md) through real entries for overall outcomes, availability during faults and recovery. Per-row names in subordinate sheets are template IDs. Select statement tracing and independent flips by risk. No quantitative memory evaluation until full acceptance of the new [black-box infrastructure](black-box.en.md).

1. Start with the [WP04 inventory](decisions/WP04.en.md) and demonstrate durable acknowledgment and reopen first. After A/B of [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12), use the [WP05 call inventory](decisions/WP05.en.md) to check cold restart after save without resending first.
   - After [WP05 #14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14), start [WP06](decisions/WP06.en.md) with the independent loop and accept [three trials](decisions/WP06-D.en.md) separately.
2. Use the [family schedule](routes.md) for current and later stages by ID and [traceability](trace.en.md) for old rules and incidents. [WP02][wp2] governs behavior and [measurement](../contracts/measurement.en.md) governs metrics.
3. Check actual decisions via [runtime observation](../contracts/fixture.en.md). Include [applicable FX cases](fixture.en.md) with each module. Separate module helpers from the external runner.

## Assigning tests in every implementation Issue

**For settled designs, the coordinator should preferably assign test writing to an execution agent independent of the feature implementer.** List implementation and testing as separate tasks with respective owners. Give the test author the same pinned contract, interfaces, decision IDs and known failures. Have them independently write executable cases, expected outcomes, counterexamples and recovery assertions. Work can proceed in parallel. Freeze inputs and expectations first if interfaces are pending. The test executor cannot serve as the independent reviewer for this round.

The implementer supplies production entries and necessary fault hooks. Once interfaces stabilize, the test executor runs against the same candidate, covers additional code branches and delivers test names, source locations, commands, raw evidence and gaps. The coordinator reconciles results against frozen expectations. Preserve the first failure on disagreement, check the contract and never revise expected results merely to match current behavior. Refer semantic changes to Master. If assignments cannot be split, record the actual division and missing independent coverage in the Issue. Follow the separate [advisory and primary reviews](../../../workflows/review.md).

## Delivery order and technical dependencies

Bring the [trial](trial.en.md) forward to WP06. Use ordinary commands, actual types, SQLite/CAS and the same model call path across WP04–WP06. Small fixtures can provide legal initial state, controlled frames, time and interruption points. No mock scheduler, executor, maintenance subsystem or direct table edits in place of tested transitions. Report protocol replay, live model, real execution and recovery separately.

Schedule by observable outcomes until effort estimates have a baseline. Arrows identify required interfaces. Row order gives priority. Follow the [module dependency direction](../system/dependencies.en.md). The [family schedule](routes.md) assigns first and later checks. Each stage demonstrates only connected paths.

**First / follow-up** counts initial and subsequent appearances by family in the schedule. Add five 04+ families starting at WP04 and repeated on integration or change and one upgrade family at the first real upgrade. First appearances sum to 278 + 5 + 1 = 284. Use these counts to find omissions. Estimate time, branches and tests separately.

**Issue priorities.** Start WP06 with the independent native loop, then accept correction readback, yielding an overfull slot and local reminders separately before combining interruptions and contention. Start WP07 with cold retrieval without semantic dependencies. Validate client recovery, offline restore and the minimal B01 bridge independently before signing M1 together. Start WP08 with local task creation and waiting, then actual writes and unknown effects. Carry forward versioned evidence, reusing only portions with unchanged conditions.

| WP | First / follow-up | Required provider → consumer | Demonstration and limits |
|---|---|---|---|
| 04 | 41 / 0 | #5 scope for 04 → Store, Log, diagnostics | [WP04](decisions/WP04.en.md) · First create a domain, append, interrupt after commit, recover the receipt and read by source. Then check corruption, rollback, pagination, formats, low space on shared media and log loss. No client or model claims |
| 05 | 24 / 3 | 04 A/B → Provider, Call | [WP05](decisions/WP05.en.md) · Save a real stream, reuse on restart, inspect actual encoding and explicitly renew only proven unsent expired work. Judge interrupted replay separately. Protocol acceptance needs no tool loop |
| 06 | 80 / 37 | 04, 05 → Runtime, Main, Context, Settings, Work, notices | [WP06](decisions/WP06.en.md) · Run a model and harmless tool independently, then connect the five trial tools through production role interfaces. Main depends on Runtime, which remains independent of Main policy. Report each trial separately. Check paired live prefixes, approvals, independent turns, shared window conflicts and tool recovery. Full M1 remains open |
| 07 · M1 | 4 / 85 | 04, 06 → local client, [B01][b1] | [WP07](decisions/WP07.en.md) · After repeated eviction and cold restart, exclude leakage, observe model paging of two original groups, next request and answer use. Interrupt settings changes, check diagnostics, slow readers and WAL, atomic sync, offline restore of Log/CAS/settings to an empty directory and minimal bridge. No semantic prerequisite, benefit or deployment claim |
| 08 | 79 / 31 | 06, 07 → Scope, Task, Execution, native Adapter | [WP08](decisions/WP08.en.md) · Query immediate delegation, waits and individual results. Check atomic assessment with creation, full source coverage, deduplication across tasks, repeated editing versus one-shot delivery. Use before and after images to verify uncertain occupancy and independent progress. No external protocol claim |
| 09 · M2 | 4 / 63 | 08 → external Adapter, task view | [WP09](decisions/WP09.en.md) · Choose one explicitly designated real agent with isolated root, stable session, verifiable writes, actual wait, reply and continuation. Check progress, disconnect, cancellation, missing capabilities, offline history and target changes. Judge answer-only goals by content and writes by target. Investigate unknown effects without assuming universal exactly-once delivery |
| 10 · M3 | 15 / 7 | Task entry from 08, Main from 06 → Scheduler | [WP10](decisions/WP10.en.md) · Deliver after 09 without an external dependency. Check real restart, misses and overlaps, occurrence, TIMER provenance, independent due work, foreground answers and proactive reporting. Separate effective dispatch, external attempts, effects, display and read receipts |
| 11 | 5 / 6 | 04, 07 → World, [Index](../modules/index.en.md), device integration also needs 09 | [WP11](decisions/WP11.en.md) · Deliver after 10 without accessing private scheduler state. Implement basic index rebuild and authorized log_recall. Verify entities, aliases, bitemporal correction, withdrawal, rebuild, probing and loss of access. Read Log during index failure. Retest headless credentials with the deployed backend |
| 12a | 14 / 16 | 07, 08, 11 → working view and segmented maintenance, scheduled triggers from 10 | [WP12a](decisions/WP12a.en.md) · Verify protected items, summary decay, excerpts, repair of failed segments, real backlog after disabling maintenance and frozen intersections. Check response, commit, subsequent assembly and answering separately. Maintenance grants no eviction right |
| 12b · M4 | 10 / 16 | 12a, 10 → alignment and soft reset | [WP12b](decisions/WP12b.en.md) · Check unlinked rescheduling, incremental and periodic scans, isolated unanswered questions and disputed fulfillment. Exercise before, at and after the configurable four-hour starting point and race new input. Repeat M1–M3 through real semantic failure, catch-up and, only after infrastructure acceptance and authorization, same-revision ablation. No cross-implementation claim |
| 13 | 1 / 11 | 09, 10, 12b → frozen candidate | [WP13](decisions/WP13.en.md) · Combine slot contention, unknown effects and backlog. Release in either order. Check queue progress, resource trends and diagnostics. Reuse valid same-version evidence, rerun affected cases and report risks |
| 14 | 0 / 6 | 13, B01 → [B02][b2] | [WP14](decisions/WP14.en.md) · Formal comparison, common judgeable set and counterexamples, separately frozen legacy control if needed. Keep safety and business acceptance independent |
| 15 | 1 / 5 | 13, 14, Master-approved uses → new domain | [WP15](decisions/WP15.en.md) · Exercise actual start, stop, backup, restore, scoped takeover and return to read-only. Check old-instance isolation, stale cursors, credentials and real usage. Legacy data migration needs separate scope |

The first Issue changing the real format owns T01-11 without a fixed calendar date. Keep WP05 and WP06 separate for the live online result and tool effects. Split 12a from 12b because segment repair delivers a usable view before long-term continuation changes. Prepare 09 and 10 independently after WP08. Facts in 11 can start after M1. Providers freeze shared interfaces first and integrate in the order above without reverse dependencies.

- Review the first WP04 demonstration separately by SHA and receipts. WP05 integration can start after A and B interfaces, reopen, originals and paging pass, alongside C. WP05 acceptance requires C logging and privilege evidence. Check only Log rights at 04. Add approval, ReadAttempt, begin_read and finish_read at 06. Apply T09-10 read cuts to log_read in 06, with the original file and task probes in 08–09. Client rows at 04 cover only Grant, receipts and storage projections. Full client checks belong to 07. For T02-05 at 05 only validate the response protocol, then at 06 add advance, settings activation, quota and segmentation. Review the independent WP06 native loop first. At the five-tool stage T07-01 covers local commits only, A1-33 only authorized reads. Check unknown calls through Call. External permits, occupancy and action.verify begin at 08.
- B01 connects at 07, adding task, trigger and semantic evidence at 09, 10 and 12b respectively. The table gives module dependencies for 12b. M4 integration also needs real M2 from 09 and all those B01 extensions. Run XG-02 same-revision ablation no earlier than M4 and formal comparison no earlier than 14. Both require the quantitative prerequisites. A4-17 checks activity generation at 10 and reset at 12b.

## From scenarios to individual conditions

1. Each row is a case family. Each implementation issue lists affected predicates, transitions, owner, entry point, ID, parameters, expected outcome, test name and evidence location. Distinguish values and specified fault points with individually checkable parameters. Append stable IDs without reuse.
2. Start with a legal baseline. Use these contrasts when isolating individual effects. Flip one conjunct false at a time. For disjunction start all false and enable each term alone. For mixed predicates show a pair where only that condition changes the outcome. Distinguish missing, invalid, expired, withdrawn, unknown and negative. Document unreachable pairs and closest legal combinations for coupled conditions.
3. Check below, at and between bounds, at and above the upper bound, plus zero and overflow. Exercise allowed and each disallowed predecessor, terminal replay and recovery per edge. Race commands in both commit orders and at the same expected revision.
4. Restart every durable write before commit, after commit before acknowledgment and after receipt. Vary same-key replay with identical or different payload, new-key equivalent intent and unauthorized replay. Also interrupt between external effect and receipt. Check state, events, evidence, holds, visible response and forbidden sends. Missing observation is not zero.
5. Each negative proves protection, independent progress and actual recovery. For permanent terminal states prove no reopening and success of new legal work. Cross grant changes with late arrivals, restart with success, revision changes with partial results, withdrawal with paging, and unknown effects with isolated new-key requests. For unknown commits or effects query the original key only. Never resend under a fresh key. Use new keys only for distinct requests in isolated copies to test business uniqueness. Single-condition coverage does not imply exhaustive combinations.

## Cases and basis

| Suite | Responsibility and assertions |
|---|---|
| [FX-01 through FX-34](fixture.en.md) | Module decisions and observation evidence · N01–N24, especially T12 and T13 |
| [T01, T02, T03, T05, T06](foundation.en.md) | Store, Call, Context, Runtime · N01, N02, N03, N05, N12, N14, N15, N18 |
| [T07, T08, T09, T10, T14](operations.en.md) | Task, Action, Scope, Executor, Scheduler · N06, N07, N08, N13, N16, N17, N18, N23, N24 |
| [T04, T11, T12, T13](memory.en.md) | Work, World, Maintenance, Log, Index · N04, N09, N10, N11, N14, N15, N17, N19–N23 |
| [A1, A2](dispatch.en.md) | Acceptance, dispatch and delivery allowance · N06, N18, N21, N24 |
| [A3, A4](continuation.en.md) | Claims, exchanges and feedback · N02, N05, N07, N08, N12, N18, N22 |

Trace [N assertions](../contracts/invariants.en.md) to [WP01](../../audit/README.en.md) or this round's decisions. A1–A4 denote 914f527 audit counterexamples, distinct from WP01 A01–A07. Legacy observations do not constitute new candidate results.

## Combined verification

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| XG-01 | WP13 combine T02 slot contention, T07 pending effect and T13 backlog | No duplicate dispatch, lost input or starvation of runnable paths | Clear in both orders. Inspect each queue and first-failure chain |
| XG-02 | After [quantitative prerequisites](black-box.en.md), WP12b runs same-revision ablation at M4 and WP14 performs formal comparisons. Toggle semantics on one revision. Compare different tools separately end to end | Control model, order, window, base tools, grants, Work and source visibility. Separate any changed control | Report coverage, common judgeable cases, errors and cost per [measurement](../contracts/measurement.en.md), retaining gaps |
| XG-03 | WP05 inspect actual encoding. WP06 compare layouts on fixed long history. WP14 vary history, page size or maintenance input separately | Require stable prefix and trusted semantics together. Assume no hit rate or multiplier | From first trial capture common prefix, native cache data, first byte and tail latency, capacity denial, WAL/CAS deltas and unknowns |
| XG-04 | WP15 simulate unfenced prior instance, unverified grants or effects and repeated takeover command | No concurrent activation or stale dispatch. Repeat command cannot change generation twice | Take over by scope. Check T01-08, prior cursors, pending operations and read-only fallback |

[wp2]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[queue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2

## Test handoff for implementation Issues

Use one row per variant with case_id, variant, predicate, entry, initial, change, crash, protection, recovery, observable, test_name, evidence and result. At each entry test fields for missing required values, omission when optional, both sides of conditional requirements, explicit null, wrong type, bounds, cross-domain keys, stale revisions, unauthorized overrides and unknown enums. Verify unchanged business state on rejection and progress after valid retry. Report total conditions, independently toggled conditions, constrained conditions with reasons and untested conditions per decision. Add cases for new implementation decisions. Citing a group alone is insufficient.

For T05-01 at final [Context](../modules/context.en.md) encoding, fix W=16384, O=2048, R=0 and G=S=512. Hold all other permissions valid and use indivisible input with no removable history. Isolate configured and native bounds in separate runs by relaxing the other one.

| variant | Conditions | Dispatch and recovery |
|---|---|---|
| input | I=14000, U=12976. Test 12975, 12976, 12977 | One send each for the first two. Park with zero sends on the last. Enlarge I, explicitly replan and verify one send on that turn |
| shared | Remove the independent cap, U=13312. Test 13311, 13312, 13313 | One send each for the first two. No send on the last until W increases. Verify final measurement, payload digest, call record and receiver counts in each run |

[b1]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1
[b2]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2
[v7]: https://github.com/ExplodeCode6324/secretary-rust-core/tree/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture
