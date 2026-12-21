# Action · 一次操作的授权、效果与核查

[架构](../README.md) · [English](action.en.md) · [D12](../decisions/architecture-decisions.zh-CN.md)

Action 是 Operation 的唯一记录。Approval 独占授权决定。授权、允许交付、效果已知及进程停止分别取证。模型请求由 [Call](provider.zh-CN.md) 管理，业务工具和 [Executor](executor.zh-CN.md) 的启动与控制经本模块。

```rust
enum Approval { Pending, Granted(Decision), Denied, Invalidated(Reason), Consumed(AttemptId) }
enum Action {
    Planned(Intent), Aborted(Reason), InFlight(Attempt),
    Reconciling(Attempt, Gap), Settled(KnownEffect, EvidenceSet),
}
enum KnownEffect { Applied, NotApplied, Partial(Coverage), NoEffectRequired }
enum Process { NotApplicable, Unknown, Running(Instance), Stopped(Proof) }
```

## 操作身份及授权

`plan` 绑定 action_id、主体、调用身份、规范化参数摘要、来源与修订、目标前像、预期效果、检查标准和时限。模型调用键为 (response_id, ordinal, tool_call_id)。重复键查原操作，异载荷 Conflict。外部委托另按启动操作与目标序号建立追踪记录。查询按 action_id 返回派发、授权、资源引用、发现的效果与进程状态。

- default 在获权范围内直接放行。仅 Master 启用 strict 后，内置模型每个写入、委托、通知、控制和首次承诺均需精确的单次批准。两种模式下，获权纯读（含每一页和可证无副作用的设备探测）均不申请、不消费 Approval。Core 的机械检查和 Master 的直接查询不递归申请审批。模型无权批准。外部执行器自身的审批另记。
- Approval.request 创建 Pending，展示来源角色、目标、范围、参数、效果、风险、版本和期限。只接受 Master 经[客户端](../contracts/client-api.zh-CN.md) 传入匹配的 expected_rev 和展示摘要。decide 使 Pending 转 Granted 或 Denied。撤销、过期、绑定版本失效使 Pending 或 Granted 转 Invalidated。Denied、Invalidated 和 Consumed 均终结。待批返回 AwaitingApproval 和定位 ID。
- consume 仅允许 Granted 在工具提交、派发许可提交或首次承诺发布的同一事务中转 Consumed，绑定唯一尝试。异步委托的工具受理与后续 start 分开。start 复查委托回执、冻结内容和当前策略，原决定未覆盖或失效则重新取授权，不再次消费旧批准。授权绝不跨目标、替换载荷或自动扩权。

## 原子边界

| Action 命令 | 迁移、证据与事件 |
|---|---|
| plan / abort | 新建 Planned 写 IntentSaved。未派发即拒绝、取消或失效可转 Aborted，记录原因且无许可。终态只读 |
| commit_local | Planned → Settled。授权、领域变更或获权读取结果的引用、工具操作回执和事件同笔提交。纯查询本身不更新被查对象。不可用于外部效果 |
| begin_read | Planned → Planned。事务外读取前按页登记唯一 ReadAttempt，绑定当前核权证据。未提交不读 |
| finish_read | Planned → Settled(NoEffectRequired)。只收当前尝试，提交获权观察或明确失败、回执和事件。取消可先走 abort |
| dispatch | Planned → InFlight。同笔保存尝试、执行或轮次、Scope 占用引用、可用进程关联令牌和 DispatchCommitted。提交后方可交付 |
| reconcile | InFlight → Reconciling，因失联、重启缺结果、冲突或证明不足记录 VerificationNeeded。允许附证、核查和独立跟踪的控制。超时不改变效果 |
| settle | InFlight 或 Reconciling → Settled，写 EffectEstablished。必须有足够证明覆盖整个目标。Settled 不再派发，仍可追加进程证据 |

各路径在提交点复查当前[设置](settings.zh-CN.md)、角色、来源及撤回、可用能力、[Scope](scope.zh-CN.md)、目标版本和控制修订。历史缺口涉及必要依据时，缺证返回 MissingEvidence 并列出待补引用，禁止派发。撤权后不签新许可，已放行尝试另行取消和核查。远端前置条件须由目标实际支持并随操作核对，无法保证条件写则拒绝依赖该保证的写入。

`DispatchPermit` 只能由提交成功的路径构造，绑定尝试、执行器、目标和载荷摘要，只可移动消费一次。不可复制或从数据库重建。追踪目标不签发许可。提交不明先查原回执，遗留 InFlight 不补发许可。

## 纯读与事务外观察

Core 按实际能力及参数分类。只有能证明不改变业务、目标或外部会话状态的读取才走此路径。记录协议和访问证据不算业务写入。读后置已读、改变焦点、启动程序或夹带写入的请求按完整副作用处理。若纯读接口收到此类请求或无法证明只读，拒绝执行，不能自动升级权限。另有获权效果命令时须独立走对应流程。

- 可在本地快照完成的查询用 commit_local。文件页、原件字节和设备观察等用 begin_read 固定页、目标身份与版本、权限、期限和尝试序号。提交后由受限读取器在写事务外读取。首次登记固定正的尝试上限与绝对截止，仅在当前时刻严格早于截止时才可发起或重试。无 DispatchPermit、履约预占、额外排他占用或进程。读取不能改变既有占用。
- finish_read 复查当前尝试及上述绑定。拒绝发布过期、失权、撤回和版本失配的内容，只留允许的失败证据。设备超时可提交期限内已核实且仍有效的部分及其余缺口。向模型或客户端交回及重用前再次核权。协议未配对时从原回执补齐，已失效的结果只返回受限原因。重启前的设备探测只作历史观察，实时判断必须另行探测。
- 断电先查原键。缺已提交结果时将旧尝试记为无结果，只有仍需该页、同版、未超时、有剩余尝试且重验通过才可在同一 Action 追加新尝试。并发重试只接受一份，旧尝试迟到丢弃。否则按失败收尾或取消。turn.end 可同笔终止未结纯读。读失败不进入 Reconciling，不产生未知外效或隔离，也不掩盖其他动作的未决效果。

## 效果和进程的合法组合

- Planned、Aborted 没有在途效果或进程。InFlight 和 Reconciling 的效果均为 Unknown。Settled 只接受已证全部生效、全部未生效、部分生效且余项明确未生效或无需效果。部分范围尚不明就保留 Reconciling。读操作无业务效果仍须单独证明结果是否取得。
- 非进程操作固定 NotApplicable。有进程的尝试从 Unknown 开始，按启动令牌和原生实例核为 Running 或 Stopped。PID 不足为据。Running 可因失联退回 Unknown 或凭证据转 Stopped。Stopped 需要未启动或已终止证明，对该实例终结。已知效果和进程存活可并存，仍须保留冲突占用。
- 重启核对同一尝试、目标前后像与渠道凭据。对已派发的业务效果，仅当证明未生效且排除迟发，才允许重新验权建立关联的新 Action。若服务确实支持幂等，可在保证范围与期限内以同键同载荷取回原回执。部分生效只另行安排已核准的剩余范围。[停止跟进](execution.zh-CN.md) 不消除未知。

**验收。** 令写入成功后回执丢失并切换为 strict。新授权不能替代核查。重启查到目标已生效但进程不明时只确定效果，核停后 Scope 方可按条件释放。原工具调用只补协议结果，不再次写入。

## 发送前后的身份复核

对[微信委托](world.zh-CN.md)，Action 在派发提交前核对当前有效的身份关系、[能力证据](executor.zh-CN.md)、发件账户、目标、渠道、内容版本和所需授权。真正发送前执行端仍须在同一受控会话核验登录主体和目标，不能只认昵称、窗口位置或先前截图。无法保持目标绑定的路径不得用于发送。已交付后发现变化，先停后续动作并核查本次效果。

核查须把渠道记录关联到同一次尝试、双方账户和正文版本。同文历史消息、点击发送或执行器自述均不能单独证明本次发送。断线后仅查同一操作。不能排除迟发时保持 Reconciling，禁止经其他 Agent 补发。

## A1 · 更正受理与最后放行

“今天先别发”在 [Main](main.zh-CN.md) 受理后即参与判定。授权来源的输入序号 `input_seq`、可能影响的范围 `potential_scope` 及待核记录与受理同笔持久化。没有任务 ID 或含义未明时，保守包括所有不能排除的目标及操作类别，必须覆盖后建任务。单靠关键词缺失、队列清空、摘要或对齐水位不能排除关联。

1. 事务外获取证据。[Main](main.zh-CN.md) 按可能冲突的范围分别给出连续核对位置 `verified_through`、未决区间 `pending_ranges` 及依据。允许无关范围独立推进。Unrelated 要有明确排除依据。Applied 同笔登记首次要求、明确追加或变更。仅修订或撤销已有要求时使被替代要求失效，保留已用机会与旧尝试。NeedsDecision、未核、缺页和范围不明均保留依赖，Master 可直接裁定。
2. 最后一笔[写事务](../system/persistence.zh-CN.md)读取当前输入上界与影响范围，逐目标检查下列合取条件。以该范围内最新可能相关的输入为核对下限，包含未细分输入。验证“无相关新增”必须覆盖整个范围，不能只核已读行的修订。事务内新建许可时绑定要求修订、目标、受理上界、范围、核对位置及处置证据，留存允许或阻断原因。

```text
release =
    verified_through >= latest_possible_input
    AND no_intersecting_pending_range
    AND current_sources_and_requirement_rev
    AND valid_role_settings_scope_and_approval
    AND current_target_capability_conditions_and_controls
    AND resources_available
    AND authorized_delivery_available_for_each_effect
```

3. 末项对新效果要求 Available。原尝试内续办须证明 Reserved 归本次、仍在途且不会重复触发，状态未知只可核查或止损。Spent 不得再发。外部 Agent 接单即可操作时，在 start 交付前与所有追踪目标同笔判定。内置在启动时复查，实际产生效果的工具还须逐次按最新上界判定。可直接导致新效果的继续、指导和回复也要复验，已有在途目标沿原预占，不能签发第二份业务许可。仅读取、核查、止损不占履约次数，仍验权。
4. 不满足时不消费批准、不新占资源、不预占履约。按原操作保存等待依赖或明确拒绝，依赖变化后从最新快照复查。许可提交在先时，后到更正立即冻结后续效果，能阻止交付则取证，否则按执行器能力停止并核查。无法证明未生效及无迟发时保持未知。见[派发验收](../acceptance/dispatch.zh-CN.md)。
