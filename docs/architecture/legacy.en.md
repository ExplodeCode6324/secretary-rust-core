# Which guarantees carry into Rust Core

[Architecture](README.en.md) · [中文](legacy.zh-CN.md) · [Implementation audit](../audit/implementation.en.md) · [Failures and feedback](../audit/README.en.md)

The numbering follows the old [main rules][M] and [frozen rules][F]. Both have 26 entries. Rules 12 and 13 change scope. Main required a complete cycle for new exits. The frozen version limits this requirement to ordinary exits and uses separate evidence for overflow trimming. Distinguish pressure assessment, actual removal and the transmitted request in the [frozen prompt and eviction guidance][P] and [diagnostic contract][D]. These decisions specify what WP03 should test. No Rust test results are implied.

**Keep** preserves a guarantee in a fresh implementation. **Rewrite** changes behavior or ownership. **Retire** cancels the old constraint while identifying any independently protected facts. A, B, X and P refer to WP01. Target contracts appear in [storage](storage.en.md), [runtime](runtime.en.md), [memory](memory.en.md) and [acceptance](acceptance.en.md).

## Decisions by rule

| Original rule | Decision · basis | Owner, rationale and replacement checks |
|---|---|---|
| 01 Single writer | Keep · A01 | Storage holds exclusive write ownership per domain. Reject a second writer, lost ownership or a closed store. Serialized SQLite transactions replace the helper. |
| 02 Durable confirmation | Keep · A01 P04 | Storage publishes only after commit. Look up the original command after a lost receipt to avoid a second application. Drop the custom journal pipe ACK. |
| 03 Immutable originals | Keep · A01 | CAS publishes before references. Reject link substitution, truncation and equal-length corruption. Locate affected sources. Orphans cannot prove domain commit. |
| 04 Successful responses | Keep · A02 | Call saves a complete successful response before tools run under stable identities. After a crash reuse the saved response and look up receipts for executed tools. |
| 05 Model retries | Rewrite · B01 B02a B02b P03 | Call counts attempts across restarts. Use bounded backoff only for safe, transient failures. Separate budget yield, denial, capacity and uncertain transmission. Drop the fixed three tries and session-wide block. |
| 06 Approval | Rewrite · A03 A05 | Approval validates display digest, scope, target and revision. Allow by default. Explicit strict mode requires individual native approval without a remembered bypass. Changes invalidate stale grants at dispatch. |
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
| 20 Items and commitments | Rewrite · A04 B05a | Ledger independently saves sources, revisions and outstanding obligations from first acceptance. Deduplicate stable operations. Task progress cannot settle obligations automatically. Reopening requires newer Master evidence. |
| 21 Bounded projection | Keep · A04 B05b | Consciousness may omit entries. Ledger provides complete versioned reads. Reads leave activity unchanged. Drop fixed slot and byte counts while retaining provable page completeness. |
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
| MemoryItemState · OPEN / COMPLETED / CANCELLED | Ledger appends evidenced progress to Open. Fulfillment of scope yields Fulfilled and authorized cancellation yields Cancelled. Rule 20 governs reopening. |
| MemoryCommitment · OPEN / COMPLETED / CANCELLED | Ledger also governs these transitions under rule 20. Keep evidence of acceptance and fulfillment criteria independently of the board and task outcome. |

If enabled, [image attachments][I] retain capacity reservation, verification of originals and active input protection. Keep K=0, with metadata only on later turns until explicit reuse. Check for pending delivery and conflicts before withdrawal. Keep read-only diagnostics and stable request evidence. Retire mandatory memory recomputation on configuration upgrades, old DTOs and replica synchronization prerequisites (A05). [Acceptance](acceptance.en.md) adds direct readback, local recovery, truthful capabilities and complete paging guarantees.

[M]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/invariants.md
[F]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/invariants.md
[P]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md
[D]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/diagnostics-contract.md
[CM]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/state_machine/catalog.json
[CF]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/state_machine/catalog.json
[G]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/state-transitions.ts#L22-L46
[I]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/attachments.md
