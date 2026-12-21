# World · 长期事实和纠正

[架构](../README.md) · [English](world.en.md) · [决策 D08](../decisions/architecture-decisions.zh-CN.md)

World 独占提案、接受决定及事实版本。它能回答“当时系统知道什么”与“今天认为什么在当时有效”。[Log](log.zh-CN.md) 证明陈述出现过。承诺归[事项](consciousness.zh-CN.md)，执行结果归[执行](execution.zh-CN.md)。模型不能凭转述把三者升级为长期事实。

## 身份和时间

```rust
struct FactVersion {
    id: FactId, rev: Revision, key: ScopedKey, value: Assertion,
    valid: Interval, recorded: EventSeq, basis: Vec<SourceRef>, decision: DecisionId,
}
enum Decision {
    Accept(FactVersion),
    Correct { prior: FactRef, replacement: FactVersion },
    Retract { prior: FactRef, reason: Reason },
}
enum Admission { Master(DecisionRef), Policy(PolicyRev, EvidenceSet) }
```

`ScopedKey` 绑定主体、谓词、作用域与是否排他。有效区间左闭右开，可无结束。记录顺序由事务内事件确定。查询先按已提交上界 `as_of` 重建当时可见的决定，再按 `valid_at` 选择适用区间。默认分别为当前已提交快照与查询时刻，不在翻页时漂移。两种时间都不能绕过当前权限和撤回。

例如 Master 在第 40 号事件确认自一月起采用地址 A，在第 90 号事件纠正为自一月起应为 B。询问二月的地址，截至事件 60 返回 A，截至事件 90 返回 B。若三月才搬迁，则以一笔变更关闭 A 在三月以后的适用区间并接受 B，二月仍为 A。

## 提案与准入

[Main](main.zh-CN.md) 的 `world_propose` 接收 `accept / correct / retract / compensate`、来源区间、候选内容和适用时间。变更已有对象还须目标或批次引用与 `expected_rev`。引用待审 `proposal_id` 时只可补新依据或请求复核，不能批准自己。[维护](maintenance.zh-CN.md) 通过同一领域校验入口提交候选。Core 在 [Log](log.zh-CN.md) 区分 Master、环境或计时器输入、模型推断、工具观察和执行方报告。转述者与原作者分别保留，来源角色不由模型填写。

| World 接受的命令 | 前置证据、后继及拒绝 |
|---|---|
| 提交候选 | 结构、引用和权限有效后，符合准入的直接 Applied，否则 Pending 并附缺少的决定。无效引文返回 MissingEvidence，不写事实。模型按[运行时](agent-runtime.zh-CN.md)限额核对原文，禁止自行补证 |
| 审核 Pending | Master 经[管理入口](../contracts/client-api.zh-CN.md)核对精确内容及修订后接受或拒绝。重新核对版本、授权、来源与政策。冲突返回 Conflict，候选须重审。Applied 和 Rejected 只读，修改另建关联提案 |
| Accept | 首次接受分配 ID。变更后的排他键在同一适用区间不得有多个当前值。重采已撤销事实需要新决定 |
| Correct / Retract | 对当前版本追加后继或撤销决定。原件和旧有效区间保留。错误版本返回 Conflict。撤销后无当前断言 |
| 补偿 | 核对整批变更、后继及依赖版本。Master 可补偿无冲突批次。Main 仅凭同会话新的 Master 原文，可补偿本会话自动接受批次。追加反向决定，禁止删历史。冲突交 Master |

工具调用的 strict 批准只允许提交候选。是否接受内容由 World 独立判定。自动准入限[版本化政策](settings.zh-CN.md)明确允许、无冲突且有逐字 Master 依据的普通事实。推断、歧义、观察或执行方报告单独出现时保留待审。外部执行器的任务类别登记及其修改只接受 Master 明示决定，精确绑定类别与执行器。每次[路由](executor.zh-CN.md)复验当前登记。历史快照不得授予派发权，登记不改变审批模式。

每个决定批次在一个 [UnitOfWork](../system/persistence.zh-CN.md) 内提交完整决定内容、来源与决定者、提案处置、当前行、`world.changed` 和回执。单独的待审与拒绝也写提案事件和回执。丢失确认时按原命令键核查。按已提交决定及其顺序离线重建当前表，无需旧模型重新裁定。

## 查询与失效

`world_search` 按 ID 直读或按查询查找，支持上述双时间和游标。返回断言、ID、版本、时效、决定、来源引用、下一页和覆盖缺口。提案只能经明确标注的提案查询查看。若[索引](index.zh-CN.md)不可用，按 ID 或结构化键查询仍有效。不能满足的语义查询返回 Unavailable，不用空列表代表不存在。

查询、回放旧工具结果、采纳建议和实际派发均须核对当前来源可见性。来源撤回立即遮蔽相关正文与派生内容，暂停依赖该依据的使用，包括路由。即使 World 离线也执行此检查。保留受限身份，补合法来源后重新决定。World 故障时仅用可验证版本，不能验证就省略并显示缺口，恢复时核查决定链和当前投影。

**验收。** 在纠正已提交而索引和看板仍显示旧值时重启。直接查询返回新值，旧页不得充当当前值。撤回新依据后不能回退选旧值。补证、重建并重查，历史与当前回答须分别符合各自时间及权限。
