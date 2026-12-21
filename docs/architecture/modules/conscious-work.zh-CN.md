# Work · 工作、待决事项与承诺

[工作记忆](consciousness.zh-CN.md) · [English](conscious-work.en.md) · [D07](../decisions/architecture-decisions.zh-CN.md)

## 哪些工作必须留下

Work 保存非任务事项和承诺的唯一耐久记录。保护决定是否允许从工作记忆退出，履约状态决定还欠什么，[活跃度](consciousness.zh-CN.md)只影响展示。

- **Protected。** Master 明确要求登记的工作、已接受的承诺和拆出的未履行义务。即使长期静默、逾期、来源受限或执行器失联，也不能降为普通事项或退出。终态后才可自然淡出。重开时恢复原保护。
- **Ordinary。** 无义务的潜在线索和待议问题。可淡出，按 ID 仍可查历史，退出不产生完成或取消事件。明确登记已有线索时，Work 核对 Master 原件后原位提升保护。接受新的履约责任则另建关联承诺。
- 只有本段登记的身份和保护可以影响上述迁移。独立 [Task](task.zh-CN.md) 保留自己的运行和验收状态。

## 自动跟进

1. 处理已存输入时，Core 对照 Master 明示登记的原件，按来源事件与事项去重，交 Work 自动登记跟踪，无需模型另调工具。登记只证明要跟踪，不能充当执行承诺的接受回执。存储失败保留原输入和原因，禁止宣称成功。
2. 已关联的任务进展、纠正、验收及汇报事件由应用服务按稳定关联投递。Work 按来源事件及目标去重，核对有效修订，自动附证并重新计算剩余条件。按回执续送未消费事件。若有更新的相关输入待核，暂停结清，补齐后重验。全部满足才可自动结清。缺少关联或需要语义判断时交[双向对齐](alignment.zh-CN.md)核实，只有歧义或授权不足才需 Master 决定。自动化不能绕过 strict 或借反馈创造授权。
3. Work 保存原始要求与历次修订引用、未决条件、任务关联、期限及下次关注时间。由 [Scheduler](scheduler.zh-CN.md) 提供关注信号。临近期限或重新涉及该事项时按最新修订申请[定向恢复](alignment.zh-CN.md)，保留旧依据和缺口直至核实。重启重查已到期且未处理的关注点，重复信号合并，改期或终态令旧信号失效。恢复背景不能自动派发任务。

## Main 按需查询与更新

- [Main](main.zh-CN.md) 的 `conscious_query` 以 ID 读详情，或按状态、期限分页。返回当前修订、依据引用、剩余条件、关联任务与未决效果。列表按固定快照排序，期限为空排末，ID 决胜。返回可见总数、未展示数和游标。读页重验可见性，不写进度。
- `conscious_update` 接收操作、类型、依据和增量，非创建须目标与 `expected_rev`。Core 核对引用、来源角色、文本、修订和权限。create 交 Work.accept，progress 和 reopen 交 Work.revise，fulfill 和 cancel 交 Work.resolve。首次承诺只允许 create 指定 commitment，须有明确约定、适用范围和可验条件，关联原跟踪项。普通进展不能升级为承诺。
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
| 无 → Open | 明示登记、核查项或 `create`。首次承诺仅经 conscious_update → Work.accept 提交，按接受依据和分项唯一。default 核现权，strict 同笔再消费精确批准。正式答复引用有效接受回执，不能随答复创建承诺 |
| Open → Open | `progress` 附证、拆分或更正范围，保留先前约定。改变约定须新的 Master 依据。剩余条件由 Core 对照证据计算，关注信号不等于创建 [Main 唤醒计划](scheduler.zh-CN.md) |
| Open → Fulfilled | `fulfill` 逐条件核对，无剩余、无相关效果未知。若汇报是条件，核对已发布答复或约定渠道回执。仅有任务成功、摘要或草稿不够 |
| Open → Cancelled | `cancel` 须 Master 明示解除。永久失联经 [Discontinued](execution.zh-CN.md) 后仍须另行解除，保留未决引用。取消承诺不能停止任务、清除效果未知或释放资源 |
| Fulfilled 或 Cancelled → Open | `reopen` 须晚于终态的新 Master 指示，创建新修订并保留旧结论。关联隔离继续生效。其他终态编辑拒绝 |

**确认与补录。** 接受后、答复前断电，先查原回执，Core 可据此展示确认，后续汇报不再接受或重批原承诺。答复引用缺失、失效或错项的接受回执时，拒绝该确认。模型仍可能直接用自由文本说出承诺，文本不能自动建项或授权。Master 或[对齐作业](alignment.zh-CN.md)可凭原件提出补录。Work 复核后文与现权，只补可证的跟踪事实。若需正式接受仍走同一工具和原授权要求，记录实际登记时点，不倒填接受。来源撤回后遮蔽正文，保留待核责任。

[Context](context.zh-CN.md) 保留相关未决 ID、剩余条件或续读入口和省略数。汇报完成须逐项引证，视图省略不能证明结清。

**验收。** Main 答应“整理清单并报告”。登记后断电，删除派生视图，重启直接读到两项条件。创建 [Task](task.zh-CN.md)、派发、执行方自述均只增加进展。验收清单正文后还欠汇报。发布报告后重放结清命令只产生一次终态迁移。恢复旧视图不得重新显示待办。

## 首次承诺未获批准

对同一承诺，strict 仅在首次接受工具提交时消费该批准。批准被拒、撤销、过期或失配时不写接受。Main 同笔使相关草稿不可发布，按原意图登记一次未接受说明，恢复只展示已存处置。不得换键重提。若已有合法接受，后续批准失效不追溯撤销，保留原承诺，仅报告被拒的新增范围。Master 提出新的明确要求后另走当前审批。

待批先 Parked。确定未获批准时，[Main](main.zh-CN.md) 与上述说明同笔将 Active 或 Parked 转 Closed、所属输入转 Handled，记录处置和剩余工作，不另请模型改写。工具组保留已提交结果，当前项写拒绝，余下未执行项按原顺序写明因终止未执行，闭合协议，不再派发。已独立委托的任务、待核更正和未知效果仍由原所有者跟进。重启重放只取该处置。

## 已履约后出现反证

例如已确认交付后，渠道给出对应退回凭据。渠道事件由负责效果的 [Action](action.zh-CN.md) 复核，验收更正由 [Task](task.zh-CN.md) 核定，Master 的原件由 Main 验身份。摘要、未证自述和对齐建议只供查证。领域所有者确认反证与原履约条件确实冲突后，同笔记录来源、更正与待送关联事件。到达 Work 前按未交接更正显示待核，禁止沿用旧证明作当前结论。

Work 复用事件交接与 Open 迁移，为原事项终态修订及条件建立关联的 Protected 核查事项。它保存仍须查明的问题、证据与实际处置，不能从已结旧项推导。重复来源事件只记一次，后续反证并入同一未结核查。登记与接收回执同笔，重启补送未确认事件，视图重建按原事项和核查项双向查询。

原 Fulfilled 修订不改写。核查项须以领域结论及所需汇报结清，或由 Master 解除。不能仅因旧证明仍存在而自动结清。反证不重开 Execution、不返还机会、不触发补发。后续履约另核 Master 依据、现权、原效果和可用机会。
