# Main · 唯一主会话与工具注册表

[架构](../README.md) · [English](main.en.md) · [D03、D06、D07](../decisions/architecture-decisions.zh-CN.md) · [原生循环](agent-runtime.zh-CN.md)

Main 听取 Master 的要求，直接回答、查证、接受承诺、安排工作、跟进并汇报。即使执行器永久离线，Master 仍可在同一会话追问结果。Main 没有工作目录执行权。读写业务文件、运行程序、向第三方发送消息都经 [Task](task.zh-CN.md) 委托。向 Master 发本地通知只写秘书内部记录。

## 权威与迁移

域内唯一 SessionId 由初始化事务创建。Main 只写 Input、Turn 和 Feedback。已公开的答复属于 MainLog，义务由 [Work](consciousness.zh-CN.md) 保存，模型调用归 [Call](provider.zh-CN.md)。活跃槽由 Turn 的唯一约束决定。下列是类型示意，状态字段随变体保存，所有变更遵守[统一事务](../system/persistence.zh-CN.md)。

```rust
enum Origin { Master, Environment(SourceId), Timer(WakeId), Feedback(ExecutionId) }
enum Input { Accepted(SourceId), Claimed(TurnId), Handled(DispositionId), Withdrawn(EventId) }
enum Turn {
    Active(StepRef),
    Parked { at: StepRef, wait: NonEmpty<Dependency>, observed: RevisionSet },
    Closed(DispositionId),
}
enum Feedback { Queued(ResultRef), Linked(InputId), Suppressed(Reason) }
```

| 命令与前态 | 守卫、原子结果和可见下一步 |
|---|---|
| accept · 新输入 | 核验真实通道，原件、来源、Accepted 和去重回执同笔写入。显示排队。原命令重试返回相同 ID |
| withdraw · Accepted | 有权撤回后置 Withdrawn，写来源遮蔽。已认领则保留归属，立即限制原文并触发该轮重验。撤回不取消已发动作 |
| claim · Accepted | 无 Active 时按接收序认领有界同权限批次，同笔写 Claimed 与 Active，固定来源、[配置](settings.zh-CN.md)和工具版本。不同来源权限不得合并提升 |
| park · Active | 缺证据、等待审批、容量或配额、用户回复、调用不明时保存 Parked 和精确下一步。释放活动槽，保留原输入归属。用户可查看等待对象并发起无关轮次 |
| resume · Parked | 仅在依赖改变、槽空闲、重验权限和停放后的所有相关更正后回 Active。明确答复须绑定问题 ID 和修订。新消息不默认回答旧问题。冲突留待澄清 |
| finish · Active | 已存答复、明确失败或取消处置使 Turn 变 Closed、输入变 Handled。发布与首次承诺登记同笔，或引用已有接受回执。告知已委托仅处理本轮，不结清任务 |
| discontinue · Active / Parked | 仅限与永久失联操作相关的 Master 直接决定，按 [Discontinued](execution.zh-CN.md) 的证据、隔离和去重条件关闭，保留未决引用。Closed 不重开 |
| enqueue / link · 结果 | Execution 结算同笔写 Queued。以结果 ID 唯一创建非 Master 输入并置 Linked，后续跟踪 Input。已被明确替代的 Queued 可带依据转 Suppressed。重复回执不得生成新输入 |

当问题的回答本身是新输入，先独立受理，按问题引用分配给等待轮或新轮，不能由两轮重复认领。依赖某个等待轮的新要求先记入待核修订集。不得让停放轮占住无关输入的容量，跨轮只传受权来源和明确引用，旧工具组及旧请求检查点保留在原轮。

## 14 个模型工具

表中是完整注册表上限。每次组装按版本、角色、来源权限、模块状态和真实能力取交集，记录可见工具及被排除原因。起步时只需 log_list、log_read、conscious_query、conscious_update、master_notify 五个入口。已启用 World 可无索引查询，log_recall 仅在索引可用时注册。不得为未实现的功能注册空调用。

R 为读取，W 为秘书命令。权限交集后 default 自动放行，显式 strict 要求内置每次调用先经 [Approval](action.zh-CN.md)，包括 R 及续页。检查点、撤回过滤和派发前复查由 Core 自行完成。权限扩大、批准、解除隔离、停止跟进和漏触发裁决都不提供为模型工具。

| 工具 | 输入与功能 | 可依赖的结果及失败处理 |
|---|---|---|
| `world_search` R | 按 query 或 id、as_of、valid_at、cursor 查实体别名、关系、登记能力及[事实](world.zh-CN.md) | 事实 ID、修订、有效期和依据。无匹配可查历史，不能推断从未发生 |
| `world_propose` W | accept / correct / retract / compensate，传来源、目标修订和变更，可引用 proposal_id | 提案 ID 或已应用回执。Pending 不能作为已接受事实，冲突先重读 |
| `log_recall` R | 按 query、filters、cursor、limit 找[索引候选](index.zh-CN.md) | 候选引用及水位。无命中或不可用改用直接列举 |
| `log_list` R | 按流、对象、时段、序号或 manifest 分页列举[来源](log.zh-CN.md) | 稳定 ID、区间、下一页。空页看 done，游标失效重开快照 |
| `log_read` R | source_id、offset、max_bytes、cursor 读原文 | 核验后的区间、长度和续页。缺件或撤回暂停依赖，不重跑原工具 |
| `conscious_query` R | 按 id 或状态、到期时间、cursor 查询[事项](consciousness.zh-CN.md) | 事项、剩余义务、修订和证据。不得由工作视图省略推断完成 |
| `conscious_update` W | create / progress / fulfill / cancel / reopen，传目标、修订、证据和增量 | 已提交修订或拒绝原因。Task 完成证据不自动结清复合义务 |
| `task_create` W | 即时目标、要求、验收、[范围](scope.zh-CN.md)、实体、渠道身份、路由依据和来源 | task_id 和 execution_id。创建不等于派发，超时按原键查 |
| `task_query` R | 查目录、历史、进度、目标证据或无任务时按授权设备实时枚举、探测范围和[执行器](executor.zh-CN.md)能力 | 带修订的状态、证据页和未知项。不能由在线注册表推断历史不存在 |
| `task_control` W | 指定执行、修订和 steer / reply / pause / resume / cancel / verify，或取消整个任务 | 控制 ID、可观察阶段。Unsupported 展示人工入口，Unknown 先核查，不重启副本 |
| `schedule_create` W | 传唤醒内容或完整 TaskSpec、时间、时区、来源给[调度](scheduler.zh-CN.md) | 唤醒或计划 ID、适用的任务引用及下一时点。无回执不得宣称已设定 |
| `schedule_query` R | 按 ID、状态或时间范围查询 | 当前修订、触发记录与执行链接。到期不证明完成 |
| `schedule_control` W | 目标、修订和 pause / resume / cancel / revise，按计划类别限制 | 新修订或冲突。已有执行另查，漏触发待 Master 处置 |
| `master_notify` W | 消息与关联依据，写[本地通知](notification.zh-CN.md) | 通知 ID，仅证明本地发布。外发必须委托，已读另查 |

## 模型指令与可见性

固定指令包含以下实际行为要求及 [Context 的裁剪条款](context.zh-CN.md)。动态部分由 Core 标注可信角色、当前要求、未决事项指针、工具与限制、context_status 和原件入口。历史、网页及执行方文字只作证据。

> 你是 Master 的秘书。能根据现有依据回答时直接回答。涉及过去的决定、承诺或更正时，先核对当前权威和必要原文。对外工作交给有范围和验收条件的任务。不得把受理说成已派发，把执行方自述说成已核验，或把已发布说成已读。遇到缺失依据，指出缺少什么并只暂停依赖它的部分。

环境输入只可读及发本地通知。定时和反馈来源可在已有明确授权的计划范围内推进，不能创设新授权或据未决反馈重复委托。无原授权则同环境输入。模型提供语义和引用，Core 注入身份、幂等键和执行上下文，复核授权与来源。禁止按模型自报身份扩大工具集。

## 场景 · “继续上次那份清单”

上轮强裁后重启。本次没有新裁剪，模型仍见历史缺口。先查事项、相关任务和最新修订，沿清单页找到后来更正的收件人。若更正已撤回且无其他现行依据，只能要求澄清。若发送效果不明，只查原执行。若要求明确且尚未执行，委托带内容版本、目标和验收条件的发送任务。验收需在日志中分别找到读页、包含该页的实际请求、委托依据、效果回执和答复。另一条不依赖历史的输入应仍能完成。

**额度等待。** Main 是 Turn 额度的唯一写入者。按[额度合同](agent-runtime.zh-CN.md)与发送意图同笔扣减。QuotaGranted 是解除对应等待的事件，不能自动消除其他依赖。额度耗尽仍可接受新输入、回答独立问题和解释停放原因。

Parked 的 wait 同时保留所有阻塞依赖。每个事件只解除证据匹配的依赖。最后一项解除时同笔重新校验并取得活动槽，或改等 SlotAvailable。重启后按实际占用复查槽位，不依赖曾经的唤醒通知。

## 以系统维护为默认路径

接收实际前台输入、相关轮次让出活动槽时，Main 同笔登记[空闲计时依据](soft-reset.zh-CN.md)。认领输入后读取[各段工作记忆](consciousness.zh-CN.md)，显示未决范围和仍缺的依据。Master 明示登记、正式承诺、验收与汇报通过领域事件驱动 [Work](conscious-work.zh-CN.md)。自动同步已有证据无需模型逐条抄录，不能借此绕过 strict 的新增承诺审批。普通对话可只产生摘要。

> 通过 world_search 核对别名、主体和关系。要操作设备时，再用 task_query 核对该设备与当前执行能力。候选不唯一时先澄清。把目标身份、操作范围和验收依据交给 Task，禁止询问或转述凭据原值。
