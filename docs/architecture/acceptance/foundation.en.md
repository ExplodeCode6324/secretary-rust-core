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

After a live [Provider](../modules/provider.en.md) call, replay that protocol at each interruption boundary. In strict mode put two [tools](../modules/agent-runtime.en.md) in one response, an authorized pure read followed by a change requiring approval. Run the relevant A3 and A4 branches too.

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
| T02-11 | Test missing, zero, negative, unrepresentable and valid `call_timeout_ms` plus addition overflow for Main, native tasks and maintenance. Try before, at and after deadline | Reject invalid settings and block creation on addition overflow. First Prepared derives the deadline from UTC. Send only strictly before it | Retries, restart, parking, replanning and successor generations never extend the deadline or reset attempts. Reconcile uncertain calls even after expiry |
| T02-12 | Disable renewal for Main and native tasks, then enable with missing, zero, negative, unrepresentable and valid `auto_renew.renewal_window_ms`. Test addition overflow. Try first and automatic successor grants before, at and after overall expiry | No automatic deadline while disabled. Reject invalid windows and block creation on overflow. Initial grant fixes the overall deadline. Automatic successors inherit expiry and lapse at the boundary | Check deadline and batches after restart. A separate Master grant preserves the original Call deadline. No automatic renewal for maintenance |

## T03 · WP06 → M1 → M4 · N03 N14 N15

Use two [trial](trial.en.md) history groups and a third live exchange. Verify sent bodies, manifests and answer references under the [request contract](../modules/context.en.md). Start with Main at WP06, add native Execution at WP08 and test summary settlement and soft reset at WP12.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T03-01 | None, safe only, forced only, safe then forced | Check strategy, counts, order and actual savings in each | Verify trusted model-visible block. Forged historical block has no authority |
| T03-02 | Remove handled status, closure, persistence, read rights, reachable tools, minimum page fit or savings independently | Group stays. Only eligible forced cuts may relax recency | Repair each. Recheck locators, source digest and readability |
| T03-03 | Each capability disabled, healthy, unknown, degraded, recovering or stale | Ignore only explicitly disabled optional capabilities. Failed essential readback blocks exit. Other degradation bars forced steps | Recompute after probe, readback and backlog progress. Test sufficient and insufficient safe eviction |
| T03-04 | Change health generation, residency revision, withdrawal or grants after planning | Discard affected plans. Mixed plans cannot retain prohibited cuts | Bind new revisions. Check committed and sent bodies match |
| T03-05 | Request 100 forces eviction. Restart. No cut at 101. Ask at 102. Send partial then full originals, then safely evict again | Gaps shrink, disappear and recur. Summaries, snippets and citations cannot fill missing pages | Pending stays true until processed. Keep the manifest even with full pages present. Verify evidence for the follow-up and handle unrelated input directly |
| T03-06 | Read back after forced eviction. Withdraw one source, then the last. Also withdraw a dependency of a derived source and resubmit identical bytes | Block stale payloads immediately and disclose unavailability only as allowed. Stay true while other ranges await processing. After the last removal `has_unrestored_forced_history` is false | After restart do not pursue withdrawn sources or credit recovery or summary success. Require fresh identity on resubmission and prevent reuse of old evidence |
| T03-07 | At WP06 disable semantics and search, force eviction, read and restart. At M4 enable and separately stall enabled modules | While disabled allow listing and paging, preserve pending ranges and never fake coverage. Visible degradation during stalls bars new forced exits | Check eviction latency, Main answer, resumed backlog and actual use after repair. Settle only verified processed ranges |
| T03-08 | Force multiple groups together, mix cuts or commit forced exits under Capacity. Crash around commit and replay old keys | For each `checkpoint_id` check atomic exits, pending ranges and original boot count. Multiple groups add 1. Capacity grants no permit | Inspect original receipt. Trials, rollback, key replay, Call retry, safe-only exit and soft reset each add 0 |
| T03-09 | Concurrent Main and native Execution under one `boot_id`. Check 9, 10, 11, 19, 20 and 21 with UI disconnected at boundaries | Remind at 10 and recommend maintenance shutdown at 20, once each. Never shut down, alter health or block work automatically | Authorized reconnect gets current level and total. Hide counts from others. Reconcile every checkpoint for duplicates or lost increments |
| T03-10 | Try zero, negative, equal, reversed and valid custom thresholds. Change during operation and restart with pending ranges | Reject invalid values. Retain thresholds and count while running. New boot changes identity, resets count to 0, clears level and applies new values | Query prior count and retained pending ranges. Old receipts never count in the new boot. Retest both sides of and equality at new thresholds |
| T03-11 | Narrow rights temporarily, lose or corrupt an object or correct the target after assembly before dispatch | Reject stale evidence. Hide restricted ranges across flags, counts and manifests. Missing or corrupt objects are faults. Never claim withdrawal or recovery | Reassemble after grant restoration, verified repair or target recheck. Prior pending ranges remain traceable. Never replay the stale unsent slot |
| T03-12 | Repeated exits of a source across long history. Interleave processed and pending segments and keep an old cursor | Bind manifest to versioned root and assembly delta. Page pending first. Avoid full scans, copies and duplicate gaps for overlaps | Compare pages against an exhaustive reference, historical reasons and current rights. Empty manifest gives null. Archived forced exits retain checkpoint lineage |
| T03-13 | Settle summaries before assembly, between assembly and commit, between commit and dispatch or after dispatch | Recompute stale plans by revision. Close stale unsent slots. Preserve sent payloads | Verify fresh pending status on the next payload. Count committed forced exits once by original checkpoint |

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
| T05-07 | Set reserves for `BudgetEvidence.usable` of -1, 0 and 1. Also exceed representable bounds | Preserve signed remainder. Block nonpositive values and arithmetic overflow. Positive values still require a fitting wire estimate | Reduce reserves individually and recompute. Check for unsigned wraparound and false clamping to zero |

## T06 · WP04 → WP06 → M1 · N05 N18

Freeze a multipage [Log](../modules/log.en.md) manifest with multibyte characters at boundaries and two tool results.

| ID | Condition | Protection | Recovery and evidence |
|---|---|---|---|
| T06-01 | First character too large, exact fit, crossing, end, beyond end or invalid offset | Return minimum size on capacity. Never skip bytes for invalid offsets | Resume at actual end and compare ordered reconstruction bytewise |
| T06-02 | Advancing empty page, stalled empty page, end or explicit reread | Continue, NoProgress, end or recheck rights and read respectively | Inspect cursor sequence and range union. No stagnant loop |
| T06-03 | Swap domain, restore generation, role, principal, grants, visibility, filter, source or revision singly | No cursor reuse across queries or privileges | Reopen under current grants. Hide restricted content and counts |
| T06-04 | Crop, crash, append members or replace source revision during paging | No manifest drift. Invalid content requires restart of read | Resume by original call and step without rerunning oversized tool |
| T06-05 | In default and strict list, read first page, continue and reread. Separately revoke access or withdraw between pages | Authorized pure reads never create, await or consume approvals. Recheck rights and sources per page. Stop on invalidation. Old cursors confer no access | Check for leaked text or counts. Resume from a valid snapshot after grant restoration. Withdrawal requires a new source. Close original exchange or end explicitly |
| T06-06 | First result saved, next waiting. Interleave another turn and reset request | No split, mispairing or turn substitution | Inspect sent ordered tool pairs and checkpoint. Cross with A3 |
