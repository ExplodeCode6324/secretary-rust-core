# Secretary 怎样持续工作

[架构](../README.md) · [English](overview.en.md) · [D01–D18](../decisions/architecture-decisions.zh-CN.md) · [依赖](dependencies.zh-CN.md) · [恢复](recovery.zh-CN.md)

一个本地数据域长期保留一个 Main 会话。Master 可以在秘书执行后台任务时继续对话。窗口会变化，当前要履行的责任、原始要求和可核验的执行结果始终按稳定身份定位。任务可以换执行器，历史查询只依赖 Core。

## 一条要求如何变成结果

假设 Master 说“明早整理最新清单，发给昨天确认的收件人，并告诉我结果”。下面的每一项都需要独立证据。即使共用一笔事务，也不能互相代替。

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

1. **要求与接受。** [Main](../modules/main.zh-CN.md) 受理原文并分配 Input。若“明早”缺少可用时区或约定时点，先澄清。核对[事项](../modules/consciousness.zh-CN.md)、[事实](../modules/world.zh-CN.md)和[历史](../modules/log.zh-CN.md)后才能固定目标。若历史被强裁，[Context](../modules/context.zh-CN.md) 在实际请求给出缺口和读取入口。接受承诺须登记交付和汇报两个条件。

   经 conscious_update 把条件交给 [Work](../modules/conscious-work.zh-CN.md)，收到接受回执才可正式确认。流式草稿不能代替接受，未接受也不应结掉独立查询。原请求包含交付和汇报两个相关条件，独立输入分别认领。
2. **委托与触发。** 用 schedule_create 原子创建[任务](../modules/task.zh-CN.md)和[计划](../modules/scheduler.zh-CN.md)。不额外调用 task_create。若此时崩溃，仅有承诺时显示“尚未安排”，有回执才显示具体时间。到期后核对条件并生成唯一执行，派发前复查新更正。收件人已变则冻结旧目标，重新确定范围。
3. **工具与效果。** [Execution](../modules/execution.zh-CN.md) 经 [Scope](../modules/scope.zh-CN.md) 取得资源，由 [Action](../modules/action.zh-CN.md) 记录派发意图。[内置 Executor](../modules/executor.zh-CN.md) 用自己的工具整理并发送。外部接单只能证明已交付委托。若收到清单正文但发送回执丢失，保留已完成部分，Main 可报告“已整理，发送待核查”。
4. **反馈与结清。** 取得匹配渠道、目标和内容版本的回执后，执行才可按约定结算。Main 取得非 Master 反馈，重新核对原要求和最新结果，发布报告。凭效果与报告两份证明结清。报告后、结清前断电，按发布键查原报告再补结清，禁止重复发送。

每步都产生[正常运行日志](../contracts/fixture.zh-CN.md)。隔离测试可按输入追到判断、尝试、获准的模型输出与答复事件。[写入器](persistence.zh-CN.md)独立分卷，观察端离线不改变业务路径。获权纯读在两种审批模式下均逐页核权免批。强裁后的补读、待整理核销和单次启动计数各自留证。

## 三种独立的连续性

| 问题 | 从哪里恢复 | 不要求什么 |
|---|---|---|
| 当时说了什么 | Log 来源和受权原件 | 旧模型、索引或摘要服务 |
| 现在还欠什么 | Work、Task、Schedule 和实际报告 | 工作视图、上一次请求仍在窗口 |
| 接下来可以做什么 | Turn、Call、Execution、Action、权限和隔离 | 全量重放、无关任务全部恢复 |

## 日常工作、恢复与空闲整理

[Log](../modules/log.zh-CN.md) 留下经历，[World](../modules/world.zh-CN.md) 记录接受的实体关系。[Consciousness](../modules/consciousness.zh-CN.md) 维持近期认知和待履行责任。[Context](../modules/context.zh-CN.md) 只装配这一刻推理需要且有权看到的内容。下图中箭头表示交付事件、依据或请求。底层读取与故障恢复不需沿图走完一圈。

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

1. **普通工作。** 先持久接受，再按受影响的段整理。Context 可提前通知维护程序，但独立执行安全退出。摘要失败时按来源补段。工具调用不要求 Main 手抄进展。
2. **恢复长期工作。** [订阅关注时间](../modules/scheduler.zh-CN.md)与[核对三个月后的原始要求](../modules/alignment.zh-CN.md)只恢复可验证的工作背景。若计划或收件人改变，必须核对新的有效范围和[执行能力](../modules/executor.zh-CN.md)，不能凭旧记忆发送。
3. **空闲整理。** 只有[软重置](../modules/soft-reset.zh-CN.md)候选才汇合相关维护与对齐结果。前台随时优先。若输入先到，旧代继续接待。若交换先提交，新代提示重置并保留原件入口。
