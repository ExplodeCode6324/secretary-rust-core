# Execution, control and time

[Case rules](index.en.md) · [中文](operations.zh-CN.md) · [Dispatch](dispatch.en.md) · [Feedback](continuation.en.md)

Check local actions, reads and reachable controls in [WP06](decisions/WP06-C.en.md) first. Integrate according to the [schedule](routes.md) and [issue inventories](index.en.md). All NOT_TESTED.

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
| T07-07 | Claim under strict or default. Switch both ways before dispatch. Switch again around replan and restart | Any strict original binding, successor binding or current grant requires individual approval for writes. Pure reads always require access checks only | Verify zero invalidated and exactly one valid consumption. Compare independent new turn and replanned old turn |
| T07-08 | Follow [A3-18](continuation.en.md) for first commitments. Test answers citing accepted tools, unbacked claims, replay and alteration. Crash around acceptance and publication | Only conscious_update via Work.accept creates first acceptance. Consume strict approval atomically. Reuse prior receipts. Answers cannot create or consume approval | Inspect unique Work, approval, draft and visible answer. Preserve prior commitments and independent inputs on denial. No rekeying |
| T07-09 | Revise a newly created file within a run. Retain predecessor hold, replace at same path, conflict by alias or keep original root hold only | Reject the first three. Root hold alone permits eligible successors. Recheck target, grants and preimage each step | Check safe release and fresh hold. Restart and verify the chain per [A2-32](dispatch.en.md) |

## T08 · WP08 → M2 · N07 N17

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T08-01 | Query one task before, during and after two runs | Keep distinct run identities, streams and evidence | Reopen. Match order, scope and count via Main and catalog |
| T08-02 | Offline, uninstall or replace with same name after completion | History survives registry changes without reassignment | Read originals and outcomes offline with original instance |
| T08-03 | Historical snapshot missing a page, restricted rights or withdrawn source | No snapshot mixing or restricted disclosure | Repair missing data and reopen allowed snapshot. Honor withdrawal |

## T09 · WP06 → WP08 → WP09 / M2 → WP11 → WP15 · N07 N13 N16 N23 N24

Start with native tools. Connect one actual external executor at M2. WP11 adds device paths with entity relations. Mark unverifiable capabilities individually.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T09-01 | Vary strong control, explicit selection, exact registered category, no mapping or unverifiable World | Native for strong control. Clarify conflicts. Else explicit, mapped, native in order. No unverified cached route | Recheck versions after repair. Selection preserves approval mode |
| T09-02 | Check tools, sources and scope per role under default and strict. Request first, last and repeated log and file pages, probes, writes, delegation and controls | Both deny excess access. No Main file or send, Task cross-domain read or maintenance tools. Authorized pure reads need no individual approvals. Other native tools follow mode | Check each page’s grants and zero approvals. Individually approve and deny strict writes and count consumptions. Allow same scope directly under default |
| T09-03 | Same completion summary for answer, file write and sending | Adequate text can satisfy answers. Absent target proof leaves writes and sends unknown | Add actual type-specific proof without requiring unavailable internals |
| T09-04 | Start refused, accepted, unconfirmed, disconnected or late same-session result | Refusal needs nondelivery proof. Acceptance is incomplete. No replica after loss | Reconcile native session or obtain manual proof and settle per item |
| T09-05 | For steer, reply, pause, resume and cancel vary supported, unsupported, unknown and lost receipt | Separate acceptance, delivery and actual adoption. No false success | Recover original control path or offer manual path. Check state and repeated command |
| T09-06 | Guidance or cancellation before, after or racing completion | Commit order governs new permits. Check prior dispatches | Inspect cancellation, applied and partial reports with remaining conditions |
| T09-07 | Crash after question or partial result. Native question lacks stable identity | Run all A4 cases. No identity inference from text | Verify client relay, original execution resumption and remaining delivery |
| T09-08 | Ambiguous Chen alias, unfinished paging, account rebind, missing capability or probe timeout. Rerun task_query under strict and interrupt the network | Require unique relation and live capability. No pure-read approval or quarantine. Keep only still-valid proven parts on timeout and mark gaps unknown | Verify authorized device, instance, login, recipient and receipt path before mode-specific delegation. Check probe and delegation authority separately |
| T09-09 | Reconnect, expired approval, wrong target, identical prior text or manual verification pending | No stale authority or receipt substitution. No secrets in payloads or logs | Revalidate after test-device verification. Record sent, delivered, read and reported independently |
| T09-10 | In both modes crash file_read, file_list and live task_query probes before registration, after commit before I/O, after I/O before receipt and after receipt before pairing | No read before commit. Revalidate original bindings before bounded retry of registered reads lacking results. After settlement repair pairing only. Probes are historical on restart | Compare physical reads and attempts, unique result, zero approvals and zero dispatch permits. No unknown effect or quarantine on restart. Independent work continues |
| T09-11 | Revoke, withdraw, switch roots, replace files or switch device sessions before first read, between pages, during wait, after commit before return and before reuse | Never start unauthorized reads or release invalidated results. Old pages, paths, caches and late results cannot cross scope or claim currency | Check permitted refusal evidence and absence of leaks. Query newly authorized targets separately. Existing holds and fences stay intact |
| T09-12 | Before, at and after read deadline, exhausted attempts, concurrent retries, superseded late reply and turn.end racing an open probe | Require current attempt within time and count limits. End first cancels, settlement first reuses. Neither blocks otherwise permitted closure | Verify attempt sequence and terminal reasons. Restart preserves limits. A separate unresolved write still requires reconciliation |
| T09-13 | Probes changing focus or marking read, mixed reads and writes, programs posing as reads, pipes or uncertain capabilities versus proven pure reads | Reject all potential effects at read interfaces. Withhold unproven probes. Exempt only proven pure reads | Verify unchanged target. Authorized effects use separate write or launch paths. Require per-operation approval under strict and verify isolation |
| T09-14 | In separate native and external runs submit one artifact after several edits. Remove required isolation, precondition enforcement, revision proof or stop evidence individually | One artifact opportunity per trial. Withhold handoff for missing capability. Reconcile later proof gaps. Never fabricate external tool steps | Check identical final criteria and actual evidence per run. Resolve the original run with new proof without repeating through another Agent |
| T09-15 | On deployment cold-start the chosen backend headlessly with missing, unresolvable, locked or invalid credentials. Separately lose an outbound receipt | Pause dependent calls and sends. Authorized history and diagnostics still work. No retry of unknown effects or keys in diagnostics | Recheck grants, account, target and attempts after recovery. Each binding change must block. Continue only eligible proven unsent work |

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
