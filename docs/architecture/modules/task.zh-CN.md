# Task · 确定要交付什么

[架构](../README.md) · [English](task.en.md) · [D10、D11](../decisions/architecture-decisions.zh-CN.md)

Task 持有一份有版本的委托。它回答“谁要求在什么范围内完成什么，以什么为准”。每次尝试的进度和结果由 [Execution](execution.zh-CN.md) 持有。秘书向 Master 接受的承诺由 [conscious::work](conscious-work.zh-CN.md) 保管。三者以 ID 和证据引用关联。

## 对象与入口

```rust
struct TaskSpec {
    goal: TextRef, sources: NonEmpty<SourceSpan>, scope: ScopeRef,
    constraints: Vec<Constraint>, checks: NonEmpty<Criterion>,
    route: RoutePreference, effects: Vec<TargetSpec>,
}
enum DeliveryMode { OneShot, EditableArtifact }
enum Criterion { Answer(Rubric), Artifact(FileCheck), Change(TargetCheck), Delivery(ReceiptCheck) }
enum TaskState { Open, Closed(Conclusion, EvidenceSet) }
enum Trigger { Immediate(CommandId), Occurrence(OccurrenceId) }
```

Core 分配 task_id、修订号和逐项检查 ID。每个来源指向稳定 ID、修订与原文区间。目标带资源键、预期前像或新建条件、所需效果和允许的证明类型。指令中已明确的禁止项必须单独保存。纯文本任务可以不指定外效，申请写入或发送则必须列出相应目标和检查项。

每个 TargetSpec 按有效授权和验收条件固定 DeliveryMode。OneShot 包括发送、付款、发布及写一次即交付的变更。只有同一文件的成果要求允许中间写入和修订，且能限定工作区、目标与动作时才用 EditableArtifact。依据不清时先澄清。模型、执行器或新任务不得改类。编辑后发布须另有获准的 OneShot 分项。

| [Main 工具](main.zh-CN.md) | 输入与原子结果 |
|---|---|
| `task_create` | 即时 TaskSpec。事务内校验来源现权、[Scope](scope.zh-CN.md)、约束与目标一致性，写 Open、MainLog 委托引用、TaskLog 起点和唯一 Ready 执行，返回 task_id、execution_id 和修订。未启动执行器 |
| `task_query` | 省略任务可按授权列举目录、可选范围及执行器能力。有 ID 时按修订分页读取目标、运行列表、逐项证明、待决问题和可用控制。返回当前版本和观察时点 |
| `task_control` | 按 execution_id、expected_rev 和指令路由至 Execution。整项 cancel 以 task_id 和任务修订停止新触发并登记各未结执行的取消请求，返回受理和仍待核的执行列表 |

定时委托由 [Scheduler](scheduler.zh-CN.md) 的 schedule_create 组合 Task 创建与计划登记，不产生即时执行。两种入口共用[同一事务规则](../system/persistence.zh-CN.md)。同一命令取原回执，异载荷 Conflict。新的命令 ID 不绕过已有目标隔离。

## 谁能改变目标

| Task 的边 | 条件、关联事件与下一步 |
|---|---|
| ∅ → Open | 获权的创建命令通过，产生 TaskCreated。创建与授权等待分离，严格模式先批准创建工具本身 |
| Open → Open | 接受新的触发引用或登记关闭请求，产生 RunLinked 或 CloseRequested。关闭请求一经提交，任何新触发均拒绝。重复到达的旧触发只读原结果 |
| Open → Closed | 新触发已停止，关联执行均有终态。按终止依据写 TaskClosed 和汇总结论。若从未启动，可凭计划已终止及无执行记录以取消收尾 |
| Closed | 只读。另立任务带前驱和仍有效的要求，先复查旧效果。迟到证据沿原 Action 追加 |

即时任务由应用服务在执行结算时请求关闭。周期任务单次成功不关整项，最后一次后再结清。汇总逐次列明结果和漏触发，存在 Discontinued 必须明示未决，禁止把关闭本身记成达标。要求改变时，指导只补充不冲突的细节。涉及验收、目标或权限变化，先冻结后续派发，重新确认并建关联新任务，旧执行继续核查。

## 从要求反查证据

[Main](main.zh-CN.md) 对原要求逐项提出判断。Execution 检查每项的主体、来源、时点、目标、证据类型与有效性。文字质量可接受标注来源的语义判断。缺失原要求、最新版更正或已撤回的依据返回 MissingEvidence 并指明待查来源，禁止无依据派发。代码能验证所列来源与检查项的对应关系，无法保证模型没有漏解自然语言。

**验收反例。** 要求“整理并发送”。外部摘要直接给出所需清单，可满足 Answer。它声称“已发”，却没有约定渠道凭证，Delivery 仍未决。重启从 Core 目录找到同一 execution_id，经原会话或目标侧取得有效证明才结算。卸载执行器后仍可沿 MainLog 和 [TaskLog](log.zh-CN.md) 检查两项依据。报告发布另由 Main 记录。

## 把任务和结果归到正确的实体

[World](world.zh-CN.md) 参与目标解析时，Task 固定被选实体及关联断言的版本、来源、实际渠道身份和验收依据。区分请求者、操作账户、收件人、设备与执行器。委托只交付必要且获权的目标资料。执行器无需浏览完整关系网。定时触发及实际派发前复核当前映射。名称变化但绑定未变时记录复核依据。目标改绑、歧义或失去访问权时冻结受影响派发，按目标变更规则处理。

Execution 将回执与原任务、尝试、目标和检查项逐一匹配。多目标分别判断。错发或对象不明时保留原始观察，将已知偏差和未知效果交 [Action](action.zh-CN.md) 处理，不得将其他联系人的回执用于达标。Main 按当时绑定解释历史结果，另列当前变更。新增关系仅经 World 准入后生效。

## A2 · 一次交付可用几次

[Scope](scope.zh-CN.md) 解除占用后，Task 仍按域保留跨任务的交付身份及处置记录。业务键为 `(authorization_id, delivery_id, occurrence_id)`。Core 从已确认的原始授权定位授权身份，从其规范化交付清单定位不可再分的业务分项，从获准次序或[计划](scheduler.zh-CN.md)定位本次机会。即时单次使用固定的首次机会。禁止用新命令、模型生成的序号、文本摘要、执行器或任务 ID 代替。

[Main](main.zh-CN.md) 先将来源解析到 AuthorizationManifest 的唯一分项。Task 按效果类别与规范目标匹配。文件用 [Scope](scope.zh-CN.md) 下的 ResourceKey，发送用渠道、操作账户和实际收件身份。以授权条件区分同目标上的独立交付。目标前像、文案、执行路线和调用参数只作版本与批准校验，不能生成新机会。只做答案且无外效时不造写入机会。

核对全部目标和分项一一对应。首次委托与 Main 的 Applied、清单和归属同笔。修订或改绑须沿原分项保留机会与历史目标。明确追加或计划的合法新期才增机会。周期按已授权规则和唯一应到时点解析，重扫或补办复用原期。来源不足、错配或一对多歧义不入队，Master 裁定后重验。

- 先按来源及授权链关联原分项，再检查当前 `requirement_rev` 和目标绑定。拆单、换文案、重拟、迁移任务、切换即时或计划入口均继承原机会。更正使旧计划失效，不增加授权次数。无法证明是独立分项或明确追加委托时暂停并请 Master 区分。授权“再发一次”保留前驱及新依据，只增一次。重复处理同一授权来源不得再增。
- 创建时同笔认领有效的业务键与当前委托，引用现有处理中的委托或已证结果，不创建第二份 Ready。周期计划先绑定授权与分项，在入队事务中逐期认领。关联替换须先冻结旧派发，核权限与剩余范围，同笔转移未用关联。已用、未决和撤回范围不能转出。不得从模型指令自行扩充分项或次数。

```mermaid
stateDiagram-v2
    [*] --> Available: authorized
    Available --> Reserved: first dispatch
    Reserved --> Reserved: verified next edit
    Reserved --> Spent: one-shot effect or closed edits with changes
    Reserved --> Available: no effect in chain and no late delivery
    Spent --> [*]
```

| Task 持有的机会 | 同笔证据与允许动作 |
|---|---|
| Available | 复验授权、要求版本、归属和 [A1](action.zh-CN.md)。首次派发时逐项比较并预占，绑定 execution_id 与 Action。外部 start 同笔预占全部可能效果，内置启动只验，实际效果工具派发才占。成组失败全部回滚 |
| Reserved | 原尝试续办须证明仍在途且不会重复触发。只有 EditableArtifact 可在同一执行内按下述条件追加新编辑。未知时仅核查和止损。全链已证未生效且排除迟发，才可同笔退回。超时、停止跟进、取消受理及还原均不退款 |
| Spent | OneShot 在 Action 证实效果时同笔耗用。已发未证送达也不能重发。EditableArtifact 依下述收尾证据耗用。两者都只读复用匹配证明。耗用不证明验收通过，验收失败、未报告、归档和解除占用均不返还次数 |

### 同一成果的编辑链

1. **首次写。** 例如委托在授权目录中形成一份报告。Task 将机会绑定到原执行和唯一目标。草稿 v1 已写入，Action 凭前后像结算。Task 保持 Reserved，允许获权读回。修改、读回和交付验收各自留证。
2. **后续写。** 内置工具每次修改都用新 Action，引用同一机会与直接前驱。按 [Action](action.zh-CN.md) 放行，v2 必须基于可核的 v1。重放旧工具只取原回执。改稿不新建分项、任务或机会。外部委托在同一预占内由[执行器](executor.zh-CN.md)提供约定的目标与版本证据。
3. **收尾。** [Execution](execution.zh-CN.md) 按分项提交定稿证据，核最终版本、检查项、全链效果及无迟发风险，Task 同笔转 Spent。失败或取消时若已修改且已排除后续写，终止同笔记 Spent 并列未交付原因。停止跟进后未知保留 Reserved，迟证查清有修改且不再写则同笔记 Spent，始终未生效且排除迟发才退回。两者都不重开执行。独立发送仍核自己的机会和当前定稿版本。

Task 独占机会记录。Reserved 的执行归属和各次 Action 引用随放行提交，防止并发抢占或重启后换执行。Action 独占每步的前后像、前驱及效果。按原业务键与提交顺序重建编辑进度，不另存一份交付计数或编辑状态机。

每个可独立发生的目标都要有单独的动作证明。不能拆分的混合效果先保持预占，核清后只安排可证未发生且仍获准的剩余内容。Task 结论保留原时点，迟到证明通过原 Action 和关联的机会记录核查，不重开终态。底层渠道不能提供的恰好一次保证不得宣称。见[履约验收](../acceptance/dispatch.zh-CN.md)。

**并发与重启。** 权限变更、预占与效果结论按[单写事务](../system/persistence.zh-CN.md)排序。核准时由 Core 绑定不可重复的来源位置和授权分项，认领关系在业务键上强制唯一，授权次数不从已创建的 Task 数量推算。重启逐项核对预占与原 Action。缺失关联、恢复副本跨越快照空档或状态冲突时隔离该范围，补证前不能回到 Available。
