# 从一条输入到可核验的交付

[架构](README.md) · [English](runtime.en.md) · [事务与版本](storage.zh-CN.md) · [请求与记忆](memory.zh-CN.md) · [故障与验收](acceptance.zh-CN.md)

本章规定目标行为。依据 [WP01 A01–A07](../audit/implementation.zh-CN.md) 与 [B01–B11、Master 裁决](../audit/README.md)。下文每次迁移均由所列所有者校验，随事件、命令回执及关联变更原子提交。未列的边拒绝。终态不原地复活，续办建立带前驱引用的新对象。新对象仍须检查原有依赖和资源占用。

## 1　执行边界

一个内置 Rust AgentRuntime 驱动 Main。Task 通过 Executor 调用同一套运行逻辑，隔离角色、指令、工具、Context 和日志。先验证内置 Executor，再接真实外部 Agent。受信程序可作为能力有限的 Executor。Adapter 返回观察，由 Core 核验提交。以下是接口草图，异步和错误类型从略。

```rust
trait Provider {
    fn limits(&self, model: ModelRef) -> ModelLimits;
    fn encode(&self, plan: RequestPlan) -> WireRequest;
    fn send(&self, attempt: SendPermit, body: WireRequest) -> FrameStream;
}
trait Executor {
    fn capabilities(&self, target: Target) -> Capabilities;
    fn start(&self, permit: DispatchPermit, spec: ExecutionSpec) -> ObservationStream;
    fn observe(&self, handle: Handle, after: Cursor) -> ObservationStream;
    fn control(&self, permit: DispatchPermit, cmd: Control) -> Delivery;
    fn verify(&self, handle: Handle, claim: Claim) -> Evidence;
}
```

- 许可由提交成功的派发路径签发，绑定尝试、目标与请求摘要，只可移动消费一次，不能从数据库反序列化复用。Adapter 禁止隐藏重试。核查只读，有外效的探测另建 Action。
- Executor 按版本逐项声明 start、流式进展、轮询状态、resume、steer、cancel、核查、去重范围与有效期、审批和隔离的实施者。未声明视为不可依赖。区分 Unsupported（换路径）、Rejected（已证拒绝）、Unavailable（未交付可稍后再试）、AwaitingInput（带问题和对象）、Unknown（可能已交付，先核查）。不能证明未交付的调用失败归 Unknown。
- Execution 保存适配器和执行器版本、能力快照、工作根、Core 关联键、原生会话 ID、续接入口及其可用条件。缺项标未知。会话迟到按尝试绑定。失联先按关联键找回原生会话，不能唯一匹配则人工核查，禁止另起副本。观察按会话和原生事件 ID 去重，无可靠 ID 时保留接收序号和可能重复标记。冻结水位与未决集逐项核对，水位后的新请求另记，缺口保留待查（B08）。

## 2　Main、模型与工具（A02、A05、B01–03、B09、B11、P03）

| 所有者 | 可以做什么，凭什么推进 |
|---|---|
| Main · Input | 接收时同事务写 Accepted、原件引用、来源类型和幂等回执。认领时按接收序号取有界批次，写 Claimed(turn_id)、轮次、指令和配置版本。Accepted 可由有权者撤回为 Withdrawn。已认领的更正或撤回立即限制原文使用并通知该轮重新校验，不能抹去已发操作。 |
| Main · Turn | 同一 Main 最多一个 Active。遇依赖原子保存 Parked(原因、对象、下一步、检查点) 并释放活动槽，Claimed 仍归原轮。依赖解除、重新验权并核对停放后新增输入和修订才可恢复 Active，冲突则等待澄清。其他输入可独立成轮。Active 以已保存的答复、明确失败或取消处置转 Closed，同笔将关联输入置 Handled，首次承诺同时或更早交 Ledger 持久接受。按第 4 节的 Discontinued 特例，Active 或 Parked 可凭 Master 决定直接转 Closed，同笔将输入置 Handled 并保留未决引用。Handled 证明已处置，不保证任务已完成。 |
| Main · Feedback | 执行结果随结算入 Queued。按结果 ID 唯一链接一条非 Master 输入并置 Linked，后续看 Input。重复或已被明确替代的 Queued 反馈可带依据置 Suppressed，保留原结果。 |
| Call · 逻辑调用 | 先按角色、轮次或执行、步骤找槽。新槽与 Context 检查点一起写 Prepared，冻结完整请求摘要及协议、配置、策略版本。校验同一待发体、预算和授权后，同笔记尝试 ID、消耗额度并转 Sending，提交后才能发送。已证未发的 Prepared 可显式关闭为 Closed 并关联替代槽。 |
| Call · 返回 | Sending 取得完整成功响应，先保存原件、停止原因、请求关联和 Saved，再发布答复或解释工具调用。Saved 为终态，重启复用该响应。流式文本仅供预览，局部工具片段不可执行。截断、拒绝、格式错分别保存，禁止从不完整协议派发。完整响应中的格式错误只可用有界新步骤纠正，已确定失败且无可复用响应转 Closed。 |
| Call · 失败 | Sending 确证未受理且属瞬时故障，按冻结的次数、退避及截止时间回 Prepared，累计尝试跨重启。认证失败、不可重试拒绝或耗尽重试转 Closed 并记录原因。中断、超时或重启遗留 Sending 缺定论转 Uncertain，查原请求后可补 Saved 或按确证未受理的规则处理。可显式放弃为 Closed，保留未知结果和费用，迟到响应只附证，不执行。新请求须独立授权和绑定。 |

每次申请调用前核查**轮次**配额。若限 20 次，第 21 次只记录让出、已做步骤和剩余意图，不创建发送尝试。收到显式续办或预先授权的下一份配额后继续，无进展不自动补额。容量不足按 [Context](memory.zh-CN.md) 单独等待。新输入、重启与配置切换都不清零尝试或解除未知。

Provider 将文本、工具、usage 与终结帧分开。按协议逐字段区分增量、累计快照与最终值，去重后累加增量，快照只取有效更新。中间缺值不抹掉末帧，真实零保留。缺帧、冲突或超时标来源和未知字段，迟到统计另记修订。缺用量不重发。首错、后续本地拒绝及服务返回分列。

工具意图以响应 ID、调用位置与原生调用 ID 定位，规范参数摘要冲突即拒绝。重启先查 Action 与领域回执，已有结果只补齐缺失的协议消息。重用前复核读取权及来源撤回。活跃工具组未闭合时，不让另一轮接管其结果或把半组送给模型。

## 3　路由、授权与外效（A03、A07、B06–08）

**路由。** 需要逐步强控制时只用内置，若与明确外部指定冲突先请 Master 澄清。否则按 Master 明确指定、World 中 Master 对该任务类别的有效登记、内置默认依次选择。World 无法核实时不据旧建议外派，未指定时可用内置并标明降级。记录选择依据和修订。已选外部不可用时展示缺口，改选须新决定。派发后不得静默换人。

**隔离。** Scope 保存允许的目录、资源和权限。Execution 固定 Scope 修订与根目录身份，Scope 修改只影响新执行的根，撤权立即限制新操作。冲突检查涵盖旧根、嵌套根和相同目标。只有 Scope 能按规范资源键一次取得全部占用或等待，不持部分新锁排队。新增资源与既有占用形成等待环时，拒绝本次扩展并请求重排。文件操作以根句柄限制路径，拒绝越界、链接别名和检查后置换。Task 只见本范围材料，不能直接访问 Main 私有历史。子进程以 OS 边界隔离存储、凭据、其他工作区和内部服务，远端仅交付获准材料。所需隔离无法实施则拒绝该路径。

**审批。** default 在上述边界内全放行。仅 Master 明确选择 strict 时，内置 Agent 每个工具操作（含委托）先请求批准。外部默认放行，记录原生审批能力和实际等待，不承诺 Core 可拦截其内部步骤。路由登记不授予额外权限。工具清单取可调用或可等待批准的集合，无法隐藏的外部工具须标明限制并给出可修正拒绝。用户直接发起的状态查询、审批和核查无需模型循环。

Approval 只接受 Master 对 Pending 的精确决定，拒绝转 Denied，同意转 Granted。绑定操作、展示摘要、主体、范围、目标版本、策略修订及期限。撤销、过期或绑定失配使 Pending 或 Granted 转 Invalidated。Granted 在派发事务内转 Consumed，不跨操作记住。派发必须复查当前权限、来源、资源前像和能力，旧批准不能绕过策略变化。以派发意图的提交为授权排序边界，撤权后不得签发新许可，已放行尝试另走取消与核查。

| Action 所有者的状态 | 合法边与证据 |
|---|---|
| Planned | 保存意图、前置版本、影响范围、验收要求和稳定操作 ID。等待批准或条件，拒绝、取消或失效且尚未派发转 Aborted。纯本地领域变更可在同一事务完成授权、变更与 Settled 回执。 |
| Aborted | 仅由未派发的 Planned 进入。未发出许可，不可重新派发，新的意图须新建。 |
| InFlight | 从 Planned 同笔写尝试、执行关联、Scope 返回的占用引用和必要的进程关联令牌后才允许外部交付。无结论时 Effect 为 Unknown，进程可为 NotApplicable、Unknown 或经核实的 Running、Stopped。 |
| Reconciling | InFlight 失联、回执冲突、重开未结或证据不足时进入。只允许查证、附证与独立追踪的控制，超时、取消请求或人工注明无法验证均不消除未知。 |
| Settled | InFlight 或 Reconciling 凭核验记录确定 Applied、NotApplied、Partial（已知完成与未完成范围）或 NoEffectRequired。仍有未知部分则保持 Reconciling。Settled 只终结效果判定，进程证据可继续追加。 |

进程身份用启动令牌与原生实例核对，PID 单独不足。Running 失联转 Unknown，Unknown 经复查可转 Running 或 Stopped，Stopped 需未启动或停机证据且对该实例终结。即便已证未生效，仍在运行或不明时保留占用。Scope 在派发事务中按执行和操作取得占用，关联动作共享同一执行的根，目标另按冲突键检查。只有确认相应进程风险解除、冲突效果已核清且无其他持有者时，Scope 才凭 Action 证据释放目标。根还须同笔结束或已经结束该执行。重试须证实未生效且不再可能迟发，重新验权建关联尝试（新 Action）。支持服务端幂等时可在保证范围与有效期内以同键同载荷取回原回执，不能泛化为恰好一次。部分完成只可另立已核准的剩余工作。

## 4　委托与结果

Task 保存目标、范围和验收条件。创建 Open 和 MainLog 委托引用同笔提交。Open 可依计划产生多个 Execution，执行各自冻结任务修订。取消或完成要求停止新触发并解决在途依赖，Task 才凭结论转 Closed。周期任务的一次结果不关闭整项。

| Execution 所有者 | 动作与迁移依据 |
|---|---|
| Ready | 由唯一触发创建。通过派发前检查并将 start Action 转 InFlight 同笔转 Running，交付是否成功查 Action。 |
| Running | 记录进度、会话与 TaskLog，按能力观察。Ready 或 Running 缺条件时转 Waiting(reason, dependency, continuation)，保留下一步是初派、观察还是续行。 |
| Waiting | 按原因等条件复查、用户决定、审批、能力恢复或核查。回答绑定问题 ID、预期修订和来源，过期拒绝。依赖解除后未派发回 Ready，已派发回 Running 从原会话继续，禁止再次 start。缺 resume 时提供可用的原生入口或人工回填核验证据。 |
| Finished | 上述非终态可凭未派发取消（含过期）、明确失败、已证停止的取消或满足验收的成功结算。派发后过期须按取消请求核查。正常结算须无相关未知效果、未决控制或进程风险。结算、依据、结果引用、Feedback 和事件同笔提交。 |

**永久失联的收尾。** 核查入口耗尽且已有核查记录时，仅 Master 可通过直接管理命令选择 Discontinued。命令绑定执行修订、未决操作及控制清单、资源和风险告知摘要。此项是 Finished 的特殊结果，禁止标成功、失败或取消已生效。一次事务由 Execution 停止业务续办并写结果，Main 收到反馈，Scope 把受影响的活动占用换成持久隔离，释放已证安全且不再被使用的资源。Task 停止新触发并处置其余执行后可按此结果关闭。无父执行的 Main 操作也可按同一条件停止跟进并结束该轮。

Action 仍保留原效果与进程证据，效果未知仍为 Reconciling，迟到证据可继续核查。每次派发都要检查隔离，包括换命令 ID、手工续办、重启和还原。不能证明不相交就拒绝。允许使用经验证独立的新根和目标继续其他工作。仅 Scope 在原风险核清后解除原资源隔离。停止跟进本身不证明恢复，不自动重试或复活旧执行。

start 已接单仅证明委托送达。含外效的外部委托在派发前另列待核目标，与 start 同笔将相应 Action 从 Planned 转 InFlight，标明仅追踪、无独立发送许可，核查本身不再派发目标操作。Main 依据任务要求提出判定，Execution 校验依据。内置执行的工具凭自身 Action 回执核验，只有外部委托另建目标跟踪。问答或清单可直接采信满足要求的外部终态及摘要，注明来源。文件交付核定位与内容，覆盖写核对每次前后版本，发送核对目标方对应消息的受理或送达证明，按原约定取舍。进程退出码、执行方自述与实际效果分列。内部步骤或 token 不可见时该字段未知。Main 另记带结果引用的报告发布，展示与已读由 Notification 记录。

steer、resume、cancel 由 Execution 记录指令与处置进度，各自以 Action 保存受理、交付和确认。内置执行器在下个安全点复查指导修订，旧响应保留但不得绕过新指导派发，记录处置和后续请求引用。外部只记可观测确认，缺回执先核查，不推断采用。若指导只要求送达，可凭送达回执结算指导操作，实际采用仍标未知。取消是控制操作，不单设执行阶段。需要等待确认时由 Running 转 Waiting。取消受理后冻结新业务派发，继续观察在途效果和停机。与完成竞态时按证据结算，记录取消是否实际生效。

## 5　调度与可用性（A01、A03、P01、P04）

Schedule 在 Armed 按版本、时区及明确的 UTC 时点生成 occurrence，重复时刻以 UTC 区分，不存在的本地时刻记跳过。按计划 ID、修订和时点唯一约束，外部触发按来源与事件 ID 去重。写触发、推进游标、创建 Execution 同事务。重复投递返回原记录。过期或与上次未结重叠时记录漏触发并转 Paused，仅由 Master 按计划修订及漏触发 ID 明确跳过或补办一次后恢复 Armed。补办仍受隔离和去重约束。修订计划须处置旧待办并从明确的新边界起算。取消或耗尽转 Ended。一次唤醒只允许 Pending → Fired 或 Cancelled，Fired 同笔产生唯一的非 Master TIMER 输入。

Scheduler 只提交命令。条件检查区分满足、未满足与未知，派发前再查。稳定轮询不改业务修订。诊断使用独立只读路径，写事务短且不等待网络。Main 有保留队列容量与执行机会，后台按有界批次轮转并随等待时间提升优先级。共享单一模型槽时轮到边界优先服务排队的 Main，限制连续前台批次以让后台推进。各调用有期限，超时释放本地等待并按证据保留远端未知及占用，不绕过服务限额。维护只用受限份额，积压显示深度与最老等待时间。停机先停新派发，保存检查点和未决集，重启逐项核查，基础对话不等全部任务恢复。
