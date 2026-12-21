# Consciousness · 自主管理的工作记忆

[架构](../README.md) · [English](consciousness.en.md) · [决策 D07](../decisions/architecture-decisions.zh-CN.md)

Master 讨论过两个备选设计，要求下月复议，并特别说“先别迁移”。秘书应记得复议这件事、两个方案的区别和那句原话。三者分别进入工作事项、摘要和摘录。即使 Master 从未主动维护清单，复议仍可跟进。若“先别迁移”限制实际操作，该约束还须随工作范围保留，摘录释放不能解除它。

## 逻辑分段与写入边界

同一[存储](../system/persistence.zh-CN.md)内独立修订，按需组合。每次发布校验受影响对象和依赖版本，变更、事件与回执同笔提交。遇到竞争只重算受影响的段。

| 分段 | 唯一写入者和职责 | 更新来源与故障边界 |
|---|---|---|
| [Work](conscious-work.zh-CN.md) | `conscious::work` 保存事项、义务、依据、期限和下次关注时间 | 受理、更正、任务进度和汇报。语义维护关闭仍可查全 |
| [Summary](conscious-summary.zh-CN.md) | `conscious::summary` 发布按主题组织的近期背景 | 依据原件分段生成。失败保留可核旧版和缺口 |
| [Excerpt](conscious-excerpt.zh-CN.md) | `conscious::excerpt` 选择可短期保留的原文区间 | 临近退出及当前关联变化触发。丢失后直接回读 |
| Metadata | `conscious::metadata` 维护活跃度、来源到派生内容的反向索引 | 从已提交事件与各段依据重建。不得据此改变义务或推定已核查范围 |

[Maintenance](maintenance.zh-CN.md) 管分段作业、覆盖与纠错，[双向对齐](alignment.zh-CN.md) 提交修复建议。只有各段所有者能发布结果。[Context](context.zh-CN.md) 决定每次实发内容及退出，维护失败不阻塞普通退出。

## 活跃度状态机

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Quiet: idle
    Quiet --> Minimal: still idle
    Minimal --> Evicted: eligible and cold
    Quiet --> Active: relevant again
    Minimal --> Active: relevant again
    Evicted --> Active: restored and verified
```

- Metadata 按[设置](settings.zh-CN.md)版本和分段策略，从最近实质更新或真实使用起计时。达到递增的闲置阈值且与当前工作无关才逐级降档。Active 优先展示完整内容，Quiet 用短摘要，Minimal 仅留主题和来源入口，Evicted 退出工作视图。具体阈值待测。摘录按[短期策略](conscious-excerpt.zh-CN.md)直接释放。
- 真实使用须有已提交的答复引证、决定依据或已验收工作中的明确引用，按使用事件去重。自动注入、读页、模型重述、后台扫描、改写和重启不刷新。新输入明确关联或关注时间到达可触发定向恢复，不伪造使用。无新证据时重复唤起不延长寿命。
- 降档前重验最新使用事件和 Work 修订。受保护的 Open 最低为 Minimal，始终保留可查的剩余义务和关注入口。展示遇到更正先屏蔽旧值，修复后才重新进入。重建时沿用原事件时间，无法确定时保留待核和保护，禁止推断已完成。

## 请求预算与恢复

先保留本次必要约束、剩余条件和未决操作身份。可用空间按段给目标和上限，空闲份额可出借，下次装配可收回。段内优先当前相关、临近到期、近期使用，再按稳定身份排序。超预算先舍非必要摘录，再缩非相关摘要，最后将非当前事项折为可见未展示数和分页入口。必要证据装不下按 Context 分页或停放。单次省略不修改活跃度。

装配逐条核验来源、权限和修订，记录实际带入的版本。核验失败标明缺口并按[健康合同](../contracts/diagnostics.zh-CN.md)限制强裁。丢失全部派生内容后先读 Work 和 Log，再按版本补建。[软重置](soft-reset.zh-CN.md)只重组窗口，不能重置衰减时钟或抹去待办。

**验收。** 反复注入同一背景而无真实使用，验证它淡出。重放一次带引证的答复，使用只记一次。关停维护并清空派生段，重新启动仍能列出下月复议和禁止迁移的依据。
