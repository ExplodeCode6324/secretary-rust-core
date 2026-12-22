# Secretary · Rust Core architecture

[中文](README.md) · [Architecture decisions](decisions/architecture-decisions.en.md) · [System overview](system/overview.en.md) · [Acceptance](contracts/invariants.en.md) · [Work record](../fix/2026-12-21-issue4-supplement/record.en.md)

**WP02 v7 · Design specification.** Secretary accepts requests, remembers promises, arranges work, verifies results and reports to Master in one continuous conversation. Even with a smaller window or an offline executor, it must answer three questions. What was requested? What is complete? What evidence permits the next action?

The revision merged into main establishes the baseline for [issue #4][issue]. Cite commit SHA, path and decision or assertion ID. These documents specify target behavior. [WP03][wp3] carries implementation and testing. Each page links to its translation. Type sketches express contracts. Unimplemented modules must not report availability.

## Reviewing v7

- The [WP06 trial](acceptance/trial.en.md) checks prefix stability and current trusted state before cache and latency. [Work](modules/conscious-work.en.md) requires a tool for initial commitment. Test [repeated editing](modules/task.en.md) separately from one-shot sending.
- [Runtime logs and fixture](contracts/fixture.en.md) define output, answer attribution and coverage. [Segments](system/persistence.en.md) have a 16 MiB cap. Master manages originals. [Observation cases](acceptance/fixture.en.md) test whether tracking changes behavior or loses evidence.
- See [dispatch](modules/action.en.md) and [delivery allowances](modules/task.en.md) for when and how often an existing instruction may run. See [Main](modules/main.en.md) and [Execution](modules/execution.en.md) for continuation after capacity limits and feedback before completion.
- Initial fields and interfaces cover [storage and Log](contracts/fields-store.en.md), [models and tools](contracts/fields-runtime.en.md), [Main and work](contracts/fields-main.en.md). Existing type sketches illustrate state. These three chapters specify fields.
- The [WP03 case index](acceptance/index.en.md) gives delivery order, technical dependencies, test assignments, conditions and system paths for WP04–15. [First hands-on trial](acceptance/trial.en.md) moves to WP06. WP07 completes M1. Acceptance design finalized. All product cases NOT_TESTED.

## Reading paths

1. For architecture review start with evidence and costs of [18 decisions](decisions/architecture-decisions.en.md), then [interaction sequence](system/overview.en.md), [process and dependencies](system/dependencies.en.md), [ownership and transactions](system/persistence.en.md) and [recovery order](system/recovery.en.md).
2. For model behavior follow [Main's 14 tools](modules/main.en.md) into the [native loop](modules/agent-runtime.en.md). Trace [Context requests 100–102](modules/context.en.md) for model visibility after forced eviction and inspect [Provider](modules/provider.en.md) verification of the actual body.
3. For tasks follow [requirements and criteria](modules/task.en.md) through [scheduling](modules/scheduler.en.md), [execution](modules/execution.en.md) and [actions](modules/action.en.md) to effect evidence. Check [fulfillment](modules/consciousness.en.md) and [reporting](modules/notification.en.md) separately.
4. Trace [automatic working memory](modules/consciousness.en.md), [restoration after three months](modules/alignment.en.md) and [idle reset](modules/soft-reset.en.md). Check identity, device and operating grants in the [Academician Chen WeChat scenario](modules/world.en.md).

## 22 module specifications

| Area | Specifications | Critical boundary |
|---|---|---|
| Conversation and inference | [Main](modules/main.en.md) · [AgentRuntime](modules/agent-runtime.en.md) · [Provider](modules/provider.en.md) | Input claim, loop control and saved model responses |
| History and window | [Log](modules/log.en.md) · [Context](modules/context.en.md) | Authorized originals and actual current visibility |
| Working memory | [Consciousness](modules/consciousness.en.md) · [Work](modules/conscious-work.en.md) · [Summary](modules/conscious-summary.en.md) · [Excerpt](modules/conscious-excerpt.en.md) | Obligations, attention and original visibility |
| Memory upkeep | [Maintenance](modules/maintenance.en.md) · [Alignment](modules/alignment.en.md) · [Soft reset](modules/soft-reset.en.md) | Segment repair, long-term restoration and window switch |
| Entities and search | [World](modules/world.en.md) · [Index](modules/index.en.md) | Accepted relationships, registered capabilities and search candidates |
| Delegation and scheduling | [Task](modules/task.en.md) · [Scheduler](modules/scheduler.en.md) · [Execution](modules/execution.en.md) · [Executor](modules/executor.en.md) | Goal, trigger, one run and actual capabilities |
| Operations and resources | [Action / Approval](modules/action.en.md) · [Scope](modules/scope.en.md) | Authorization, verification and release of conflicting resources |
| Configuration and reporting | [Settings](modules/settings.en.md) · [Notification](modules/notification.en.md) | Version switch, in-flight work and actual delivery |

## Shared contracts and open evidence

[Client and administration](contracts/client-api.en.md) · [Health and diagnostics](contracts/diagnostics.en.md) · [Observation and measurement](contracts/measurement.en.md) · [N01–N24](contracts/invariants.en.md)

WP03 arranges the following evidence within the established authority and recovery boundaries. Separate later batches by version. Revisit affected decisions when evidence contradicts a guarantee.

- Provider and Executor implementers select first integrations with real request, stop, permission, continuation and contact-loss evidence.
- Runtime and Context owners calibrate recency, queue shares, health deadlines and segmentation against small windows, backlogs and wait distributions.
- Memory and benchmark owners use same-version direct reads, correction cases and cost to choose retrieval and summary improvements. Storage owners select checkpoint granularity by cold reopen, restore and write amplification. Client owners schedule attachments, push and GUI using feedback and permission checks.

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
