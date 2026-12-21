# Module composition and waits

[Architecture](../README.en.md) · [中文](dependencies.zh-CN.md) · [D01–D03](../decisions/architecture-decisions.en.md) · [Authority table](persistence.en.md)

One Rust service process owns one domain. Clients, controlled subprocesses and external agents may exit independently. Keep project, build, CI, configuration and runtime independent. Development and production never share writable data, cursors or credentials. Benchmark connects to an isolated instance through the [local interface](../contracts/client-api.en.md).

```mermaid
flowchart TD
    UI[Local API] --> APP[Application services]
    APP --> Main
    APP --> S[Scheduler]
    S --> T[Task and Execution]
    Main --> R[AgentRuntime]
    T --> X[Executor port]
    X --> R
    X --> E[External instance]
    R --> C[Context]
    R --> P[Provider port]
    R --> A[Action port]
    C --> L[Log]
    C -.-> M[Optional read views]
    APP --> U[UnitOfWork]
    U --> DB[SQLite WAL and CAS]
```

The graph shows runtime calls. Dashed reads are optional with deadlines. Task tools queue through application commands and return IDs. Main never waits for a task model while holding a writer transaction or model slot.

| Rust module boundary | Allowed dependency | Exclusion and fallback |
|---|---|---|
| domain | Shared ID, revision, event and evidence types and read snapshots | No SQL, client, model or private peer tables. Application services compose owners |
| application | Domain commands, query ports, clock and UnitOfWork | No direct domain row changes. External I/O runs outside transactions with version rechecks |
| runtime | Role contract, Context, Call, tool execution ports and checkpoints | No Main or Scheduler business dependency. Missing Provider pauses inference, missing Executor pauses delegation, queries remain independent |
| maintenance | Committed events, scoped reads, independent model share and command ports | No reverse wait. World, Working view and Index never gate one another's startup or publication. Mark missing optional coverage |
| infrastructure | Implement inward Store, CAS, Provider, Executor, transport and diagnostic ports | No application policy. Inject at process entry. No extra service or message bus required initially |

## Resource order

1. Supervisor and management have their own control queue. Status timeouts never await a hung component. Write transactions install prepared data with local checks. Collection and backup cannot monopolize the writer. Reserve capacity in the bounded domain writer queue for foreground work and outstanding receipts. Return Busy for unaccepted input under congestion.
2. Reserve service for Main. With a single shared model slot prefer queued Main at boundaries, cap consecutive foreground batches and rotate aging background queues. Tasks cannot hold model slots while awaiting tools or approvals. Maintenance takes a bounded share in short segments without borrowing reserves. Timeouts free local waits while retaining remote uncertainty, quota and fences.
3. Bound optional reads. Never await models on the UI thread, writer queue or while holding publication locks. Scope acquires resource sets together and rejects cyclic expansion. Requeue only with a trigger or next probe time. Expose depth, oldest wait, rejections and resource usage via [diagnostics](../contracts/diagnostics.en.md).

## Rotation with one slot

Main queues fresh inputs and unblocked prior turns separately by readiness. At the configured positive consecutive batch limit with both queues nonempty, give the next Main opportunity to the other class. Persist the last class, consecutive count and original readiness evidence so restarts cannot repeatedly jump the queue. Under background contention grant the oldest eligible background work one bounded step at the foreground batch limit, then return to foreground. Never idle a slot for an empty class.

Count actual steps, excluding rejection, polling and read-only queries. Revalidate before allocation and record ownership atomically with dequeue. On timeout release the local slot and reconcile the remote attempt independently. Rebuild occupancy from durable steps after restart. Lost contact cannot release effect isolation. See [T02 and T13](../acceptance/index.en.md).
