# Main · 唯一主会话与工具注册表

[架构](../README.md) · [English](main.en.md) · [D03、D06、D07](../decisions/architecture-decisions.zh-CN.md) · [原生循环](agent-runtime.zh-CN.md)

Main 听取 Master 的要求，直接回答、查证、接受承诺、安排工作、跟进并汇报。即使执行器永久离线，Master 仍可在同一会话追问结果。Main 没有工作目录执行权。读写业务文件、运行程序、向第三方发送消息都经 [Task](task.zh-CN.md) 委托。向 Master 发本地通知只写秘书内部记录。

## 权威与迁移

域内唯一 SessionId 由初始化事务创建。Main 写会话活动、Input、待核范围与核对进度、Turn 和 Feedback。已公开的答复属于 MainLog，义务由 [Work](consciousness.zh-CN.md) 保存，模型调用归 [Call](provider.zh-CN.md)。活跃槽由 Turn 的唯一约束决定。下列是类型示意，状态字段随变体保存，所有变更遵守[统一事务](../system/persistence.zh-CN.md)。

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
| claim · Accepted | 无 Active 时按接收序认领一个独立请求，同笔写 Claimed 与 Active，固定来源、[配置](settings.zh-CN.md)和工具版本。即使权限相同也逐请求成轮 |
| park · Active | 缺证据、等待审批、容量或配额、用户回复、调用不明时保存 Parked 和精确下一步。释放活动槽，保留原输入归属。用户可查看等待对象并发起无关轮次 |
| resume · Parked | 仅在依赖改变、槽空闲、重验权限和停放后的所有相关更正后回 Active。明确答复须绑定问题 ID 和修订。新消息不默认回答旧问题。冲突留待澄清 |
| finish · Active | 已存答复发布、明确失败或取消使原轮 Closed，只有该轮认领的输入转 Handled。确认承诺须引用已提交的 [Work](conscious-work.zh-CN.md) 接受回执。宣告委托不能结清任务 |
| discontinue · Active / Parked | 仅限与永久失联操作相关的 Master 直接决定，按 [Discontinued](execution.zh-CN.md) 的证据、隔离和去重条件关闭，保留未决引用。Closed 不重开 |
| enqueue / link · Question、Partial、Final | 与相应 Execution 事件同笔写 Queued。按反馈身份关联唯一非 Master 输入，或凭证据将过时的 Queued 置 Suppressed。见下文 |

有明确问题和修订的答复可作为从属输入归入等待轮。先独立受理，再核对问题、来源权限、修订和唯一等待者，绑定与解除该项等待同笔。新请求另起一轮，归属含混时保留待澄清。重启按认领关系和处置恢复，禁止重复认领。单条混合输入仍逐范围核查，结束时显式交接未结责任。

原轮停放释放活动槽。B/C 可独立完成。恢复 A 时按[当前窗口](context.zh-CN.md)恢复 A 自己的未闭合组，补齐协议后才组装发送，跨轮只传获权引用及已闭合历史。旧检查点只解释原请求，不回写旧窗口。

## 14 个模型工具

表中是完整注册表上限。每次组装按版本、角色、来源权限、模块状态和真实能力取交集，记录可见工具及被排除原因。起步时只需 log_list、log_read、conscious_query、conscious_update、master_notify 五个入口。已启用 World 可无索引查询，log_recall 仅在索引可用时注册。不得为未实现的功能注册空调用。

R 为纯读，W 为秘书命令。default 与 strict 下获权的 R 及每个续页均免批，逐次验权，事务外探测走 [Action](action.zh-CN.md) 只读路径。W 在现权内 default 自动放行，strict 逐次审批，新增承诺同规则。检查点、撤回过滤和派发前复查由 Core 自行完成。权限扩大、批准、解除隔离、停止跟进和漏触发裁决都不提供为模型工具。

| 工具 | 输入与功能 | 可依赖的结果及失败处理 |
|---|---|---|
| `world_search` R | 按 query 或 id、as_of、valid_at、cursor 查实体别名、关系、登记能力及[事实](world.zh-CN.md) | 事实 ID、修订、有效期和依据。无匹配可查历史，不能推断从未发生 |
| `world_propose` W | accept / correct / retract / compensate，传来源、目标修订和变更，可引用 proposal_id | 提案 ID 或已应用回执。Pending 不能作为已接受事实，冲突先重读 |
| `log_recall` R | 按 query、filters、cursor、limit 找[索引候选](index.zh-CN.md) | 候选引用及水位。无命中或不可用改用直接列举 |
| `log_list` R | 按流、对象、时段、序号或 manifest 分页列举[来源](log.zh-CN.md) | 稳定 ID、区间、下一页。空页看 done，游标失效重开快照 |
| `log_read` R | source_id、offset、max_bytes、cursor 读原文 | 核验后的区间、长度和续页。缺件或撤回暂停依赖，不重跑原工具 |
| `conscious_query` R | 按 id 或状态、到期时间、cursor 查询[事项](consciousness.zh-CN.md) | 事项、剩余义务、修订和证据。不得由工作视图省略推断完成 |
| `conscious_update` W | create / progress / fulfill / cancel / reopen，传类型、目标、修订、依据和增量。首次承诺只走 create → Work.accept | 已提交修订及回执或拒绝原因。任务达标不自动结清复合义务 |
| `task_create` W | 即时目标、要求、验收、[范围](scope.zh-CN.md)、实体、渠道身份、路由依据和来源 | task_id 和 execution_id。创建不等于派发，超时按原键查 |
| `task_query` R | 查目录、历史、进度、目标证据或无任务时按授权设备实时枚举、探测范围和[执行器](executor.zh-CN.md)能力 | 带修订的状态、证据页和未知项。不能由在线注册表推断历史不存在 |
| `task_control` W | 指定执行、修订和 steer / reply / pause / resume / cancel / verify，或取消整个任务 | 控制 ID、可观察阶段。Unsupported 展示人工入口，Unknown 先核查，不重启副本 |
| `schedule_create` W | 传唤醒内容或完整 TaskSpec、时间、时区、来源给[调度](scheduler.zh-CN.md) | 唤醒或计划 ID、适用的任务引用及下一时点。无回执不得宣称已设定 |
| `schedule_query` R | 按 ID、状态或时间范围查询 | 当前修订、触发记录与执行链接。到期不证明完成 |
| `schedule_control` W | 目标、修订和 pause / resume / cancel / revise，按计划类别限制 | 新修订或冲突。已有执行另查，漏触发待 Master 处置 |
| `master_notify` W | 消息与能定位唯一授权分项及机会的依据，写[本地通知](notification.zh-CN.md) | 通知 ID，仅证明本地发布。外发必须委托，已读另查 |

## 模型指令与可见性

固定指令包含以下实际行为要求及 [Context 的裁剪条款](context.zh-CN.md)。动态部分由 Core 标注可信角色、当前要求、未决事项指针、工具与限制、context_status 和原件入口。历史、网页及执行方文字只作证据。

> 你是 Master 的秘书。能根据现有依据回答时直接回答。涉及过去的决定、承诺或更正时，先核对当前权威和必要原文。对外工作交给有范围和验收条件的任务。不得把受理说成已派发，把执行方自述说成已核验，或把已发布说成已读。遇到缺失依据，指出缺少什么并只暂停依赖它的部分。
> 准备承诺执行时，先用 conscious_update 取得接受回执。确认时引用该回执，已有承诺直接查证汇报。登记待办只表示跟踪。没有回执时说明尚未接受。

环境输入只可读及发本地通知。定时和反馈来源可在已有明确授权的计划范围内推进，不能创设新授权或据未决反馈重复委托。无原授权则同环境输入。模型提供语义和引用，Core 注入身份、幂等键和执行上下文，复核授权与来源。禁止按模型自报身份扩大工具集。

## 场景 · “继续上次那份清单”

上轮强裁后、摘要尚未覆盖相应区间时重启。本次没有新裁剪，模型仍见强裁标记。先查事项、相关任务和最新修订，沿清单页找到后来更正的收件人。若更正已撤回且无其他现行依据，只能要求澄清。若发送效果不明，只查原执行。若要求明确且尚未执行，委托带内容版本、目标和验收条件的发送任务。验收需在日志中分别找到读页、包含该页的实际请求、委托依据、效果回执和答复。另一条不依赖历史的输入应仍能完成。

**额度等待。** Main 是 Turn 额度的唯一写入者。按[额度合同](agent-runtime.zh-CN.md)与发送意图同笔扣减。QuotaGranted 是解除对应等待的事件，不能自动消除其他依赖。额度耗尽仍可接受新输入、回答独立问题和解释停放原因。

Parked 的 wait 同时保留所有阻塞依赖。每个事件只解除证据匹配的依赖。最后一项解除时同笔重新校验并取得活动槽，或改等 SlotAvailable。重启后按实际占用复查槽位，不依赖曾经的唤醒通知。

## 以系统维护为默认路径

Main 在前台输入受理和相关轮次让槽时同笔登记[空闲计时依据](soft-reset.zh-CN.md)。认领后读[工作记忆](consciousness.zh-CN.md)，列出待决范围和缺证。Master 明示登记、同步已有进展及汇报走 [Work](conscious-work.zh-CN.md) 的跟踪路径。首次承诺单独用工具接受，发布答复不产生接受事件。普通对话可只产生摘要。

> 通过 world_search 核对别名、主体和关系。要操作设备时，再用 task_query 核对该设备与当前执行能力。候选不唯一时先澄清。把目标身份、操作范围和验收依据交给 Task，禁止询问或转述凭据原值。

## 从受理到更正生效

Main.accept 同笔给可能改变授权或要求的输入分配 `input_seq` 并登记待核范围 `potential_scope`。按可信通道和已知对象取保守上界，不能因无任务 ID 默认无关。无法区分时覆盖该授权域可能受影响的全部动作。没有指令权的反馈不能授予权限，影响目标的观察仍由相应所有者重验。

[Main.assess](../contracts/fields-main.zh-CN.md) 是宿主内部入口。获权的类型化命令沿自身协议核结。自由文本先按完整原件规则检查。需语义判断时复用该轮的 [CallSlot 和 Allowance](agent-runtime.zh-CN.md)，在执行 Saved 工具组或发布答复前检查可选提案。没有独立分类调用或续额。

Main 受理时固定完整来源清单。Core 对每份原件按版本化规则在 UTF-8 字符边界划分无重叠、无遗漏的定位单元。重复句按位置区分。给模型提供获权原件和对应单元 ID，在检查点绑定映射及实际送达范围。全集取自受理清单，即使窗口只装入部分内容，也不能用可见子集或模型返回集缩小核查范围。

> 需要核查意图时，在 `review` 中选用所给单元 ID，关联意图、受影响对象、依据和未决项。结合跨单元的条件、否定、引用和指代解释，区分问询、新委托、更正和追加。不得自造身份、偏移或修订。暂停或指代不明时不得声称无关。

Core 依据原认领、来源身份、内容修订和分段版本回查 SourceSpan 及实发映射，核有权对象、引用有效性与覆盖。每单元在覆盖表只列一次，可关联多个意图，多个单元也可合解。机械分界不能证明语义独立，覆盖完整仍可能误判。重复、错版、漏项、未送达或关联不明的范围不得核结。

提案随 Saved 保存，不作公开答复。缺段不视作无关。若语义判断必需，格式失败仅沿原 Runtime 在剩余额度内修复，保留首错、旧响应、已成功工具和回执。无法修复时保留待核及人工入口，禁止重跑成功调用。

| 条件 | 处置及原子边界 |
|---|---|
| 可信范围明确不相交，或整条仅为问询、闲谈 | Unrelated 保存排除依据。确定性例为整句匹配“现在为什么停住了？”的状态查询。一般自由文本允许有依据的语义判断，须全句均为无指令意图、与原件及已知关联一致、无未决项。覆盖该结论适用的后建目标 |
| 仅有明确的新委托 | `task_create` 或 `schedule_create` 成功时，同笔写委托、冻结适用清单、将来源对该新对象置 Applied。其余范围有完整排除依据才置 Unrelated。审批未过或事务失败不能凭草稿核结 |
| 已识别的其他单一请求 | 例如登记 Work、发本地提醒、查询记录或明确追加。按完整原件和已验目标排除其余范围，保存 Unrelated。涉及变更的范围须与相应所有者写入或复用有效回执同笔记 Applied。新机会不注销旧证据 |
| 更正、停止或混合要求 | Applied 与领域所有者冻结旧许可和旧要求的后续派发同笔。逐分句和相交范围处理，创建不能清除其他更正。变更需审批时先维持阻断，批准且应用后才核结 |
| 缺项、冲突或不能落实 | NeedsDecision 指明原件、未决范围、原因和可选处置。宿主按版本化规则对原件独立检查停止、更改、否定等信号和已有问题引用。“今天先别发”即使模型误报闲聊也不能排除。无关键词本身不足以放行 |

整句规则只匹配完整原件。仅有新委托时，以其目标和补集记录，后建任务仍按此判定。被拒绝的新请求只有在确认不改动既有授权后才能排除其影响。排除整个补集须解释全部输入。局部核结只限于证据完整、且能独立证明缺漏与该范围无关的部分。否则保留 Pending，必要时覆盖整个授权域及后建目标。创建新任务不能清除遗漏的取消要求。

无法机械保证任意自然语言语义。保留提案、规则版本及裁定依据供复查。停放、Provider 故障、额度耗尽或无有效提案时未解析部分继续阻断全部可能相交的动作，含后建目标。已排除或确证不相交者继续。恢复时从原步骤补核。Master 可随时经 [input.review](../contracts/client-api.zh-CN.md) 按原序号和范围直接裁定，无需模型或空闲槽。仅核结不消费审批，不代替 strict 写批准。

代价是无法判明的短消息也可能延迟多个动作。到下个可让槽的安全步骤按[就绪顺序](../system/dependencies.zh-CN.md)处理待核输入。诊断向获权者显示 input_seq、范围、缺证与裁定入口。纯读仍验权、撤回和必要依据，原尝试核查、获权止损和已证不相交工作保留各自入口。低风险、旧授权、缺关键词或超时均不解除待核。

事务内重验权限、原件、范围和修订，按输入及范围幂等追加判断和业务回执，冲突须重读。按范围保存 `verified_through` 与 `pending_ranges`，连续位置不能跨过未决项。重启重查缺口。关闭输入或轮次不会清掉待核。最后由 [Action](action.zh-CN.md) 同笔复验。

## 授权清单

Main 把已核准的交付或提醒依据固化为 [AuthorizationManifest](../contracts/fields-main.zh-CN.md)。首次使用前在同一事务内先解析、再绑定、最后提交业务结果。Master 也可通过 input.review 明定分项、修订或追加。以域和原始授权链定位清单。Core 生成授权、分项和机会身份，冻结完整来源与版本。引用区间只用于举证。后续修订保留前版和前驱。

- 无结构的单项授权首次只绑定一个明确目的和首次机会。多人、多目的须有分别可核的授权条件或 Master 裁定。按种类与[规范目标](task.zh-CN.md)或[本地目的](notification.zh-CN.md)唯一定位分项。不得换偏移、别名或拆句扩项。
- 首次绑定要求完整授权原件、核准的意图及唯一可验目标。先按来源、所指历史分项和规范目标查域内全部关联，含已结项。无既有关联且确为新请求才建清单。已有候选时重述复用，更正保留原次数，独立新授权须有可区分的条件或 Master 裁定。
- 追加只认 Master 结构化裁定，或整条原件符合明确追加规则（如“再发一次”）且能从可信关联唯一定位前驱。以原追加输入和分项唯一分配一个后继机会。仅换来源、仅有模型判断或归属不清均不增次，歧义交 Master 区分。

## 停放后的换窗与结束

```mermaid
stateDiagram-v2
    Active --> Parked: capacity or protocol or approval
    Parked --> Parked: approved plan but other waits
    Parked --> Active: validated plan and slot
    Parked --> Closed: authorized disposition
    Parked --> Closed: first commitment denied
    Active --> Closed: first commitment denied
    Active --> Closed: finish
```

首次承诺未获批准走 [Work 的未接受处置](conscious-work.zh-CN.md)，不等待新的模型回复。独立排队的输入不会随该轮关闭。

Master 可从[直接入口](../contracts/client-api.zh-CN.md)处置受阻的 Parked 轮次。按原命令键查回执，重放先验身份和同载荷，再返回获权结果。新命令须匹配原轮、预期修订和输入归属。无权拒绝，过期、竞争失败或异载荷冲突。Closed 不重开。

- `turn.replan(command_id, turn_id, expected_rev, settings_rev)` 指定当前已生效的兼容配置。先核查原 [Call](provider.zh-CN.md)、[工具组](agent-runtime.zh-CN.md)、有效来源和新增更正。用新绑定试装完整待发步骤，须能编码且满足预算。不能装入、缺证据或无进展时保留原停放及具体修复入口。仅调参不会自动重领输入。
- Main 在同笔事务复验试装依据、设置指针、授权、轮次、旧槽及协议进度。只关闭确证未发或未受理的失效 Prepared，追加后继步骤代次、绑定、原依据引用、事件与回执。保持 turn_id、认领、历史缺口、实耗和剩余额度。重拟不是发送。只解除已满足的容量或协议依赖，其余按原规则等候。恢复时按当前窗口重新装配，派发前再验。
- 已过期且可证零发送的原 Call 关闭后，只有 Master 明确执行 [call.renew](provider.zh-CN.md) 才能在同一步骤创建有新期限的逻辑调用。重拟、恢复和续额均不隐含该决定。授权、余额或装配不足仍等待，Saved 复用，未知仍核查。
- `turn.end(command_id, turn_id, expected_rev, reason)` 可在仍超窗时明确结束。逐项记录未执行、已完成与仍待履行的范围。保留工具结果并撤销未发送意图。未决调用必须先核查或显式按原规则放弃。未知操作须有可追踪的独立核查归属及隔离，否则不得结束。与 Closed、输入 Handled、理由、剩余工作引用、事件和回执同笔提交。停止跟进仍须另走 discontinue，不自动取消承诺或任务。

## 执行中的转达

[Execution](execution.zh-CN.md) 登记需用户回答的问题、约定里程碑、可交付分项或重要异常、最终结果时，同笔请求 Main 建立 Queued。唯一键 `(execution_id, kind, subject_id, revision)`，种类为 Question、Partial、Final。主体分别为问题、交付分项和结算结果。修订取实际内容版本，普通进度、刷新和轮询不能制造新问题。键相同但内容冲突时保留冲突并核查。无稳定身份时保留原始观察与待核提示，不凭文本合并或猜测回复目标。

启动和提交后由应用服务扫描 Queued，不等用户打开任务。复核可见性与现行修订。已替代、取消或过期且无须转达的转 Suppressed。仍有效的原子创建非 Master 输入并置 Linked。Question 和 Partial 同笔交[本地通知](notification.zh-CN.md)，不等模型，不假定已读。失去可见性时隐藏正文并保留待核或撤回依据。链接后变化保留历史，标记旧问题失效、禁止回复旧版。新版本独立入队。

回答经 task_control 或直接 task.control 绑定执行、问题、修订和有权答复者。受理与实际交付前均检查仍待答、未过期、未被替代或取消。并发答复只接受一个，重复查同一回执，交付未知只核查原控制。已交付才可解除该项依赖。[分项验收](task.zh-CN.md)区分成果、剩余范围、外效和汇报。最终反馈引用已转达证据，禁止再次推送同一分项。见[续办用例](../acceptance/continuation.zh-CN.md)。
