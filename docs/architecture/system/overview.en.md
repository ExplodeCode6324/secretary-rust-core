# How Secretary keeps working

[Architecture](../README.en.md) · [中文](overview.zh-CN.md) · [D01–D18](../decisions/architecture-decisions.en.md) · [Dependencies](dependencies.en.md) · [Recovery](recovery.en.md)

One local data domain preserves a single Main session. Master can keep talking while background work runs. Windows change. Obligations, original requirements and verifiable outcomes remain addressable by stable identity. Executors can change while Core alone serves historical queries.

## How a request becomes an outcome

Suppose Master says “Prepare the latest list tomorrow morning, send it to the recipient confirmed yesterday and tell me the result.” Each step needs distinct evidence even when multiple records commit together.

```mermaid
sequenceDiagram
    participant U as Master
    participant M as Main
    participant C as Context + Log
    participant I as conscious::work
    participant S as Schedule + Task
    participant E as Execution
    participant X as Executor
    U->>M: Original request
    M->>C: Resolve recipient and corrections
    C-->>M: Authorized source spans
    M->>I: conscious_update to Work.accept for delivery and reporting
    I-->>M: Committed acceptance receipt
    M->>S: Register TaskSpec and due rule
    S-->>M: Task and schedule receipt
    M-->>U: Confirm exact scope and time
    S->>E: One occurrence, one Ready execution
    E->>X: Authorized start
    X-->>E: Delivery evidence or unknown
    E-->>M: Progress or result reference
    M->>C: Recheck current evidence
    M-->>U: Publish scoped result
    M->>I: Resolve only proven criteria
```

1. **Request and acceptance.** [Main](../modules/main.en.md) accepts the original as Input. Clarify “tomorrow morning” if time zone or exact time is unresolved. Check [items](../modules/consciousness.en.md), [facts](../modules/world.en.md) and [history](../modules/log.en.md) before fixing the target. After forced eviction [Context](../modules/context.en.md) exposes gaps and read paths in the actual request. Acceptance records both delivery and reporting criteria.

   Submit both criteria to [Work](../modules/conscious-work.en.md) via conscious_update. Require the acceptance receipt for confirmation. Streaming drafts cannot accept, and refusal cannot dispose of independent queries. Delivery and reporting are linked criteria of this request. Claim independent inputs separately.
2. **Delegation and trigger.** Use schedule_create to create [task](../modules/task.en.md) and [schedule](../modules/scheduler.en.md) atomically. Do not also call task_create. After a crash show “unscheduled” if only the obligation exists. Show a time only with a receipt. Check conditions at due time and create a unique execution. Recheck corrections before dispatch. A changed recipient freezes the old target pending new scope.
3. **Tools and effects.** [Execution](../modules/execution.en.md) obtains resources through [Scope](../modules/scope.en.md). [Action](../modules/action.en.md) records dispatch intent. The [native Executor](../modules/executor.en.md) prepares and sends via its own tools. External job acceptance proves delegation only. If the list arrives without a send receipt, retain partial progress. Main can report “Prepared, delivery awaiting verification.”
4. **Feedback and discharge.** Settle against the agreed criteria only with matching channel, target and content revision evidence. Main receives non-Master feedback, checks original requirements and latest result and publishes a report. Discharge against both proofs. If interrupted after reporting, look up publication by key and finish discharge without resending.

Each step emits [normal runtime logs](../contracts/fixture.en.md). Isolated tests can trace inputs to decisions, attempts, authorized model output and answer events. The [writer](persistence.en.md) rotates independently without requiring an observer. Both approval modes recheck authorized pure reads per page without approvals. Track rereads, pending settlements and per-boot counts separately after forced cropping.

## Three independent kinds of continuity

| Question | Recovery source | Unnecessary prerequisite |
|---|---|---|
| What was said | Log source and authorized original | Old model, index or summary service |
| What remains due | Work, Task, Schedule and actual report | Working view or residency of prior request |
| What is allowed next | Turn, Call, Execution, Action, grants and fences | Full replay or all unrelated work recovering |

## Routine work, restoration and idle cleanup

[Log](../modules/log.en.md) preserves experience and [World](../modules/world.en.md) records accepted relationships. [Consciousness](../modules/consciousness.en.md) keeps recent understanding and outstanding obligations. [Context](../modules/context.en.md) assembles what is needed and permitted at this step. Arrows show events, evidence or requests. Basic reads and recovery never require a full circuit.

```mermaid
flowchart TD
    M[Main] -->|input and response| L[Log]
    M -->|acceptance| W[Work]
    T[Task and Execution] -->|evidence| W
    T --> L
    L -->|new ranges| J[Segment maintenance]
    J --> S[Summary]
    C[Context] -->|exit candidates| E[Excerpt]
    W --> V[Working memory selection]
    S --> V
    E --> V
    V --> C
    C -->|authorized request| M
    L -->|independent scan| A[Bidirectional alignment]
    F[World] -->|accepted versions| A
    W -->|claims| A
    K[Periodic sweep or attention due] --> A
    A -->|verified proposals| O[Domain owners]
    I[Idle interval] --> R[Prepare soft reset]
    R -->|scoped segments| J
    R -->|retiring ranges| A
    J --> H[Verify continuation]
    A --> H
    H -->|only if still idle and complete| C
```

1. **Routine work.** Persist acceptance first and maintain affected segments. Context may notify maintenance early and performs safe exits independently. Recover failed summaries by source. Main need not transcribe tool progress.
2. **Long-running work.** [Attention signals](../modules/scheduler.en.md) and [checks of the original request after three months](../modules/alignment.en.md) restore verifiable context only. Recheck effective scope and [current capabilities](../modules/executor.en.md) if plans or recipients change. Old memory alone cannot justify sending.
3. **Idle cleanup.** Only a [soft reset](../modules/soft-reset.en.md) candidate joins relevant maintenance and alignment results. Foreground always takes priority. Input arriving first continues on the old generation. A committed switch first yields a new generation with reset notice and original access.
