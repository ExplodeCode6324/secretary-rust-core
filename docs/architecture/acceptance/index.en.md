# WP03 · Acceptance index for implementation issues

[中文](index.zh-CN.md) · [Architecture](../README.en.md) · [Trial](trial.en.md) · [Assertions](../contracts/invariants.en.md) · [Initial fields](../contracts/fields-store.en.md)

**Candidate only. All product scenarios NOT_TESTED.** [WP02][wp2] defines behavior. [WP03][wp3] uses this bilingual set as candidate source, finalizing sequencing, implementation issues and real entry points after architecture approval. WP numbers follow [tracking candidates][queue]. Later issues cite revision, path and ID instead of divergent condition lists. The [fixture profile](../contracts/fixture.en.md) enables detailed observation. Run the [FX cases](fixture.en.md) with each implementation. Keep module test helpers separate.

## Initial delivery

Bring the [trial](trial.en.md) forward to WP06. Use ordinary commands, actual types, SQLite/CAS and the same model call path across WP04–WP06. Small fixtures can provide legal initial state, controlled frames, time and interruption points. No mock scheduler, executor, maintenance subsystem or direct table edits in place of tested transitions. Report protocol replay, live model, real execution and recovery separately.

| Package and ordering | Runnable result and first cases | Remaining checks |
|---|---|---|
| WP04 | [Writes, restart and originals](../contracts/fields-store.en.md) · T01, T06, T12, FX | Protect writes at low space. Check format refusal and request closure. Restore to empty storage at M1, independent takeover at WP15 and interruptions at first real upgrade |
| WP05 ← WP04 | [Live calls and recovery](../contracts/fields-runtime.en.md) · T02, T05, T12, A3 | Save a real online reply. Inspect encoded prefixes, tool groups and trusted placement. Renew unsent expiry. Separate replays |
| WP06 ← WP05 | [Minimal Main](../contracts/fields-main.en.md), native loop, settings, window, Work and notices · M1-01 through M1-03, T02, T03, T05, T06, T07, T11, T14, A3 | Require long-history prefixes, shared residency, per-input resolution, single acceptance and drafts. Full M1, delegation and semantic gains remain unproven |
| WP07 ← WP06 | Complete T01, T02, T03, T05, T06, T12, WAL cases in T13 and A3, client and minimal bridge | M1 checks switching, concurrent slow reads, diagnostics, no semantic dependencies and offline restore. Keep Log baseline. Repeat mutable paging as Work and Task become available |
| WP08 ← WP07 | Immediate tasks and scope · T07, T08, T09, A1, A2, A4 | Native authorization, controls, waits and reconciliation |
| WP09 ← WP08 | External delegation · T07–T09, A1, A2, A4 | M2 uses an actual external Agent for capabilities, questions, delivery and contact loss |
| WP10 needs WP08, delivered after WP09 | Scheduling and wakes · T07, T10, T13, T14, A1, A2 | M3 actual restarts, missed triggers and single-slot contention |
| WP11 needs WP04, WP07 | Entities and facts · T09, T11, A1, A2 | Device paths also require WP09. Deliver after WP10 |
| WP12 needs WP07, WP08, WP11 and WP10 for attention triggers | Maintenance, alignment and reset · T03, T04, T11, T13, A3, A4 | M4 validates real semantic failures, recovery and same-revision ablation |
| WP13 → WP14 → WP15 | Combined faults, formal comparison and activation drill · XG-01 through XG-04 | Reuse valid same-revision evidence and rerun affected cases |

## From scenarios to individual conditions

1. Each row is a case family. Each implementation issue lists affected predicates, transitions, owner, entry point, ID, parameters, expected outcome, test name and evidence location. Instantiate each value and each listed fault separately. Append stable IDs without reuse.
2. Start with a legal baseline. Flip one conjunct false at a time. For disjunction start all false and enable each term alone. For mixed predicates show a pair where only that condition changes the outcome. Distinguish missing, invalid, expired, withdrawn, unknown and negative. Document unreachable pairs and closest legal combinations for coupled conditions.
3. Check below, at and between bounds, at and above the upper bound, plus zero and overflow. Exercise allowed and each disallowed predecessor, terminal replay and recovery per edge. Race commands in both commit orders and at the same expected revision.
4. Restart every durable write before commit, after commit before acknowledgment and after receipt. Vary same-key replay with identical or different payload, new-key equivalent intent and unauthorized replay. Also interrupt between external effect and receipt. Check state, events, evidence, holds, visible response and forbidden sends. Missing observation is not zero.
5. Each negative proves protection, independent progress and actual recovery. For permanent terminal states prove no reopening and success of new legal work. Cross grant changes with late arrivals, restart with success, revision changes with partial results, withdrawal with paging, and unknown effects with fresh keys. Single-condition coverage does not imply exhaustive combinations.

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
| XG-02 | WP14 toggle semantics on one revision. Compare different tools separately end to end | Control model, order, window, base tools, grants, Work and source visibility. Separate any changed control | Report coverage, common judgeable cases, errors and cost per [measurement](../contracts/measurement.en.md), retaining gaps |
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
