# Architecture decisions

[Overview](../README.en.md) · [中文](architecture-decisions.zh-CN.md) · [Audit evidence](../../audit/README.en.md) · [Implementation differences](../../audit/implementation.en.md) · [Performance](../../audit/performance.en.md)

This page records historical reasons and replacement guarantees. D numbers identify choices. The tables that follow account for individual tools, original rule numbers and old states. The linked specifications govern operation. Revise the decision, module and acceptance assertion together whenever a guarantee changes.

Sources are [old main][M], the [tested freeze][F], [WP01 feedback](../../audit/README.en.md) and [archive checks](../../fix/2026-12-21-issue4-wp02/record.en.md). A, B, P and X refer to the audit. Counts apply only to the corresponding run. Costs below are design judgments. Performance and memory gains remain unmeasured.

## Choices and trade-offs

| ID · Prior intent and evidence | Decision and replacement | Cost accepted |
|---|---|---|
| D01 · [#150][old] [#151][split] envisaged continuity through renaming and migration. P04–05 show startup and write costs | Keep workflows, retire prerequisite renaming, inherited runtime dependencies and DTO compatibility. Use an [independent Rust process](../system/dependencies.en.md) | No automatic domain import. Process failures require restart |
| D02 · A01 helper and ACK protected durable acknowledgement but lost replies still needed reconciliation | Replace with [SQLite transactions and immutable CAS](../system/persistence.en.md), keeping one writer and idempotency | Publication and consistent snapshots span media. Keep writer transactions short |
| D03 · A02, B01–02b, B11 session-wide blocking affects unrelated work. Batch rejection could lose independent questions | [Main](../modules/main.en.md) separates independent inputs by turn and rechecks after parking. Core locates source units. Uncertain impact stays pending | Models propose meaning only. Ambiguity may delay dispatch. Keep direct resolution |
| D04 · A01, X02 require distinct execution detail, conversation and originals | Preserve logical streams. Strengthen cross-stream navigation, original pages and offline executor history in [Log](../modules/log.en.md) | Retain catalogs and references and recheck access on each page |
| D05 · A06, B04 ordinary eviction waited for maintenance and indexing while forced trimming could lack readback | Retire cycle gate. [Context](../modules/context.en.md) verifies each group. Forced mode relaxes only recency and is disabled during degradation | Pause the step if required content cannot fit |
| D06 · [Frozen prompt][hint] warned of possible cropping. 28 of 29 exits were mixed. In X02, 10 regressions showed no pre-answer reads. Causality unproven | [Requests](../modules/context.en.md) distinguish current strategy, missing pages and pending spans across turns. Settle by segment summary and separate withdrawals. Count checkpoints per boot. Warn at 10 and advise maintenance shutdown at 20 by default | Retain queryable cold segments and sent evidence. Prompts cannot guarantee comprehension |
| D07 · A04 mixes obligations and context. B05a exposes validation failures. Two acceptance paths complicate approval | [Working memory](../modules/consciousness.en.md) maintains segments automatically. Drop the separate Ledger and manual replacement. First commitment only via conscious_update → Work.accept. Confirmation cites receipt. Link dispute review separately | May add a tool round trip. Speech can escape registration. Preserve alignment follow-up and verify segment revisions |
| D08 · A04, X03, X05 historical statements, corrections and current facts may diverge | [World](../modules/world.en.md) records acceptance, both time axes and compensation. Never rejudge accepted facts from summaries | Conflicts remain pending. Derived content needs provenance |
| D09 · B05, B05a, P03 mixed accounting with model output, spreading failures | [Segment maintenance](../modules/maintenance.en.md) and [alignment](../modules/alignment.en.md) discover omissions independently from originals and restore older work on demand. Core allocates identities. [Indexes](../modules/index.en.md) catch up independently | More requests possible. Distinguish scanning, adoption, actual dispatch and effectiveness |
| D10 · A03 multiple waits and initialization branches guarded delivery | [Task](../modules/task.en.md) owns goals, [Scheduler](../modules/scheduler.en.md) triggers only. Type waits and deduplicate durably | Master decides overlap and missed occurrences |
| D11 · A07, B07–08 process exit and channel receipts differ in evidentiary value | [Execution](../modules/execution.en.md) checks criteria and [Executor](../modules/executor.en.md) preserves native identity. Authorized pure reads recheck access per page without approval. Register out-of-transaction reads separately | Require proof of effect-free reads. Lost contact after effects may require human review |
| D12 · A03, B06 repeated targets, uncertainty and grants interact. Counting the first edit as delivery can block revision | [Task](../modules/task.en.md) reserves by outcome. Allow multiple edits in the same execution only with explicit authority. [Action](../modules/action.en.md) separates process and effect. [Scope](../modules/scope.en.md) holds resources even after discontinuation while risk remains | Verify each preimage. Editing authority cannot repeat one-shot delivery |
| D13 · B03, P01–03 missing frame fields, estimation error and retry growth. Dynamic prefixes harmed reuse | [Provider](../modules/provider.en.md) verifies stable history and current trusted placement in actual encoding. Keep frame evidence, meter the sent body and save responses first. Only explicit renewal replaces expired unsent calls | Reject unsupported protocols. Understanding and cache benefits need measurement |
| D14 · A05 settings application could wait on semantic rebuild | [Settings](../modules/settings.en.md) switches active revision. Preserve sent versions and verify current grants | Retain decoders and isolate incompatible work |
| D15 · A01, B05b display limits broke evidence | [Client](../contracts/client-api.en.md) pins pages. [Notifications](../modules/notification.en.md) separate publication, display and reading. Independent [diagnostics](../contracts/diagnostics.en.md) | Support resynchronization and complete evidence |
| D16 · B09–11, X01–05 execution, judging and adaptation gaps differ | Isolate [measurement](../contracts/measurement.en.md). Redact normal logs. Add condition evidence and authorized model output in [fixture](../contracts/fixture.en.md). Rotate both before writes and retain originals | Master manages capacity. Mark loss unknown and preserve denominators and counterexamples |
| D17 · Master requests periodic window cleanup. A06 and B04 expose eviction dependency risks | [Soft reset](../modules/soft-reset.en.md) during idle after maintenance and checks, retaining minimal continuity. Keep separate from pressure cropping and ordinary exit | Cleanup costs resources and defers on missing proof. Benefits await measurement |
| D18 · D08 facts must support aliases, devices, custody and capability discovery. B06 exposes risks in effect evidence | [World](../modules/world.en.md) supplies entities and registration, [Executor](../modules/executor.en.md) live capabilities. Check grants and effects separately | Probes take time. Ambiguity or unobservable capability can pause dispatch |

### v7 · Earlier evidence and revised choices

**D06, D13.** Legacy [Stage E][stageE] observed different cache behavior for Secretary and pi. Both [main][prefixMain] and the [frozen build][prefixFrozen] already assembled host context before current input. See [origin verification][carrier] and [#123 regression tests][prefixTest]. Retain stable placement and verification. A legacy internal user role with host markers establishes host provenance only. It cannot prove model-visible priority under a new protocol. Remove the v6 dynamic system-header fallback. Check the [sent sequence](../contracts/measurement.en.md) independently of cache hits.

**D03, D05, D09, D17.** Parking creates no window branch. [Closure events](../modules/context.en.md) order groups while source and correction history govern requirements. Keep forced-crop health gates and pending spans through disabled maintenance. Reset other history only when questions are isolatable. Reuse valid incremental proofs and retain independent periodic rediscovery at the cost of local capacity waits and scanning.

**D01, D02, D04, D15, D16.** [Store](../system/persistence.en.md) owns formats and object composition. Freeze logical bytes and list versions and release physical reads. Apply proactive log watermarks while keeping originals. Costs include migration space, resync and possible observation gaps. Unavailable headless credentials affect dependent capabilities. Recheck via [World](../modules/world.en.md) and current grants.

[stageE]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/fix/archive/evidence/issue122-capability/stage-e.md#L208
[prefixMain]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/pi_secretary/src/main-loop.ts#L900-L904
[prefixFrozen]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/main-loop.ts#L855-L859
[carrier]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/turn-context.ts#L13-L45
[prefixTest]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/test_case/offline/issue123/request-stability.test.ts#L24-L229

## Disposition of Main tools

[Old main][mt] and [freeze][ft] each define 16 tools statically. Map them to [14 new tools](../modules/main.en.md) and direct administration. Names carry no compatibility promise.

| Old entry | Replacement and boundary |
|---|---|
| memory_state, memory_update | conscious_query, conscious_update survive working view outages |
| memory_candidate_resolve | conscious_update for items, world_propose for facts. Required approvals via administration |
| memory_search, memory_list, memory_read | Separate world_search from log_recall. log_list and log_read ensure unindexed access |
| memory_propose_change, memory_undo_change | world_propose for proposals and compensation under current grants |
| scope_import, scope_query | Owner import in admin UI, task_query discovers granted scopes |
| task_propose, task_query, task_control | task_create, task_query, task_control without implicit redispatch |
| schedule_wakeup, cancel_wakeup | schedule_create, schedule_control with new schedule_query |
| MasterInteract | master_notify publishes locally only |

[hint]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/instructions.ts#L23
[mt]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/pi_secretary/src/main-tools.ts
[ft]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/main-tools.ts
[old]: https://github.com/ExplodeCode6324/Secretary/issues/150
[split]: https://github.com/ExplodeCode6324/Secretary/issues/151

The numbering follows the old [main rules][M] and [frozen rules][F]. Both have 26 entries. Rules 12 and 13 change scope. Main required a complete cycle for new exits. The frozen version limits this requirement to ordinary exits and uses separate evidence for overflow trimming. Distinguish pressure assessment, actual removal and the transmitted request in the [frozen prompt and eviction guidance][P] and [diagnostic contract][D]. These decisions specify what WP03 should test. No Rust test results are implied.

**Keep** preserves a guarantee in a fresh implementation. **Rewrite** changes behavior or ownership. **Retire** cancels the old constraint while identifying any independently protected facts. A, B, X and P refer to WP01. Target contracts appear in [storage](../system/persistence.en.md), [runtime](../modules/execution.en.md), [memory](../modules/context.en.md) and [acceptance](../contracts/invariants.en.md).

## Decisions by rule

| Original rule | Decision · basis | Owner, rationale and replacement checks |
|---|---|---|
| 01 Single writer | Keep · A01 | Storage holds exclusive write ownership per domain. Reject a second writer, lost ownership or a closed store. Serialized SQLite transactions replace the helper. |
| 02 Durable confirmation | Keep · A01 P04 | Storage publishes only after commit. Look up the original command after a lost receipt to avoid a second application. Drop the custom journal pipe ACK. |
| 03 Immutable originals | Keep · A01 | CAS publishes before references. Reject link substitution, truncation and equal-length corruption. Locate affected sources. Orphans cannot prove domain commit. |
| 04 Successful responses | Keep · A02 | Call saves a complete successful response before tools run under stable identities. After a crash reuse the saved response and look up receipts for executed tools. |
| 05 Model retries | Rewrite · B01 B02a B02b P03 | Call counts attempts across restarts. Use bounded backoff only for safe, transient failures. Separate budget yield, denial, capacity and uncertain transmission. Drop the fixed three tries and session-wide block. |
| 06 Approval | Rewrite · A03 A05 | Allow in-scope pure reads in both modes. In strict check each native write, delegation, control, notice and first commitment against displayed digest, target and revision. Never remember approvals. Invalid grants cannot dispatch. |
| 07 Pending effects | Rewrite · A03 B06 | Action preserves target evidence before and after and supports verification. Verify a write or its absence before relying on it. Record partial effects separately. Unverified disposition cannot justify retries. Unknown liveness keeps affected resources fenced. Master may discontinue follow-up with uncertainty retained, without normal settlement. |
| 08 Process launch | Rewrite · A03 A07 | Action records the attempt and available identity first. Execution binds later native session details by attempt. Reconcile unless non-start is proven. Drop the custom launch frame. Exit code cannot prove target effects. |
| 09 Execution root | Keep · A03 | Execution pins Scope revision and root. Edits affect future executions. Include occupied old roots in conflict checks and prevent conflicting concurrent writes. |
| 10 Isolation | Keep · A03 A07 B07 | Scope and Executor enforce boundaries in both modes. Reject escapes, including links, and access to other workspaces, private Core data, credentials or protected services. Unclear declarations cannot establish isolation. |
| 11 Command identity | Keep · A01 | Deduplicate by principal, action and canonical payload. Reject conflicting intent under the same key. Commit the first mutation atomically. Check durable progress after interruptions to long operations before considering another key. |
| 12 Maintenance | Rewrite · A04 B05 | Maintenance saves segments and successes against frozen sources. Fill only missing parts after extraction failure. Pending proposals remain undecided. Cycle progress no longer grants eviction. |
| 13 Eviction | Rewrite · A06 B04 | Context checks provenance, current permissions, actual direct access and whole protocol groups. Record one effective removal map. Drop cycle and index watermark gates. Disable forced steps during degradation, including mixed paths. Trimming cannot confer maintenance success. |
| 14 Internal changes | Rewrite · A03 A04 X05 | World distinguishes manual and evidenced automatic acceptance. Main needs valid Master evidence to compensate same-session automatic acceptance. Master can compensate any conflict-free batch. Both check versions and successors. Scope expansion requires explicit Master direction. Commit domain change and receipt atomically. Forbid the local commit shortcut for external effects. |
| 15 Sync | Keep · A01 | Log binds principal, domain, restore epoch and transaction position. Deliver whole changes or explicitly invalidate for refresh. Reject old cursors after a divergent restore. |
| 16 Timed wake | Keep · A01 | Schedule firing and unique Main enqueue commit together. Only pending wakes accept cancellation. Repeated ticks cannot enqueue twice. A timer lacks Master identity. |
| 17 Notification | Rewrite · A01 B02b | Notification separates channel acceptance, per-client presentation and first read. External delivery uses Action when enabled. Drop fixed four-attempt redelivery. Lost contact cannot mean read. |
| 18 Transition table | Retire · A01 A03 | Drop runtime admission by legacy JSON state pairs. Each domain checks prior state, revision and evidence through typed commands. Reject illegal combinations and check relationships on offline restore. |
| 19 Guidance | Rewrite · A03 A07 B08 | Execution links guidance to affected turns. Native continuation reconciles old responses and new guidance first. Record observable external stages independently. Missing confirmation remains unknown without fabricated adoption or automatic failure. |
| 20 Items and commitments | Rewrite · A04 B05a | conscious::work independently saves sources, revisions and outstanding obligations from first acceptance. Deduplicate stable operations. Task progress cannot settle obligations automatically. Reopening requires newer Master evidence. |
| 21 Bounded projection | Keep · A04 B05b | The working view may omit entries. conscious::work provides complete versioned reads. Reads leave activity unchanged. Drop fixed slot and byte counts while retaining provable page completeness. |
| 22 Conditions | Keep · A03 P04 | Schedule distinguishes met, unmet and unknown by observation. Recheck before dispatch. Stable result, reason, fingerprint and evidence leave revisions unchanged and suppress repeated notices. |
| 23 Frozen reads | Keep · A04 A06 X03 | Log and World pin membership, rechecking access, withdrawal and integrity per page. Empty pages can continue. Old references, caches and indexes cannot restore withdrawn text. Tasks lack Main's read privileges. |
| 24 Supplemental reads | Rewrite · A04 X02 | Maintenance distinguishes supplemental and required coverage. Mark unread gaps and revalidate evidence before publication. Reading proves neither fact acceptance, full processing nor eviction. |
| 25 Alignment repair | Rewrite · A04 B05 | Alignment proposes repairs against verified sources, prior revisions and event bounds. Target owners reject stale writes. Drop legacy journal frame ordering. Review cannot overwrite failure records or change residency. |
| 26 RFC research | Rewrite · A03 B06 X04 | Retire the dedicated proposal format. If research tools are offered, Action binds network attempts, hits, verification and originals to one execution. Reject borrowed evidence. Reconcile lost contact before proceeding and never resend unknown operations. |

## What each old state permits next

The [main catalog][CM] and [frozen catalog][CF] match across 8 machines, 44 states and 96 transition records. The [generic guard][G] constrained state pairs for Input, Execution and Operation only. It cannot establish enforcement of every guard. The left column uses the old names. The right maps behavior, combining equivalent waits with typed reasons and dependencies. This mapping defines no legacy data import protocol.

| Original object and states | Target owner, transition evidence and simplification |
|---|---|
| Input · ACCEPTED / CLAIMED / HANDLED / WITHDRAWN | Main allows claim or withdrawal after acceptance. Resume a bound Turn from its checkpoint. Close only on durable handling evidence. Withdrawal after claim restricts source use and triggers revalidation. Existing effects still need reconciliation. |
| Execution · CREATED / READY / DISPATCHING / RUNNING | Execution starts Ready. On successful recheck commit Running with a start Action. Verify delivery through that Action. Check the same attempt after restart. |
| Execution · WAIT_PRECONDITION / WAIT_DECISION / WAIT_AUTH / RESULT_UNKNOWN / CANCEL_REQUESTED | Waiting retains condition, decision, grant or reconciliation dependencies. Cancellation is a control request, entering Waiting only when confirmation is needed. Require a valid observation, user decision, current grant, verification or stop evidence as applicable. Settle completion races with actual results. |
| Execution · SUCCEEDED / FAILED / CANCELLED / EXPIRED | Finished retains outcome and reason. The new Discontinued lets Master end follow-up while keeping fences, with no mapping to prior success or failure. Verify delivery, definite failure or effective cancellation. Expiry can cancel before dispatch. After dispatch verify cancellation and effects. Continue through a new linked execution. |
| Operation · PREPARED / WAIT_AUTH / AUTHORIZED | Action uses Planned with approval evidence. Even valid grants require a final check. Abort before dispatch and invalidate grants. Purely local changes may settle in the same transaction. |
| Operation · DISPATCHED / RESULT_UNKNOWN / SUCCEEDED / FAILED / CANCELLED | After InFlight, settle on evidence or enter Reconciling. Settled holds known results. Aborted covers pre-dispatch cancellation. Establish effects and process state independently. Remove compatibility edges for legacy authorization recovery and World redispatch. |
| Authorization · PENDING / APPROVED / REJECTED / REVOKED / EXPIRED / CONSUMED | Approval grants or denies pending requests on matching decisions. Combine revocation and expiry in Invalidated with reasons. Consume once in the dispatch transaction. Invalidated or spent grants require a new request. |
| AttachmentImport · PENDING / READY / FAILED | Optional import belongs to the Log source interface. Reserve capacity and verify CAS before use. Release reservations on definite failure. Reconcile uncertainty by original ID. Reject explicitly when unavailable. |
| Feedback · QUEUED / DELIVERED / HANDLED / SUPPRESSED | Main atomically links queued feedback to one input. Derive progress from that input. Suppress obsolete prompts with a reason to avoid a second handling state. |
| MemoryItemState · OPEN / COMPLETED / CANCELLED | conscious::work appends evidenced progress to Open. Fulfillment of scope yields Fulfilled and authorized cancellation yields Cancelled. Rule 20 governs reopening. |
| MemoryCommitment · OPEN / COMPLETED / CANCELLED | conscious::work also governs these transitions under rule 20. Keep evidence of acceptance and fulfillment criteria independently of the working view and task outcome. |

If enabled, [image attachments][I] retain capacity reservation, verification of originals and active input protection. Keep K=0, with metadata only on later turns until explicit reuse. Check for pending delivery and conflicts before withdrawal. Keep read-only diagnostics and stable request evidence. Retire mandatory memory recomputation on configuration upgrades, old DTOs and replica synchronization prerequisites (A05). [Acceptance](../contracts/invariants.en.md) adds direct readback, local recovery, truthful capabilities and complete paging guarantees.

[M]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/invariants.md
[F]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/invariants.md
[P]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md
[D]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/diagnostics-contract.md
[CM]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/state_machine/catalog.json
[CF]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/state_machine/catalog.json
[G]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/state-transitions.ts#L22-L46
[I]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/attachments.md
