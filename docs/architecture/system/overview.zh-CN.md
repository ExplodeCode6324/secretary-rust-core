# Secretary 怎样持续工作

[架构](../README.md) · [English](overview.en.md) · [D01–D16](../decisions/architecture-decisions.zh-CN.md) · [依赖](dependencies.zh-CN.md) · [恢复](recovery.zh-CN.md)

一个本地数据域长期保留一个 Main 会话。Master 可以在秘书执行后台任务时继续对话。窗口会变化，当前要履行的责任、原始要求和可核验的执行结果始终按稳定身份定位。任务可以换执行器，历史查询只依赖 Core。

## 一条要求如何变成结果

假设 Master 说“明早整理最新清单，发给昨天确认的收件人，并告诉我结果”。下面的每一项都需要独立证据。即使共用一笔事务，也不能互相代替。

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

1. **要求与接受。** [Main](../modules/main.zh-CN.md) 受理原文并分配 Input。若“明早”缺少可用时区或约定时点，先澄清。核对[事项](../modules/consciousness.zh-CN.md)、[事实](../modules/world.zh-CN.md)和[历史](../modules/log.zh-CN.md)后才能固定目标。若历史被强裁，[Context](../modules/context.zh-CN.md) 在实际请求给出缺口和读取入口。接受承诺须登记交付和汇报两个条件。
2. **委托与触发。** 用 schedule_create 原子创建[任务](../modules/task.zh-CN.md)和[计划](../modules/scheduler.zh-CN.md)。不额外调用 task_create。若此时崩溃，仅有承诺时显示“尚未安排”，有回执才显示具体时间。到期后核对条件并生成唯一执行，派发前复查新更正。收件人已变则冻结旧目标，重新确定范围。
3. **工具与效果。** [Execution](../modules/execution.zh-CN.md) 经 [Scope](../modules/scope.zh-CN.md) 取得资源，由 [Action](../modules/action.zh-CN.md) 记录派发意图。[内置 Executor](../modules/executor.zh-CN.md) 用自己的工具整理并发送。外部接单只能证明已交付委托。若收到清单正文但发送回执丢失，保留已完成部分，Main 可报告“已整理，发送待核查”。
4. **反馈与结清。** 取得匹配渠道、目标和内容版本的回执后，执行才可按约定结算。Main 取得非 Master 反馈，重新核对原要求和最新结果，发布报告。凭效果与报告两份证明结清。报告后、结清前断电，按发布键查原报告再补结清，禁止重复发送。

## 三种独立的连续性

| 问题 | 从哪里恢复 | 不要求什么 |
|---|---|---|
| 当时说了什么 | Log 来源和受权原件 | 旧模型、索引或摘要服务 |
| 现在还欠什么 | Items、Task、Schedule 和实际报告 | 看板、上一次请求仍在窗口 |
| 接下来可以做什么 | Turn、Call、Execution、Action、权限和隔离 | 全量重放、无关任务全部恢复 |
