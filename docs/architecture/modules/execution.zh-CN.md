# Execution · 一次委托的进度与结算

[架构](../README.md) · [English](execution.en.md) · [D10–D12](../decisions/architecture-decisions.zh-CN.md)

一次即时命令或计划触发对应一个 execution_id。Execution 保存任务、范围与设置版本、固定工作根引用、所选执行器及原生会话、控制进度、交付物和结算。原生会话 ID 属于执行器命名空间。[Action](action.zh-CN.md) 独占派发、效果与进程证据，[Scope](scope.zh-CN.md) 独占资源。

```rust
enum Phase { Ready, Running(StartRef), Waiting(Wait), Finished(Outcome) }
enum Next { Start, Observe(StartRef), Continue(StartRef, CheckpointRef) }
struct Wait { blockers: NonEmpty<Dependency>, next: Next }
enum Outcome { Succeeded(ProofSet), Failed(Cause), Cancelled(Proof), Discontinued(Decision) }
```

## 执行状态与派发边界

| Execution 命令与迁移 | 证据、提交和返回 |
|---|---|
| create · ∅ → Ready | [Task](task.zh-CN.md) 仍开放，触发合法且唯一。固化目标、验收条件、来源和工作根，写 ExecutionCreated。根引用不表示已取得占用 |
| dispatch · Ready → Running | 复查当前来源、更正、目标、设置、权限、能力、条件及控制修订。同笔取得占用、使 start Action 进入 InFlight、写 StartCommitted 和 StartRef。提交后才将一次性许可交 [Executor](executor.zh-CN.md) |
| observe · Running 或 Waiting → 原阶段 | 绑定同一次尝试的会话、序号、水位和原始观察，写入 TaskLog。进度不代表已交付。当前能力、原生入口和缺失证据可查询 |
| wait · Ready 或 Running → Waiting | 记录条件、授权、容量、问题、人工暂停、能力缺失或待核对象，显式列出继续依据。未派发只允许 Start，已派发只允许 Observe 或 Continue |
| unblock · Waiting → Ready 或 Running | 逐项重验，仍有阻塞就只更新依赖。Start 回 Ready，其余回 Running，沿原会话观察或继续。仅当执行器已确认接续或内置检查点可用才继续运行 |
| finish · 非终态 → Finished | 按下述规则写 ExecutionFinished、结果、证据及 TaskLog，同笔请求 [Main](main.zh-CN.md) 将结果入 Feedback 并由 Scope 处置占用。终态不可再启动 |

Running 只表示启动尝试已提交。外部委托还需随 start 把预期目标的追踪 Action 从 Planned 转 InFlight。这些 Action 没有独立发送许可。若证实启动被拒且未交付，逐项核对未生效依据。内置工具每次使用自身的 Action。

## 控制也是需要回执的工作

`task_control` 携带 execution_id、expected_rev、操作和来源。Execution 管意图、适用轮次及处置，产生 ControlAccepted。需要交付时用独立 Action 记录受理、交付、确认与核查。只读核查不产生新的业务派发。

| 命令 | 允许的行为 |
|---|---|
| steer | 保存指导版本。内置在下一安全点重读指导，旧响应不得绕过新版本派发。把指导放入下一请求并留采纳、拒绝或需澄清的处置依据。外部按实际能力送达，若只要求送达，可凭送达结算，采纳仍未知 |
| reply | 等待输入时保留问题 ID、提问方和可用回复路径。经 Main 展示问题。回复须匹配该问题及最新修订，核对回答人权限。重复回执复用，过期冲突。送达后复核其余阻塞 |
| pause / resume | 派发前本地停放，内置运行中在安全点停放。外部暂停要求真实能力及确认，缺失能力返回 Unsupported。续行只移除已满足的暂停原因，原生继续入口不可用时展示人工路径，不另起会话 |
| cancel | 受理即冻结新业务派发。未派发可直接取消。已派发时按能力取消并等待效果和停机核查。无取消能力时仍冻结本地新派发并说明外部可能继续。与完成竞态按实际证据裁定 |
| verify | 定位原会话、目标或 Action，追加受权观察。未能核实则保留未决并提供下一核查入口 |

## 结算与恢复

正常结算要求所有相关效果已核清、进程风险解除且无待决控制。成功须逐项符合要求。问答可直接引用符合要求的文本或外部回执。文件核对位置和内容，覆盖写核对每次前后版本。发送按约定核对目标侧受理或送达。明确失败需错误及影响范围，取消需证明未派发或已停止且取消成立。过期只在未派发时可直接取消。任务结果、Main 报告、展示与已读分别留证。

**成果定稿。** 同一执行内执行器可提出多个中间版本。Execution 以已登记检查项和最终交付声明为准，核准最后一次写入、当前目标版本及可验内容，确认该分项不会再写，才在 partial 或 finish 事务内登记定稿并请求 [Task](task.zh-CN.md) 耗用机会。中间版本通过一次写入检查，甚至碰巧符合内容要求，都不单独视为定稿。重启按原分项回执复用。同一执行可继续处理其他分项。

重启按 StartRef 查 Action 和原生会话，先补查已存结果。未决派发只观察，不再 start。进度流的缺口先冻结水位及未决集合，按同一会话与事件 ID 去重，水位后的新请求另记。无可靠 ID 时保留接收序号及可能重复标记。结果已入库而反馈未消费时只消费原反馈。

**永久失联。** 核查路径耗尽并留证后，仅 Master 可在管理入口选择 Discontinued，绑定修订、所有未决操作及控制、关联资源和风险告知摘要。结算同时冻结业务续办，Scope 把有风险的占用转为持久隔离。禁止据此认定成功、失败、取消生效或履约。未知效果仍由 Action 核查。无父执行的 Main 管理操作适用同一规则，由 Main 结束该轮。

**验收。** 对等待输入的外部任务注入过期回答、有效回答后断线及迟到完成。应拒绝过期回答，核查有效回答是否已送达，不能重复启动。另在停止跟进后重启，证明独立目标仍可推进、换键同目标仍受阻、迟到证明只更新核查且不复活执行。

**额度等待。** 内置任务由 Execution 持有[发送额度](agent-runtime.zh-CN.md)。Waiting 追加 Quota 依赖时保留原检查点和继续方式，QuotaGranted 只解除该项。续办不重新 start。外部执行器内部额度按可观察能力报告。

## A1–A2 · 派发或等待

执行 start 与外效目标按 [Action 的最终放行](action.zh-CN.md) 和 [Task 的业务授权](task.zh-CN.md) 校验。若是暂时未核，Ready 转 Waiting 并记录具体输入、资源或核查依赖。Running 中的内置工具受阻则保留检查点并等待。核实无关后再查所有条件。已失效的计划不得复用许可或靠 unblock 恢复，按取消或失败规则处置并由 Task 确认是否需要新的关联委托。

## A4 · 执行中也能主动交接

Execution 在以下事务中与 [Main](main.zh-CN.md) 协作。Execution 独占问题版本、分项证据和等待依赖，Main 独占 Feedback，按 `(execution_id, kind, subject_id, revision)` 唯一。任一写入失败则本次观察和交接共同回滚，不提前确认外部游标。重启按原观察与回执补交，不能靠用户轮询发现。

| 事件 | 同一事务的决定 |
|---|---|
| observe / wait | 普通进度只存观察。派发前仅 Core 可对欠缺的启动条件发起本地澄清。Ready 转 Waiting，续办方式为 Start，登记 Question 与本地回复路径。答复后核清全部依赖也只能回 Ready，不创建执行器会话或转发控制。派发后原尝试的问题使 Running 转 Waiting，已 Waiting 则追加依赖，登记原回复路径及 Question。无可靠主体身份时保留待核观察并核原会话，不能按文字合并或臆造可回复身份 |
| partial | 约定里程碑、可用的分项交付或重要异常，按分项及修订记证据、已知与未知范围并提交 Partial。只解除已满足条件，无需答复不新建等待 |
| replace / expire / cancel | 原问题作废则同步抑制过时反馈，已发布者保留历史并标明失效。替代问题另写新修订和依赖。过期时无继续依据则等待重问或明确处置。取消受理后停止业务答复，仍核查控制和效果 |
| reply / finish | 转交前再验问题、修订及授权。旧答复不推进。已答只解除对应等待，交付不明按原控制核查。结算提交 Final 并注明已转达分项，禁止整批重复交付 |

**部分取消。** 对已完成的分项保留证明及已用次数。明确未发且取消成立的剩余范围不得继续。仍可能生效的项留待核查。正常结算时全部条件先已满足则按成功记录取消未生效，存在明确取消的未完成项则列明部分结果和已取消余项。仅在其他必需项均已完成或取消时以 Cancelled 收尾，独立失败仍须报告并按 Failed 收尾。终止执行不自动解除 [Work](conscious-work.zh-CN.md) 的承诺。
