# Execution, control and time

[Case rules](index.en.md) · [中文](operations.zh-CN.md) · [Dispatch](dispatch.en.md) · [Feedback](continuation.en.md)

## T07 · WP06 local → WP08 → M2 → M3 · N06 N13 N18 N24

Test notices locally first. Once tasks are connected use observable writes in an isolated directory with an independent control target. Validate external sends only on an authorized test channel with receipt evidence. The [dispatch suite](dispatch.en.md) covers corrections, allowances and partial fulfillment.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T07-01 | Interrupt before intent, after permit commit, after effect and after persisted evidence | Expect no permit, reconciliation, reconciliation and reuse. Exit cannot prove success | Compare before and after state, attempts, external records and receipts. No redispatch of success |
| T07-02 | No effect yet but late effect possible, late effect excluded or partially applied | Hold, retry after revalidation or assess remainder only | Trace late proof by original key. List proven and unknown per target |
| T07-03 | Known effect with running process, stopped with unknown effect, both unknown | Retain holds while risk remains. PID reuse proves no identity | Verify native identity and effects. Release only safe targets |
| T07-04 | Intersecting roots, aliased targets, shared desktop or reversed acquisition order | Block conflicts, reject cycles, no partial new holds | After release verify independent progress and recovered holds |
| T07-05 | On permanent loss omit Master identity, inquiry history, risk confirmation or current revision singly | Reject discontinuation. Even complete proof transfers risk to durable quarantine | After restart allow closure but block new keys. Release after conclusive late evidence |
| T07-06 | Change grants and trigger independent plan during unknown effect | No permit from stale grants. Hold affected target only | Resume under current grants and proof. Count independent occurrences and effects |

## T08 · WP08 → M2 · N07 N17

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T08-01 | Query one task before, during and after two runs | Keep distinct run identities, streams and evidence | Reopen. Match order, scope and count via Main and catalog |
| T08-02 | Offline, uninstall or replace with same name after completion | History survives registry changes without reassignment | Read originals and outcomes offline with original instance |
| T08-03 | Historical snapshot missing a page, restricted rights or withdrawn source | No snapshot mixing or restricted disclosure | Repair missing data and reopen allowed snapshot. Honor withdrawal |

## T09 · WP08 → WP09 / M2 → WP11 · N07 N13 N16 N23 N24

Start with native tools. Connect one actual external executor at M2. WP11 adds device paths with entity relations. Mark unverifiable capabilities individually.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T09-01 | Vary strong control, explicit selection, exact registered category, no mapping or unverifiable World | Native for strong control. Clarify conflicts. Else explicit, mapped, native in order. No unverified cached route | Recheck versions after repair. Selection preserves approval mode |
| T09-02 | Check each role tool list, vary origin and scope under default and strict | Deny out-of-scope. No Main file or external send, Task cross-domain read or maintenance tools | Success after scoped approval. Check consumption per call and page |
| T09-03 | Same completion summary for answer, file write and sending | Adequate text can satisfy answers. Absent target proof leaves writes and sends unknown | Add actual type-specific proof without requiring unavailable internals |
| T09-04 | Start refused, accepted, unconfirmed, disconnected or late same-session result | Refusal needs nondelivery proof. Acceptance is incomplete. No replica after loss | Reconcile native session or obtain manual proof and settle per item |
| T09-05 | For steer, reply, pause, resume and cancel vary supported, unsupported, unknown and lost receipt | Separate acceptance, delivery and actual adoption. No false success | Recover original control path or offer manual path. Check state and repeated command |
| T09-06 | Guidance or cancellation before, after or racing completion | Commit order governs new permits. Check prior dispatches | Inspect cancellation, applied and partial reports with remaining conditions |
| T09-07 | Crash after question or partial result. Native question lacks stable identity | Run all A4 cases. No identity inference from text | Verify client relay, original execution resumption and remaining delivery |
| T09-08 | Ambiguous Chen alias, unfinished paging, account rebind, missing capability or probe timeout | Require unique relation and live capability. Distinguish unsupported from unknown | Verify authorized device, instance, login, recipient and receipt path before delegating |
| T09-09 | Reconnect, expired approval, wrong target, identical prior text or manual verification pending | No stale authority or receipt substitution. No secrets in payloads or logs | Revalidate after test-device verification. Record sent, delivered, read and reported independently |

## T10 · WP10 / M3 · N08 N24

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T10-01 | Before, at and after activation, revision, due time and cutoff | Compare first and next occurrence with [schedule](../modules/scheduler.en.md) boundaries | Check frozen zone rules and UTC list without invented restart triggers |
| T10-02 | Leap day, clock jump or rollback, repeated or skipped local time, rule mismatch | Use unique UTC instants. Pause unexplained timing | Restore rules and inspect skips and missed decisions. No duplicate instant |
| T10-03 | Condition met, unmet, expired, unknown or changed after observation | Only current positive permits dispatch. Stable checks do not mutate business revisions | Real change advances one occurrence |
| T10-04 | Duplicate external event, concurrent ticks, crashes around enqueue and before dispatch | One execution identity per occurrence. Enqueue proves no effect | Restore by original key. Check occurrence, attempt and target |
| T10-05 | Overlap, missed tick, manual pause, cancellation, revision or stale catch-up decision | Check current revision in each case. No unauthorized replay | Skip and catch up separately. Deduplicate decisions without affecting unrelated plans |

## T14 · WP06 local → M3 · N08 N16

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T14-01 | Interrupt after notice commit. Same source and purpose with new key | No duplicate publication. Distinct authorized purposes remain independent | Reopen and check unique notice, presentation and explicit read |
| T14-02 | Two clients repeat sync, presentation and read. Unauthorized acknowledgment | Sync cannot prove presentation or read. Reject invalid acknowledgments | Check first presentation per client, first valid read and withdrawal filtering |
| T14-03 | Timer races cancellation, duplicate TIMER or forged Master role | Unique trigger or cancellation by commit order. Preserve actual source | Reopen with original identity. Verify no expanded rights |
| T14-04 | Environment, feedback and timer inputs seek fresh effects or follow prior authorized plans | Reject fresh unauthorized effects. Existing plans stay scoped | Check external and local evidence separately. Resume permitted work only |
