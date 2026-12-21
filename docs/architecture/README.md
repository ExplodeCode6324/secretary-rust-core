# Secretary · Rust Core 架构

[English](README.en.md) · [设计任务 #4][issue] · [证据 WP01](../audit/README.md) · [工作记录](../fix/2026-12-21-issue4-wp02/record.zh-CN.md)

**WP02 v1 · 设计规格。** 以合入 main 的修订为正式基线。引用时同时记录提交 SHA、章节和断言 ID。本文约定系统应当如何工作。实现和效果仍待 [WP03][wp3] 安排验证。

**Main 延续的是对话身份、可追溯的历史和仍待履行的义务。** 每次模型请求只带当前需要的内容。即使一个任务失联、语义维护停滞或模型窗口已满，Master 仍能查到秘书接受过什么、做到了哪一步、还缺哪份证明。

| 从问题进入 | 规范与 #4 决定 |
|---|---|
| 哪条记录可信，断电和换机后怎样找回？ | [权威、事务、历史、设置与还原](storage.zh-CN.md) · 1、2、9 |
| 一段原文何时可以退出，承诺由谁保管？ | [记忆、驻留与请求预算](memory.zh-CN.md) · 3、4、7、10 |
| 一次调用、委托或唤醒如何完成？ | [运行时、状态机与执行证据](runtime.zh-CN.md) · 5、6、11 |
| 出错时还能做什么，怎样证明恢复？ | [故障、客户端与 N01–N12](acceptance.zh-CN.md) · 5、8、11 |
| 哪些保证值得继承？ | [26 条旧规则和 8 类状态机](legacy.zh-CN.md) |

## 进程与依赖

```mermaid
flowchart TD
  UI["TUI / Local API"] --> App["Application commands & queries"]
  App --> Main
  App --> Scheduler
  Scheduler --> Work["Task / Execution / Schedule"]
  Main --> Runtime["AgentRuntime"]
  Work --> Executor["Executor port"]
  Executor --> Runtime
  Executor --> External["External agent / program"]
  Runtime --> Context
  Runtime --> Provider["Provider port"]
  Runtime --> Action
  Main --> Ledger
  Context --> Log
  Context -.-> Views["World / Consciousness / Index"]
  Views -.-> Log
  App --> Unit["UnitOfWork"]
  Unit --> Store["SQLite WAL + CAS"]
```

图示调用或数据需求，虚线为可降级读取。只画主要路径。所有写入都遵守[所有权表](storage.zh-CN.md)。

| 层 | 允许依赖与禁止反向依赖 |
|---|---|
| 进程装配与应用服务 | 注入端口实现，调度领域命令，组织 UnitOfWork。UI、自动化、维护和 Scheduler 均经命令入口。独立工程、构建、CI、配置与数据域，开发与生产分离，旧系统只作离线参照 |
| 领域 | 只依赖类型、纯规则和显式快照。跨领域传 ID、修订与证据，通过应用服务调用对方命令。禁止互写表、直接依赖 Adapter 或在事务中等回调 |
| 运行时 | 硬依赖 Log 直读、Context、Call、Settings 和受控工具接口。推理需要可用 Provider。原生 Executor 复用运行时，运行时不依赖 Main 或调度。外部启动和控制必须经 Action |
| 基础设施 | SQLite、CAS 与 Adapter 实现向内定义的端口。Store 不调用模型。可选维护在提交后消费变更，各自追赶。基础启动不等待视图、索引、执行器注册或外部服务 |

Rust 以承载数据的枚举表示等待原因与下一步，以私有构造器约束合法迁移。可重建投影可丢弃。启动按当前行、未决索引和引用恢复，禁止每次行动前全量重放。单写事务串行决定受理和派发顺序，绝不将外部执行纳入本地原子性。

## 一条跨模块路径

1. Master 要求“明早把整理好的清单发给指定收件人并告诉我”。受理返回 Input ID。Main 接受后，Ledger 单独记下发送与汇报两项条件，Schedule 登记到期动作。仅有承诺不能声称已设好定时。
2. Main 委托整理，Task 记录清单验收条件，Execution 默认使用内置执行器。若指定外部 Agent，合格清单本身可以满足整理任务。TaskLog 保存交付物，MainLog 引用结果。历次对话退出后，Main 仍可经 Ledger 和 Log 找回原始收件人要求。
3. 到期触发唯一输入，Main 核对后续更正和当前授权。发送 Action 落盘后才交付。若连接断开，Main 可以回答其他问题并说明待核状态，不能重复发送或宣告履约。
4. 重启后凭原操作查渠道证明，确认收件人与内容。若符合约定，记录效果并向 Master 发布报告，Ledger 凭两项证据结清。若渠道无法证明结果，保留未决和核查入口。即使看板永久丢失，这些步骤仍有依据。

## 证据如何改变选择

[WP01](../audit/README.md) 区分旧 main、冻结批次与其他历史结果。两版精确来源见[旧规则](legacy.zh-CN.md)。[旧计划 #150][old] 的可测成本和可靠性要求进入验收。[#151][split] 的改名、迁移及旧准入次序不继承。

| 观察 | 取舍 |
|---|---|
| B01–B02b、B11 · 36 个恢复阻断臂有不同首因。另批结果不并入 | 预算让出、传输不明与外效不明分开，见 N02、N06、N12 |
| B04、B05、B05a · 29 次退出有 28 次混合裁剪，摘要提交与答题使用也有间隔 | 强裁只放宽近期保护，健康变化重算，维护和请求各自举证，见 N03–N05 |
| B03、B05b、B09、B10 · 缓存统计、截断、宿主和裁判各有缺口 | 逐字段保存来源，证据快照全量分页，独立评分，见 N10 |
| B06–B08 · 重复目标、工具权限错配和在途漂移 | 逐目标核查，声明真实能力，按水位区分新旧请求，见 N06–N07 |
| [X01–X05](../audit/cases.zh-CN.md) · 可发现、可读取和答对有不同反例 | 暴露范围与实际读回分别记账，按时点核对纠正。N03、N09 不保证回答质量 |
| [P01–P05](../audit/performance.zh-CN.md) · 服务等待、估算差、重试和本地放大 | 请求稳定指令与工具定义前置，可变视图和轮次内容随后，协议要求优先。复用不可变来源，测量实际前缀及写入，见 N05、N11、N12 |

## 待证事项

以下不改变首批所有权、端口或恢复规则。[WP03][wp3] 安排具体实现和试验。后到证据若推翻上述保证，只重审受影响决策。

| 范围 | 承接者与决定所需证据 |
|---|---|
| 首个模型与外部执行器 | Provider / Executor 实现者验证实发载荷、停止、权限、原生续接和失联核查后选择具体版本 |
| 近期保护、分段、健康期限与队列份额 | Runtime / Context 负责人用小窗口、长积压和主会话等待分布定参数。不能放松完整协议和降级禁强裁 |
| 检索与记忆收益 | 记忆与 benchmark 负责人用同版直读对照、纠正反例及新增成本决定 FTS5、向量与摘要策略 |
| 存储优化与外围流程 | 存储负责人用冷重开与还原、写放大决定检查点粒度。客户端负责人凭实际使用与权限验证安排附件、推送和图形客户端 |

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[old]: https://github.com/ExplodeCode6324/Secretary/issues/150
[split]: https://github.com/ExplodeCode6324/Secretary/issues/151
