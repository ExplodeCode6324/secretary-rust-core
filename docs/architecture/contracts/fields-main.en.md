# WP06–WP07 · Main, window and work

[Types and transactions](fields-store.en.md) · [中文](fields-main.zh-CN.md) · [Model and tools](fields-runtime.en.md) · [Acceptance](../acceptance/index.en.md)

The initial trial uses real intake, model, tools, original reads, Work and local notifications. External execution, scheduling and semantic memory interfaces activate with their respective modules. Disabled capabilities cannot generate fictitious data or appear as usable tools.

## [Main](../modules/main.en.md) · Inputs and continuation

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Session | session_id ID, activity_generation N, last_foreground Utc? | Unique per domain. Foreground timestamp absent before activity. Ordinary progress never refreshes it. Derive active slot from Turn uniqueness |
| Input | input_id ID, session_id ID, source_id ID, origin Enum, accepted_at Utc, state Enum, turn_id ID?, disposition Ref?, withdrawal Ref? | Commit acceptance with original, source and receipt. Claimed requires a single owning turn. Handled retains ownership and disposition. Withdrawn requires evidence before claim. After claim restrict visibility and preserve responsibility |
| Pending review | input_seq Seq, input_id ID, potential_scope Ref, assessments [Ref] | Create atomically on accepting potentially changing input. Unique in domain input order with nonempty conservative scope. Each assessment binds scope, revision, evidence and Unrelated, Applied or NeedsDecision. Empty means unreviewed |
| Coverage | scope Ref, verified_through Seq, pending_ranges [Range], evidence [Ref] | Verify continuous coverage per intersecting scope. Range denotes unresolved input sequence intervals. Both unreviewed and pending decision block. Applied invalidates old requirements atomically. Check through latest relevant acceptance inside [dispatch](../modules/action.en.md) |
| Turn | turn_id ID, session_id ID, claims [ID], state Enum, step Ref?, grant_id ID, plan Ref, wait [Dependency], observed [Ref], disposition Ref? | Nonempty claims are the same relation as Input ownership. At most one Active per session. Nonterminal turns require a step. Only Parked has nonempty dependencies, cleared by kind, object and observed revision. Closed requires disposition and cannot reopen |
| Step | owner ID, ordinal N, generation N, binding Ref, predecessor Ref?, checkpoint Ref?, group Ref?, intent ObjectRef | Unique owner, ordinal and step generation. Replanning advances generation. Initial step has no predecessor. Bind checkpoint, unfinished group and residual intent to their original identity. Never reset allowance or reclaim across turns |
| Feedback | execution_id ID, kind Enum, subject_id ID, revision Pos, payload Ref, state Enum, input_id ID?, reason Ref? | After execution integration, unique first four fields. Question, Partial and Final bind question, delivery part and final outcome respectively. Commit Queued with observation. Linked creates one non-Master input and publishes atomically if required. Suppressed requires grounds |

## [Settings](../modules/settings.en.md) and [Context](../modules/context.en.md)

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Application | application_id ID, base_rev Pos?, candidate ObjectRef, state Enum, decision Ref?, activated_rev Pos? | After initialization compare the active base revision. Validate before activation. Only Activated produces a new active revision with pointer swap and event. Preserve rejection reason |
| Binding | settings Pos, instructions Pos, schema Digest, model Ref, policy Ref, tool_set ObjectRef | Bind settings, instructions, tools and model on a new turn. Policy includes grant mode, window and independent caps, reserves, send and retry limits. Default mode is default. auto_renew defaults off. Use restricted credential references only |
| Policy | mode Enum, config_window Pos?, input_cap Pos?, output_reserve Pos, reasoning_reserve N, tool_growth N, safety_margin N, send_allowance Pos, auto_renew Renewal?, retry_limit N, deadline Utc | Absent independent caps do not remove native limits. Only reserve reasoning separately when independently enforced. Renewal requires a positive increment, positive batch limit and overall deadline |
| Gate | grant_rev Pos, scope_rev Pos, visibility ID, evidence [Ref] | Check current authority at approval and actual use. Native reads also obey strict. Session read scope does not require external workspace integration |
| Residency | session_id ID, revision Pos, context_generation N, retained [ID], exits [Ref], reset_reason Enum? | Keep group order and exit revisions. Restart preserves window generation. Replanning changes only step generation. Register idle reset cause only after that capability exists |
| Checkpoint | slot CallSlot, base_rev Pos, revision Pos, inputs [ID], groups [ID], exits [Ref], status ContextStatus, manifest Ref?, mapping [WireSpan], policy Ref, health Ref, budget Ref, wire ObjectRef | Commit with Prepared on admission. WireSpan binds source, original range, transformation revision and message position. Only reversible originals in the actual request reduce gaps. On overflow keep wait evidence and verified exits without a permit |
| ContextStatus | schema_version Pos, revision Pos, context_generation N, reset_reason Enum?, crop_strategy Enum, safe_evicted_groups N, forced_evicted_groups N, has_unrestored_forced_history Bool, history_manifest ID?, available_recovery_tools [Text] | Measure the trusted block with the actual payload. Counts cover only whole groups exited here. Even none may have earlier forced gaps. Manifest matches checkpoint reference. List only usable or approvable tools on this request |
| Manifest | manifest_id ID, owner ID, revision Pos, visibility ID, members [Entry] | Freeze a manifest when gaps exist. Entry carries ordinal, group, source span and exit cause. Preserve prior forced origin. Mask restricted members to permitted disclosure. Paging grants no rights |

## [Work](../modules/conscious-work.en.md) and [local notifications](../modules/notification.en.md)

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Work | item_id ID, kind Enum, protection Enum, accepted_at Seq, basis [SourceSpan], scope ObjectRef, criteria [Criterion], due_at Utc?, next_attention_at Utc?, state Enum, proof [Ref], release Ref? | Distinguish tracking from commitment. Deduplicate by acceptance evidence and part. First promise requires nonempty criteria and registration before or with publication. Denied drafts cannot create obligations. A future or absent deadline never discharges work |
| Criterion | criterion_id ID, required ObjectRef, evidence [Ref], outstanding [Ref] | Track conditions and unresolved effects, deriving remaining work from current evidence. Omission or missing sources never discharge open Protected work. Fulfilled requires complete proof and Cancelled requires Master release |
| Notice | notice_id ID, origin Ref, purpose Ref, occurrence Ref, body ObjectRef, related [Ref], receipts [Ref] | Unique source, agreed purpose and authorized occurrence. Feedback notices use the original Feedback key. New calls cannot republish. Distinguish local publication, presentation per client and reading by Master. Return original time on retry |

## Commands and recovery

All writes use the [command envelope](fields-store.en.md). Bound common parameters are omitted. Check the receipt first for uncertain commits.

| Entry | Arguments → result | Refusal or recovery |
|---|---|---|
| main.accept | text / authorized source → input_id, tx_seq | Replay never recreates input. Changed payload conflicts. No Accepted without original |
| settings.stage / activate | candidate / application_id, expected_rev → application, active_rev? | Invalid candidate preserves current settings. Switching does not activate parked turns |
| turn.resume | turn_id, expected_rev, grant_id?, increment? → dependencies, grant | Renewal requires authorized predecessor and positive increment together. Duplicate commands cannot grant again. Clear dependencies individually |
| input.review | input_seq, scope, expected_rev, basis, decision → assessment, coverage | Master only. Main checks grants, pending ranges and current basis. Record the decision and business impact atomically. Reread stale state. Do not advance coverage before effect |
| turn.replan | command_id, turn_id, expected_rev, settings_rev → step, dependencies | Master chooses current compatible settings. Reconcile uncertain attempts and reuse saved results. Failed assembly preserves parking. Success closes invalid unsent slots and binds successor with original claims atomically |
| turn.end | command_id, turn_id, expected_rev, reason → disposition, residuals | Authorized blocked turn only. Reject missing reconciliation owner or isolation. Resolve input atomically at closure without releasing obligations or dispatching |
| conscious_query / conscious_update | filters, cursor? / op, target?, expected_rev?, basis, delta → page / item_id, rev, state | Noncreation requires target revision. Repair missing proof or reread on denial or conflict. Denied approval cannot publish a promise |
| master_notify | message, basis → notice_id | After restart check original authorization without inferring duplicates from text. Changed payload conflicts |
| task.control · reply | execution_id, question_id, revision, answer → control_id, stage | Requires executor integration. Retrieve original receipt on duplicate answer, reject stale replies and check uncertain delivery against the original control only |

**Initial trial checkpoint.** Restart after turn A saves a response, finishes its first tool and parks on capacity. Let turn B finish independently and replan A for a larger window. Verify turn_id, step generation, original response, spent approvals, remaining allowance and actual group order without reclaim or replay. Separately lose a local notification receipt after commit. Retrieve the same notice by original authorization and by command.
