# WP09-A · External delegation and original-session recovery

[中文](WP09-A.zh-CN.md) · [WP09](WP09.en.md) · [CSV](WP09-A.csv) · [Pairs](WP09-A-pairs.csv) · [Routes](../routes.md) · [Series](Series.en.md)

**NOT_TESTED** · Families / groups / local targets / pairs / inputs · 36 / 63 / 326 / 674 / 808 · 13 evidence · 6 isolate · 95 state · 212 target

Start with a01 and the grouped external start commit. Fix an explicitly permitted instance, working directory, two independent test targets and verifiable correlation. Block delivery if either target is pending. Acquire all holds and reservations atomically. Set each tracking Action to InFlight and issue only one permit for start. Observe the original session without resending on recovery. Use WP08 native execution as a control. Never assume native step-level control over an external platform. Real registration and entity resolution follow in WP11 and recurrence in WP10. Test device, platform approval, messaging, editing and cancellation at actual integrations separately. A refusal proves only that path.

For a27 start with two eligible targets. Make each pending separately and then both. Split requirement revision, current authority, opportunity, preimage, owner, conflict and tracking commit per target. Observe actual order and skipped checks. For valid continuation also check original reservation, identity, in-flight state and absence of duplication, varying blocker order. Separate platform receipts from adoption. Missing evidence on one item precludes whole-group success.

## Reproduction and decisions

1. An independent test author pins expectations first. Build equivalent isolated copies through ordinary commands. Fix authority, revisions, clock, input order, capability, instance, window and initial holds. In c control only peers, timing and faults with real owners, storage, program entry and target witnesses. Never write business tables directly. This inventory uses normal. See E for live and isolated fixture paths. Keep only permitted summaries in ordinary logs and preserve originals and sensitive proof privately with authorization.
2. Group counts are local targets, pair rows and inputs. Compare the left of ↔ with each right variant. Append underscore and variant to each prefix and cross with each cut. Lowercase the first nine CSV columns, replace hyphens with underscores and join by underscores for the test name. Entries locate tests. In pairs control_predicate names the baseline relative to the change. if_true and if_false give local criteria. Deduplicate by pair_id within this WP. Add subkeys for further cases or needed preconditions.
3. Map to actual Rust locations per [WP04 conditions](WP04-conditions.en.md). For target change one term holding others fixed. For isolate separate coupled factors, for state compare legal states and for evidence vary proof copies only. Flip conjunction terms from all true and disjunction terms from all false. Split match arms, guards, error returns, short circuits, races, timeout and recovery statement by statement. Record actual order, skips and unknowns without reevaluation. Deduplicate by source site and separate observed, proven constraints and gaps. No downstream credit after refusal.
4. Check original ownership, command key, requirement revision, rights, opportunities, holds, actual sends and acceptance, target images, events, user view and independent work. Blocked release adds no permit, consumption, hold or effect. Proven independent work continues during a local freeze. Stop dispatch on domain-wide write failure. Missing proof remains UNKNOWN. Query the original key and revalidate after repair. Keep terminal states closed.
5. Expand every durable mutation before commit, after commit before receipt and after receipt against identical replay, changed payload on one key, equivalent fresh key and revoked replay. Prove rollback, no pending work and absence of effects for uncommitted changes. Check receipt reuse and conflicts only with a binding. Withhold restricted receipts after revocation. Fresh keys test business uniqueness on isolated copies only. Use actual owner keys for internal events. Also cut after permit and after effect before receipt. Reconcile the original attempt without reconstructing permits. Document unreachable cuts and supply legal controls separately. Test process exit and isolated power cuts independently.

Heading numbers reference family rows. Letters locate contracts. All lines refer to the [#13 merge](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture). Locate current rows by stable ID.

[T task](../../modules/task.en.md) · [E execution](../../modules/execution.en.md) · [X executor](../../modules/executor.en.md) · [S scope](../../modules/scope.en.md) · [A action](../../modules/action.en.md) · [M main](../../modules/main.en.md) · [W conscious-work](../../modules/conscious-work.en.md)

### a01 · T09-04 · `start` · [38](../operations.en.md) · E18–23,45 X23,50–61

8 / 8 / 9 · `confirmed ↔ rejected accepted_only no_ack disconnected late_matching ambiguous_id wrong_instance delayed_duplicate`

Follow StartRef to the attempt. Disconnect after acceptance and recover the original session and continuous watermark. Late IDs require a unique match. Never start again on uncertainty. Even after proving no effect or late delivery, revalidate and create a linked action for any retry.

### a02 · T07-01 · `dispatch` · [11](../operations.en.md) · A29–35,51–53 E19,45

4 / 8 / 10 · `settled ↔ before_intent committed effected_no_receipt exit_only` · prefix `file message`

Cut before intent, after permit commit, after target change and after effect recording. Compare actual acceptance and target images. Reopen to reconcile outstanding items only. No delivery without permit.

### a03 · T07-02 · `action_verify` · [12](../operations.en.md) · A34–35,51–53 T79–81

5 / 5 / 6 · `absent_final ↔ late_possible partial_unknown partial_final affected stale_proof`

Check original attempt per target. Only proven absence without late delivery permits a linked new action after revalidation. Separate known and unknown portions before considering remainder.

### a04 · T07-03 · `action_verify` · [13](../operations.en.md) · A51–53 S28,30 E41

5 / 5 / 6 · `known_stopped ↔ known_running unknown_stopped both_unknown pid_reused token_missing`

Resolve process and effect separately in both orders. A running process can become unknown. A proven stopped instance cannot revive. Release per holder, with execution end also required for root.

### a05 · T07-04 · `acquire` · [14](../operations.en.md) · S16–20,26–38

5 / 5 / 6 · `disjoint ↔ nested alias same_destination reversed_cycle partial_grant`

Have two executions request intersecting sets in opposite orders. Reject the closing cycle, withdraw and select an independent target. Recheck persistent keys on restart. No lease-based release.

### a06 · T07-05 · `discontinue` · [15](../operations.en.md) · E47–49 S27–28

8 / 24 / 27 · `direct_confirmed ↔ wrong_principal paths_left missing_attempt missing_control missing_resource unconfirmed stale_digest stale_revision` · cut `before_commit after_commit_before_receipt after_receipt`

Only Master decides after exhausting verification. Commit Discontinued with Fenced. Block fresh keys across restart. Late proof updates verification only. Release only after clearing risk.

### a07 · T07-06 · `dispatch` · [16](../operations.en.md) · A34,81–84 S30 E55

3 / 3 / 4 · `independent ↔ overlap stale_rights old_permit`

Switch rights during uncertainty and dispatch independent immediate work. Freeze affected targets and verify old work even after rights return. Add actual due schedules in WP10.

### a08 · T07-09 · `dispatch` · [19](../operations.en.md) · A90–92 S32 T79–83

6 / 6 / 7 · `held_root ↔ prior_hold replaced alias_conflict unrelated_owner preimage_changed risk_remaining`

Create then edit one artifact. A retained root alone does not block. Check parent-to-object identity, preimage and each new hold on reopen. Require observable chains for external work.

### a09 · T08-01 · `log_list` · [25](../operations.en.md) · T27–29,38 E20,23

4 / 12 / 15 · `matching ↔ other_task wrong_execution hidden_source wrong_epoch` · prefix `running finished reopened`

Compare membership, order, counts, sources and events via Main reference and directory. Before atomic creation with Ready neither exists. Also use two valid triggers through the production owner for the same Task. Check before and after creating the second execution. If unavailable record untested, never substitute distinct tasks. Retest with recurrence in WP10.

### a10 · T08-02 · `log_read` · [26](../operations.en.md) · E20,45 X52

3 / 3 / 4 · `online ↔ offline removed same_name`

Remove or recreate an executor under the same name after finish. Check offline originals and results by original instance, attempt and rights. Never attach an old session to the new instance.

### a11 · T08-03 · `log_read` · [27](../operations.en.md) · E20,45 T28

4 / 4 / 5 · `intact ↔ missing lost_snapshot revoked withdrawn`

Change conditions between pages. Forbid splicing and leakage. Repair by original identity and reopen an authorized snapshot. Repair cannot undo withdrawal.

### a12 · T09-01 · `route` · [35](../operations.en.md) · X9–11 T52

5 / 5 / 6 · `unassigned ↔ strong conflict explicit stale_route selected_down`

Hold approval mode fixed. Clarify conflicts between strong control and outsourcing. Report absent external support in 08 and check exact instance in 09. WP11 adds real category registration and unavailable World.

### a13 · T09-02 · `authorize` · [36](../operations.en.md) · X25–46 A21,45 S17–20

5 / 30 / 36 · `authorized ↔ wrong_role out_of_scope source_revoked changed_version mixed_effect` · prefix `default strict` · cut `first last reread`

Main may read authorized logs and task observations. Native execution reads its own files and logs. Check zero consumption on each page. Reject Main file access and sends and cross-domain task access.

### a14 · T09-03 · `finish` · [37](../operations.en.md) · E41–43 T46–48

6 / 6 / 7 · `answer ↔ write_claim send_claim wrong_subject wrong_time wrong_source outdated_requirement`

One summary can support a qualifying answer. Prove location, content, each write version and agreed delivery separately. Add evidence on the original attempt. A Main report cannot prove effects.

### a15 · T09-05 · `task_control` · [39](../operations.en.md) · E27–37,63–66 X23,58–61

6 / 30 / 35 · `supported ↔ unsupported unknown lost_ack stale_execution lost_authority duplicate` · prefix `steer reply pause resume cancel`

Check admission, actual delivery and adoption separately. A reply clears only its question and resuming a pause clears only its dependency. Even without external cancellation freeze on local acceptance. Offer manual continuation when needed.

### a16 · T09-06 · `task_control` · [40](../operations.en.md) · E33–37,41 T29,42

4 / 8 / 10 · `before ↔ after completion_first control_first partial` · prefix `steer cancel`

Check guidance revision and old response at the next safe point. Early cancellation blocks new dispatch. Later cancellation needs effect and process evidence. Reopen for both commit orders and inspect original receipts.

### a17 · T09-07 · `observe` · [41](../operations.en.md) · E45,63–66

5 / 30 / 36 · `stable ↔ lost_ack duplicate no_id superseded revoked` · prefix `question partial` · cut `before_commit after_commit_before_receipt after_receipt`

Commit question or partial with feedback. Apply A4 to relay, same execution continuation and remaining delivery after restart. No text-based matching without identity. Resolve uncertain commits by original key.

### a18 · T09-08 · `task_query` · [42](../operations.en.md) · X76–83 S20,38

8 / 8 / 9 · `current ↔ ambiguous incomplete stale_mapping unsupported timeout wrong_account wrong_device missing_receipt_path`

Probe per page under strict and separately cut the network. Retain time, instance, session and gaps. On timeout return only still-valid proven portions. World alias ambiguity and account rebinding integration await WP11.

### a19 · T09-09 · `dispatch` · [43](../operations.en.md) · X78–83 T52–54

5 / 5 / 6 · `bound ↔ reconnect stale_approval wrong_target historical_match human_pending`

Use test devices and authorized human intervention. Exclude sensitive values from instructions and logs. Recheck session, identity and approval after recovery. Separate send, delivery, reading and reporting.

### a20 · T09-10 · `begin_read` · [44](../operations.en.md) · A45–47 X37–38,83

4 / 8 / 10 · `registered ↔ uncommitted result_missing committed settled_stale` · prefix `default_task_query strict_task_query`

In both modes interrupt before registration, after commit before read, after read before receipt and after receipt before pairing. Use scoped probes on connected devices.Check physical reads, attempts and one result. No approval or dispatch permit. Pre-restart device evidence is historical only.

### a21 · T09-11 · `finish_read` · [45](../operations.en.md) · A45–47 S17–20

4 / 20 / 25 · `current ↔ revoked withdrawn session_changed device_changed` · prefix `task_query` · cut `before_first between_pages waiting before_return before_reuse`

Use scoped probes on connected devices.Vary one condition per cut. Withhold stale results and never follow a different target. Start a fresh authorized query without changing prior holds.

### a22 · T09-12 · `finish_read` · [46](../operations.en.md) · A45–47 M141

6 / 6 / 7 · `current ↔ equal after spent late_old race_lost reboot` · prefix `task_query`

Pin attempts and deadline at first read. Use scoped probes on connected devices.Compare initiation and settlement separately. Also race Main turn.end against a pure read belonging to that turn. Reuse settled results or honor earlier cancellation. Judge pending writes separately.

### a23 · T09-13 · `begin_read` · [47](../operations.en.md) · A45–47 S18–20 X44,79–83

5 / 10 / 12 · `proven_pure ↔ focus mark_read session_switch mixed unknown` · prefix `default strict`

Neither mode may change a target through probing. Check zero actual side effects. Authorized effectful operations require separate entry, per-action strict approval and existing isolation.

### a24 · T09-14 · `finish` · [48](../operations.en.md) · E41–43 X46,54 T79–83

6 / 6 / 7 · `final ↔ isolation_missing no_version_guard missing_chain stale_final still_writing no_declaration`

Edit repeatedly against identical criteria in a separate root. Block delegation if prerequisites fail beforehand. Resolve later gaps on the original execution. Even qualifying intermediate output is not final.

### a25 · T11-02 · `conscious_resolve` · [34](../memory.en.md) · T46–48 E41–43 W16,41

6 / 6 / 7 · `complete ↔ self_report task_only partial unknown report_missing old_snapshot`

Keep a compound commitment requiring a report. Prove each delivery and actual report. Resolve once after evidence arrives. Old snapshots cannot reopen it. Link late counterevidence separately.

### a26 · A1-10 · `reconcile` · [27](../dispatch.en.md) · A53,81–84 E55

3 / 3 / 4 · `stopped_absent ↔ delivered lost late_possible`

Commit permit before correction. Block subsequent effects and verify full original scope. Without proof excluding late arrival only verify and mitigate. Never reuse the old permit.

### a27 · A1-12 · `start` · [29](../dispatch.en.md) · T79 E19 A81–82

4 / 4 / 5 · `both_clear ↔ first_pending second_pending stale_revision one_held`

External start may perform two effects directly. One pending blocks the whole delegation. Explicitly split and recheck the clear subset without reserving the blocked opportunity.

### a28 · A1-13 · `task_control` · [30](../dispatch.en.md) · E33–37 A81–84

3 / 9 / 12 · `eligible ↔ pause_arrived stale_target authority_lost` · prefix `resume steer reply`

Give each control a possible effect. After pause before commit allow only authorized verification and mitigation. On release reconcile the original control and session.

### a29 · A1-14 · `dispatch` · [31](../dispatch.en.md) · A37,68–82

6 / 6 / 7 · `unchanged ↔ hidden withdrawn correction_changed requirement_changed preimage_changed control_changed`

Change between preparation and final revalidation. Never dispatch stale payloads. Reacquire targets and sources and replan when necessary.

### a30 · A1-15 · `dispatch` · [32](../dispatch.en.md) · A37,68–82 X9–11

6 / 6 / 7 · `current ↔ role_removed settings_forbid scope_lost tool_missing executor_missing executor_unknown`

Revoke individually. Missing and unknown capabilities both prevent delivery. Verify current revisions after restoring grants or capability.

### a31 · A1-16 · `dispatch` · [33](../dispatch.en.md) · A21–23,37 E19

7 / 21 / 24 · `granted ↔ pending denied expired revoked wrong_target wrong_payload consumed` · cut `before_commit after_commit_before_receipt after_receipt`

Strict consumes only the matching new operation approval. Check coverage at creation and start without consuming the same grant twice. External platform approval is independent.

### a32 · A1-17 · `acquire` · [34](../dispatch.en.md) · S26–38

3 / 3 / 4 · `available ↔ root_busy target_busy fenced`

Forbid partial new holds on any conflict. Check shared desktops separately where interactive capability exists. Require evidence clearing the original holder risk before competing.

### a33 · A1-19 · `dispatch` · [36](../dispatch.en.md) · X76–83 T52–54 S38

4 / 4 / 5 · `unchanged ↔ recipient_changed sender_changed session_changed control_lost`

Use verified test bindings. Change identities individually. Revalidate before delivery, verify only the original operation afterwards. Keep missing device paths unproven. Entity rebinding integrates in WP11.

### a34 · A1-20 · `dispatch` · [37](../dispatch.en.md) · A37,91 X54

3 / 3 / 4 · `conditional ↔ no_conditional_write cannot_bind_target stale_probe`

Let readiness succeed while conditional write guarantees fail. Reject before delegation, reconcile after it. Recheck end-to-end guarantees after repair.

### a35 · A1-29 · `begin_read` · [46](../dispatch.en.md) · A43–47 X44,83

4 / 8 / 10 · `pure ↔ revoked hidden_effect missing_basis stale_page` · prefix `default strict`

Check originals, next pages and available pure probes in both modes. Query the current version after recovery without unauthorized reuse of earlier pages.

### a36 · A1-33 · `authorize` · [50](../dispatch.en.md) · A81–84 S30

4 / 12 / 15 · `permitted ↔ revoked withdrawn missing_basis added_effect` · prefix `original verify mitigate`

Under domain-wide pending review test pure reading, original verification and mitigation only. Check applicable control approval. Verification cannot clear review or add effects.

### a37 · T07-01 · `dispatch` · [11](../operations.en.md) · A33–39 X23

7 / 14 / 16 · `bound ↔ wrong_attempt wrong_instance wrong_target wrong_digest moved restart uncertain_commit` · prefix `start control`

Check one-use permit ownership. Show compile evidence for statically forbidden copies and runtime evidence for binding and nonreconstruction on restart. Reconcile conflicting evidence.

### a38 · T07-04 · `acquire` · [14](../operations.en.md) · S17–20,26–36

6 / 12 / 14 · `stable_handle ↔ absolute outside link_alias swapped_parent folded_alias unsupported_addressing` · prefix `create existing`

Use isolated roots for creation and existing targets. Freeze parent identity, name and existing object version. A replaced root or object cannot continue earlier access.

### a39 · T09-02 · `capabilities` · [36](../operations.en.md) · S18–20 X23,31,52

8 / 16 / 18 · `isolated ↔ root_unbounded home_visible temp_shared core_visible sibling_visible credential_visible services_open unapproved_network` · prefix `default strict`

Use isolated test markers and nonsecret materials. Prove effective boundaries. Missing any required isolation blocks delegation. Recheck local and remote inputs after scope changes.

### a40 · T09-05 · `reply` · [39](../operations.en.md) · E21–22,34,63–66

7 / 14 / 16 · `bound ↔ wrong_question stale_revision wrong_actor expired answer_lost duplicate other_wait` · prefix `before_dispatch after_dispatch`

A local question before dispatch can only restore Ready. Later use the original reply path and verify uncertain delivery by control. Race cancellation and answer both ways. Never answer unrelated questions.

### a41 · T09-05 · `unblock` · [39](../operations.en.md) · E21–22,35

5 / 5 / 6 · `all_cleared ↔ dependency_left missing_checkpoint no_confirmation stale_scope superseded`

Separate Observe and Continue after dispatch. Clearing pause leaves other waits intact. Without valid continuation evidence observe or offer a manual path. No second execution.

### a42 · T09-06 · `finish` · [40](../operations.en.md) · E41–47 T38–42

7 / 7 / 8 · `all_proven ↔ effect_unknown process_unresolved control_pending missing_criterion partial_result failure_without_scope cancel_unconfirmed`

Prove effects, process safety, settled controls and requirements. Failure needs error scope. Cancellation needs no dispatch or confirmed stop and cancellation. Check feedback and holds at finish.

### a43 · T09-06 · `task_control` · [40](../operations.en.md) · T29,38–42 E36

5 / 5 / 6 · `all_terminal ↔ active open_trigger stale_task repeated_request discontinued`

Stop new triggers against Task revision and list unsettled executions. Check old and new triggers around closure. Old keys return original receipts. Terminal states persist. Materially changed requirements need a linked task.

### a44 · T07-09 · `dispatch` · [19](../operations.en.md) · A88–92 T85–89

14 / 14 / 15 · `verified ↔ not_reserved wrong_execution wrong_item wrong_rev final writing_stopped added_effect stale_predecessor predecessor_unsettled chain_gap late_risk stale_postimage conditional_missing approval_reused`

Native edits require each guard on a new action. For external editors check guarantees before delegation and actual evidence after it. Never invent local actions. One winner per predecessor.

### a45 · T09-14 · `finish` · [48](../operations.en.md) · T85–91 E43,47

4 / 4 / 5 · `modified_stopped ↔ inflight missing_chain absent_no_late unknown_after_discontinue`

After failure or cancellation mark spent only for proven modification with no later writes and report nondelivery. After discontinuation use late evidence for opportunity disposition without reviving execution.

### a46 · T09-04 · `dispatch` · [38](../operations.en.md) · E19,25 X23 T79

6 / 6 / 7 · `all_current ↔ wrong_binding target_missing scope_changed unsupported partial_reserve tracker_missing`

One movable permit for external start. Reserve every possible target and record InFlight tracking actions atomically. Tracking actions get no permits. Roll back the whole failed group.

### a47 · T09-04 · `observe` · [38](../operations.en.md) · E45 X23,52–61

6 / 6 / 7 · `continuous ↔ gap duplicate id_missing wrong_session late_id_ambiguous new_event`

Freeze watermark and unresolved set after a progress gap. Recover by original session and event IDs. Record later work separately. Keep invisible tokens, bytes and internal steps unknown.

### a48 · T09-01 · `capabilities` · [35](../operations.en.md) · X9–11,52–61

5 / 60 / 72 · `supported ↔ unavailable unsupported unknown outdated changed_version` · prefix `start progress observe reply resume steer pause cancel verify isolation native_approval idempotency`

Vary absence, expiry and change per instance and version. Block affected operations or report unknown. Optional capabilities need not be universal prerequisites.

### a49 · T07-04 · `acquire` · [14](../operations.en.md) · S26–38 X78–81

4 / 4 / 5 · `independent ↔ same_desktop same_destination session_busy unknown_identity`

With verified aliases and targets change Agent, contact and device separately. Acquire both interactive session and destination atomically. No partial holds on either conflict.

### a50 · A1-19 · `task_query` · [36](../dispatch.en.md) · X76–83 S38

7 / 42 / 48 · `verified ↔ not_registered incomplete_list unreachable incompatible conflicting stale reboot` · prefix `interaction desktop app account recipient receipt`

Restart probes from Unknown per device, instance, session and operation. Report observation time and gaps. No implicit registration. Master chooses if fallback lacks basis. Entity links await WP11.

### a51 · T09-04 · `start` · [38](../operations.en.md) · X23 E19,25

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · prefix `answer artifact` · cut `before_commit after_commit_before_receipt after_receipt`

Apply the three cuts and four replay modes to every cell. Check original start and each tracked target.

### a52 · T09-05 · `task_control` · [39](../operations.en.md) · E29–37 X23

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · prefix `reply cancel` · cut `before_commit after_commit_before_receipt after_receipt`

Apply the three cuts and four replay modes to every cell. Check admission, delivery and actual disposition by original control.

### a53 · T07-05 · `discontinue` · [15](../operations.en.md) · E47 S27

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · prefix `fenced` · cut `before_commit after_commit_before_receipt after_receipt`

Apply the three cuts and four replay modes to every cell. Check atomic persistent isolation and terminality.

### a54 · A1-17 · `release` · [34](../dispatch.en.md) · S26–38 A51–53

6 / 12 / 14 · `safe ↔ wrong_holder running late_possible unproven root_active sibling_holder` · prefix `active fenced`

Retain other holders of the same resource. Clear each risk before final Released. A later acquisition needs a fresh record.

### a55 · A1-20 · `dispatch` · [37](../dispatch.en.md) · A37,39 X23

5 / 5 / 6 · `actual ↔ stale_root wrong_account changed_session bad_digest capability_expired`

Pass initial checks then change one binding before handoff. Never recreate a committed permit. If stopped prove nondelivery, otherwise reconcile the original attempt.

### a56 · T09-05 · `task_control` · [39](../operations.en.md) · E29–37 X23,52

5 / 15 / 18 · `accepted ↔ delivered_only rejected platform_approval opaque unsupported` · prefix `steer reply resume`

Separate external delivery from adoption proof. Core cannot approve on behalf of the platform. Verify real manual entry and session when needed. No submission under a different session.

### a57 · T09-05 · `verify` · [39](../operations.en.md) · E29–37 X23,52–61

4 / 4 / 5 · `read_only ↔ mutating inaccessible wrong_session reply_lost`

Inspect original session and target. Any effectful verification needs separately authorized action. Reconcile unknown delivery by original control without withdrawing established facts.

### a58 · T09-01 · `start` · [35](../operations.en.md) · X9–11,23,52–61

6 / 6 / 7 · `selected ↔ wrong_version wrong_workspace cannot_isolate no_session_proof disallowed_input incomplete_instructions`

Select exact instance and version. Send only required authorized materials with frozen target and checks. Block if isolation cannot be guaranteed. Native IDs may be late only with verifiable unique correlation.

### a59 · A1-17 · `acquire` · [34](../dispatch.en.md) · S26,38

4 / 4 / 5 · `independent ↔ desktop_busy same_recipient unknown_sharing undisclosed_target`

Acquire both actual shared desktop and delivery destination for an interactive test device. Vary agent or recipient to recheck conflict. Mark untested without device capability.

### a60 · A1-16 · `dispatch` · [33](../dispatch.en.md) · A21–23,37 X52

5 / 5 / 6 · `covered ↔ coverage_lost changed_target stronger_mode pending_native native_denied`

Check that start never reconsumes an approval covering delegation. Exercise pending, denied and granted native approvals separately. No approval on behalf of an external party.

### a61 · T09-06 · `finish` · [40](../operations.en.md) · E41–47,68

5 / 5 / 6 · `fully_met ↔ unresolved cancelled_remainder failure cancel_not_proven stopped_only`

Race external completion and cancellation. Report completed, unresolved, unfinished and cancelled items separately. Normal settlement also requires process, control and effect checks.

### a62 · T09-02 · `task_control` · [36](../operations.en.md) · X23,52 E29–37 A21–23

5 / 20 / 24 · `authorized ↔ wrong_role missing_source stale_scope changed_grant revoked` · prefix `default strict` · cut `delegate control`

Check Main delegation and control in each mode. Test one-use Core approvals separately under strict. Selecting an executor grants no additional authority. Strong step-by-step control requires native execution.

### a63 · T08-01 · `task_query` · [25](../operations.en.md) · T27–29,38 E18,20

4 / 4 / 5 · `earlier ↔ second_created wrong_trigger repeated_trigger fresh_task`

Inspect a Task with one execution at the second creation boundary. Expose a new member only on valid commit and preserve evidence on the first execution.
