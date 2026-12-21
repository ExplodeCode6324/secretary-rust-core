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
enum Criterion { Answer(Rubric), Artifact(FileCheck), Change(TargetCheck), Delivery(ReceiptCheck) }
enum TaskState { Open, Closed(Conclusion, EvidenceSet) }
enum Trigger { Immediate(CommandId), Occurrence(OccurrenceId) }
```

Core 分配 task_id、修订号和逐项检查 ID。每个来源指向稳定 ID、修订与原文区间。目标带资源键、预期前像或新建条件、所需效果和允许的证明类型。指令中已明确的禁止项必须单独保存。纯文本任务可以不指定外效，申请写入或发送则必须列出相应目标和检查项。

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
