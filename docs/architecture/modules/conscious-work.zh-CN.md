# Work · 工作、待决事项与承诺

[工作记忆](consciousness.zh-CN.md) · [English](conscious-work.en.md) · [D07](../decisions/architecture-decisions.zh-CN.md)

## 哪些工作必须留下

Work 保存非任务事项和承诺的唯一耐久记录。保护决定是否允许从工作记忆退出，履约状态决定还欠什么，[活跃度](consciousness.zh-CN.md)只影响展示。

- **Protected。** Master 明确要求登记的工作、已接受的承诺和拆出的未履行义务。即使长期静默、逾期、来源受限或执行器失联，也不能降为普通事项或退出。终态后才可自然淡出。重开时恢复原保护。
- **Ordinary。** 无义务的潜在线索和待议问题。可淡出，按 ID 仍可查历史，退出不产生完成或取消事件。明确登记已有线索时，Work 核对 Master 原件后原位提升保护。接受新的履约责任则另建关联承诺。
- 只有本段登记的身份和保护可以影响上述迁移。独立 [Task](task.zh-CN.md) 保留自己的运行和验收状态。

## 自动跟进

1. Core 在处理已存输入时接收 Main 标出的明确登记和接受范围。确认登记前按原事件及事项对应关系去重并自动写入 Work，不要求单独调用工具。要求登记只证明要跟踪，不能当作已承诺执行。批准或存储失败时保留待处理输入及原因，不宣称登记成功。
2. 已关联的任务进展、纠正、验收及汇报事件由应用服务按稳定关联投递。Work 按来源事件及目标去重，核对有效修订，自动附证并重新计算剩余条件。按回执续送未消费事件。若有更新的相关输入待核，暂停结清，补齐后重验。全部满足才可自动结清。缺少关联或需要语义判断时交[双向对齐](alignment.zh-CN.md)核实，只有歧义或授权不足才需 Master 决定。自动化不能绕过 strict 或借反馈创造授权。
3. Work 保存原始要求与历次修订引用、未决条件、任务关联、期限及下次关注时间。由 [Scheduler](scheduler.zh-CN.md) 提供关注信号。临近期限或重新涉及该事项时按最新修订申请[定向恢复](alignment.zh-CN.md)，保留旧依据和缺口直至核实。重启重查已到期且未处理的关注点，重复信号合并，改期或终态令旧信号失效。恢复背景不能自动派发任务。

## Main 按需查询与更新

- [Main](main.zh-CN.md) 的 `conscious_query` 以 ID 读详情，或按状态、期限分页。返回当前修订、依据引用、剩余条件、关联任务与未决效果。列表按固定快照排序，期限为空排末，ID 决胜。返回可见总数、未展示数和游标。读页重验可见性，不写进度。
- `conscious_update` 接收操作、证据和增量。创建以外均须目标与 `expected_rev`。模型只引用已给出的对象和原文区间。Core 核对来源角色、文本、版本及可用性，从已存输入和操作取身份。工具操作 create 交给 Work.accept，progress 和 reopen 交给 Work.revise，fulfill 和 cancel 交给 Work.resolve。strict 下，最终答复中的新增承诺也须经与工具相同的批准，不能绕过授权。事项可以仅为重要跟进线索。承诺还要有明确约定、适用范围和可观察的履行条件。新增承诺保留关联事项 ID，不能用普通进展隐式升级。
- 每次成功由 Work 与 [Log](log.zh-CN.md) 在同一事务保存新修订、来源边、`item.changed`、命令回执及返回的 ID 与状态。重放同一命令复用回执。异载荷或过时修订返回 `Conflict`，缺依据返回 `MissingEvidence`，无权限返回 `Denied`。模型收到缺项或冲突位置，依[运行时](agent-runtime.zh-CN.md)限额补查，不得用换键重复创建绕过拒绝。

## Work 的合法迁移

```mermaid
stateDiagram-v2
    [*] --> Open: register or accept
    Open --> Open: evidence or revision
    Open --> Fulfilled: all criteria proven
    Open --> Cancelled: Master releases
    Fulfilled --> Open: Master reopens
    Cancelled --> Open: Master reopens
```

| 从 → 到 | 入口与证据 |
|---|---|
| 无 → Open | `create`。用户要求首先只是 Input。Main 接受时立即提交。若在最终答复首次承诺，结构化接受项与答复同笔发布。先经工具接受则答复引用原回执，重启后复用。流式预览不作确认 |
| Open → Open | `progress` 附证、拆分或更正范围，保留先前约定。改变约定须新的 Master 依据。剩余条件由 Core 对照证据计算，关注信号不等于创建 [Main 唤醒计划](scheduler.zh-CN.md) |
| Open → Fulfilled | `fulfill` 逐条件核对，无剩余、无相关效果未知。若汇报是条件，核对已发布答复或约定渠道回执。仅有任务成功、摘要或草稿不够 |
| Open → Cancelled | `cancel` 须 Master 明示解除。永久失联经 [Discontinued](execution.zh-CN.md) 后仍须另行解除，保留未决引用。取消承诺不能停止任务、清除效果未知或释放资源 |
| Fulfilled 或 Cancelled → Open | `reopen` 须晚于终态的新 Master 指示，创建新修订并保留旧结论。关联隔离继续生效。其他终态编辑拒绝 |

**请求约束。** [Context](context.zh-CN.md) 保留相关未决 ID、剩余条件或明确的续读入口及省略计数。系统指令要求“接受承诺时登记，汇报完成时逐项引证。不得把视图省略解释为没有义务”。未登记的自由文本疑似承诺供 Master 或[对齐作业](alignment.zh-CN.md)提出补录，保留原文身份和实际登记时间。无法保证自动识别任意措辞。来源撤回后遮蔽受影响正文，保留受限的待核标识，不自动销账。

**验收。** Main 答应“整理清单并报告”。登记后断电，删除派生视图，重启直接读到两项条件。创建 [Task](task.zh-CN.md)、派发、执行方自述均只增加进展。验收清单正文后还欠汇报。发布报告后重放结清命令只产生一次终态迁移。恢复旧视图不得重新显示待办。

## 首次承诺未获批准

strict 下工具接受与最终答复中的接受使用同一授权来源和承诺身份。未批准内容只能标为草稿。批准拒绝、撤销、过期或版本失配时，Work 不写接受。Main 原子标记该草稿不可发布并持久登记一次“未接受”的说明，按原接受意图去重。展示只可从该记录恢复，崩溃后先查批准和接受回执。不得换工具重提相同拒绝内容。若已有合法接受，保留原承诺，报告被拒绝的新增范围。Master 提出新的明确要求后另走当前审批。

待批先 Parked。确定未获批准时，[Main](main.zh-CN.md) 与上述说明同笔将 Active 或 Parked 转 Closed、所属输入转 Handled，记录处置和剩余工作，不另请模型改写。工具组保留已提交结果，当前项写拒绝，余下未执行项按原顺序写明因终止未执行，闭合协议，不再派发。已独立委托的任务、待核更正和未知效果仍由原所有者跟进。重启重放只取该处置。
