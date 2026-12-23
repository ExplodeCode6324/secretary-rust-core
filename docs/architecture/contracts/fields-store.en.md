# Initial fields and interfaces · WP04 storage, provenance and reads

[Architecture](../README.en.md) · [中文](fields-store.zh-CN.md) · [Runtime](fields-runtime.en.md) · [Main](fields-main.en.md) · [Acceptance](../acceptance/index.en.md)

These three pages define initial logical fields and call boundaries. Module chapters govern transitions. Physical storage can split or group records. References point to the original record. The TUI uses the same typed commands exercised early.

## Reading the tables

- All records are scoped by domain_id, omitted below. IDs are opaque and typed. Check domain, type and existence on references. Never reuse assigned identities. Ref binds identity and version, or identity alone for immutable records. Mutable records have rev starting at 1 and increasing on successful change. Unique keys survive restarts.
- N is nonnegative, Signed is a signed integer, Pos is positive and Seq is ordered within a domain with 0 reserved for the initial position. Reject overflow and lossy casts. Utc is absolute time. Use Seq for ordering. Text is UTF-8 and Digest is SHA-256. Each module defines its Enum values.
- Grouped fields share a type. A trailing ? allows absence and defaults to absent. All others are required without implicit defaults. Conditional fields are mandatory in the indicated states. Brackets denote ordered lists. Supply empty lists explicitly. Unknown differs from known empty. The host binds identity and authority from connection and durable state, outside model control.

## [Store](../system/persistence.en.md)

| Object | Logical fields | Constraints and checks |
|---|---|---|
| Domain | domain_id ID, restore_epoch N, takeover_id ID, schema_version Pos, tx_head Seq, event_head Seq, profile Enum, isolation_proof Ref? | Single writer. Commits advance transaction and actual event heads. Increment generation on restore, replace identity on takeover and keep both on restart. Require current fixture isolation proof for storage, credentials, test session and delivery targets. Recheck on boot and takeover. Disable test access on invalidation |
| Active directory | directory_id ID, writer_floor Pos, schema_version Pos, formats Ref, completion Ref | Store publishes the sole active choice under lock. formats pins object and checkpoint formats. completion references verified conversion or initialization evidence. Recover interrupted upgrades at the [activation boundary](../system/persistence.en.md) |
| Command | v Pos, domain_id ID, restore_epoch N, takeover_id ID, principal ID, command_id ID, op Text, target Ref?, expected_rev Pos?, args ObjectRef | Unique by principal and command_id. Creation may omit target. Updates require target and expected revision. Handshake-bound fields need not recur in every frame. principal denotes the stable caller identity. args is the canonical intent including affected targets |
| Receipt | command Ref, intent_digest Digest, tx_seq Seq, outcome Enum, subjects [Ref], result ObjectRef?, followups [Ref] | At most one committed receipt per command. Digest covers route, target, expected versions and content. Asynchronous acceptance requires a locator. Read final outcomes from their owners |
| ObjectRef | digest Digest, length N, format Text, version Pos, role Enum | Length and digest cover all logical bytes. Store encapsulates layout and verifies all dependencies at publication and recovery. Shared bytes keep distinct provenance, purpose and rights. No reading by bare digest |
| Backup | snapshot_id ID, domain_id ID, restore_epoch N, takeover_id ID, schema_version Pos, database_digest Digest, tx_head Seq, event_head Seq, settings Ref, objects [ObjectRef], missing [Ref], complete Bool | Use heads from the backup copy. Retain reverse references and decoder versions. Missing objects prevent completion. Offline inspection issues no runtime permit |

Bind every request, response, receipt, sync watermark and cursor to domain, recovery epoch and takeover identity. Preserve original identity on historical receipts. Reject stale branch requests and resync. Access old evidence only from an authorized current connection after takeover.

**Commit order.** Authenticate principal, domain and epoch first. In the write transaction look up the original key before checking fresh preconditions. A matching replay returns the original receipt subject to current visibility. Mismatched payload or stale revision on a fresh command returns Conflict. Commit domain changes, business keys, events, follow-ups and receipt together or roll back all. Look up receipt by original key on lost response. Connection failure cannot establish absence. Retry by the same key only after ruling out both commit and outstanding effect. Never overwrite a prior receipt on rejection.

## [Log](../modules/log.en.md)

| Object | Logical fields | Constraints and checks |
|---|---|---|
| Event | event_seq Seq, tx_seq Seq, stream Enum, recorded_at Utc, kind Enum, subject Ref, correlation_id ID, causes [Seq], sources [ID] | Unique event_seq. A stream binds a Main session, Task with optional execution, or System. Causes reference earlier events only |
| Source | source_id ID, origin Seq, actor Ref, content ObjectRef, dependencies [SourceSpan], scope Ref, visibility Enum, withdrawal Seq? | origin is the first event. actor includes author and role. Content is immutable. Withdrawal revises visibility only and requires an event for Withdrawn. Equal content does not merge sources |
| SourceSpan | source_id ID, content_rev Pos, start N, end N | Half-open byte range with start ≤ end ≤ length. Empty ranges prove no content. Never split characters on text pages |
| Cursor | restore_epoch N, takeover_id ID, principal Ref, role Enum, grant_rev Pos, visibility_epoch ID, filter Digest, upper Seq, last_key Key, snapshot Ref?, source Ref?, offset N? | Tamper-resistant within domain. Bound append-only streams by upper. Mutable sets require snapshot naming a reproducible revision or ordered version manifest. Bind body reads to source revision and next byte. Return ResyncRequired on snapshot loss |
| Page | upper Seq, members [Ref], total N, next Cursor?, done Bool, coverage [SourceSpan], gaps [Ref] | Count authorized members only. done excludes next, otherwise require advancement. Report gaps where coverage is unproven without disclosing restricted counts |

## Entry points and refusals

| Entry | Input → output | Guards |
|---|---|---|
| append | Command, [Event], [Source] → Receipt | Host composition only. Reject missing objects or invalid sources. Orphaned bytes stay invisible |
| log.withdraw | Command, source_id, reason → Receipt | Authorized updates only. Commit event, source state and visibility epoch together. No automatic reinstatement |
| log.list | filters / manifest, limit Pos, cursor? → Page | Mutually exclusive modes. Default to the authorized current stream with time and sequence filters. Freeze first upper bound, recheck each page. Changed or expired cursor scope returns ResyncRequired |
| log.read | source_id, offset N, max_bytes Pos, cursor? → SourceSpan, length, digest, bytes, next?, done | Reject out-of-bounds reads. End offset yields an empty terminal page. Return Capacity if the first character cannot fit. Distinguish MissingObject, CorruptObject and Denied. Recheck dependency grants before returning |
| snapshot / sync | subject, filter, watermark? → snapshot / transactions | Start from a consistent snapshot watermark and deliver whole transactions only. Gaps or epoch changes require fresh sync. Never splice across epochs |

[Client](client-api.en.md) queries never mutate business records. Per-object diagnostics include component, health epoch, observation time, validity deadline, cause and recovery entry. An independent process channel reports unwritable storage. For T01 and T12 [acceptance](../acceptance/index.en.md), compare original receipt, source, object range and page upper bound after restart.

## Internal [runtime observation](fixture.en.md) records

| Record | Logical fields | Scope |
|---|---|---|
| Grant | principal Ref, domain_id ID, session_id ID?, capability Enum, scope Ref, revision Pos | Recheck per connection. Grant submission, control, observation and output access separately |
| Detail | domain_id ID, restore_epoch N, takeover_id ID, boot_id ID, detail_seq Seq, schema_version Pos, module Enum, kind Enum, stage Enum, observed_at Utc, elapsed_ms N, correlation_id ID, parents [Ref], scope Ref, dependencies [SourceSpan], provenance Ref, commit Ref?, output Ref? | Pin dependency closure or explicit independence even outside transactions. Suppress disclosure on incomplete proof and retain only safe missing-evidence status |
| TraceView | view_id ID, principal Ref, grant_rev Pos, visibility_epoch ID, filter Digest, bounds Ref, position Ref, coverage Ref, identity_map Ref | Inherit domain, takeover and restore generation. Page internal positions and identity mappings. Expose opaque tokens only. Never splice keys across views |
| TraceIdentity | view_id ID, boot_id ID, detail_seq Seq, detail_id ID | Uniquely map boot and sequence to a random identity within a view. Allocate for authorized rows only. Keep keys internal. Reuse on reconnect. Lost mappings require a fresh view without summing across views |

<a name="host-field-assignment"></a>

## How the host assigns fields

As modules and clients come online, the host assigns fields using the authenticated connection, durable state and call site. The program supplies the field names and values it can determine. Design tool arguments to minimize the number of field names the model must emit. The model supplies only required content, semantic judgments or choices among authorized options. The program checks each choice and places it in the appropriate field. Even if content contains matching field names, it cannot set command keys, correlations, sessions, principals, capabilities or scopes.

- On first use, the host binds text to a type by its position in the call. Assign a nonempty `Command.command_id` per principal within a domain. The host may supply a nonblank `Event.correlation_id`. The program generates one when omitted. Identical bytes in another ID type do not affect either assignment. Never use this coincidence to look up a source, create a reference or grant access.
- Once bound, retain the original command key and intent and verify originals and their correlations. Replay, conflicts, foreign keys and permissions retain their own checks. Correlation filters return only records already visible to the caller.
- Only the trusted host may issue a Grant. It supplies the principal, session and scope separately from verified context. Well-formed text matching the bytes of another ID is allowed at issuance. At use, check the entire registered grant on the original connection and the permission for the operation, along with the applicable principal, scope and object bindings. Issuance cannot replace these checks. Submission still requires the designated session. Never honor a tampered or revoked grant.

[Field acceptance](../acceptance/decisions/WP04-fields.en.md) separates first assignment, changes to existing bindings and grant use. WP05 checks encoded model requests, WP06 checks the mapping from tool arguments to commands and WP07 checks client decoding and connection bindings. At each stage verify that the program supplies the fields it can determine and that forged metadata cannot alter effective bindings.
