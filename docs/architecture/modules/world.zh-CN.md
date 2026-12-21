# World · 实体、关系与长期事实

[架构](../README.md) · [English](world.en.md) · [决策 D08](../decisions/architecture-decisions.zh-CN.md)

World 独占提案、接受决定及事实版本。它能回答“当时系统知道什么”与“今天认为什么在当时有效”。[Log](log.zh-CN.md) 证明陈述出现过。承诺归[事项](conscious-work.zh-CN.md)，执行结果归[执行](execution.zh-CN.md)。模型不能凭转述把三者升级为长期事实。

## 登记的对象与关系

World 给每个实体分配稳定身份。名称、外号、联系地址、所属关系及当前能力声明都作为有来源和有效期的断言。关系两端引用实体身份。支持沿关系分步查询，共用同一快照，逐跳重验可见性。

| 登记内容 | 可回答的问题 | 操作前还需核实 |
|---|---|---|
| 人、组织、地点、项目 | 称谓属于谁、与哪个单位及项目有关、工作地点在哪里 | 同名对象、调岗或迁址、是否仍是目标联系人 |
| 可用资产、注册设备、其上的 Agent 实例 | 所有者、使用方、所在设备、登记的用途与能力 | 实际占用、设备身份、可达性及[当前能力](executor.zh-CN.md) |
| 自持或代 Master 持有的账户、密钥及验证方式 | 区分所有人、保管者、获准操作者、登录设备及所需验证步骤 | 使用授权、当前登录主体、凭据有效性及人工验证是否完成 |

密钥按受限引用登记，允许查询存在性、用途、保管关系与失效情况。密钥材料、验证码、会话令牌由受信凭据设施或设备掌管，禁止经 World 工具、模型上下文、工作记忆、任务材料、日志或诊断转发。需要人工验证时由 [Execution](execution.zh-CN.md) 等待，Master 在受信设备完成，执行器仅核实结果。引用丢失、失效或离线还原后无法验证时，停用依赖该凭据的操作，重新绑定并验证后再评估。

**无头启动。** 部署时选定凭据后端和无人值守边界。首次无交互冷启动及还原后，逐个核验必要引用可解析、设施可用且已解锁。失败时仅暂停依赖的调用和外发，获权本地历史与诊断仍可读。仅报告可披露的故障原因和恢复入口。后端恢复后重验引用、当前权限、登录主体及目标再决定能否继续。未知外效仍走原 [Action](action.zh-CN.md) 核查，禁止因解锁自动重发。无需全局解锁状态。

## World 如何改变一项登记

```mermaid
stateDiagram-v2
    [*] --> Pending: review required
    [*] --> Applied: automatic admission
    Pending --> Rejected: denied
    Pending --> Applied: verified decision
    Rejected --> [*]
    Applied --> [*]
```

图中状态属于一次提案。World 经下文的准入规则应用登记、变更和停用。新建实体可与关联断言同批提交。改名保留身份，改绑账号须明确旧关联和新依据。实体停用由 Master 确认，当前查询排除该实体和依赖它的路线，历史仍可按权限复查。恢复使用须新决定和关系复核。禁止因同名合并身份、复用已停用的 ID 指代别人或把旧任务改挂到新身份。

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

**验收。** 在纠正已提交而索引和工作记忆仍显示旧值时重启。直接查询返回新值，旧页不得充当当前值。撤回新依据后不能回退选旧值。补证、重建并重查，历史与当前回答须分别符合各自时间及权限。

## 沿实体找到执行路径 · 给“陈院士”发微信

以下为架构推演。假设 Master 已提供消息正文。

1. Main 以 `world_search` 查“陈院士”，沿外号、人物、收件微信账户查到唯一有效的渠道目标。若存在多个匹配、未读完分页或缺少足以区分身份的依据，先补查或向 Master 澄清。搜索排序和当前窗口标题均不证明身份。
2. 独立查获准的发件账户、可操作它的注册设备、设备上的 Secretary 触手 Agent 和其他已登记实例。用 `task_query` 在该设备上[核对实时清单与能力](executor.zh-CN.md)。触手能报告设备状态但没有 Computer Use 时，列出同设备其他实例的探测结果和缺口。
3. 若另一实例具备 Computer Use、可在正确账户中识别会话并取得所需回执，按现行选择顺序核对该实例是否可委托。需新的路由决定则先等 Master。无合格路线时说明缺口。只有[任务](task.zh-CN.md)接受明确委托后才可安排执行，Main 自身不操控微信。
4. 按[范围](scope.zh-CN.md)和[操作](action.zh-CN.md)合同验证目标与凭据，报告中区分已委托、已发送、已送达及已读。若只取得发送证明，仅可确认已发送。任务中发现的新别名交提案审核，不直接改写联系人。
