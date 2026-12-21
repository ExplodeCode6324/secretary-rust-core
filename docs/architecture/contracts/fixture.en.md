# Fixture mode · From question to internal decisions

[Architecture](../README.en.md) · [中文](fixture.zh-CN.md) · [Local protocol](client-api.en.md) · [Measurement](measurement.en.md) · [Acceptance](../acceptance/fixture.en.md)

**Goal.** The runner performs three operations. It submits questions through ordinary conversation, collects published answers and follows module logs to establish what happened. Secretary follows its ordinary authorization, scheduling and recovery rules even with the runner disconnected.

## Authority

- The host explicitly selects the fixture observation profile at startup in an isolated test domain. Default off. The host owns isolation, frozen binaries and settings, process lifecycle, restarts and archival. Refuse activation without verified isolation. Readiness declares build, settings revision, module list, event versions, coverage, retention and resource limits. Check the manifest on restart and split trials on change.
- The submitter can speak only with ordinary input authority in the assigned test session, check its own receipts and collect answers. Grant a separate observer scoped read-only access. Identity comes from the connection. Test text cannot confer Master status. The runner cannot administer, approve, fill tool results, force maintenance, alter clocks or inspect databases, CAS, process memory or private files. Report waits for human decisions.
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

1. **Submit.** Pin the initial watermark with snapshot and follow sync before sending text via main.accept. Durably map the external question to domain, takeover identity, submitter and command_id. Bind input_id and tx_seq on receipt. On disconnect query by original key and retain uncertainty until resolved. End old tracking on restore epoch or takeover change. Never resubmit across domains automatically.
2. **Receive.** Follow input_id through claim set, turn_id and disposition in sync to the committed public MainLog answer event. Deduplicate by that event and collect the complete authorized answer projection and version, paging large replies at the same revision. Preserve batched membership and shared answers. Leave individual attribution undecidable if ambiguous. Never match by timing or text. Previews, notices, feedback, tool results and provider completion cannot establish a public reply. Preserve park reasons and distinguish withdrawal, rejection, no-answer disposition, restricted answer and timeout. A deadline ends observation only. Record late results separately without cancelling work.
3. **Trace.** The observer follows committed logs via sync and reads evidence.list by input, causal event and object revision across turns and derived work. Bound evidence at the prespecified cutoff by snapshot watermark and log segment ends. For each assertion record support, contradiction or UNKNOWN with evidence. Count pending work, incomplete records and failed results separately. An answer can be valid with insufficient evidence of internal use. An answer does not establish delegated completion.

## Log contract

[Authoritative transactions](../system/persistence.en.md) retain existing events and receipts. Detail logs project evidence or add process observations. Modules must behave independently of observer presence. Use [field conventions](fields-store.en.md) and join existing records for logical fields.

| Record | Linkage and interpretation |
|---|---|
| Committed | Domain, restore_epoch, takeover_id, tx_seq, event_seq, correlation_id, causes, subject, sources and revisions. Replay whole committed transactions only. Rollback produces no success event |
| Detail | Same domain and takeover binding. Unique by boot_id and detail_seq, with schema_version, module, kind, stage, observed_at, monotonic elapsed time within process, correlation keys, parent references and optional committed event references. Previews, refusals, timeouts and rollbacks lack commit proof. Order asynchronous work by causal links rather than wall time |
| Decision | Record rule version, subject, prior state, expected and actual revisions, individual predicate results, evidence references, selected branch, resulting state or no change, blockers and next entry. Distinguish true, false, unknown, short-circuited and inapplicable. Log original evaluation without extra evaluation |
| Attempt | For each applicable enqueue, start, dispatch, return, validation, retry, settlement and recovery record original key, step generation, attempt number, duration, counts, reason code, first failure and retry predecessor. Link reuse to its original. Unknown external steps stay unknown |
| Coverage | Per version, authorized scope, module, kind and interval distinguish enabled, unsupported, lagging, filtered, lost, expired or complete. Provide page and set digests, bounds and end flags for disclosable members only. Missing coverage declarations cannot establish completeness |

## Required detail by module

Decision and attempt fields apply to every row. Link requests and results by immutable references without copying bodies into detail logs. Register event kinds, applicable phases and completeness criteria with each module version. Mark unavailable capabilities unsupported.

| Module | Required questions and evidence |
|---|---|
| Store / Client | Request owner, deduplication hit, expected version, commit or rejection, receipt, object verification, reopen generation and failed write scope |
| [Supervisor](diagnostics.en.md) | Health generation, probe expiry, first failure, backlog, actual progress, recovery conditions and impact |
| [Main](../modules/main.en.md) | Origin role, acceptance, claims, review ranges, active slot, waits and clearance, replans, feedback, replies and per-input dispositions |
| [Settings](../modules/settings.en.md) | Applied or rejected settings, validation and actual settings, instruction and tool-set versions per turn |
| [Context](../modules/context.en.md) | Budget components, estimated and final measurements, groups removed and reasons, forced crop disclosure, manifest, outstanding gaps and actual request positions |
| [AgentRuntime](../modules/agent-runtime.en.md) | Step, tool group order, approval and allowance consumption, reuse, checkpoint and successor request |
| [Provider](../modules/provider.en.md) | Slot, requested and observed model, payload reference, intent and actual send stage, first and last frames, persistence, stop and usage gaps |
| [Log](../modules/log.en.md) | Source, version, manifest order, authorized and delivered byte ranges, page progress and missing objects. Distinguish model reads from observer reads |
| [Index](../modules/index.en.md) | Generation, watermark, visible candidates, rank basis, filtering and source checks |
| [Consciousness](../modules/consciousness.en.md) | Segment versions, relevance basis, actual references, fading and assembled ranges. Scans cannot count as use |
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

- Advance sync by whole transactions only. Page the detail projection of evidence.list separately per process segment. Pin the end on first read. Bind continuation to boot_id, fixed end and last scanned position in addition to principal, restore epoch, takeover identity, grant generation, visibility and filters. Resume after the verified end for the next batch. Transaction watermarks and trace offsets are independent. Deduplicate replay by respective keys. On unsealed segments, lost tails, expired cursors or discontinuity, reacquire an authorized snapshot and mark unrecoverable gaps.
- Produce allowlisted structured details before nonblocking enqueue to a separate bounded buffer. Account for discarded sequence numbers as gaps. On buffer, storage or retention limits protect business operation and authoritative evidence first. An independent read-only status reports lag, lost ranges, earliest available offset and last contiguous flushed position. Unknown integrity if reporting fails. Observers cannot hold business locks, prolong business snapshots or recursively generate logs from observation.
- Exclude credentials, verification values, raw free-form errors, private paths and hidden model reasoning at capture. Recheck source dependencies and grants for every page, reconnect, export and cache reuse. Withdrawal stops disclosure and invalidates dependent caches and proofs. The host handles already delivered copies under isolation and retention policy. Hide restricted counts and revealing internal sequences from unauthorized readers through opaque continuation tokens.
- Infer zero occurrences within the observed interval only with enabled paths, coverage of every required stage, verified cutoff and final flush, adequate grants and a gap-free set. Missing logs cannot exclude external effects. Delivery still requires channel proof. Report logging overhead and loss separately without assuming zero latency impact.

## Projection and reconstruction example

These are logical views of existing [client](client-api.en.md) operations. Assign a fresh boot_id at each process start. Business commits never wait for trace flush. For one cutoff, capture the transaction watermark then allocated upper bounds per process segment. Only observation may wait. Include only records proven in scope at the cutoff. Mark affected stages UNKNOWN for incomplete flush, ambiguous concurrent ordering or lost process state.

| View | Arguments → result |
|---|---|
| sync · answers | session_id, watermark → input_ids, turn_id?, disposition?, answer_event?, answer_rev?, authorized_body?, next_watermark |
| evidence.list · trace | subject, projection, upper?, cursor?, limit → segment, rows, coverage, gaps, page_digest, set_digest, next?, done |

Start with c9 for Q7. Transaction 81 accepted i42. Its owning turn t5 read bytes [20,40) of s8 through tool g2. Checkpoint p3 binds that source, revision and range. The actual send mapping for attempt a6 includes p3 and saved response r4 links to a6. Transaction 93 publishes reply e107 in the disposition of t5. The runner collects e107 once. Trace back to a6 and g2. A later read of s8 in another turn cannot substitute. With only p3 and no send mapping the answer remains gradable while actual inclusion of s8 stays unknown.
