# WP06–WP07 · Main, window and work

[Types and transactions](fields-store.en.md) · [中文](fields-main.zh-CN.md) · [Model and tools](fields-runtime.en.md) · [Acceptance](../acceptance/index.en.md)

The initial trial uses real intake, model, tools, original reads, Work and local notifications. External execution, scheduling and semantic memory interfaces activate with their respective modules. Disabled capabilities cannot generate fictitious data or appear as usable tools.

## [Main](../modules/main.en.md) · Inputs and continuation

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Session | session_id ID, activity_generation N, last_foreground Utc?, last_class Enum?, consecutive N, foreground_batches N, ready_heads [Ref] | Unique per domain. Time absent before foreground activity. Progress leaves it unchanged. Turn enforces the active slot. Persist last class, consecutive and foreground batches and ready heads with claims. Recover by [fairness rules](../system/dependencies.en.md) |
| Input | input_id ID, session_id ID, source_id ID, origin Enum, accepted_at Utc, state Enum, turn_id ID?, disposition Ref?, withdrawal Ref? | Commit acceptance with original, source and receipt. Claimed requires a single owning turn. Handled retains ownership and disposition. Withdrawn requires evidence before claim. After claim restrict visibility and preserve responsibility |
| Pending review | input_seq Seq, input_id ID, potential_scope Ref, assessments [Ref] | Create atomically on accepting potentially changing input. Unique in domain input order with nonempty conservative scope. Each assessment binds scope, revision, evidence and Unrelated, Applied or NeedsDecision. Empty means unreviewed |
| Coverage | scope Ref, verified_through Seq, pending_ranges [Range], evidence [Ref] | Check intersections through latest acceptance. Range denotes unresolved inputs. Absent or undecided assessments block. Commit Applied with creation and binding or with freezing superseded requirements. Recheck in the [dispatch](../modules/action.en.md) transaction |
| Assessment | input_seq Seq, scope Ref, revision Pos, rule Ref, basis [SourceSpan], proposal Ref?, decision Enum, affected [Ref] | [Main](../modules/main.en.md) validates. Trace structural rules, Saved proposals or human decisions. Resolving a new object cannot clear other scopes |
| AuthorizationManifest | authorization_id ID, origin Ref, revision Pos, basis [SourceSpan], entries [Entry] | Unique by domain and original authorization chain. Preserve revisions. Resolve from authoritative requirements without model keys or text similarity |
| AuthorizationManifest.Entry | delivery_id ID, kind Enum, target Ref, requirement_rev Pos, occurrence_id ID, predecessor Ref? | Pin item and occurrence by explicit condition, canonical target and authorized order. Preserve identity on rebinding. Check predecessors on additions. Shared with [Task](../modules/task.en.md) across tasks |
| Turn | turn_id ID, session_id ID, claims [ID], state Enum, step Ref?, grant_id ID, plan Ref, wait [Dependency], observed [Ref], disposition Ref? | Nonempty claims are the same relation as Input ownership. At most one Active per session. Nonterminal turns require a step. Only Parked has nonempty dependencies, cleared by kind, object and observed revision. Closed requires disposition and cannot reopen |
| Step | owner ID, ordinal N, generation N, binding Ref, predecessor Ref?, checkpoint Ref?, group Ref?, intent ObjectRef | Unique owner, ordinal and step generation. Replanning advances generation. Initial step has no predecessor. Bind checkpoint, unfinished group and residual intent to their original identity. Never reset allowance or reclaim across turns |
| Feedback | execution_id ID, kind Enum, subject_id ID, revision Pos, payload Ref, state Enum, input_id ID?, reason Ref? | After execution integration, unique first four fields. Question, Partial and Final bind question, delivery part and final outcome respectively. Commit Queued with observation. Linked creates one non-Master input and publishes atomically if required. Suppressed requires grounds |

## [Settings](../modules/settings.en.md) and [Context](../modules/context.en.md)

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Application | application_id ID, base_rev Pos?, candidate ObjectRef, state Enum, decision Ref?, activated_rev Pos? | After initialization compare the active base revision. Validate before activation. Only Activated produces a new active revision with pointer swap and event. Preserve rejection reason |
| Binding | settings Pos, instructions Pos, schema Digest, model Ref, policy Ref, tool_set ObjectRef | Bind settings, instructions, tools and model on a new turn. Policy includes grant mode, window and independent caps, reserves, send and retry limits. Default mode is default. auto_renew defaults off. Use restricted credential references only |
| Policy | mode Enum, config_window Pos?, input_cap Pos?, output_reserve Pos, reasoning_reserve N, tool_growth N, safety_margin N, send_allowance Pos, auto_renew Renewal?, retry_limit N, call_timeout_ms Pos | Native limits still apply without an input cap. Deduct reasoning separately only if independent. Compute each logical deadline at first Prepared. Neither retries nor replans extend it |
| Renewal | increment Pos, max_batches Pos, renewal_window_ms Pos | No renewal by default. Pin the absolute automatic renewal horizon at first grant issuance. Successors cannot roll it forward |
| Gate | grant_rev Pos, scope_rev Pos, visibility ID, evidence [Ref] | Recheck grants, sources and scope per page in every mode. Pure reads including out-of-transaction queries need no individual approval. Mixed or unknown effects never qualify |
| Residency | session_id ID, revision Pos, context_generation N, retained [ID], exits [Ref], reset_reason Enum? | Keep group order and exit revisions. Restart preserves window generation. Replanning changes only step generation. Register idle reset cause only after that capability exists |
| Checkpoint | slot CallSlot, base_rev Pos, revision Pos, inputs [ID], groups [ID], exits [Ref], status ContextStatus, manifest Ref?, mapping [WireSpan], policy Ref, health Ref, budget Ref, wire ObjectRef | Commit with Prepared on admission. WireSpan binds source, original range, transformation revision and message position. Only reversible originals in the actual request reduce gaps. On overflow keep wait evidence and verified exits without a permit |
| ContextStatus | schema_version Pos, revision Pos, context_generation N, reset_reason Enum?, crop_strategy Enum, safe_evicted_groups N, forced_evicted_groups N, has_unrestored_forced_history Bool, history_manifest ID?, available_recovery_tools [Text] | Meter with sent payload. Separate current group counts from boot counts. Visible pending spans set the flag even with none and temporary full inclusion. List only available tools |
| Manifest | manifest_id ID, owner ID, revision Pos, visibility ID, root Ref, pending_rev Pos, assembly_delta Ref | Omit only without missing pages, pending spans or disclosable unavailable items. Shared segmented roots locate ordered groups, sources, spans, exit reasons and historical checkpoints. Page cold segments on demand |
| ForcedExit | checkpoint_id ID, owner ID, boot_id ID, ranges [Ref], pending [Ref], settlements [Ref] | Commit new forced exits once including Capacity without Call. Settle only frozen and successfully processed intersections. Withdrawal marks unavailability separately. Temporary grant loss leaves work pending |
| ForcedBoot | boot_id ID, count N, thresholds Ref, level Enum | Freeze 0 < warning < maintenance shutdown advice at boot, initially 10 and 20. Count each new forced checkpoint atomically. Only restart resets the counter. Pending work survives |

## [Work](../modules/conscious-work.en.md) and [local notifications](../modules/notification.en.md)

| Object | Logical fields | Guards and atomicity |
|---|---|---|
| Work | item_id ID, kind Enum, protection Enum, accepted_at Seq, basis [SourceSpan], scope ObjectRef, criteria [Criterion], due_at Utc?, next_attention_at Utc?, state Enum, proof [Ref], release Ref? | Distinguish tracking from commitment. Deduplicate by acceptance evidence and part. First promise requires nonempty criteria and registration before or with publication. Denied drafts cannot create obligations. A future or absent deadline never discharges work |
| Criterion | criterion_id ID, required ObjectRef, evidence [Ref], outstanding [Ref] | Track conditions and unresolved effects, deriving remaining work from current evidence. Omission or missing sources never discharge open Protected work. Fulfilled requires complete proof and Cancelled requires Master release |
| NoticeBasis | sources [SourceSpan], selector Ref? | Require nonempty sources. selector references only a registered Work criterion or AuthorizationManifest.Entry and its revision. Require it for multiple items from one source. Verify original, rights, purpose and occurrence. Models cannot assign identities |
| Notice | notice_id ID, origin Ref, purpose Ref, occurrence Ref, body ObjectRef, related [Ref], receipts [Ref] | Reminder origin, purpose and occurrence reference authorization_id, delivery_id and occurrence_id respectively, unique together. Feedback notices retain the Feedback key. Separate local publication, display and Master read. Return original time on retry |

## Commands and recovery

All writes use the [command envelope](fields-store.en.md). Bound common parameters are omitted. Check the receipt first for uncertain commits.

| Entry | Arguments → result | Refusal or recovery |
|---|---|---|
| main.accept | text / authorized source → input_id, tx_seq | Replay never recreates input. Changed payload conflicts. No Accepted without original |
| settings.stage / activate | candidate / application_id, expected_rev → application, active_rev? | Invalid candidate preserves current settings. Switching does not activate parked turns |
| turn.resume | turn_id, expected_rev, grant_id?, increment? → dependencies, grant | Renewal requires authorized predecessor and positive increment together. Duplicate commands cannot grant again. Clear dependencies individually |
| input.review | input_seq, scope, expected_rev, basis, decision → assessment, coverage | Master only. Main checks grants, pending ranges and current basis. Record the decision and business impact atomically. Reread stale state. Do not advance coverage before effect |
| Main.assess | input_seq, scope, expected_rev, basis, decision → assessment, coverage | Host internal only. No model tool or client write access. Recheck original scope and retain unresolved portions |
| turn.replan | command_id, turn_id, expected_rev, settings_rev → step, dependencies | Master chooses current compatible settings. Reconcile uncertain attempts and reuse saved results. Failed assembly preserves parking. Success closes invalid unsent slots and binds successor with original claims atomically |
| turn.end | command_id, turn_id, expected_rev, reason → disposition, residuals | Authorized blocked turn only. Reject missing reconciliation owner or isolation. Resolve input atomically at closure without releasing obligations or dispatching |
| conscious_query / conscious_update | filters, cursor? / op, target?, expected_rev?, basis, delta → page / item_id, rev, state | Noncreation requires target revision. Repair missing proof or reread on denial or conflict. Denied approval cannot publish a promise |
| master_notify | message Text, basis NoticeBasis → notice_id | Core maps basis uniquely to authorization, item and occurrence. Hold ambiguity, reject conflicting payloads and look up lost receipts by original key |
| task.control · reply | execution_id, question_id, revision, answer → control_id, stage | Requires executor integration. Retrieve original receipt on duplicate answer, reject stale replies and check uncertain delivery against the original control only |

**Initial trial checkpoint.** Restart after turn A saves a response, finishes its first tool and parks on capacity. Let turn B finish independently and replan A for a larger window. Verify turn_id, step generation, original response, spent approvals, remaining allowance and actual group order without reclaim or replay. Separately lose a local notification receipt after commit. Retrieve the same notice by original authorization and by command.
