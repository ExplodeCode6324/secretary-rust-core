# How Secretary keeps working

[Architecture](../README.en.md) · [中文](overview.zh-CN.md) · [D01–D16](../decisions/architecture-decisions.en.md) · [Dependencies](dependencies.en.md) · [Recovery](recovery.en.md)

One local data domain preserves a single Main session. Master can keep talking while background work runs. Windows change. Obligations, original requirements and verifiable outcomes remain addressable by stable identity. Executors can change while Core alone serves historical queries.

## How a request becomes an outcome

Suppose Master says “Prepare the latest list tomorrow morning, send it to the recipient confirmed yesterday and tell me the result.” Each step needs distinct evidence even when multiple records commit together.

```mermaid
sequenceDiagram
    participant U as Master
    participant M as Main
    participant C as Context + Log
    participant I as conscious::Items
    participant S as Schedule + Task
    participant E as Execution
    participant X as Executor
    U->>M: Original request
    M->>C: Resolve recipient and corrections
    C-->>M: Authorized source spans
    M->>I: Accept delivery and reporting obligations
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
2. **Delegation and trigger.** Use schedule_create to create [task](../modules/task.en.md) and [schedule](../modules/scheduler.en.md) atomically. Do not also call task_create. After a crash show “unscheduled” if only the obligation exists. Show a time only with a receipt. Check conditions at due time and create a unique execution. Recheck corrections before dispatch. A changed recipient freezes the old target pending new scope.
3. **Tools and effects.** [Execution](../modules/execution.en.md) obtains resources through [Scope](../modules/scope.en.md). [Action](../modules/action.en.md) records dispatch intent. The [native Executor](../modules/executor.en.md) prepares and sends via its own tools. External job acceptance proves delegation only. If the list arrives without a send receipt, retain partial progress. Main can report “Prepared, delivery awaiting verification.”
4. **Feedback and discharge.** Settle against the agreed criteria only with matching channel, target and content revision evidence. Main receives non-Master feedback, checks original requirements and latest result and publishes a report. Discharge against both proofs. If interrupted after reporting, look up publication by key and finish discharge without resending.

## Three independent kinds of continuity

| Question | Recovery source | Unnecessary prerequisite |
|---|---|---|
| What was said | Log source and authorized original | Old model, index or summary service |
| What remains due | Items, Task, Schedule and actual report | Board or residency of prior request |
| What is allowed next | Turn, Call, Execution, Action, grants and fences | Full replay or all unrelated work recovering |
