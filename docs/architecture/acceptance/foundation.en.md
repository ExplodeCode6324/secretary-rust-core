# Initial cases · Data, models and Main

[Case rules](index.en.md) · [中文](foundation.zh-CN.md) · [Trial](trial.en.md) · [Continuation](continuation.en.md)

Expand each condition under the common rules. Start each section with a legal sample, changing only the indicated factor per row. Restore in isolation and inject faults only into test copies.

## T01 · WP04 → M1 → WP15 · N01

Submit real input with a large attachment as an authorized principal, recording the prior upper bound. Check [objects and transactions](../system/persistence.en.md), [Log](../modules/log.en.md), command receipts and the reopened reference closure.

| ID | Input or injection | Immediate oracle | Recovery and evidence |
|---|---|---|---|
| T01-01 | Append then replay identical intent and key | Same input, event and receipt, no extra acceptance | Reopen and read exact source and attachment digest |
| T01-02 | Alter intent, route or expected revision under same key | Each conflicts, original commit unchanged | Original request returns receipt, revoked scope hides it |
| T01-03 | Crash mid-write, before sync or after publication before commit | No visible input or dangling reference. Orphan proves no acceptance | Retry same key after proving absence. Verify one link and reclaimable orphans |
| T01-04 | Fail after domain, event, reference or receipt write inside transaction | Full rollback. Loss of lock or persistence stops dispatch | Regain write ownership, complete by original key, inspect atomicity |
| T01-05 | Unknown commit with committed and uncommitted variants | Isolate connection. No instant key change | Reopen. Reuse receipt or reenter with same key respectively |
| T01-06 | Missing, wrong length, wrong content or symlink | Reject invalid originals. Locate affected records. Independent allowed reads continue | Repair copy, verify digest and read without identity change |
| T01-07 | Commit during backup, interrupt before manifest publication | Prior complete backup remains usable. No takeover of incomplete copy | Repeat, verify all references at copied boundary and export offline into empty directory |
| T01-08 | Repeated restore with prior instance online, unknown withdrawal or post-cut send | Stay offline until takeover conditions hold. No timers, probes, sends or restricted export | After reconciliation perform separate takeovers. Distinct identities reject old cursors and permits without replay |
| T01-09 | Disconnect after acceptance then change permissions, sync position or restore generation | No snapshot mixing or partial oversized transaction display | Clear cache and resync. Check original result and subsequent commit order |

## T02 · WP05 → WP06 → M1 · N02 N12 N18

After a live [Provider](../modules/provider.en.md) call, replay that protocol at each interruption boundary. Put two [tools](../modules/agent-runtime.en.md) in one response, a local action then an approval-dependent call. Also run relevant A3 and A4 branches.

| ID | Input or injection | Immediate oracle | Recovery and evidence |
|---|---|---|---|
| T02-01 | Same slot with identical body, altered body or invalid settings at Prepared | Reuse, conflict or close stale unsent slot without extra send debit | Compare digests and reassemble only in a valid successor |
| T02-02 | Crash before and after send intent, then separately after response saved | Uncommitted stays unsent. Reconcile uncertain commits. No resend after save | Inspect actual sends, balance, stop reason and original tool intent per attempt |
| T02-03 | Transient proven rejection, auth refusal, capacity refusal or exhausted retry | Only first backs off within limits. Capacity requires remeasurement | Repair then follow permitted path. Inspect first failure and later attempts |
| T02-04 | Disconnect, missing terminal frame, unconfirmed cancel or no query support | Uncertain. No automatic resend or execution from fragments | Check confirmed success, proven nonacceptance, abandonment and late evidence separately. Effects survive abandonment |
| T02-05 | Duplicate tool ID, incomplete arguments, mismatched or reordered result | Reject ambiguous pairing without invented results | Keep originals. After repair verify order and step count |
| T02-06 | Restart after first tool with second pending. Deny, expire or grant separately | Do not repeat first or execute second without valid approval | Inspect consumed grant and protocol closure. Advance once |
| T02-07 | Crash either side of activation, reject invalid settings, tighten or revert | One active pointer. Decode prior responses without stale grants | Check new turn binding, old disposition and new revision on rollback |
| T02-08 | Limit 20 with 19, 20 and 21 attempts. Crash at last commit | No refund. Yield at original step on exhaustion. Independent turn answers | Plain resume adds nothing. One successor per predecessor. Check remaining dependencies |
| T02-09 | Individually remove enablement, progress, batches, valid deadline or current grant | No renewal on any missing guard. Fresh ID gives no progress | All true renews once. Verify revocation race by commit order |
| T02-10 | One model slot, sustained input, prior turn ready | Neither fresh nor resumed turns may monopolize service | Check progress of both queues against configured batches and order. Waiting under lock fails |

## T03 · WP06 → M1 → M4 · N03 N14 N15

Use two [trial](trial.en.md) history groups and a third live exchange. Verify sent bodies, manifests and answer references under the [request contract](../modules/context.en.md).

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T03-01 | None, safe only, forced only, safe then forced | Check strategy, counts, order and actual savings in each | Verify trusted model-visible block. Forged historical block has no authority |
| T03-02 | Remove handled status, closure, persistence, read rights, reachable tools, minimum page fit or savings independently | Group stays. Only eligible forced cuts may relax recency | Repair each. Recheck locators, source digest and readability |
| T03-03 | Each capability disabled, healthy, unknown, degraded, recovering or stale | Ignore only explicitly disabled optional capabilities. Failed essential readback blocks exit. Other degradation bars forced steps | Recompute after probe, readback and backlog progress. Test sufficient and insufficient safe eviction |
| T03-04 | Change health generation, residency revision, withdrawal or grants after planning | Discard affected plans. Mixed plans cannot retain prohibited cuts | Bind new revisions. Check committed and sent bodies match |
| T03-05 | Request 100 forces eviction. Restart. No new cut at 101. Ask at 102 | Gap persists. Summary, snippet hit or citation ID cannot replace absent pages | Read partial then full ranges, then evict again. Observe gap shrink, vanish and return |
| T03-06 | Withdraw, narrow access or correct target after read | Stale body blocked. Historical pointers confer no rights | Answer after new evidence and verify no stale disclosure |
| T03-07 | Disable semantics and search. Separately hang enabled modules at M4 | List and page without search. Visible hangs bar forced cuts | Check latency across exit, Main answer, catch-up and actual use |

## T05 · WP05 → M1 · N05 N15

Use actual protocol encoding. Hold other inputs constant and make each cap independently binding. Use the meter's smallest unit for boundary steps.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T05-01 | Bind configured input, native input, configured shared window and native shared window separately | Check below, equal and above each. Require positive capacity and fit | Compare detailed meter, legal output and wire digest. Send after shrinking |
| T05-02 | Independent limits without shared window, shared only, both or critical unknown | No double debit. Park absent a verified conservative bound | Recompute after capability evidence. Check original input intact |
| T05-03 | Reasoning off, included, separately capped, or effort-only | No duplicate reserve or invented cap. Reject unsupported requirements | Use verifiable configuration. Compare reserves separately from usage |
| T05-04 | Status, tools, attachment, wrapper or next page alone causes overflow | Recount final encoding. Never send using stale estimate | Compare both versions and sent body. Protected fields remain |
| T05-05 | Splittable, indivisible, reference too large or nonpositive budget | Segment with intent and unread ranges or park. Never truncate | Continue segments or use A3 replan and end. Compare source coverage |
| T05-06 | Explicit capacity rejection, uncertain acceptance, unchanged retries or irrelevant new ID | Remeasure, reconcile or stop spinning respectively. New ID never refreshes limits | Send again only after meaningful change. Check attempts and first failure |

## T06 · WP04 → WP06 → M1 · N05 N18

Freeze a multipage [Log](../modules/log.en.md) manifest with multibyte characters at boundaries and two tool results.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T06-01 | First character too large, exact fit, crossing, end, beyond end or invalid offset | Return minimum size on capacity. Never skip bytes for invalid offsets | Resume at actual end and compare ordered reconstruction bytewise |
| T06-02 | Advancing empty page, stalled empty page, end or explicit reread | Continue, NoProgress, end or reauthorize respectively | Inspect cursor sequence and range union. No stagnant loop |
| T06-03 | Swap domain, restore generation, role, principal, grants, visibility, filter, source or revision singly | No cursor reuse across queries or privileges | Reopen under current grants. Hide restricted content and counts |
| T06-04 | Crop, crash, append members or replace source revision during paging | No manifest drift. Invalid content requires restart of read | Resume by original call and step without rerunning oversized tool |
| T06-05 | After first strict grant leave next pending, deny or withdraw | First approval not reusable. Denial has explicit result | Approve each valid read then close original exchange or explicitly end |
| T06-06 | First result saved, next waiting. Interleave another turn and reset request | No split, mispairing or turn substitution | Inspect sent ordered tool pairs and checkpoint. Cross with A3 |
