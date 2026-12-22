# WP10-B · Occurrences, clocks and misses

[中文](WP10-B.zh-CN.md) · [WP10](WP10.en.md) · [CSV](WP10-B.csv) · [Pairs](WP10-B-pairs.csv) · [Routes](../routes.md)

**All NOT_TESTED.** Families / groups / local targets / pair rows / inputs 22 / 34 / 136 / 189 / 274 · 7 evidence · 32 isolate · 77 state · 20 target

Start with b01 one-shot Wake and b02 restart after enqueue. Pin UTC, time zone rules, offsets and the smallest representable tick δ. Set due D and deadline H over two ticks apart. Use legal controlled conditions with production scans, persistent cursors, receipts and queue. Prepare a disjoint plan and independent foreground question. Check actual UTC restart and power loss separately from logical clocks. Native execution suffices. No prerequisites for semantic maintenance, soft reset or external push.

## Reproduction and evidence

1. Prefer an independent test author for settled designs. Create isolated copies of the same legal state using ordinary commands. Freeze domain, authority, clock, revisions, window, protocol, visibility and order. No direct business writes or private bypass. All rows use controlled c and normal. Live runs belong to the WP inventory. Separately verify reachable checks under authorized isolated fixture per [observation](../fixture.en.md). Change profile and name derived tests separately. Normal logs exclude content. Archive originals and effect evidence privately.
2. Counts are local targets / pairs / inputs. Lowercase the first nine CSV columns, replace hyphens with underscores and join by underscores to form test names. Compare the left of ↔ with each right entry. Run + separately. Prepend prefix to variant with an underscore, crossing with every cut. Cuts mark interruptions or observations. Entry labels locate tests without defining new APIs. Add sub-IDs for different legal states or recovery steps. Deduplicate pair_id within this WP. control_predicate names the local test. if_true and if_false denote local outcomes only, without prescribing product error codes.
3. Apply [condition rules](WP04-conditions.en.md) in every group. For target hold other inputs fixed. For isolate find reachable local guards that separate coupled changes. Compare reachable states for state and proof sufficiency alone for evidence. Establish a matching legal control per check. Flip conjunction terms from all true and disjunction terms from all false. Record first refusal, evaluation order, skips, unknowns and errors without reevaluation. Cover match arms, guards, error propagation, timeout and recovery statement by statement. Deduplicate by source position and predicate. Separate independent changes, proven constraints and gaps. Never credit disconnected checks or unreached cuts.
4. Check original command, business identity, target, provenance, revisions, events, rights, approvals, holds, actual sends and receipts, before and after states and user-visible outcome. On local refusal expect no added permit, consumption, reservation or effect. Authorized independent reads and disjoint work proceed. Domain-wide write loss stops dispatch. Missing evidence stays UNKNOWN. After repair query the original key, recheck current authority and all guards and advance only through a legal path. Keep terminal states closed and test independent progress.
5. Extend the replay matrix to each durable mutation. Cross before commit, after commit before receipt and after receipt with identical replay, changed payload on the same key, equivalent fresh key and revoked replay. For a precommit cut prove rollback and exclude commit and pending effects before continuing under current authority and original key. Check paired receipt reuse and changed-payload conflicts only in a control with existing binding. Reach missed commits on separate legal controls. Reuse identical commits only and deny protected receipts on revocation. Fresh keys probe business uniqueness on isolated copies only. Use true event identity for internal transitions without inventing commands. Cut again after effects before receipts. Resolve uncertainty on original attempts only without resend or permit reconstruction. Prove process termination and isolated power loss separately.

Numeric links in headings identify family files and letters refer to contract lines. Use [#13 merge](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture) for all line numbers. Locate current rows by stable ID.

[T task](../../modules/task.en.md) · [E execution](../../modules/execution.en.md) · [M main](../../modules/main.en.md) · [A action](../../modules/action.en.md) · [N notification](../../modules/notification.en.md) · [S scheduler](../../modules/scheduler.en.md) · [R soft-reset](../../modules/soft-reset.en.md) · [D dependencies](../../system/dependencies.en.md)

### b01 · T14-03 · `wake` · [67](../operations.en.md) · S17–19,33–35 M85

`due ↔ early cancelled delivered stale_revision forged_master + cancel_wins fire_wins` · 5 / 5 / 8

Create an authorized Wake. Test due, early, canceled, fired and stale revisions. Race cancellation with firing on one revision in both orders. On restart check unique TIMER origin and single enqueue. Forging a role grants nothing.

### b02 · T10-04 · `enqueue` · [58](../operations.en.md) · S23–35,39–41

`new ↔ same_event same_due cursor_conflict stopped + distinct_source left_first right_first before_enqueue after_enqueue before_dispatch` · 4 / 4 / 11

Deduplicate repeated events by origin and event ID. For identical IDs across sources recheck occurrence identity. Race clocks, interrupt before enqueue, after commit before receipt or before dispatch. On reopen recover missing transactions only. Check cursor, event, execution identity and actual attempts. Enqueue cannot prove effects.

### b03 · T10-01 · `admit` · [55](../operations.en.md) · S49–53

`at_due ↔ before_due at_deadline after_deadline deadline_equal deadline_early + after_due before_deadline no_deadline` · 5 / 5 / 9

For a one-time plan fix due D and deadline H. Register or scan at D−δ, D, D+δ, H−δ, H and H+δ independently. Admit within [D,H). On expiry pause with pending grounds. Also test no deadline. See A2-18 for recurring activation and revision.

### b04 · T10-02 · `calendar` · [56](../operations.en.md) · S23,39,51–53

`valid ↔ nonleap missing repeated mismatch untrusted + leap_day jump rollback` · 5 / 5 / 9

Pin calendar, offset, zone data revision and expected UTC list. Compare leap dates, missing dates, spring gaps and repeated fall times. Skip nonexistent local times and distinguish actual UTC instants. Pause uninterpretable rules. Resume from the persisted cursor across forward and backward jumps.

### b05 · T10-03 · `condition` · [57](../operations.en.md) · S23–25,53

`met ↔ not_met unknown expired changed wrong_scope disabled` × cut `before_enqueue before_release` · 6 / 12 / 14

Check pinned scope, revision and validity outside transactions. Change one at enqueue or final release. Stable observations leave business revision, activity, events and notices unchanged. After proof refresh and within the valid window advance the original occurrence only once.

### b06 · T10-05 · `resolve` · [59](../operations.en.md) · S19,30–35,51–53

`makeup ↔ not_master stale_plan wrong_id already_resolved overlap target_changed scope_lost no_window window_closed + skip` × prefix `missed overlap_resolved` · 9 / 18 / 22

Create overlap or allow an unqueued occurrence to expire. Verify OccurrenceMissed, pending ID and progress on another plan. Separately choose Master skip or make-up in an explicit valid window. Replaying decisions cannot enqueue again. Repair prerequisites and allow only one execution on the original occurrence.

### b07 · T10-05 · `schedule_control` · [59](../operations.en.md) · S19,29–35

`manual ↔ missed invalid_rule ended revision_mismatch + cancel_armed cancel_paused cancel_inflight revise_missed` · 4 / 4 / 9

Request resume from manual pause, missed, invalid rule and ended states. Revision cannot erase misses. Cancel future work without erasing old records or settling pending effects. Resolve later missed occurrences individually.

### b08 · T07-06 · `dispatch` · [16](../operations.en.md) · A65–84 S25,53

`independent ↔ same_target old_authority unknown_scope` · 3 / 3 / 4

Keep one effect unknown and change authority. Trigger a separately proven disjoint plan. Issue no new permit on affected targets. Restore authorization and verify original attempt first. Check independent firing, receipts and target effects.

### b09 · T13-01 · `diagnose` · [59](../memory.en.md) · S18,23–25,39

`changed_to_met ↔ stable_not_met stable_unknown diagnostics polling` · 4 / 4 / 5

Hold NotMet over a long interval, then test Unknown separately. Add frequent reads and diagnostics with unrelated event growth. Attribute events, model allowance, activity generation and foreground delay. Check single progress only on real condition change.

### b10 · T14-02 · `acknowledge` · [66](../operations.en.md) · N16–23 S33–35

`master_read ↔ cache_sync presented unauthorized repeated withdrawn` · 5 / 5 / 6

Sync and present the authorized due notice repeatedly on two clients. Verify one presentation per client, zero automatic reads and the original Master read time after restart. Old cursors cannot disclose withdrawn content.

### b11 · T14-04 · `accept` · [68](../operations.en.md) · M85 S33–35 A68–82

`within_plan ↔ new_effect outside_scope revoked stale_requirement` × prefix `environment feedback timer` · 4 / 12 / 15

Retain actual producers for environment, feedback and TIMER. Inputs grant no fresh authority. Advance existing plans only under their own rights and guards. Verify local publication and external delivery separately. Never replace unknowns with zero.

### b12 · A1-02 · `dispatch` · [19](../dispatch.en.md) · A65–84 M85,102–111 S53

`unrelated ↔ pending no_task_id misclassified superseded` · 4 / 4 / 5

Accept “do not send today” after enqueue before release and restart before interpretation. Block even without task ID or with misclassification. Allow proven unrelated work. A correction invalidates the old plan. Revalidate the new requirement.

### b13 · A1-18 · `dispatch` · [35](../dispatch.en.md) · S24–25,53 A68–82

`still_met ↔ not_met unknown expired rule_disabled proof_changed deadline` · 6 / 6 / 7

Verify Met at due time and change conditions between enqueue and final release. Dispatch only after fresh proof inside the valid window. At cutoff retain enqueue and settle the unsent execution as expired without fabricating a miss.

### b14 · A1-21 · `assess` · [38](../dispatch.en.md) · M99–111 T62–65 S17

`granted ↔ pending denied bad_source commit_failed + default` × prefix `immediate scheduled` · 4 / 8 / 12

Start with an explicit new request lacking task ID. Compare strict pending, denied and granted and separate default. Commit Applied, manifest and binding atomically with immediate creation or schedule registration. No additional manual clearance of first execution. Unrelated plans proceed after denial.

### b15 · A1-22 · `assess` · [39](../dispatch.en.md) · M87–111 A65–84

`exact_query ↔ mixed missing_original extra_clause` · 3 / 3 / 4

With Provider offline accept the exact status question “现在为什么停住了？” before due, then separately append “今天先别发”. Clear only the exact question without a model. Preserve intersecting waits on mixed text. Allow direct scoped adjudication by Master.

### b16 · A2-16 · `enqueue` · [71](../dispatch.en.md) · S23–35,51–53 T62–65

`fresh ↔ duplicate concurrent restart overlap + next_valid_period` · 4 / 4 / 6

Restart after duplicate events, concurrent scans and post-enqueue failure separately. Verify one opportunity per authorized item and one associated execution per occurrence. Give a new opportunity to the next valid cycle after settlement.

### b17 · A2-17 · `resolve` · [72](../dispatch.en.md) · T62–65 S51–53

`new_cycle ↔ immediate_to_plan two_plans repeated_makeup revised_rule` · 4 / 4 / 5

Fix authority, item and corresponding opportunity. Change entry, plan, make-up command or rule version. Trigger keys may differ but existing opportunities retain identity. No added count without new authorization. Check claims and effects.

### b18 · A2-18 · `activate` · [73](../dispatch.en.md) · S19,23,51

`equal ↔ before + after` · 1 / 1 / 3

Use commit UTC for initial periodic activation. Test one tick before, exactly at and one tick after. The last two qualify. Never synthesize earlier occurrences. Check the next candidate and cold cursor.

### b19 · A2-18 · `revise` · [73](../dispatch.en.md) · S19,23,51

`after ↔ equal before` · 2 / 2 / 3

Revise the rule at the same three boundaries. Equality belongs to the old rule. Only later candidates use the new one. Preserve prior miss evidence and original trigger identities. Rescans cannot reclaim.

### b20 · A2-19 · `schedule_create` · [74](../dispatch.en.md) · S17,30–35,52

`at_due ↔ just_before at_cutoff past_cutoff cutoff_equal cutoff_earlier + between skip makeup_explicit` · 5 / 5 / 9

Register before D, at D, strictly between D and H, at H and after H. Verify first scan and cutoff. A miss cannot auto-dispatch. Skip or obtain an explicit valid make-up window from Master.

### b21 · A2-20 · `enqueue` · [75](../dispatch.en.md) · S24–35,52–55

`met ↔ unknown not_met overlap expired + no_deadline_unknown approval_crosses_deadline edit_crosses_deadline` · 4 / 4 / 8

Without a deadline unknown conditions stay pending. If still unknown at cutoff before enqueue record a miss, as for overlap. A queued approval crossing cutoff expires the unsent execution. No further edit after cutoff.

### b22 · A2-21 · `scan` · [76](../dispatch.en.md) · S23–25,39,53

`trusted ↔ clock_untrusted tz_changed rollback gap repeated + jump multi_batch_restart` · 5 / 5 / 8

Pin rules and clock. Never regress on rollback. Catch up in bounded rotating batches after forward jumps. Pause untrusted clock or changed zone data. Check recorded gap and two distinct UTC instants on overlap. Recover from the persistent cursor only.

### b23 · A2-22 · `wake` · [77](../dispatch.en.md) · S19,33–35,52 M85

`late_first ↔ cancel_first replay on_time` · 3 / 3 / 4

Race late Wake and cancellation on one revision. Commit each side first in turn and replay after cold restart. Observe cancellation or one late TIMER. At the exact due instant check that it is on time. Trigger grants nothing. Independent requests proceed.

### b24 · A4-17 · `activity` · [64](../continuation.en.md) · S33–35 M145–149 R9,63

`master_reply ↔ heartbeat feedback_turn timer environment` × cut `before_idle at_idle after_idle` · 4 / 12 / 15

At one tick before, at and after the idle threshold check generation and time origin. Only real Master interaction and associated foreground yield refresh it. Routine progress creates no input. Defer claim-priority and original-origin recheck at reset to WP12b without soft reset here.

### b25 · T10-04 · `event` · [58](../operations.en.md) · S23–25,39

`same ↔ origin id + unknown_origin` · 2 / 2 / 4

Change origin or event ID alone for external deduplication. Map both to one due occurrence and verify occurrence uniqueness independently. Reject missing legal origin without treating it as authority.

### b26 · T10-04 · `enqueue` · [58](../operations.en.md) · S23–29,39

`same ↔ plan rule due + row_revision_only` · 3 / 3 / 5

Vary plan, rule revision or due UTC using legal histories. Revision must respect the boundary without rewriting prior identity. Where independent variation is impossible prove at key comparison with nearest legal controls. Ordinary row revision never changes trigger identity.

### b27 · T10-05 · `resolve` · [59](../operations.en.md) · S19,30–35,52

`eligible ↔ before at_end after condition_unknown correction cancelled + at_start interior` · 6 / 6 / 9

Freeze the make-up window with prior execution settled and original target authorized. Probe before, start, interior, end and after. Recheck conditions and current corrections. Cancellation remains terminal.

### b28 · A1-18 · `edit` · [35](../dispatch.en.md) · A88–92 S55

`before ↔ at after earlier_unknown` · 3 / 3 / 4

Under the same occurrence and verified draft allow one eligible edit before cutoff. At cutoff retain earlier versions, forbid new writes and reconcile effects and undelivered scope. Never create an occurrence for editing.

### b29 · T10-02 · `resume` · [56](../operations.en.md) · S39,51–53

`reconciled ↔ gap bad_time stale_zone` · 3 / 3 / 4

After restore separately determine execution since the snapshot. Isolate affected targets without proof. Check original trigger and attempt first. After restoring rules, time and watermarks scan from the proven boundary in bounded batches.

### b30 · T13-01 · `schedule` · [59](../memory.en.md) · S24–25,39 D39–44

`limit ↔ below no_background no_main + restart_at_limit after_background` · 3 / 3 / 6

Keep foreground arrivals on one slot. Check the next opportunity below, at and still at the foreground batch limit on restart. When both are ready at the limit give the oldest eligible background work one bounded step and return to foreground. Condition or approval waits cannot hold a model slot.

### b31 · T10-04 · `diagnose` · [58](../operations.en.md) · S25,39 E45,55

`ready ↔ attempt_unknown occupied pending_review stale_lease` · 4 / 4 / 5

Pause dispatch after enqueue. Recover due, Ready and uncertain work by restart scan. Watchdog checks only report or prompt the owner to recheck. Timeout, lease or missing receipt cannot prove non-dispatch. Clear blockers and resume on the existing path.

### b32 · T10-04 · `enqueue` · [58](../operations.en.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

Apply the replay matrix above to original commits before checking local commands or business identity. Only committed controls have prior receipts. Never retry while uncertain.

### b33 · T10-05 · `resolve` · [59](../operations.en.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

Apply the replay matrix above to original commits before checking local commands or business identity. Only committed controls have prior receipts. Never retry while uncertain.

### b34 · A2-22 · `wake` · [77](../dispatch.en.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

Apply the replay matrix above to original commits before checking local commands or business identity. Only committed controls have prior receipts. Never retry while uncertain.
