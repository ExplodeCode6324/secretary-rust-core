# Summary · 近期背景与增量整理

[工作记忆](consciousness.zh-CN.md) · [English](conscious-summary.en.md) · [D07](../decisions/architecture-decisions.zh-CN.md)

“讨论了迁移的两种路线，尚未决定”值得保留，但不能生成已接受的工作或事实。摘要保留主题、范围、不同观点与原文入口，区分猜想、讨论结论和未决问题。发现遗漏的承诺或有效事实时，交[对齐](alignment.zh-CN.md)向 [Work](conscious-work.zh-CN.md) 或 [World](world.zh-CN.md) 提议。

## 单个摘要版本

```mermaid
stateDiagram-v2
    [*] --> Candidate: saved response
    Candidate --> Published: validated swap
    Candidate --> Omitted: verified no retention
    Candidate --> Discarded: rejected or stale
    Published --> Invalid: source changed
    Published --> Retired: replaced or evicted
    Invalid --> Retired: repaired or withdrawn
```

- [Maintenance](maintenance.zh-CN.md) 在对话批次结束、临近退出或空闲时按新增来源及失效范围选段。优先在原文退出前安排，未完成时记下待补范围，允许 [Context](context.zh-CN.md) 先安全退出。只传当前段、同主题必要前文和可核引用。没有值得保留的内容可以仅提交该段的处理结论。
- Candidate 由已存响应确定。Summary 校验主题边界、引证、来源权限、有效修订和大小后发布，与段回执同笔切换指针。合并同主题旧版时沿引用追到原始区间，保留分歧与缺口。换版成功才退休前版。格式错误交维护限次纠错，冲突只重算受影响段，失败时仍可使用有效旧版。
- 撤回、更正或关联修订不符立即禁止使用受影响版本，即使失效事件尚在队列。修复产生新候选，终态版本不复活。重启查发布指针、原件及段回执，缺失时从 [Log](log.zh-CN.md) 重建，不能凭重新概括恢复已退出的约束。

**强裁段回执。** Published 记录本次实际处理范围、来源修订、实发映射和摘要版本。若逐段核查明确无需保留背景，提交 Omitted 及逐段依据，不制造空摘要。两种结果都需通过相同的原件、权限、范围和缺口检查，才可由 [Context](context.zh-CN.md) 同笔解除相应待整理区间。未指明范围的空结果、旧版合并、Restore 背景和 Discarded 均不算。原文缺页始终按实发载荷独立判断。

**验收。** 合并期间收到“迁移暂停”的新指示。旧候选不得覆盖新修订。另一主题可独立发布。修复后仍可区分当初讨论、后到指示和实际任务进度。
