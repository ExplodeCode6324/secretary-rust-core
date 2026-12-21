# Transactions, authority and originals

[Architecture](../README.en.md) · [中文](persistence.zh-CN.md) · [D01–D02](../decisions/architecture-decisions.en.md)

## Who can establish a fact

One local Rust process serves one data domain. An owner is the sole module that validates and constructs a change of its kind. Except for Supervisor’s live health signals, every row below commits changes, events, command receipt and references in one SQLite transaction. Application services compose decisions across owners. Any rejection rolls the group back. Readers see committed versions only. Recovery starts with authoritative current rows and linked revisions. Restore damaged authority from a consistent backup. Never infer it from caches.

| Object and sole owner | Write entry and atomic group | Read, recovery and fault scope |
|---|---|---|
| Store | commit allocates tx_seq, dedup receipt and object references, checks expected versions | Look up by command. Losing write access stops commits and new dispatch |
| Log | append adds MainLog, TaskLog or system events and source_id. withdraw versions withdrawal | Order and source catalog are original records. Isolate dependencies on missing originals. Append failure blocks writes |
| Main | accept, assess, claim, park, finish own the single session, turn allowance, Input, authorization manifests, correction scopes and coverage, Turn and Feedback. Claim binds a turn, settlement includes reply or explicit disposition | Inspect open queue and checkpoints by session. Retain claimed inputs on failure |
| Context | checkpoint / evict (including pending forced exits and boot counts) commit residency revision, group mapping and request basis | Restore from sources and last valid map. Missing groups pause this request |
| Call | prepare, send intent, save, reconcile own logical call, attempts, stop and actual response. prepare binds Context or a maintenance segment | Retrieve original request and response by slot. Uncertainty blocks dependents only |
| Scope | import / revise version resource boundaries and allowed roots. Only Scope writes root and target holds via acquire / quarantine / release | Read fixed root and current grants. Invalid scope pauses affected access |
| Task | create / close record objective, acceptance, execution links, cross-task delivery allowances and outcome | Core history joins Task and Execution rows. Unclear objectives block new runs |
| Execution | create / observe / finish own run, native execution allowance, native session, guidance, control progress, fixed root reference and delivery evidence. Main queues feedback atomically for questions, material partial results and settlement | Query snapshot and TaskLog by execution_id. Contact loss fences affected runs and resources |
| Action (Operation) | plan / commit_local / dispatch / reconcile / settle own dispatch, effect and process evidence including external executor start and control | Query intent, attempts and proof by action_id. Pending verification blocks duplicates and conflicts |
| Approval | request / decide / consume bind operation, display digest, policy and resource revision. Consume with local execution or dispatch intent | Read decision and scope. Reevaluate expired or mismatched approvals |
| Schedule | arm / tick / cancel own schedule, occurrence and Wake. Fire with Execution creation or Main enqueue | Recover via due index and unique keys. Pausing leaves live work intact |
| Scheduler / Executor | Scheduler deduplicates internal attention signals and handoff receipts. Executor owns device capability observations | Rebuild due inputs from Work and recheck devices after restart. Neither can register new facts or expand grants |
| Settings | stage / activate own settings and instruction revisions, applications and active pointer | Resolve old request basis by version. Isolate incompatible dependencies |
| conscious::work | accept / revise / resolve own important non-task items and commitments. Commit acceptance no later than publication | Query directly by source or open obligation. No commitment claim on write failure |
| World | accept / correct / retract append sourced decisions and current version including routes | Read as of a point and check current validity. Rebuild from decisions. Suppress untrusted facts on fault |
| Maintenance | stage / advance store jobs, job allowance, source sets, segments and validation progress | Recover saved steps by job. Keep gaps on failure |
| Summary / Excerpt | Each verifies scope and revisions before publishing its own summary or reference. Compare critical dependencies atomically | Rebuild per segment. Hide invalid content. A missing page cannot become blank |
| Metadata | Consciousness records derived links and evidenced activity. Work alone owns original terms and attention times | Rebuild from valid evidence without renewing activity or removing protection |
| Context soft reset | One switch per activity generation. Commit window, exit causes, continuation links and receipt together | Check active generation and originals. Never replay exits or invoke models automatically |
| Index | build / advance / swap own derived generation and watermark. Advance only with successful batches | Rebuild from source and fact versions. Enumerate directly when absent |
| Notification | queue / acknowledge store notice, channel acceptance, presentation per client and first read. Outbound sends use Action | Inspect actual receipts by notice. Keep local messages on channel failure |
| Supervisor | observe / probe publish in-process health epochs. Best-effort system events on transitions | Rebuild from live probes and faults, start Unknown. See [fault contract](../contracts/diagnostics.en.md) |

## Commit protocol

- Use distinct newtypes for DomainId, SourceId, TaskId, ExecutionId, ActionId and peers. IDs are random opaque values with uniqueness and foreign keys enforced, never recycled. Revisions increase monotonically. Domain modules expose `decide(snapshot, command) -> Result<ChangeSet, Reject>` with private ChangeSet constructors. Store installs authorized decisions only. Clients and adapters hold no write connection.
- One instance holds the local directory lock. Use one writer queue and short read snapshots. SQLite/WAL with foreign keys, FULL synchronization and reliable device flush where supported. Check ownership before writing. A stale file or PID alone proves nothing. No shared network writers or concurrent takeover. Lock loss stops new writes and dispatch. Verify domain, schema, database and recovery epoch first, then scan indexed outstanding work. Read-only access can operate during verification and repair.
- Write large objects to private temporary files on the same filesystem. Compute SHA-256 and length, sync the file, atomically publish without replacement into digest-addressed CAS, then sync the directory and newly created parents. Reject links, non-regular files and path escapes. Verify existing objects too. Hold publication protection through settlement. Originals are immutable. References include digest, length, format and role. Verify before returning content.
- Inside `BEGIN IMMEDIATE`, authenticate principal and domain, then look up unique (domain_id, principal, command_id). Matching route, canonical intent digest and expected version return the receipt subject to current access. Changed payload conflicts. For new requests recheck expected_rev, sources, grants, resources, references and unique business keys. Install row changes, Log events, reference edges, follow-up work and receipt, then COMMIT before acknowledgement or notification. Never wait on models, file transfer or children inside the transaction. Long commands return an acceptance receipt with an object ID. Query the object for outcome.
- On ambiguous commit quarantine the connection, reopen and inspect receipt and transaction by original key. Re-enter only after proving no commit. Reconcile dispatched effects separately. Unreferenced objects establish no state. Initially collect offline only with writes stopped and no publishers, backups or readers. Mark the full reference closure, quarantine orphans and rescan before deletion. Retain uncertain, unexpired or incompletely catalogued objects.

## Offline restore and reactivation

1. Suspend collection and pin immutable objects. Use SQLite online backup to produce a standalone consistent database. From the finished copy derive domain, restore epoch, schema and transaction and event bounds. Traverse all reference edges recursively including history, instructions, raw requests and responses, corrections, withdrawals, outstanding attempts and provenance. Verify each copied digest and length and record reverse locators in the manifest. Never copy just a live database file.
2. Include database digest, format and decoder versions, necessary nonsecret settings and a missing-object list. Supply an offline read-only decoder and format description. Sync and atomically publish the backup and completion marker only after integrity, foreign keys, reference closure, digests and sample offline reads pass. Preserve the prior backup on failure. Protect originals as private data and manage credentials separately.
3. Recheck everything read-only in a fresh isolated directory. List gaps by digest, source and record ID. Allow verified partial read-only export with explicit gaps and reverify fully after repair. Export JSONL timelines, domain revisions, facts and corrections, obligations, task catalog and permitted originals without the old model, executor or search service. Historical queries still check current restrictions.
4. Restored copies start offline with sends and timers disabled. Fence the old instance before activation and reconcile grants, withdrawals, executions and external reality since the snapshot. If newer withdrawals cannot be ruled out, allow restricted custodial inspection only, with no ordinary export or model access. On confirmed takeover preserve domain_id, advance restore_epoch and invalidate old cursors and runtime permits, retain Scope fences and rebuild holds from unresolved evidence. Even apparently unsent work may have run after the cut. Check every operation, trigger and queued item that could span the gap. Keep possible duplicates unresolved. Release verified scopes separately and never run both copies.

## Repeated restore identity

Assign a fresh takeover_id when initializing or taking over a [domain](../contracts/fields-store.en.md). Two isolated restorations incrementing the same restore_epoch must have distinct takeover identities. Normal restart preserves both. Exclude other live copies before each takeover or remain read-only. A fresh identity alone cannot fence another writer.

Commit takeover decision, original snapshot, new identity and receipt atomically. Verify retries on that copy against the original takeover command and return its receipt without incrementing twice. Old connections cannot write under the command. Check domain, restore generation and takeover identity for requests, responses, paging, sync and execution permits. Never renew grants, delivery opportunities or call allowances through takeover.

## Segmenting and preserving normal and fixture runtime logs

An independent Core writer appends [runtime logs](../contracts/fixture.en.md) in a restricted directory per domain, separate from the business store, CAS and model-readable Log. Preserve original segments in both profiles. Master manages capacity. No quota eviction, expiry, wraparound overwrite, automatic compression replacing originals or startup cleanup. Withdrawal restricts disclosure without rewriting originals. CAS orphan collection and business restore exclude this directory. Runners use only the protocol.

```mermaid
stateDiagram-v2
    [*] --> Opening
    Opening --> Appending: exclusive create and header durable
    Appending --> Appending: complete frame fits
    Appending --> Sealing: size or UTC date change or shutdown
    Sealing --> Opening: sealed and continuing
    Sealing --> [*]: sealed at shutdown
    Opening --> Impaired: create or sync failed
    Appending --> Impaired: write or sync failed
    Sealing --> Impaired: incomplete seal
    Impaired --> Opening: storage writable and new identity
    Impaired --> [*]: shutdown with unconfirmed tail
```

1. **Open.** Assign a fresh boot_id per start. Enter Opening only with a pending record or boundary. Create exclusively, reject links and escapes and choose a new identity on collision. Headers bind format, domain, restore generation, takeover, boot, segment ordinal, UTC date and previous verifiable tail. Fixed-size footers carry fixed-width sequence range, frame count, gap count and digest, integrity flag and segment digest. Write gap details as ordinary frames, rotating if needed. Mark integrity unknown on missing details or counter overflow without growing the footer. Sync footer and directory before advertising the seal. Use only bounded in-memory catalog pages rebuilt on demand from headers and footers. The catalog has no independent persistent log.
2. **Preflight.** Cap each file at 16 MiB. Count final uncompressed encoded bytes. Bytes written including header + next entire frame including length, escapes and checksum + fixed footer reserve must be ≤ cap. Exact fits succeed. Seal and reopen first on overflow or UTC date change. Avoid empty rotations during idle time. Stream into frames of at most 64 KiB before writing. Verify item identity, piece order, total length and whole-item digest against a closing record. Each frame belongs to one segment. Physical writes may span disk pages. Decode before repaging to negotiated protocol limits. Never stage a whole oversized item in a temporary file. If even a minimal frame cannot fit, report a gap and avoid an open loop.
3. **Interruption.** On reopen verify read-only through the last trustworthy complete frame. Flag partial frames, missing segments, bad digests, unsealed tails and missing item endings as gaps. Mark unknown extent UNKNOWN. Distinguish verified manual removal by Master from unexplained absence. Preserve damaged originals without truncation, further writes or number reuse. Record verified boundaries in a new segment. Certify completeness only within verified continuous ranges. Restart grants no authority from old observations.
4. **Space pressure.** On bounded queue overflow drop unwritten observations and mark gaps. On full disk or uncertain writes stop appending to that segment. Independent status and rate-limited stderr show the last successful write, available space and manual recovery guidance. Completeness is unknown if gap recording fails. After Master frees space, probe, open a fresh segment, record gaps and verify continuity. Business proceeds through observation-only failures. If authoritative storage also fails, apply its existing write and dispatch stops.
