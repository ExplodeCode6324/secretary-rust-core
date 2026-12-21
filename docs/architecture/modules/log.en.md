# Log · From a historical event to its original

[Architecture](../README.en.md) · [中文](log.zh-CN.md) · [Decisions D02, D04, D06](../decisions/architecture-decisions.en.md) · [Context](context.en.md)

**“The executor reported sending it”** can be a complete, verifiable TaskLog entry. It proves the report occurred. Delivery depends on [Execution](execution.en.md) criteria and [Action](action.en.md) channel evidence. Accepting the statement into long-term knowledge requires a separate [World](world.en.md) decision.

## 1 · Record once, read through different views

Log alone appends events and writes the original catalog, provenance edges and withdrawal records. Domain owners supply events as they commit changes. Store provides [bytes and transactions](../system/persistence.en.md). Models have no general tool to append, rewrite or withdraw logs. [Runtime logs](../contracts/fixture.en.md) rotate diagnostic files independently of these originals and events. Rotation leaves sources, visibility and history cursors unchanged.

```rust
enum Stream {
    Main(SessionId),
    Task(TaskId, Option<ExecutionId>),
    System,
}
struct Event {
    domain_id: DomainId, tx_seq: TxSeq, event_seq: EventSeq,
    stream: Stream, recorded_at: UtcInstant, kind: EventKind,
    subject: SubjectRef, correlation_id: CorrelationId,
    causes: Vec<EventSeq>, sources: Vec<SourceId>,
}
struct Source {
    id: SourceId, origin: EventSeq, actor: ActorRef, content: ObjectRef,
    format: Format, dependencies: Vec<SourceSpan>, scope: ScopeRef,
}
```

| Stream | Locatable evidence |
|---|---|
| MainLog | Inputs, replies, tool exchanges, delegation, progress and reports. Link the latter to Task, Execution and events without duplicating the entire run |
| TaskLog | Task goal, execution steps, session observations, deliverables and available process and effect evidence. Query by task_id even before Execution exists |
| System | Settings changes, persistable component faults and recovery, system maintenance events. Access requires separate authorization |

- Each event belongs to one stream. One tx_seq per transaction may contain multiple strictly increasing domain-wide event_seq values. Filter by Core ingestion time in UTC. Native clocks supply provenance only. Order the unified timeline by event_seq, group by correlation_id and follow causes for causality. Clients [sync](../contracts/client-api.en.md) whole transactions. History page boundaries are independent.
- Each original has a permanent, never-reused source_id binding initial event, domain, actor role, immutable content digest and length. Identical bytes may share storage but their source identities and permissions remain distinct. Distinguish Master, timer, environment, model inference, tool observation and executor report. Derived material records source ranges and authors. Quoting cannot elevate authority.
- History joins authoritative [Task](task.en.md) and Execution records. Navigate from a Main result link or catalog to task_id, execution_id, TaskLog, source_id and original. Interpret external session IDs only within the matching instance and version. Removing the executor leaves this path intact.

## 2 · Append, withdrawal and damage

| Log entry | Preconditions and transition | Interruption and reactivation |
|---|---|---|
| `append` | CAS published, identity valid, references verified. Absent becomes Available. Commit event, domain changes, references and receipt together | Uncommitted bytes cannot be listed. Resolve lost acknowledgement by original key. Never edit committed events in place |
| Correction | A new event references the corrected event and new source. Preserve the prior statement for historical queries | Resolve current revisions at domain owners. Never execute old tool results to reconstruct facts |
| `withdraw` | Only an authorized administrative command with expected revision moves Available to Withdrawn. Commit withdrawal basis, visibility generation and invalidation event together | Repeat commands return the original receipt. Withdrawn is terminal for that identity. Reintroduction requires fresh authority and a new source without clearing old withdrawal |

Missing or damaged bytes are read faults. They do not alter source state. Reject links, wrong length and digest mismatch. Return MissingObject or CorruptObject with restricted locators to authorized principals. Report to [Supervisor](../contracts/diagnostics.en.md) and pause affected reads, eviction and dependent decisions. [Repair](../system/recovery.en.md) requires the same identity, digest and length, a grant check and a successful page read. Summaries, search copies and similar bytes cannot replace an original.

## 3 · A real path available to the model

[Main](main.en.md) and the [native executor](executor.en.md) use the first two tools within their respective grants. Tasks see only authorized delivered materials and scoped logs. Main private source references do not grant Task access. Direct reads use SQLite relational indexes and CAS without semantic maintenance or search services. Models cannot supply local paths, bare digests or self-selected caller identities.

| Model tool → interface | Input | Success |
|---|---|---|
| `log_list` → `log.list` | Filter by stream, session_id, task_id, execution_id, half-open UTC range and after_seq, or supply manifest alone. Both modes accept cursor and limit | Authorized membership count, event and source IDs, role, links, length, readable ranges, next and done. Manifests also list groups, missing ranges, ranges pending maintenance, unavailability and eviction reasons (including prior forced cuts), filtered by access |
| `log_read` → `log.read` | source_id, offset, max_bytes and optional cursor. Cap each page | Source and content revision, digest, total bytes, actual half-open range, original, next and done. Return text or permitted original chunks according to format |
| `log_recall` → [Index](index.en.md) | Optional for Main. query and optional filters, cursor and limit | Candidate sources, match ranges, watermark and coverage gaps. Recheck access at source. Use log_read for evidence. When unavailable read by stream or manifest |

**Manifest mode.** [Context](context.en.md) builds the manifest. The application verifies domain, role, session or execution and residency revision, then passes immutable membership to Log. Log lists by stable manifest ordinal and checks each source. When tool exchanges advance residency, continue paging the original read-only manifest at its bound revision. A manifest ID grants no authority and cannot bypass withdrawal with an old snapshot. Re-locate intervals against the currently valid manifest when needed. Membership and pending maintenance reflect assembly time. Resolve originals under current grants, revealing only permitted gaps after loss of access or withdrawal. Protect restricted identities, counts and content. Retrieval alone never clears pending maintenance.

**Paging and grants.** Pin the committed upper bound on first enumeration. Tamper-resistant cursors bind domain, restore epoch, takeover_id, principal, role, grant and visibility generations, filters, upper bound and last scanned key. Body continuations also bind source_id, content version and next byte. Advance strictly by event_seq or manifest ordinal. Byte offsets never identify members. Continue through an empty page only when next advances. Only done marks completion. New members wait for a fresh snapshot. Count only authorized membership and show restricted gaps only as permitted.

Before releasing each page check current grants, withdrawal and the source dependency chain. Return Denied on loss of access or ResyncRequired on changed cursor scope, fork or expiry. Reauthorize cached pages, saved tool results, derived text, historical exports and unsent requests. Withhold content if dependency validity is unknown. Already sent requests cannot be recalled retroactively. Preserve restricted evidence and reassemble before new dispatch.

**Paging example.** Manifest m128 identifies s7 with range [0,600). Request 256 bytes under the current budget. If a UTF-8 character straddles the boundary, return only [0,254). Continue at 254, never 256. If even the first character cannot fit return Capacity with minimum viable bytes. A continuation that repeats a position with no new range yields NoProgress. Explicit rereads still recheck access and return the requested range. Shrink pages, correct or park within [Runtime](agent-runtime.en.md) limits. Both default and strict require access checks per pure-read page without individual approval.

Queries never mutate business state, refresh activity or trigger maintenance. Runtime separately persists the page, matched result and continuation checkpoint under the tool invocation identity. On restart recover saved results and check which page reached an actual request. Distinguish unread, returned but not included, included and cited in a reply. Never rerun a historical command to obtain its output.

## 4 · Acceptance

- Uninstall the executor, disable semantic modules and cold restart. Locate TaskLog from the Main delegation event. Enumerate 21 sources, adding an event after member 20. The original snapshot must yield the original 21 exactly once. Only a fresh snapshot shows the addition. Retrieve all bytes of s7, match the digest and verify the actual request.
- Withdraw s7 between pages. Old cursors, tool results and cached grants must not recover restricted content. Continue on independently valid sources and complete unrelated reads and conversation. Separately repair a missing original and resume by the same identity. See [acceptance contracts](../contracts/invariants.en.md).
