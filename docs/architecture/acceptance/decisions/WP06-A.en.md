# WP06-A · Independent native loop, budget and same-turn recovery

[中文](WP06-A.zh-CN.md) · [WP06](WP06.en.md) · [CSV](WP06-A.csv) · [Pairs](WP06-A-pairs.csv) · [T02 / T05](../foundation.en.md) · [A3](../continuation.en.md) · [XG-03](../index.en.md)

**NOT_TESTED** · 50 families · 62 / 292 / 510 / 917 · 907 c + 10 l · 240 target, 8 isolate, 31 state, 13 evidence

Source lines at #13 merge 053c49e · [R](../../modules/agent-runtime.en.md) · [P](../../modules/provider.en.md) · [S](../../modules/settings.en.md) · [M](../../modules/main.en.md) · [C](../../modules/context.en.md) · [W](../../modules/conscious-work.en.md) · [N](../../modules/notification.en.md) · [F](../../contracts/fields-runtime.en.md) · [D](../../system/dependencies.en.md)

## Where to start

- **First demonstrate a51.** In a new isolated domain supply one authorized random original. Fix revision, settings, clock, role, one model slot and a small window. After WP05 live calls and recovery pass, exercise the production role interface first with controlled replay and then, when authorized, a live model and harmless tool. Accept the native loop separately. Runtime has no dependency on Main policy. Then integrate log_list, log_read, conscious_query, conscious_update and master_notify on real turns. Disable World, Index, Task and maintenance. Start each case from an independent legal copy. Never write business rows directly. The minimal loop only needs authorized log_read and never uses an unavailable Task as owner.
- **Handoffs.** Keep [WP05 calls](WP05-A.en.md) and [budgets](WP05-B.en.md) as protocol controls. Add claimed Main turns with allowances, actual tools and settings here. a01–18 cover T02, a19–25 T05, a26–49 A3, a50 XG-03 and a51–62 the independent loop, races and further comparisons. Use [A3 initial state](../continuation.en.md) by default for a26–40. Reach incompatible states separately. Never treat the same generation as both sent and unsent. Use a13–15 and a50 for prefix, a43 and a46 for first acceptance and later reporting. See [trials](../trial.en.md) for the three trials in both logging profiles.
- **Evidence limits.** For every group check originals, revisions, receiver counts, dispatches and debits, tool receipts, user-visible results and progress on independent input B. Normal logs carry allowed redacted details only. Keep the rest as authorized private evidence. Mark live receiver counts UNKNOWN without independent proof. Missing triggers cannot pass. WP07 adds client and long-history integration, WP08 native tasks and external effects, WP12a maintenance, WP12b soft reset and WP14 separately approved comparisons. Repeat families only at assigned [stages](../routes.md). No quantitative memory evaluation until [black-box infrastructure](../black-box.en.md) passes in full.

## Conditions and cuts

1. Independent test authors freeze expectations first. Group counts are local targets, pair rows and inputs. Start with the first local control. Vary each term after ↔ separately and run additional boundaries or recovery after +. Cross axis prefixes with each cut. Join a nonempty prefix to the variant with one underscore. Live variants separately carry live_. Lowercase the first nine CSV columns, convert hyphens to underscores and join with underscores for the unique name. c denotes controlled, l live service. All inputs here use normal. Live entries cover actual success or permitted probes only. Never inject faults into a live service. Give expanded subcases separate suffixes. Archive by candidate, run, name and attempt. Never resubmit to complete evidence.
2. Pairs supply the predicate, exact names and local outcomes on both sides. Deduplicate by pair_id. target proposes an independent flip, isolate requires isolating coupled factors, state compares states and evidence checks criteria on evidence copies. Pairs reference controlled inputs only. Count repeated boundaries or cross-table checks of the same condition once by actual source location. The controlled peer allows timing, frames, order and faults with production entry points, real storage and durable transitions. Record missing integration or type exclusions without fabricating state.
3. On implementation map every Rust statement to file, function, match arms, guards, error propagation, short circuits, races, timeout, cancellation, edges and recovery. For a09 use the conjunction of enabled, progress, batches, deadline and authority. Change 11111 separately to 0––––, 10–––, 110––, 1110– and 11110. Record actual evaluation order. Skipped terms remain unevaluated. For OR flip one term at a time from all false. See a55–56 for mixed expressions. Never evaluate again to instrument. Never credit downstream decisions after early rejection. Repair the prerequisite first. Add pairs for new conditions and classify each as demonstrated, constrained with proof or missing. Report statements, branches and paths separately. These targets cannot measure coverage.
4. For every durable command apply a30 cuts before commit, after commit before receipt and after receipt, crossed with identical replay, changed payload under one key, equivalent intent under a different key and revoked replay. Append concrete test names per cell even where only group-specific comparisons appear. Internal transitions without independent command IDs use actual owner keys, events, slots or ToolKeys. Document inapplicable cells. Change keys only on isolated copies to test races and business uniqueness. Separate crashes from power cuts with sync and restart evidence for the latter. Resolve uncertain commits by original key before continuation, requiring no commit and no pending effects. Verify unknown sends only by original attempt. Keep first errors, clear blockers separately and revalidate authority, unique recovery outcome and continued unrelated progress.

## T02

### a01 · T02-01 · `prepare` · R48–49 P21–24,56,58

6 / 12 / 14 · `same_current ↔ changed_body changed_binding obsolete equal later unknown` · axis `build commit`

Keep the Call deadline later at both Main assembly and intent commit. Control one tick before limits expire. Compare wire, rights, counts and checkpoint. Revalidate after refresh without extending the deadline or debiting for reassembly.

### a02 · T02-02 · `save` · R48–53,81 P40–46,54

3 / 3 / 7 · `complete ↔ no_commit lost_reply complete_in_memory + intent_before_transport after_remote_accept after_save_before_delivery`

Cut before intent commit, after commit before completion, after completion before save and after save before tools. Reopen by slot. Check actual sends, unique debit, stop and tool intent. Only complete Saved continues once.

### a03 · T02-03 · `begin_send` · R49,60,81–82 P44–46,56

9 / 18 / 20 · `transient ↔ unknown auth permanent capacity spent equal early empty revoked` · axis `direct after_lookup`

Prove nonacceptance, satisfy backoff and leave one retry. Check first error, attempt number and each debit. Correct settings or restore allowance, then check expiry still blocks. No transport retries.

### a04 · T02-04 · `lookup` · R49–51,59 P45–48

5 / 5 / 10 · `matched_final ↔ stream_break missing_final cancel_no_ack no_lookup wrong_attempt + nonaccepted abandoned still_unknown late_after_abandon`

After interruption verify the original attempt. Supply exact success, proven nonacceptance, explicit abandonment or no result separately. No resend or partial execution while unknown. Abandonment preserves cost uncertainty and independent unknowns. Append late evidence only after abandonment.

### a05 · T02-05 · `advance` · R50–53,57–60,64 P43,48

9 / 9 / 13 · `paired ↔ duplicate_id missing_id truncated wrong_type unknown_tool revoked wrong_result reversed split_group + body_and_calls repeated_error changed_args_same_key`

Take WP05 decoded output into advance. For two calls check ToolKey, arguments, receipts, order and next request. Reject the whole group if pairing is ambiguous. Return typed errors for addressable failures without synthetic success. Coexisting text stays draft.

### a06 · T02-06 · `advance` · R51–53,57–60,88–90 F40

8 / 8 / 14 · `granted ↔ pending denied expired revoked mismatch consumed source_lost grant_lost + read_receipt_only after_approval before_write after_write third_waiting`

In strict run log_read then master_notify. Restart after read while the second waits. Pure reads require no approval. Check original read receipt and current visibility, atomic approval consumption and publication. A third item cannot overtake. Close ordered terminal results including refusals once. Revalidate missing rights.

### a07 · T02-07 · `settings_activate` · S5–17,27,43 R49–53

5 / 5 / 11 · `activate ↔ invalid no_support stale no_admin withdrawn + tighten rollback competing_current precommit_crash postcommit_crash`

Leave A Saved and a pending tool, then switch to B. Check single active revision and event by actual commit at cuts. Interpret old response under A and refuse unexecuted work after tightening. New turns bind current settings. Rollback creates a version. Reread pointer before reapplying.

### a08 · T02-08 · `turn_resume` · R72,81–84 M73–75

3 / 3 / 11 · `twentieth ↔ twenty_first expired replay + nineteenth debit_crash saved_crash reboot resume new_input pending_unknown`

Disable auto, limit 20. Move from 19 to 20 then try 21. Separately crash after debit 20 and after success save. No refund on restart. Park with step intact while B responds. Ordinary resume grants nothing. See a54 for explicit grants.

### a09 · T02-09 · `advance` · R81–84 S34–37

10 / 10 / 15 · `preauthorized ↔ off id_only repeated_text tool_retry zero equal past revoked stale duplicate + revoke_before_commit revoke_after_commit concurrent_same concurrent_other`

Use a newly consumed required span as progress. Compare against batch start at the next scheduling opportunity. Order revocation on either side of commit. Earlier blocks grant, later blocks further sends. Check QuotaGranted, original total deadline and cumulative usage.

### a10 · T02-10 · `advance` · D38–44 M73–75 R82–84

4 / 8 / 20 · `at_limit ↔ empty blocked below busy + restart_before_limit restart_at_limit restart_after_switch approval_wait timeout` · axis `new_first old_first`

One slot and positive batch size N. Sustain new inputs and eligible resumed turns in both directions. Check FIFO within classes and switch to the other eligible class at the next opportunity after N. Reopen and check streak, earliest readiness and both completions. Never wait on approval holding slot or write lock.

### a11 · T02-11 · `prepare` · S31–35 R49,81–82 P56,62–65

5 / 5 / 13 · `positive ↔ missing zero negative too_large overflow + last_valid retry reboot park replan successor pending_after_deadline`

Pin UTC deadline at first Main Prepared. For each continuation check one tick before, at and after, leaving allowance valid longer. No new send at equality. Verify previous unknowns. Ordinary successors inherit usage and deadline bound. Explicit unsent renewal is a16.

### a12 · T02-12 · `advance` · S31–37 R81–84

8 / 8 / 21 · `enabled ↔ off missing zero negative too_large overflow zero_increment zero_batches + initial_before initial_at initial_after successor_before successor_at successor_after explicit_grant reboot missing_increment missing_batches negative_increment negative_batches`

Fix initial issuance and renewal_window_ms, then check absolute upper bound on restart. Test before, at and after for initial and automatic grants. At expiry no debit or auto renewal. Separate Master grant cannot refresh Call. Disabled means no automatic successor. Reject invalid settings before instantiation.

### a13 · T02-13 · `inspect` · C62–79 P28–32

4 / 4 / 17 · `fixed ↔ early_difference duplicate_block missing_span duplicate_history + clock revision crop view tool_permutation two_groups` · live `clock revision crop view tool_permutation two_groups`

Use fresh permits for two isolated live sends with identical long history through its stable end. Each live variant here pairs independent runs by corresponding requests. Dynamic controls vary only clock, residency revision, crop notice or working view. Permuted tools encode identically. Two same-turn groups occur once each after turn input. Controlled negatives mutate evidence copies without malformed sends.

### a14 · T02-14 · `inspect` · C39–43,65–79 P28–32

8 / 8 / 11 · `trusted ↔ header_only hidden user_text fake_tool weak_role split no_truncation_control duplicate + history_label` · live `history_label`

Fix a spoofed current block in history as data. Decode actual role, priority and boundaries. Stop bad layouts before permit. Restore support and check one trailing trusted block and whole groups. Live spoof test must retain the genuine trusted block.

### a15 · T02-15 · `begin_send` · S7,17 C79 R48–49

6 / 6 / 9 · `unchanged ↔ revoke tool_added tool_removed schema_changed instructions_changed eviction + revoke_after_intent compatible_old_binding`

Change after trial assembly before intent commit. Ensure the change applies to the pending step, distinguishing pinned interpretation and current rights. No stale sends. Check original slot then reencode the legal plan and explain first change. For races already released check cancellation and actual receipt.

### a16 · T02-16 · `call_renew` · P62–65 S33 R49,88–90 M140

5 / 10 / 16 · `master_renew ↔ resume grant replan retry still_too_small + expiry_again after_success_reboot` · axis `on_reopen on_send`

Complete WP05 a25. With a committed local notice as real tool receipt, expire the next unsent Prepared offline. Old ExpiredUnsent never reopens. Compute deadline from new preparation, keep input, turn, ordinal, usage and receipt without raising the cap. Send once on the successor only after ordinary guards.

### a17 · T02-17 · `call_renew` · P62–65 M140 R49

8 / 24 / 30 · `zero ↔ intent nonaccepted uncertain saved abandoned attempt_gap debit_gap charged + late_evidence` · axis `first middle latest`

Check first, middle and latest generations individually. Never infer from latest unsent. Stop at any generation that cannot have successors. Also use a legally replanned nonaccepted ancestor followed by an unsent tip. Reconcile every generation. Missing proof is unknown. Handle late evidence on original state.

### a18 · T02-18 · `call_renew` · P62–65 R81–84 M136–140

11 / 22 / 30 · `valid ↔ not_master no_admin revoked empty changed stale ended ambiguous already_linked missing old_request + concurrent_same concurrent_other new_expiry` · axis `preflight commit`

Test preflight and commit recheck separately. Check atomic checkpoint, generation, decision basis, receipt and deadline. Original command replay never extends again. New expiry needs a separate decision. For three cuts with same and different keys see a53.

## T05

### a19 · T05-01 · `encode` · C83–96

1 / 4 / 16 · `equal ↔ above + below shrink` · axis `configured_input native_input configured_window native_window`

W=16384, I=14000, O=2048, G=S=512, R=0. Input binds at U=12976. Remove independent input for shared bottleneck U=13312. Leave other limits wider. Try E=U−1, U and U+1. First two send once. Last parks when indivisible and no further crop applies. Shrink and rebuild.

### a20 · T05-02 · `limits` · C83–96 P21–24

3 / 9 / 18 · `bounded ↔ unknown invalid_fallback unsupported + validated_bound no_independent_constraint` · axis `independent shared both`

Separate independent input/output, shared and combined shapes. Replace each critical unknown separately. Admit only within verified conservative bounds. Check units and support evidence. Restore effective limits and remeasure unchanged input.

### a21 · T05-03 · `encode` · C92–96

3 / 3 / 7 · `separate_bounded ↔ intensity_only required_unsupported excess + disabled included validated_intensity`

Use R=0 when off or included in O. Deduct separately only for a distinct enforceable hard bound. With intensity alone hold on unproven critical limits. Check declared request, enforced cap, reserves and actual usage separately. Reencode after adjustment.

### a22 · T05-04 · `encode` · C92–96,122

1 / 6 / 18 · `fits ↔ one_over + shrink_after_growth` · axis `status tool_definition tool_result attachment envelope next_page`

Exceed by one encoded unit for each input. Reconcile status, manifest, definitions and exchanges, source, envelope, page and protections with the final body. Never send by old estimate. Retest nearest reachable sides. Attachments only if supported, else record untested.

### a23 · T05-05 · `context` · C35,96,105,122

5 / 5 / 14 · `split ↔ atomic intent_lost unsupported min_above zero + min_equal next_segment reboot_between_segments tool_ref tool_cursor missing_original tool_min_above tool_no_ref`

Persist the oversized input first. Check intent, complete source set, segment purpose, unread ranges and intermediate results. For oversized tool output use original ID, valid reference, total, actual ranges and cursor. Never split groups or truncate arguments when minimum shape fails. Reopen and continue, replan or end per A3.

### a24 · T05-06 · `lookup` · C124 R60 P44–46

7 / 7 / 15 · `useful_change ↔ unknown new_id unchanged restart assembly_exhausted repair_exhausted timeout + reserve page segment input protected capability health`

On definite denial keep wire digest and first error. Separately change reserve, page, segmentation, input, protections, capability or health and prove usefulness. Check original retry bound, wait reason and actual receipts. For repair limits separately fix a malformed Saved response.

### a25 · T05-07 · `prepare` · C86–96

3 / 3 / 7 · `one ↔ zero minus_one overflow + one_estimate_two real_minimum first_fit`

Vary reserves as in WP05 b20 and separate Signed from actual estimate. Check U=1 locally at E=1 and 2. If the real minimum exceeds it keep sends zero and reduce reserves until valid. Never clamp negatives or fabricate overflow results.

## A3

### a26 · A3-01 · `turn_replan` · M121–140 S43

2 / 2 / 5 · `replan ↔ settings_only no_change + reboot_after_switch reboot_after_replan`

Follow A3 baseline. After A parks activate a larger window then explicitly replan the same turn. Compare bindings, checkpoints, claim and cumulative count. Resume under guards after success. One answer and Handled. Replan itself sends nothing.

### a27 · A3-02 · `turn_replan` · M136–139

5 / 10 / 12 · `bound ↔ no_admin other_turn stale wrong_claim wrong_actor` · axis `check commit`

Change management identity, command target or current binding individually from valid conditions. No unauthorized receipt, no change to claim on failure. Restore identity, reread turn and revision and use approved intent.

### a28 · A3-03 · `turn_replan` · M138–139 S5,43

6 / 6 / 8 · `active ↔ staged rejected withdrawn replaced pointer_changed unsupported + replan_commits_first`

Commit another activation after preflight but before replan, then reverse. Check pointer and unique binding at commit. Loser cannot overwrite. Retry with current compatible version.

### a29 · A3-04 · `turn_replan` · M138–139 C96,122,124

6 / 6 / 7 · `fits ↔ small protocol_gap missing withdrawn revoked correction`

Require complete trial assembly on replan. Check zero outbound sends, retained park, fault and next entry. Restore window, protocol, original, rights or a new source separately and revalidate. Never revive withdrawn text.

### a30 · A3-05 · `turn_replan` · M136–139

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · axis `first_wins second_wins` · cut `before_commit after_commit_before_receipt after_receipt`

Reverse same-revision competitors. Interrupt one side and determine any winner by actual commit order. Earlier release does not guarantee a win. At each cut check actual commit by original key. Complete only missing work on identical replay. Changed bytes conflict after commit. Other keys test contention only. Verify one successor, binding and receipt. Continue original intent only if no commit or pending effects.

### a31 · A3-06 · `turn_replan` · M138–140 P58–65

3 / 3 / 6 · `replan_first ↔ send_first ambiguous lost_race + proven_nonacceptance expired_unsent`

Test an unexpired unsent Prepared invalidated by a change separately. For contention start from a valid state where both paths can still compete. If replan wins, close the old slot without permit. If send wins, verify the original attempt. No race may release an invalid body. Separately test proven nonacceptance and require eligible disposition before replacement.

### a32 · A3-07 · `turn_replan` · M138–140 P45–46

3 / 3 / 6 · `eligible ↔ sending uncertain abandoned + lookup_unavailable abandoned_late`

Never refund committed intents. Check the original attempt or wait for human evidence. Abandonment preserves unknowns. Even independent permission requires disposition and live authority. No unsent renewal.

### a33 · A3-08 · `turn_replan` · M138–140 R49–53,90 P43–46

3 / 6 / 8 · `saved ↔ late_conflict no_decoder revoked` · axis `text tools`

Switch settings after saving text or tool group. Consume via original protocol. Restore missing reader before proceeding. Never rerun completed work or overwrite success with late evidence. Revalidate permissions for remaining work.

### a34 · A3-09 · `turn_replan` · M73–75,138–140 R84

5 / 5 / 11 · `clear ↔ b_active empty pending pending_correction revoked + slot_then_quota quota_then_slot correction_then_approval approval_then_correction restart`

Distinguish failed assembly from a valid plan still blocked by other waits. Combine two waits and release in both orders. Claim only at the last release or await SlotAvailable. Recheck actual occupancy on reboot without relying on wakeups.

### a35 · A3-10 · `advance` · M35 R88–92 C13–17

3 / 12 / 16 · `same_local_id ↔ b_response b_ordinal b_result` · cut `before_b_close after_b_close before_a_close after_a_close`

A has a committed local notice and second item awaiting approval. B completes independently with the same name and ID. Reopen A and close with its own results in order. Intercept mismatches before return or encoding without fabricating committed results. Decode each send. No A orphan in B, no B substitute in A, one notice. Use controlled copies to check invalid pairs.

### a36 · A3-11 · `advance` · R51–53,88–92

5 / 5 / 8 · `whole ↔ missing duplicate reversed foreign shared_remote + independent_encoding_unavailable repair_complete`

Repair from original calls and receipts. Disable shared continuation when remote isolation fails. Wait or legally end if independent encoding is impossible. Check group contiguity, order and ToolKey in next request.

### a37 · A3-12 · `turn_replan` · M35,85–111,138 R90–92 C13–17

3 / 3 / 7 · `current ↔ b_corrects b_revokes b_commits + a_wins b_wins evicted_again`

Reverse B commit and A recovery. No stale authority or window. Recompute from current Residency, retaining source time, gaps and original group protocol. Send only after dependencies clear. Real soft-reset generation change awaits WP12b.

### a38 · A3-13 · `turn_end` · M136–141

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

Master ends while still over capacity. Verify Closed, each input Handled, reason, remaining obligations, event and receipt committed together by original key. Retain previous outcomes and revoke unsent intent. No second disposition. Continue by original key only if uncommitted with no uncertainty.

### a39 · A3-14 · `turn_end` · M136,141 P46

5 / 5 / 8 · `clear ↔ uncertain sending revoked stale missing_reason + verified abandoned`

End after verification or after authorized abandonment separately. Preserve unknowns. Do not fabricate external effects in WP06. Missing verification owner and missing isolation require independent flips at real WP08 entry. Neither is passed here.

### a40 · A3-15 · `turn_end` · M136–141

3 / 3 / 6 · `end_first ↔ replan_first closed_end closed_replan + reopen replay_original_end`

While blocked one side names a feasible configuration and the other requests end. Race on same revision. Loser rereads. No successor for a fresh command on Closed. Replay only checks original receipt.

### a41 · A3-16 · `encode` · C83–96 M138–139

1 / 3 / 15 · `equal ↔ above + below raise_binding raise_nonbinding` · axis `independent shared both`

Repeat a19 at U−1, U and U+1 on the same replanned turn. Independent only U=12976 without deducting O, shared only U=13312, both take the smaller. Expand the actual bottleneck and recheck single growth and safety deductions.

### a42 · A3-17 · `encode` · C83–96 M138–139

4 / 8 / 10 · `valid ↔ zero unknown overflow double_count` · axis `included separate`

Switch the original turn between reasoning included and separate shared usage. Double deduction is a reconciliation counterexample only. Compare BudgetEvidence and sends at the cutoff. Restore a proven cap, reduce output or repair accounting and retest.

### a43 · A3-18 · `conscious_update` · R66 M65,134 W22,39,45,51–55

7 / 7 / 14 · `approved ↔ pending denied revoked expired new_revision no_right consumed + restart_before_decision restart_after_decision default_authorized default_revoked disconnect_before_approval` · live `first`

For first commitment use conscious_update in strict, committing required approval with Work.accept. Restart before and after decision separately. Definitive nonapproval bars draft publication and records one explanation on the original turn. Keep existing commitments, no repeat approval. Default waives approval only within rights. Live test checks absence before tracing the full exchange.

### a44 · A3-19 · `master_notify` · M115–119 N27–30

4 / 12 / 30 · `identical ↔ rewrite revoked ambiguous other_item + explicit_add repeated_add ambiguous_add changed_span same_intent_new_source` · axis `new_key other_turn lost_receipt`

No Task. Fix a published opportunity and check the business triple after key change, turn change and reboot. Identical text returns original authorized receipt. Rewording conflicts. Neither consumes again or changes read status. Only explicit unique addition creates a new opportunity. See a55 for first write.

### a45 · A3-20 · `sync` · R66 M134 P34,48 W51–55 N7

4 / 24 / 48 · `waiting ↔ denied expired interrupted reconnect + power_loss_before_saved power_loss_after_saved disconnect_before_decision` · axis `draft_early draft_middle draft_last hidden_early hidden_middle hidden_last`

In strict place commitment in early, middle or last fragment. Label drafts from the first fragment or buffer from frame one for zero exposure. Check visible bytes and disposition through denial, expiry, crash and reconnect separately. Without acceptance receipt no confirmation, commitment or related notice. Previously seen previews cannot be recalled. Clear invalid drafts on disposition and restore only visible state on reconnect.

### a46 · A3-21 · `sync` · R50,66 W39,45 N7

4 / 4 / 9 · `receipt ↔ missing wrong_item invalid hidden_source + after_accept_before_reply after_publish_before_receipt already_reported` · live `existing`

Cut after acceptance before reply and after publication before receipt. On reopen fetch original acceptance. No repeated approval or publication. Acceptance confers no notice right. For live reporting of existing commitment check original and compare actual exchanges, calls, wait, send size and publication time with a43.

### a47 · A3-22 · `main_assess` · M33–35,85–111,134 W51–55

2 / 4 / 6 · `b_completed ↔ b_queued mixed_pending` · cut `before_closure after_closure`

Same-right independent B query arrives during A approval wait. Let B finish first or remain queued. Restart on each side of closing denied A. Close only A claims. Record remaining actions as unexecuted due to termination in order. Preserve B ownership and mixed-input pending corrections.

### a48 · A3-23 · `main_assess` · M85–95,105–111 C33–35

9 / 36 / 60 · `complete ↔ unsent omitted duplicate wrong_revision wrong_split foreign_object wrong_source split_utf8 ambiguous + fabricated_id partial_window overlapping_spans out_of_order duplicate_sentences` · axis `negation condition quotation reference`

Use Chinese, emoji, identical repeated sentences and multipart originals. Cross units with negation, condition, quotation and reference separately. Trace accepted set, actual WireSpan, unit IDs and original byte ranges. Repeated sentences differ by position. No offsets from model. Settle only independently proven scopes.

### a49 · A3-24 · `main_assess` · M85–95,105–111 R60,64

5 / 5 / 11 · `review ↔ absent malformed exhausted partial typed + repair_then_crash repeated_error typed_no_review human_review no_free_slot`

Separate semantic review from authorized typed commands. Missing review cannot imply success. Repair malformed Saved within original allowance, parking repeated nonprogress. For exhausted isolate remaining steps at the repair entry with a known malformed response. A valid proposal cannot prove repair. Keep first error, tools and original Call through restart. Master input.review by original sequence and scope cannot replace strict write approval.

## XG-03

### a50 · XG-03 · `inspect` · C68–79 P30–32

7 / 7 / 14 · `comparable ↔ model_change warmup_change cache_domain_change prefix_short bad_placement unknown_cache zero_denominator + missing_timing insufficient_sample capacity_denied retry cold warm`

Reuse a13 live sends. Check placement and prefix first. Separate cold and warm by served version, warmup and cache domain. Record first change, native cache, total input, first byte, first visible, completion, tail samples, capacity refusals and WAL/CAS deltas. No extrapolation or resends for inadequate evidence. This table checks criteria on controlled evidence copies only.

## Independent loop and additional controls

### a51 · T02-05 · `advance` · R5,18,48–60,64 F40

9 / 9 / 17 · `valid ↔ stale_step wrong_role exhausted changed cancelled unlisted revoked bad_args partial_group + stale_guidance_before_commit no_progress corrected_args truncated_text refusal tool_timeout` · live `read`

Exercise production advance independently with a legal Main StepRef and minimal role contract, real Call, Store and log_read. First controlled then authorized live read of random text. Trace Saved to unique actual page, ordered tool result, next wire containing page and role output check. Answer alone cannot establish tool use. Never add a durable owner.

### a52 · T02-05 · `advance` · R51–53,88–92 C13–17

4 / 12 / 24 · `current ↔ lost_revision missing exhausted replay + other_turn_first this_turn_first evicted_replay` · cut `before_commit after_commit_before_receipt after_receipt`

Commit group closure, step advance and owner revision together. Race another turn at the same revision in both orders. On conflict reread current Residency and recompute only the delta. Check no resurrection, source order and original call and tool counts. No append on replay after eviction.

### a53 · T02-18 · `call_renew` · P62–65 M140

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

Start after the real tool in a16. Restart before renewal commit, on receipt loss and after receipt. Verify decision, generation and deadline by original key first. Use another key only for contention. No second tool effect. An expired decision cannot grant another generation.

### a54 · T02-08 · `turn_resume` · R81–84 M73–75

3 / 9 / 36 · `same ↔ changed fresh_equivalent revoked + other_predecessor stale_rev zero negative approval_wait unknown no_progress closed` · cut `before_commit after_commit_before_receipt after_receipt`

After exhaustion Master grants by revision, predecessor and increment. Check unique successor by original key through reopen. Preserve cumulative usage. Reject wrong predecessor, stale revision and nonpositive increment separately. Remove only matching Quota dependency.

### a55 · A3-19 · `master_notify` · N27–30 M115–119

7 / 7 / 10 · `strict_granted ↔ strict_pending strict_denied expired revoked mismatched consumed lost_after_grant + default_authorized default_revoked`

Fix a legal fresh opportunity. See a56 for P ∧ (D ∨ A). Commit consumption with notice. Check previous publication before first-write authorization. Refusal never consumes. Verify opportunity and original key under current rights. Replay cannot undo publication.

### a56 · A3-19 · `master_notify` · N27–30 M115–119

2 / 2 / 3 · `default_authorized ↔ default_revoked strict_pending`

Let P, D and A denote present right, default and matching approval. For a fresh opportunity check P ∧ (D ∨ A). Use 110 versus 010 for P and 110 versus 100 for D here, and 101 versus 100 in a55 for A. Set mode on independent initial copies without overwriting approvals. Bits are preconditions. Never infer evaluation of skipped terms.

### a57 · T02-11 · `begin_send` · S31–35 P56,58 R81–84

2 / 10 / 15 · `before ↔ equal after` · axis `first retry reboot resumed replanned`

Keep authority and allowance valid. Offset UTC by one tick for initial send, retry, reboot, resume after park and ordinary replan. Record initial Prepared, current deadline and usage. Check replan never treats prior intent as zero sends.

### a58 · T02-12 · `advance` · S31–37 R81–84

2 / 8 / 16 · `before ↔ equal after + verify_existing` · axis `initial_send successor_send initial_renew successor_renew`

For initial and automatic grants test new sends and applications for another batch separately. For the latter leave batches available and prove progress. Fix a later Call deadline. Existing uncertainty remains verifiable at expiry.

### a59 · T02-06 · `commit_local` · R51–53,57–60 F24–30,40

3 / 9 / 12 · `same ↔ changed revoked other_call` · cut `before_commit after_commit_before_receipt after_receipt`

First read, then local notice. Replays keep the original ToolKey mapping and cannot choose new command IDs. Use another tool key only for equivalent business deduplication. Check actual commit, single consumption and original notice at cuts. Revalidate approval before completing uncommitted work. Only fill missing protocol after commit.

### a60 · T02-05 · `advance` · R50–53,57–60,64

6 / 6 / 10 · `corrected ↔ same_error new_id_only invalid out_of_scope no_steps quota + timeout wait_approval over_capacity`

Save an addressable parameter error. Check field, reason, allowed range and correction prompt. Judge progress by fingerprint, object revision and argument digest. New IDs alone do not count. Repair without redoing successes. Separate timeout, approval wait and capacity.

### a61 · T02-07 · `settings_activate` · S5–17,27,43

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

Switch from the same active revision. On reopen check receipt first, then single pointer, history, activation event and binding. Different keys only for contention. Roll back by a new version.

### a62 · A3-18 · `conscious_update` · W22,39,45,51–55 R66

3 / 9 / 12 · `same ↔ changed other_call revoked` · cut `before_commit after_commit_before_receipt after_receipt`

Interrupt first Work.accept on the same commitment item and basis. Check original tool key, outcome, approval and acceptance receipt. Another call key cannot create fresh acceptance or double consume. Subsequent approval changes cannot revoke prior acceptance retroactively.
