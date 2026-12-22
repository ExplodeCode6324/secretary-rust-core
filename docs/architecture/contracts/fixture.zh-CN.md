# 运行日志与 fixture · 从提问追到内部决定

[架构](../README.md) · [English](fixture.en.md) · [本地协议](client-api.zh-CN.md) · [测量](measurement.zh-CN.md) · [验收](../acceptance/fixture.zh-CN.md)

**目标。** 黑盒执行器只有两个能力。按正常会话投题，从[获权 fixture 日志](../acceptance/black-box.zh-CN.md)读取系统状态和正式输出。下文收答和追踪是同一读取职责的不同投影，仍须分权。即使执行器断开，Secretary 也应按原来的权限、时序规则和恢复路径工作。

## 两种记录级别共用一条写入路径

- **normal 默认开启。** 各模块记录启动与退出、版本、阶段和状态变化、耗时、计数、重试、首错及最近错误码、降级与恢复，按内部关联键追踪。默认文件为结构化帧，终端 stderr 另发精简脱敏状态和告警，协议流不混入人读文本。白名单不含输入、提示、模型输出正文、工具参数值、原文和任意异常字符串。
- **fixture 显式启用。** 在相同基础上增加下表逐判断、逐尝试与覆盖证明。独立的 model.output 采集开关及 observe.model_output 授权控制可见模型输出。两种模式遵守[写前分卷与原卷保留](../system/persistence.zh-CN.md)，都不作为模型记忆、审批依据或业务恢复源。

## 谁能改变什么

- 宿主在隔离测试域冻结版本、配置、启停与封存，核验独立存储和投递边界。未证实隔离拒开 fixture。就绪声明模块、构建、配置修订、事件版本、记录范围、输出开关、卷限与队列上限。重启变化另分试验。
- 宿主把 session.speak_as_master 限定到该域、该会话和投题连接。main.accept 产生正常 Origin::Master 输入，允许查本人的命令回执与对应回答。该能力可触发测试域内正常委托，不能授予 admin.control、代签批准或在域外执行。独立观测连接仅有 observe.readonly 及另授的输出读取权。禁止执行器回填工具、调时钟、强制维护、读库、CAS、内存或私有文件。需人工决定时报告等待。
- 题号与命令的对应表、参考答案、评判规则及评分留在外部。fixture 不增加模型工具、提示、历史、隐藏答案或预算，也不启用业务特例。隔离单元测试用的 Fixture Helper、可控帧和故障注入均无运行时入口给执行器。每次试验标明真实或受控依赖。

## 一次投递的两个独立结果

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

1. **投题。** snapshot 固定起点并订阅 sync，main.accept 投题。持久映射外部题号到域、接管、主体和 command_id，回执绑定 input_id 与获权事务标记。断线按原键核实，未证未提交保持未知。换代或换接管终止跟踪，禁止跨域重投。
2. **收答。** 按 input_id → turn_id → disposition → MainLog 公开答复事件追踪。独立请求各自成轮，不能共享处置。按发布事件去重，按同版投影跨页收齐。不能按顺序或同文匹配。草稿、工具返回、接受回执、通知、反馈与模型输出各自留证，均不算正式答复。停放、撤回、拒绝、无答、受限及超时分列。截止只结束观测，迟到另记。
3. **追踪。** 观察者经 sync 追踪已提交日志，用 evidence.list 按输入、因果事件及对象版本追溯，含跨轮派生工作。以试验预定截止时取得的快照水位和各日志段尾为上界。对每个断言分别记录支持、反证或 UNKNOWN 和依据。未完成、记录不完整与结果失败分别统计。答复可以有效而内部使用证据不足。已答不意味着委托完成。

## 日志合同

[权威事务](../system/persistence.zh-CN.md)保留已有事件与回执。详细日志只投影已有证据或补充过程观察。任何模块不得根据观察者是否在线改变行为。下表沿用[字段约定](fields-store.zh-CN.md)，逻辑字段可由原记录联查。

| 记录 | 关联和判读 |
|---|---|
| Committed | 域、restore_epoch、takeover_id、tx_seq、event_seq、correlation_id、causes、subject、来源和修订。只按完整已提交事务重放。回滚不发布成功事件 |
| Detail | 域和接管同上。内部以 boot_id、detail_seq 唯一。采集时绑定 scope、来源及传递依赖版本、显式无依赖依据、schema_version、module、kind、stage、observed_at、单调耗时、关联键、父引用及可选提交引用。未提交与回滚也绑定依赖，缺证封闭。异步按因果，不按墙钟排序 |
| Decision | 每次判断记录规则版本、对象、前态、预期及实际修订、逐条件结果、证据引用、选择分支、后态或无变化、阻断依赖和下一入口。区分真、假、未知、短路未执行和不适用。按原求值过程记录，禁止为填日志额外求值 |
| Attempt | 每次入队、开始、派发、返回、校验、重试、结算和恢复按适用阶段留原键、步骤代、尝试号、耗时、计数、原因码、首错引用和重试前驱。复用须指向被复用记录。外部未暴露的步骤保持未知 |
| Coverage | 各模块、种类、版本与获权区间分别声明启用、未支持、延迟、过滤、丢失或完备。仅为可披露成员提供页和集合摘要、边界与结束标志。无法披露过滤事实时对同类视图统一返回范围受限，缺声明不能证明完整 |

## 模型输出如何取证

在 fixture 启用输出采集时，Provider 为每个调用尝试记录 model.output。按调用、尝试、角色、输出项顺序和种类关联获准的可见文本、工具提议及维护结构化结果。区分部分实返、完整实返、解析或策略拒绝、已存、已采纳和已发布。逐阶段只记实际观察。拒绝与中断不能补写成完整结果。仅 Main 已提交的答复事件能充当答案。

已存结果引用不可变响应及获准区间，按需投影。未保存的可见片段仅在测试数据获准、来源可界定且通过白名单时分片记录。两者都排除隐藏推理、密钥、凭据、验证值、私有路径及未过滤的原始帧。不能确认安全时整项抑制。获权投影明确完整、部分、已遮蔽或不可用，按输出修订、片序、长度及摘要核实可见全集。禁止依据遮蔽结果声称还原全部原文。

## 各模块的最小详细日志

判断和尝试字段逐行适用。请求与已存结果采用引用，唯一的可见输出扩展见上节。各模块随版本登记事件种类、阶段与完备条件，未接入显式标为不支持。

跨模块核查以原输入和事件因果为准。按受限视图关联单元覆盖、逐轮处置、草稿可见性、Work 接受与争议、GroupId 闭合顺序、共享驻留修订、前缀检查与失效原因、过期调用前驱与续办决定、成果机会和各步 Action。复用下表来源与 [Store 诊断](diagnostics.zh-CN.md)，不在观察端重演判断或引入新写入口。

| 模块 | 必须能从日志回答的问题与依据 |
|---|---|
| Store / Client | 请求归属、去重命中、预期版本、提交或拒绝、回执、原件校验、重开代次和失写范围 |
| [Supervisor](diagnostics.zh-CN.md) | 健康代、探针期限、首错、积压与实际推进、恢复条件和受影响范围 |
| [Main](../modules/main.zh-CN.md) | 来源角色、受理与认领集合、待核范围、活动槽、等待及解除、重拟、反馈关联、答复和逐输入处置 |
| [Settings](../modules/settings.zh-CN.md) | 申请、校验、拒绝、生效版本和各轮实际绑定的配置、指令及工具集版本 |
| [Context](../modules/context.zh-CN.md) | 预算、实际退出组、强裁通告、缺页、待整理、核销、单次启动计数、告警及实发位置 |
| [AgentRuntime](../modules/agent-runtime.zh-CN.md) | 步骤、工具组顺序、批准和额度消耗、复用、检查点及后继请求 |
| [Provider](../modules/provider.zh-CN.md) | 逻辑槽、绑定模型与可见实返身份、载荷引用、发送意图和实发阶段、首末帧、保存、停止与逐项用量缺口 |
| [Log](../modules/log.zh-CN.md) | 来源、版本、清单序、获权区间、实读字节范围、分页推进与缺件。区分模型读取和观测读取 |
| [Index](../modules/index.zh-CN.md) | 代次、水位、可见候选、排序依据、过滤和回源结果 |
| [Consciousness](../modules/consciousness.zh-CN.md) | 各段版本、相关性依据、实际引用、摘要衰减与装配范围。扫描不算使用 |
| [Work](../modules/conscious-work.zh-CN.md) | 接受、保护、未决条件、关注时点、证明、解除或拒绝依据 |
| [Summary](../modules/conscious-summary.zh-CN.md) | 来源覆盖、候选修订、冲突、衰减与退出原因 |
| [Excerpt](../modules/conscious-excerpt.zh-CN.md) | 关联原文区间、去重、是否装配、失效与回收 |
| [Maintenance](../modules/maintenance.zh-CN.md) | 作业、段、冻结范围、调用、格式首错、逐项校验、额度、发布和采纳回执 |
| [Alignment](../modules/alignment.zh-CN.md) | 两方向游标、未挂接后文、缺页、冲突、修正建议及领域处置 |
| [Soft reset](../modules/soft-reset.zh-CN.md) | 前台活动代、空闲时长、维护与对齐回执、推迟条件、切换前后窗口和首次接续 |
| [World](../modules/world.zh-CN.md) | 实体与关系版本、有效区间、可见候选、消歧、冲突及当前路线复核 |
| [Task](../modules/task.zh-CN.md) | 要求修订、授权及分项机会、预占与耗用、剩余条件和逐项验收 |
| [Scope](../modules/scope.zh-CN.md) | 资源引用、冲突范围、取得、隔离、解除与证据 |
| [Action](../modules/action.zh-CN.md) / Approval | 最后放行时输入上界、逐项守卫、批准消费、目标绑定、进程和效果分别核查 |
| [Execution](../modules/execution.zh-CN.md) | 启动引用、阶段、问题修订、控制交付、分项证据、取消与最终反馈 |
| [Executor](../modules/executor.zh-CN.md) | 能力观察时效、候选与路由理由、原生接单、续接或失联及不可观测边界 |
| [Scheduler](../modules/scheduler.zh-CN.md) | 规则版本、时钟依据、发生项、条件、漏触发处置、唤醒和关注交接 |
| [Notification](../modules/notification.zh-CN.md) | 去重键、发布、渠道接受、展示与已读分别留证 |

## 断流、限流和撤回

- sync 按完整事务推进。evidence.list 独立冻结获权视图和跨卷上界，续页令牌绑定域、恢复代、接管、主体、权限代、可见性、过滤、各启动尾与扫描位置。重放以同视图稳定的随机 detail_id 去重。所有受限投影含回执、父引用、事务和事件均使用不透明身份和水位。禁止外露 detail_seq、物理卷、偏移、跳号及受限数量。服务端跨越过滤行再组页。失联重连先验原视图、映射和游标，仍有效则同视图续读。换权、映射丢失、重启缺尾或无法验证连续性时重取获权快照，声明无法补证的范围。
- 模块非阻塞投递至独立有界缓冲。分配序号后失写须记缺口，按[分卷合同](../system/persistence.zh-CN.md)报告积压、丢失和可证尾部。观测者不持业务锁、不延长业务快照，不因观测递归产生日志。
- 采集仅取允许字段。逐页发布、重连、导出与缓存复用均重验依赖和现权，撤回立即限制后续披露并使相关缓存与证明失效。已交付副本由宿主隔离保管，系统无法收回。禁止因撤回或保留时长删除原始日志。
- 只有受测路径已启用、所需阶段均有覆盖、截止与最终写出已核清、权限充分且无缺口时，才可由完整集合证明观察区间内次数为零。缺日志不能证明没有外效。对外送达仍需原渠道证据。另报日志开销与丢失，不预设零时延影响。

## 投影与还原示例

以下是 [客户端](client-api.zh-CN.md)上已有操作的逻辑视图。每次启动分配新 boot_id。业务事务不等日志落盘。对同一截止点，先记事务水位，再取各进程段已分配上界，等待只发生在观测侧。仅计入可证明属于该截止范围的记录。未完成写出、并发跨界无法排序或进程已丢失时，相关阶段标 UNKNOWN。

| 视图 | 参数 → 结果 |
|---|---|
| sync · answers | session_id, watermark, answer_cursor?, limit → input_ids, turn_id?, disposition?, answer_event?, answer_rev?, answer_source_id?, authorized_body?, next_answer_cursor?, done, next_watermark |
| evidence.list · trace / model.output | subject, projection, upper?, cursor?, limit → view_id, rows, coverage, gaps, page_digest, set_digest, next?, done |

下例数字用于内部核查，执行器只收不透明关联标记。从题目 Q7 对应的 c9 开始。已受理 i42，事务 81。认领轮 t5 经工具 g2 读到 s8 的 [20,40) 字节。检查点 p3 绑定该来源、修订及区间。调用 a6 的实发映射包含 p3，已存响应 r4 关联 a6。事务 93 在 t5 处置中发布答复 e107。执行器按 e107 只收一次。取证时回到 a6 和 g2，另一个轮次事后读取 s8 不得补作证明。若只查到 p3 而找不到实发映射，则回答仍可评分，s8 是否实际送入保持未知。
