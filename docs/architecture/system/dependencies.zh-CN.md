# 模块装配与等待关系

[架构](../README.md) · [English](dependencies.en.md) · [D01–D03](../decisions/architecture-decisions.zh-CN.md) · [权威表](persistence.zh-CN.md)

一个 Rust 服务进程管理一个数据域。客户端、受控子进程和外部 Agent 可独立退出。工程、构建、CI、配置和运行域独立。开发和生产不得共用可写数据、游标或凭据。benchmark 通过[本地接口](../contracts/client-api.zh-CN.md)连接隔离实例。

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

图示运行时调用，虚线为限时可省略的读取。任务工具通过应用命令排队返回 ID。Main 不在持有写事务或模型槽时同步等待任务模型完成。

| Rust 模块边界 | 允许依赖 | 禁止及降级 |
|---|---|---|
| domain | 共享 ID、版本、事件、证据类型及只读快照 | 不依赖 SQL、客户端、模型或其他领域私有表。不同领域由应用服务组合 |
| application | 领域命令、读取端口、时钟和 UnitOfWork | 不直接改领域行。外部 I/O 在事务外执行，结果重新核版本 |
| runtime | 角色合同、Context、Call、工具执行端口、检查点 | 无 Main 或 Scheduler 业务依赖。缺 Provider 只停推理，缺 Executor 只停委托，查询始终独立 |
| maintenance | 已提交事件、限定读取、独立模型额度与命令入口 | 无反向等待。World、Working view、Index 不互为启动或发布前置。可选输入缺失时标缺范围 |
| infrastructure | 实现内层定义的 Store、CAS、Provider、Executor、传输和诊断端口 | 不拥有应用策略。进程入口负责注入，首期不要求独立服务或消息总线 |

## 资源次序

1. Supervisor 及管理入口有独立控制队列，状态超时不等待挂起组件。写事务只装入已准备的数据和本地复查，回收和备份不得长占写锁。每个域用一个有界写队列，为前台和未决回执保留位置；拥塞时未受理输入明确返回 Busy。
2. Main 保留运行机会。共享单模型槽时先服务排队的 Main，限制连续前台批次，后台按等待时间轮转。任务不得持有调用槽等待审批或工具。维护按小段占用受限份额，积压不能借走保留容量。调用超时释放本地等待，保留远端不确定性、配额和隔离。
3. 非必要读取有期限，不在 UI 线程、写队列或持有发布锁时等模型。Scope 收集资源集合后一次申请，新增依赖成环则拒绝扩展。可重排等待必须带触发条件或下次核查时间，禁止空转。暴露队列深度、最老等待、拒绝量和资源使用，见[诊断](../contracts/diagnostics.zh-CN.md)。

## 单槽的轮换规则

Main 内部将新输入和依赖已解除的原轮各自按就绪顺序排队。同一类连续服务达到配置的正批次上限且另一类非空时，下一次 Main 机会给另一类。保存上次服务类别、连续批次和各队首次就绪依据，重启不能无限插队。与后台争用时，同样在前台批次到限后让最老的合格后台工作推进一个有界步骤，再回前台。若某类无合格项则不浪费槽。

机会以实际获得步骤为准，拒绝、轮询和只读查询不算服务。每个模型步骤在取得槽前复验、与出队同笔登记归属，超时释放本地槽并单独核查远端。重启从持久步骤核实旧占用，不能按失联释放外效隔离。见 [T02、T13](../acceptance/index.zh-CN.md)。
