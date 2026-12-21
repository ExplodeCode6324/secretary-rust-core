# Fixture 模式 · 从提问追到内部决定

[架构](../README.md) · [English](fixture.en.md) · [本地协议](client-api.zh-CN.md) · [测量](measurement.zh-CN.md) · [验收](../acceptance/fixture.zh-CN.md)

**目标。** 执行器只做三件事。按正常会话投递问题，收取实际公开回答，追踪模块日志确认发生过什么。即使执行器断开，Secretary 也应按原来的权限、时序规则和恢复路径工作。

## 谁能改变什么

- 在独立测试域启动时，宿主显式选择观测配置 fixture，缺省关闭。宿主负责隔离、冻结二进制和配置、进程启停、重启与封存。隔离无法核准时拒绝启用。就绪信息声明构建、配置修订、模块清单、事件版本、记录范围、保留与资源上限。重启核对清单，变化另分试验。
- 投题身份仅能在指定测试会话按已授予的正常输入权限发言、查自己命令的回执及收答。观测身份单独授予限定范围的只读权限。角色从连接取得，测试文字不能自授 Master 身份。执行器无管理入口，不批操作、不回填工具结果、不强制维护、不调时钟、不直读数据库、CAS、进程内存或私有文件。需要人工决定时报告等待。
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

1. **投题。** 先以 snapshot 固定起始水位并订阅 sync，再用 main.accept 发送正文。外部持久映射题号到域、接管身份、投递主体和 command_id。收到回执后绑定 input_id、tx_seq。失联按原键查，未证未提交则保持未知。换恢复代或接管身份时终止旧跟踪，禁止自动跨域重投。
2. **收答。** 由同步日志从 input_id 经认领集合、turn_id、disposition 找到 MainLog 已提交的公开答复事件，按该事件身份去重，用获权答案投影取完整正文和版本。大答复沿同版分页取全。合批时保留原输入集合与共享答复，缺单题归属则单题不可判。禁止按先后或文本匹配。预览、通知、反馈、工具结果及 Provider 完成均不算公开答复。停放保留等待原因，撤回、拒绝、无答处置、答复受限、超时分别列示。截止只结束本次观测，迟到另记，不取消原工作。
3. **追踪。** 观察者经 sync 追踪已提交日志，用 evidence.list 按输入、因果事件及对象版本追溯，含跨轮派生工作。以试验预定截止时取得的快照水位和各日志段尾为上界。对每个断言分别记录支持、反证或 UNKNOWN 和依据。未完成、记录不完整与结果失败分别统计。答复可以有效而内部使用证据不足。已答不意味着委托完成。

## 日志合同

[权威事务](../system/persistence.zh-CN.md)保留已有事件与回执。详细日志只投影已有证据或补充过程观察。任何模块不得根据观察者是否在线改变行为。下表沿用[字段约定](fields-store.zh-CN.md)，逻辑字段可由原记录联查。

| 记录 | 关联和判读 |
|---|---|
| Committed | 域、restore_epoch、takeover_id、tx_seq、event_seq、correlation_id、causes、subject、来源和修订。只按完整已提交事务重放。回滚不发布成功事件 |
| Detail | 域和接管信息同上。按 boot_id、detail_seq 唯一，另有 schema_version、module、kind、stage、observed_at、进程内单调耗时、关联键、父引用和可选已提交事件引用。试算、拒绝、超时和回滚没有提交凭据。异步顺序靠因果边，禁止按墙钟合并 |
| Decision | 每次判断记录规则版本、对象、前态、预期及实际修订、逐条件结果、证据引用、选择分支、后态或无变化、阻断依赖和下一入口。区分真、假、未知、短路未执行和不适用。按原求值过程记录，禁止为填日志额外求值 |
| Attempt | 每次入队、开始、派发、返回、校验、重试、结算和恢复按适用阶段留原键、步骤代、尝试号、耗时、计数、原因码、首错引用和重试前驱。复用须指向被复用记录。外部未暴露的步骤保持未知 |
| Coverage | 按版本、授权范围、模块、事件种类与区间列启用、未支持、延迟、过滤、丢失、过期或完备。仅对可披露成员提供页摘要、整集摘要、上下界和结束标志。缺失覆盖声明即不可证明完整 |

## 各模块的最小详细日志

每行同时适用前述判断和尝试字段。请求与结果按不可变引用关联，正文不复制进详细日志。每个模块接入时随版本登记事件种类、适用阶段与完备性条件。未接入的能力显式标为不支持。

| 模块 | 必须能从日志回答的问题与依据 |
|---|---|
| Store / Client | 请求归属、去重命中、预期版本、提交或拒绝、回执、原件校验、重开代次和失写范围 |
| [Supervisor](diagnostics.zh-CN.md) | 健康代、探针期限、首错、积压与实际推进、恢复条件和受影响范围 |
| [Main](../modules/main.zh-CN.md) | 来源角色、受理与认领集合、待核范围、活动槽、等待及解除、重拟、反馈关联、答复和逐输入处置 |
| [Settings](../modules/settings.zh-CN.md) | 申请、校验、拒绝、生效版本和各轮实际绑定的配置、指令及工具集版本 |
| [Context](../modules/context.zh-CN.md) | 各预算项、估算与最终计量、退出组及原因、强裁通告、清单、未恢复范围与实际请求位置 |
| [AgentRuntime](../modules/agent-runtime.zh-CN.md) | 步骤、工具组顺序、批准和额度消耗、复用、检查点及后继请求 |
| [Provider](../modules/provider.zh-CN.md) | 逻辑槽、绑定模型与可见实返身份、载荷引用、发送意图和实发阶段、首末帧、保存、停止与逐项用量缺口 |
| [Log](../modules/log.zh-CN.md) | 来源、版本、清单序、获权区间、实读字节范围、分页推进与缺件。区分模型读取和观测读取 |
| [Index](../modules/index.zh-CN.md) | 代次、水位、可见候选、排序依据、过滤和回源结果 |
| [Consciousness](../modules/consciousness.zh-CN.md) | 各段版本、相关性依据、实际引用、降档与装配范围。扫描不得伪装成使用 |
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

- sync 仅推进完整事务。evidence.list 的详细日志投影按进程段独立分页。首次冻结段尾，续页游标另绑定 boot_id、段尾和最后扫描位置，沿用主体、恢复代、接管身份、权限代、可见性和过滤条件。下一批从已核尾部之后开始。事务水位和日志位置不可互换。断线重放按各自键去重。旧段未封尾、重启丢尾、游标过期或序列不连贯时，重取获权快照并标明无法补证的区间。
- 模块先按允许字段生成结构化摘要，再非阻塞投递到独立有界缓冲。分配序号后即使丢弃也记录缺口。缓冲、写盘或保留上限触发时，先保业务和原有权威证据。只读状态独立报告积压、丢失范围、可用起点和最后连续写出位置。无法可靠报告则该段完整性未知。观察者不持业务锁、不延长业务快照寿命，不因观察请求递归产生日志。
- 采集时排除凭据、验证值、自由格式异常原文、私有路径和模型隐藏推理。每页发布、重连、导出与缓存复用都重验来源依赖和当前权限。撤回立即停止披露并使相关缓存和证明失效。已交付副本按宿主隔离与保留策略清理。无权者看不到受限成员数量或可推算数量的内部序号，使用不透明续传标记。
- 只有受测路径已启用、所需阶段均有覆盖、截止与最终写出已核清、权限充分且无缺口时，才可由完整集合证明观察区间内次数为零。缺日志不能证明没有外效。对外送达仍需原渠道证据。另报日志开销与丢失，不预设零时延影响。

## 投影与还原示例

以下是 [客户端](client-api.zh-CN.md)上已有操作的逻辑视图。每次启动分配新 boot_id。业务事务不等日志落盘。对同一截止点，先记事务水位，再取各进程段已分配上界，等待只发生在观测侧。仅计入可证明属于该截止范围的记录。未完成写出、并发跨界无法排序或进程已丢失时，相关阶段标 UNKNOWN。

| 视图 | 参数 → 结果 |
|---|---|
| sync · answers | session_id, watermark → input_ids, turn_id?, disposition?, answer_event?, answer_rev?, authorized_body?, next_watermark |
| evidence.list · trace | subject, projection, upper?, cursor?, limit → segment, rows, coverage, gaps, page_digest, set_digest, next?, done |

从题目 Q7 对应的 c9 开始。已受理 i42，事务 81。认领轮 t5 经工具 g2 读到 s8 的 [20,40) 字节。检查点 p3 绑定该来源、修订及区间。调用 a6 的实发映射包含 p3，已存响应 r4 关联 a6。事务 93 在 t5 处置中发布答复 e107。执行器按 e107 只收一次。取证时回到 a6 和 g2，另一个轮次事后读取 s8 不得补作证明。若只查到 p3 而找不到实发映射，则回答仍可评分，s8 是否实际送入保持未知。
