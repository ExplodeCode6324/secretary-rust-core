# Consciousness · 事项、承诺与工作看板

[架构](../README.md) · [English](consciousness.en.md) · [决策 D07](../decisions/architecture-decisions.zh-CN.md)

Master 问“你上次答应我的事还有哪些没办完？”时，Main 必须能直接查到每项承诺、剩余范围及依据，即使摘要服务从未启动。工具名统一用 `conscious_`。模块内分开两种寿命与写权限。

| 所有者 | 唯一可写对象 | 丢失后的处理 |
|---|---|---|
| `conscious::Items`（底座） | 重要事项和承诺的身份、修订、接受记录、范围、进度、证据与处置 | 按[持久化](../system/persistence.zh-CN.md)恢复。无法可靠写入时禁止宣告接受或结清 |
| `conscious::Board`（可选） | 看板版本、摘要、建议、覆盖区间与当前指针 | 可整代丢弃。直接查 Items、任务和日志，再从权威版本重建 |

## 命令与查询

```rust
enum Kind { Matter, Commitment }
enum State {
    Open { remaining: Vec<CriterionId> },
    Fulfilled { proof: Vec<EvidenceRef> },
    Cancelled { release: SourceRef, unresolved: Vec<ActionId> },
}
struct Item {
    id: ItemId, rev: Revision, kind: Kind, accepted_at: EventId,
    basis: Vec<SourceRef>, scope: ScopeText, due: Option<InstantUtc>,
    criteria: Vec<Criterion>, state: State,
}
struct Card { subject: ObjectRef, rev: Revision, sources: Vec<SourceRef>, text: String }
```

- [Main](main.zh-CN.md) 的 `conscious_query` 以 ID 读详情，或按状态、期限分页。返回当前修订、依据引用、剩余条件、关联任务与未决效果。列表按固定快照排序，期限为空排末，ID 决胜。返回可见总数、未展示数和游标。读页重验可见性，不写进度。
- `conscious_update` 接收操作、证据和增量。创建以外均须目标与 `expected_rev`。模型只引用已给出的对象和原文区间。Core 核对来源角色、文本、版本及可用性，从已存输入和操作取身份。工具操作 create 交给 Items.accept，progress 和 reopen 交给 Items.revise，fulfill 和 cancel 交给 Items.resolve。strict 下，最终答复中的新增承诺也须经与工具相同的批准，不能绕过授权。事项可以仅为重要跟进线索。承诺还要有明确约定、适用范围和可观察的履行条件。新增承诺保留关联事项 ID，不能用普通进展隐式升级。
- 每次成功由 Items 与 [Log](log.zh-CN.md) 在同一事务保存新修订、来源边、`item.changed`、命令回执及返回的 ID 与状态。重放同一命令复用回执。异载荷或过时修订返回 `Conflict`，缺依据返回 `MissingEvidence`，无权限返回 `Denied`。模型收到缺项或冲突位置，依[运行时](agent-runtime.zh-CN.md)限额补查，不得用换键重复创建绕过拒绝。

## Items 的合法迁移

| 从 → 到 | 入口与证据 |
|---|---|
| 无 → Open | `create`。用户要求首先只是 Input。Main 接受时立即提交。若在最终答复首次承诺，结构化接受项与答复同笔发布。先经工具接受则答复引用原回执，重启后复用。流式预览不作确认 |
| Open → Open | `progress` 附证、拆分或更正范围，保留先前约定。改变约定须新的 Master 依据。剩余条件由 Core 对照证据计算，设期限不会自动[唤醒](scheduler.zh-CN.md) |
| Open → Fulfilled | `fulfill` 逐条件核对，无剩余、无相关效果未知。若汇报是条件，核对已发布答复或约定渠道回执。仅有任务成功、摘要或草稿不够 |
| Open → Cancelled | `cancel` 须 Master 明示解除。永久失联经 [Discontinued](execution.zh-CN.md) 后仍须另行解除，保留未决引用。取消承诺不能停止任务、清除效果未知或释放资源 |
| Fulfilled 或 Cancelled → Open | `reopen` 须晚于终态的新 Master 指示，创建新修订并保留旧结论。关联隔离继续生效。其他终态编辑拒绝 |

**请求约束。** [Context](context.zh-CN.md) 保留相关未决 ID、剩余条件或明确的续读入口及省略计数。系统指令要求“接受承诺时登记，汇报完成时逐项引证。不得把看板省略解释为没有义务”。未登记的自由文本疑似承诺供 Master 或[对齐作业](maintenance.zh-CN.md)提出补录，保留原文身份和实际登记时间。无法保证自动识别任意措辞。来源撤回后遮蔽受影响正文，保留受限的待核标识，不自动销账。

## Board 发布与核验

Maintenance 提交 `publish(base_rev, cards, coverage)`。Board 校验各条的主体版本、来源与覆盖证明，原子交换指针、记录 `board.published` 并与作业进度同笔提交。无旧版时从空集合开始。发布失败或修订冲突保留原指针，重读后重新计算。崩溃按指针与段回执恢复，不从看板倒写事项。

看板进入请求前逐条核对当前任务、[事实](world.zh-CN.md)、事项与撤回状态。过时、无权或无法验证的条目省略并标记缺口。故障仅移除依赖视图的内容，并按[健康合同](../contracts/diagnostics.zh-CN.md)限制强裁。看板不会授予操作权或产生裁剪证明。

**验收。** Main 答应“整理清单并报告”。登记后断电，删除派生看板，重启直接读到两项条件。创建 [Task](task.zh-CN.md)、派发、执行方自述均只增加进展。验收清单正文后还欠汇报。发布报告后重放结清命令只产生一次终态迁移。恢复旧看板不得重新显示待办。
