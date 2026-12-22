# Runtime logs and fixture · From a question to internal decisions

[Architecture](../README.en.md) · [中文](fixture.zh-CN.md) · [Local protocol](client-api.en.md) · [Measurement](measurement.en.md) · [Acceptance](../acceptance/fixture.en.md)

**Goal.** The black-box runner only submits questions through ordinary conversation and reads system state and published output from [authorized fixture logs](../acceptance/black-box.en.md). Answer collection and tracing below use separate grants for projections of the same read responsibility. Secretary follows ordinary authorization, scheduling and recovery rules even when disconnected.

## Two profiles share one writer

- **normal is on by default.** Every module records start and stop, versions, stage and state changes, timings, counts, retries, first and latest error codes, degradation and recovery with internal correlation keys. Write structured frames to files and concise redacted status and alerts to stderr. Keep human text out of the protocol stream. The allowlist excludes input, prompts, model output bodies, tool argument values, source text and arbitrary exception strings.
- **fixture requires opt-in.** Add per-decision, per-attempt and coverage evidence below. A separate model.output capture option and observe.model_output grant control visible model output. Both profiles follow [pre-write rotation and preservation](../system/persistence.en.md). Neither feeds model memory, approvals or business recovery.

## Authority

- The host controls builds, configuration, lifecycle and archival in an isolated test domain. Verify independent storage and delivery boundaries. Refuse fixture without isolation proof. Readiness declares modules, build, configuration revision, event versions, coverage, output option, segment and queue limits. Separate trials if these change on restart.
- The host binds session.speak_as_master to the submitter connection, test domain and session. main.accept produces ordinary Origin::Master input with access to own receipts and related answers. This permits normal in-domain delegation without admin.control, signing approvals or execution outside the domain. A separate observer connection has only observe.readonly and any explicit output grant. Runners cannot inject tool results, change clocks, force maintenance or read databases, CAS, memory or private files. Report waits for human decisions.
- Keep the question-to-command map, references, grading rules and scores outside Core. Fixture adds no model tools, prompts, history, hidden answers, budget or business exceptions. The runner has no runtime access to the Fixture Helper for isolated unit tests, controlled frames or fault injection. Label real and controlled dependencies per trial.

## Two independent outcomes per submission

```mermaid
stateDiagram-v2
    [*] --> Listening: snapshot and grants
    Listening --> Submitted: main.accept
    Submitted --> Checking: receipt lost
    Checking --> Submitted: absence proven / same key
    Checking --> Tracking: original receipt
    Submitted --> Tracking: accepted
    Submitted --> Rejected: denied or invalid
    Tracking --> Tracking: parked or progress
    Tracking --> Resync: gap or disconnect
    Resync --> Tracking: same lineage and verified cursor
    Resync --> Tracking: same lineage and fresh snapshot with declared gaps
    Tracking --> Answered: published reply for input
    Tracking --> Disposed: closed without reply
    Answered --> Report: evidence through cutoff
    Disposed --> Report: evidence through cutoff
    Resync --> Report: cannot verify
    Checking --> Report: unresolved at cutoff
    Tracking --> Report: observation deadline
    Rejected --> Report
    Report --> [*]
```

1. **Submit.** Pin the start via snapshot, subscribe to sync and submit via main.accept. Persist the external question mapping to domain, takeover, principal and command_id. Bind input_id and authorized transaction token on receipt. Resolve disconnects by the original key. Remain uncertain until absence is proven. End tracking on generation or takeover changes without cross-domain resubmission.
2. **Collect.** Follow input_id → turn_id → disposition → published MainLog reply. Independent requests have separate turns and dispositions. Deduplicate by publication event and collect one revision across pages. Never match by order or wording. Track drafts, tool results, acceptance receipts, notices, feedback and model output separately from official answers. Separate parking, withdrawal, refusal, no reply, restricted and timed out. Cutoff ends observation only. Record late outcomes separately.
3. **Trace.** The observer follows committed logs via sync and reads evidence.list by input, causal event and object revision across turns and derived work. Bound evidence at the prespecified cutoff by snapshot watermark and log segment ends. For each assertion record support, contradiction or UNKNOWN with evidence. Count pending work, incomplete records and failed results separately. An answer can be valid with insufficient evidence of internal use. An answer does not establish delegated completion.

## Log contract

[Authoritative transactions](../system/persistence.en.md) retain existing events and receipts. Detail logs project evidence or add process observations. Modules must behave independently of observer presence. Use [field conventions](fields-store.en.md) and join existing records for logical fields.

| Record | Linkage and interpretation |
|---|---|
| Committed | Domain, restore_epoch, takeover_id, tx_seq, event_seq, correlation_id, causes, subject, sources and revisions. Replay whole committed transactions only. Rollback produces no success event |
| Detail | Same domain and takeover. Internal key boot_id, detail_seq. At capture bind scope, source and transitive dependency revisions, proof for empty dependencies, schema_version, module, kind, stage, observed_at, monotonic elapsed time, correlation keys, parents and optional commit. Bind dependencies even for uncommitted or rolled-back attempts. Fail closed on missing evidence. Order asynchronous work by causality, not wall time |
| Decision | Record rule version, subject, prior state, expected and actual revisions, individual predicate results, evidence references, selected branch, resulting state or no change, blockers and next entry. Distinguish true, false, unknown, short-circuited and inapplicable. Log original evaluation without extra evaluation |
| Attempt | For each applicable enqueue, start, dispatch, return, validation, retry, settlement and recovery record original key, step generation, attempt number, duration, counts, reason code, first failure and retry predecessor. Link reuse to its original. Unknown external steps stay unknown |
| Coverage | Declare enabled, unsupported, delayed, filtered, lost or complete by module, kind, version and authorized interval. Page and set digests, bounds and end markers cover disclosable members only. Apply a uniform restricted view when filtering itself is confidential. Missing declarations cannot prove completeness |

## Obtaining model output

With fixture output capture on, Provider records model.output per call attempt. Link permitted visible text, tool proposals and structured maintenance output by call, attempt, role, item order and type. Distinguish partial reception, complete reception, parse or policy rejection, storage, adoption and publication. Log only observed stages. Rejection or interruption cannot imply completion. Only a committed Main reply event qualifies as the answer.

Project stored results from immutable responses and permitted ranges on demand. Chunk unsaved visible fragments only for authorized test data with known provenance and allowlisted content. Both paths exclude hidden reasoning, keys, credentials, verification values, private paths and unfiltered frames. Suppress the whole item if uncertain. Indicate complete, partial, redacted or unavailable in the authorized view. Verify visible sets by output revision, piece order, length and digest. Redacted results cannot establish full original content.

## Required detail by module

Decision and attempt fields apply to each row. Reference requests and stored results. The preceding section defines the sole visible output extension. Version event types, stages and completeness conditions by module. Mark absent capabilities unsupported.

Cross-module checks use original inputs and event causality. In authorized views correlate unit coverage, turn dispositions, draft visibility, Work acceptance and disputes, GroupId closure order, shared residency revisions, prefix checks and invalidations, expired call predecessors and renewal decisions, outcome occurrences and individual Actions. Use the sources below and [Store diagnostics](diagnostics.en.md) without replaying decisions or adding writer interfaces.

| Module | Required questions and evidence |
|---|---|
| Store / Client | Request owner, deduplication hit, expected version, commit or rejection, receipt, object verification, reopen generation and failed write scope |
| [Supervisor](diagnostics.en.md) | Health generation, probe expiry, first failure, backlog, actual progress, recovery conditions and impact |
| [Main](../modules/main.en.md) | Origin role, acceptance, claims, review ranges, active slot, waits and clearance, replans, feedback, replies and per-input dispositions |
| [Settings](../modules/settings.en.md) | Applied or rejected settings, validation and actual settings, instruction and tool-set versions per turn |
| [Context](../modules/context.en.md) | Budget, actual group exits, crop notice, missing pages, pending work, settlements, per-boot count, alerts and sent positions |
| [AgentRuntime](../modules/agent-runtime.en.md) | Step, tool group order, approval and allowance consumption, reuse, checkpoint and successor request |
| [Provider](../modules/provider.en.md) | Slot, requested and observed model, payload reference, intent and actual send stage, first and last frames, persistence, stop and usage gaps |
| [Log](../modules/log.en.md) | Source, version, manifest order, authorized and delivered byte ranges, page progress and missing objects. Distinguish model reads from observer reads |
| [Index](../modules/index.en.md) | Generation, watermark, visible candidates, rank basis, filtering and source checks |
| [Consciousness](../modules/consciousness.en.md) | Segment versions, relevance evidence, actual references, summary decay and assembly ranges. Scanning is not use |
| [Work](../modules/conscious-work.en.md) | Acceptance, protection, outstanding conditions, attention time, proofs, release or rejection basis |
| [Summary](../modules/conscious-summary.en.md) | Source coverage, candidate revision, conflicts, decay and eviction reasons |
| [Excerpt](../modules/conscious-excerpt.en.md) | Linked original spans, deduplication, inclusion, invalidation and removal |
| [Maintenance](../modules/maintenance.en.md) | Job, segment, frozen range, call, first format error, individual validation, allowance, publication and adoption receipts |
| [Alignment](../modules/alignment.en.md) | Both cursors, unlinked later material, missing pages, conflicts, proposed corrections and domain dispositions |
| [Soft reset](../modules/soft-reset.en.md) | Foreground generation, idle duration, maintenance and alignment receipts, deferral, windows before and after swap and first continuation |
| [World](../modules/world.en.md) | Entity and relation versions, validity, visible candidates, disambiguation, conflicts and current route checks |
| [Task](../modules/task.en.md) | Requirement revision, grant and delivery opportunity, reservation and consumption, remaining conditions and acceptance per item |
| [Scope](../modules/scope.en.md) | Resource references, conflict scope, acquisition, quarantine, release and proof |
| [Action](../modules/action.en.md) / Approval | Input boundary at release, individual guards, approval consumption, target binding, separate process and effect checks |
| [Execution](../modules/execution.en.md) | Start reference, phase, question revision, control delivery, partial evidence, cancellation and final feedback |
| [Executor](../modules/executor.en.md) | Capability freshness, candidates and route basis, native acceptance, continuation or loss and visibility limits |
| [Scheduler](../modules/scheduler.en.md) | Rule version, clock evidence, occurrence, conditions, missed triggers, wake and attention handoff |
| [Notification](../modules/notification.en.md) | Deduplication key, publication, channel acceptance, display and explicit read evidence separately |

## Disconnection, resource limits and withdrawal

- sync advances by whole transactions. evidence.list independently freezes the authorized view and cross-segment bounds. Opaque page tokens bind domain, restore generation, takeover, subject, grant revision, visibility, filter, boot tails and scan positions. Deduplicate replays by random detail_id stable within the view. All restricted projections including receipts, parents, transactions and events use opaque identities and watermarks. Never expose detail_seq, physical segments, offsets, skipped numbers or restricted counts. Skip filtered rows server-side before forming pages. Resume the same view on reconnect after verifying the original view, mapping and cursor. Resnapshot and declare any unprovable ranges on lost continuity, changed rights, lost mapping or missing restart tails.
- Producers enqueue without blocking into an independent bounded buffer. Record gaps on loss after sequence allocation. Report backlog, loss and verified tails per the [rotation contract](../system/persistence.en.md). Readers hold no business locks, extend no business snapshots and generate no recursive observation logs.
- Capture allowlisted fields only. Recheck dependencies and current grants before each page, reconnect, export and cache reuse. Withdrawal restricts further disclosure and invalidates affected caches and proofs immediately. The host protects already delivered copies beyond system recall. Never delete original logs due to withdrawal or age.
- Infer zero occurrences within the observed interval only with enabled paths, coverage of every required stage, verified cutoff and final flush, adequate grants and a gap-free set. Missing logs cannot exclude external effects. Delivery still requires channel proof. Report logging overhead and loss separately without assuming zero latency impact.

## Projection and reconstruction example

These are logical views of existing [client](client-api.en.md) operations. Assign a fresh boot_id at each process start. Business commits never wait for trace flush. For one cutoff, capture the transaction watermark then allocated upper bounds per process segment. Only observation may wait. Include only records proven in scope at the cutoff. Mark affected stages UNKNOWN for incomplete flush, ambiguous concurrent ordering or lost process state.

| View | Arguments → result |
|---|---|
| sync · answers | session_id, watermark, answer_cursor?, limit → input_ids, turn_id?, disposition?, answer_event?, answer_rev?, answer_source_id?, authorized_body?, next_answer_cursor?, done, next_watermark |
| evidence.list · trace / model.output | subject, projection, upper?, cursor?, limit → view_id, rows, coverage, gaps, page_digest, set_digest, next?, done |

Numbers here illustrate internal verification. The runner receives opaque correlation tokens only. Start with c9 for Q7. Transaction 81 accepted i42. Its owning turn t5 read bytes [20,40) of s8 through tool g2. Checkpoint p3 binds that source, revision and range. The actual send mapping for attempt a6 includes p3 and saved response r4 links to a6. Transaction 93 publishes reply e107 in the disposition of t5. The runner collects e107 once. Trace back to a6 and g2. A later read of s8 in another turn cannot substitute. With only p3 and no send mapping the answer remains gradable while actual inclusion of s8 stays unknown.
