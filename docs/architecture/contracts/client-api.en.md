# Local client and synchronization protocol

[Architecture](../README.en.md) · [中文](client-api.zh-CN.md) · [D15](../decisions/architecture-decisions.en.md)

The local process serves authenticated, versioned requests and an event stream. Version one uses length-prefixed UTF-8 JSON over a restricted local socket. TUI, automation and benchmark share application entry points. If the socket fails the launcher still reads stderr, exit cause and version. The domain owner grants administrative rights and separate read-only observer rights. No public listener.

| Entry | Request and visible result |
|---|---|
| Lifecycle | Launch with isolated domain and settings. status returns version, domain, restore epoch, ready capabilities and faults. stop quiesces work and returns outstanding items. Check status after restart |
| command / receipt | Protocol version, domain, command_id, intent, target and applicable expected_rev. Return acceptance, ID, revision, tx_seq or explicit rejection. Query timeouts by original key. Unacknowledged input remains a local draft |
| snapshot / sync | Consistent snapshot and transaction watermark. Resume by domain, restore epoch, principal, grant filter and watermark. Apply whole transactions and ignore duplicates. Invalidate and resnapshot oversized transactions. Clear affected caches and resync on gaps, forks or changed access |
| log.list / log.read / evidence.list | Follow [history paging](../modules/log.en.md). Pin evidence revision and membership, include count, range, page digest, full set digest and end marker. Distinguish projection omissions, gaps, withdrawals and unknowns. Do not certify incomplete proof. Display bounds never cap evidence |
| sync / evidence.list · fixture | [Answer and trace projections](fixture.en.md). Submitters read their published replies. Observers page authorized events, detail segments and coverage. No control or acknowledgment |

**Restricted views.** Examples below use a fully authorized connection. Restricted connections receive opaque tx_seq, watermarks, events and references. Counts and digests cover the authorized projection only. sync · answers pins a published body by answer_event, answer_rev and opaque answer_source_id. Bind answer_cursor to the next byte and original view. Page on UTF-8 boundaries within negotiated frame limits. Require done, matching length and digest and continuous pages for completeness. Recover the same answer via snapshot after oversized transaction invalidation. Recheck missing pages or rights changes without skipping or mixing revisions.

**Separate capabilities.** session.speak_as_master grants only scoped speech, own receipts and related replies. Human controls below also require admin.control and object rights. observe.readonly allows only granted observation views. Model bodies additionally require observe.model_output, enabled capture and page-level source access. Test principals cannot invoke administrative controls via text, tool requests or asserted roles.
| diagnose | Trace health, capacity, outcome, pending actions, native continuation, attempts and first cause by correlation ID. Reads never trigger maintenance, refresh business activity or disclose secrets |

Preserve continuous Main conversation, streaming previews, original pages, settings, instructions, per-object continuation, verification and approval. Keep TUI input, history and nonmodal fault bar visible. Distinguish queued, claimed, preview, published and unresolved. Add delegation, catalog, evidence, replies, steering and cancellation with tasks, then wakes, missed occurrences and notifications with scheduling and provenance, corrections and retractions with semantic features. Show why capabilities are disabled. Replace session-wide resume with object-specific continuation. Defer images, outbound push, research tools and full graphical clients. No promise of old command spelling, wire compatibility or migration.

**Streaming.** Label previews as unpublished drafts from the first fragment, including after reconnect. When zero exposure is required, buffer the entire candidate server-side within output limits from generation start and send progress only. Never wait for a keyword to interrupt output. Show the approval scope and required evidence separately. On uncertain visibility withhold generated text and show only Core confirmation from a [Work](../modules/conscious-work.en.md) receipt or a nonacceptance disposition. Prose cannot accept commitments. Recognition of all wording is not guaranteed.

Recover formal replies from committed events only. Separately show accepted commitments awaiting a reply by receipt. Clear draft displays on denial, revocation, expiry or mismatch. Already seen previews cannot be recalled. Authorized diagnostics show original input_seq, potential scope, gaps and input.review. For a closed item with linked review show the historical outcome, current dispute and disposition route together.

## Protocol and direct controls

Frame each JSON object with its byte length as a 4-byte unsigned big-endian integer. Bind principal through local identity and paired credentials, ignoring self-asserted roles. Negotiate protocol version, domain, restore_epoch, takeover_id, maximum frame size, capabilities and grants. Reject malformed or oversized frames before acceptance. Page large results. IDs below are illustrative.

```json
{"v":1,"domain_id":"d1","restore_epoch":3,"takeover_id":"k7","command_id":"c9","op":"main.accept","args":{"text":"列出未完成的承诺"}}
```

```json
{"v":1,"domain_id":"d1","restore_epoch":3,"takeover_id":"k7","command_id":"c9","result":"Accepted","input_id":"i42","revision":1,"tx_seq":81}
```

Separate reads and writes. Queries never create domain activity. Errors include type, correlation, permitted evidence, verification requirement and next entry. Conflict requires rereading, Unknown requires lookup by original identity, Denied withholds sensitive fields and Unsupported names missing capability. Reject commands from stale restore epochs before resync. Clients must not retry uncertain commands with new keys.

| Human control | Evidence and effect |
|---|---|
| turn.replan / turn.end | Master replans or ends by original turn revision. [Turn rules](../modules/main.en.md) preserve claims, usage and pending checks |
| input.review | Master resolves relevance by source sequence, scope, basis and expected revision. Main verifies. Apply correction and freeze prior dispatch atomically. No blanket clearance |
| task.control · reply | Bind reply to execution, question and revision. Reconcile the original control on replay. No fresh reply on uncertain delivery |
| turn.reply / resume, call.abandon | Question ID, revision and explicit answer, or prior call and confirmation of unknown risks. Abandonment does not mean zero charge |
| call.renew | Only Master may specify predecessor [Call](../modules/provider.en.md) slot, expected revision and basis. Authorize a fresh deadline only after closure for expiry with zero sends. Retry, replanning and quota renewal confer no such right |
| approval.decide, scope.import / revise, settings.stage / activate | Direct Master decision with target revision, scope and display digest. No model proxy signature |
| schedule.resolve, execution.discontinue, turn.discontinue | Master identifies missed occurrence and skip or catch-up, or confirms exhausted checks, outstanding items and risk digest. Follow [Execution](../modules/execution.en.md) and [Scope](../modules/scope.en.md). No manual fence erasure |
| action.verify, task.control, notification.acknowledge | Bind original object, question or attempt and actor. Verification cannot rerun an effect. Presentation never implies reading |
| log.withdraw, world.decide, conscious.resolve | Check source grants, target revision and successors. Withdrawal immediately restricts reads. Facts and obligations remain with their owners |

**Acceptance.** Disconnect after commit before acknowledgement and retrieve the same input by key on reconnect. Cross a large transaction during sync and verify no partial changes enter an older snapshot. Try altered payload, stale grant and stale restore epoch separately and verify conflict, denial and resynchronization.

## Allowance controls

On turn.resume or execution.resume Master may explicitly supply grant_id (predecessor), expected_rev, increment and command_id. Return QuotaGranted, successor grant ID and remaining dependencies. Ordinary resume adds no quota. maintenance.reauthorize requires original job ID, revision, repair basis and successor limits. Direct administration only. Show grant origin, consumption and increment. Look up receipts on timeout. See [native continuation](../modules/agent-runtime.en.md) and [maintenance reauthorization](../modules/maintenance.en.md).

## Working memory and entity access

The TUI pages through authorized open [Work](../modules/conscious-work.en.md), protection, next attention and resolution evidence. Show summaries, excerpts, alignment conflicts and gaps separately. conscious.resolve reuses Work validation. Hiding or resetting cannot cancel work.

The authorized status area shows per-boot Core forced crop count, thresholds and pending status. By default warn at 10 and recommend shutdown for maintenance at 20 while keeping service and input available. Show runtime log health, write-loss alerts and manual space guidance separately.

[World](../modules/world.en.md) offers sources, aliases, relations, validity, edits and retirement by entity. Device views distinguish registration from live observations. Active probing requires an authorized command. Show relationship conflicts, missing authority, inability to verify and confirmed lack of support separately. Approval displays the exact target and scope without credential contents.
