# Notification · 向 Master 汇报

[架构](../README.md) · [English](notification.en.md) · [D15](../decisions/architecture-decisions.zh-CN.md)

[Main](main.zh-CN.md) 的正常答复写 MainLog。主动提醒使用 master_notify，由 Notification.queue 写本地收件箱和可见事件。两者引用已发布内容，不隐式执行外部推送，也不授予访问其他资料的权限。执行回报由 [Execution](execution.zh-CN.md) 同笔请求 Main 提交 Feedback。必达反馈按下文自动发布，其余结果由 Main 另行汇报。

流式草稿和未接受的承诺不得进入通知。确认承诺须核 [Work](conscious-work.zh-CN.md) 的已提交接受回执、适用范围和当前可见性。该回执不授予通知权限。展示确认、主动发布、Master 已读分别核证。

```rust
struct Notice { id: NoticeId, origin: Ref, purpose: Ref, occurrence: Ref, body: ObjectRef, related: Vec<VersionRef> }
enum Receipt { ChannelAccepted(ChannelId, Proof), Presented(ClientId), Read(PrincipalId) }
```

| 命令或证据 | 唯一写入及后续查询 |
|---|---|
| queue | 校验角色、版本及消息引用。通知 ID、原件、事件、命令回执同笔。无持久提交则无可靠发布。重试取原 ID |
| acknowledge · Presented | 由获权客户端显式上报已展示，按通知与客户端去重。同步到缓存不算展示。重复回执返回原时间 |
| acknowledge · Read | 仅凭 Master 身份的已读操作，保留首次时间。允许另一客户端先读，不能据此补造本机展示 |
| ChannelAccepted | 若将来启用外部推送，仅凭相关 [Action](action.zh-CN.md) 的渠道回执登记。缺失保留未知，禁止依据本地发布自动重发 |

按 ID 或未读过滤分页，返回来源、受限正文、发布和各类回执。每次显示重验撤回与引用权限。旧通知可标注被替代并链接新版本，不覆盖原证据。若承诺要求“汇报”，按接受条件选择本地发布或指定渠道证明，交 [Work](consciousness.zh-CN.md) 决定是否履约。不得将执行成功推导为已汇报。

**验收。** 提交后断线，客户端按[事务水位](../contracts/client-api.zh-CN.md)恢复，一条消息只能出现一次。两个客户端各重复上报展示，预期两条展示记录和零次已读。Master 阅读后重启，已读时间不改变。撤回来源后，旧游标不能再取正文。

## 本地发布的业务去重

无需 Task。对 `master_notify(message, basis)`，Main 从 `basis` 回溯有权原件和[授权清单](main.zh-CN.md)。Core 将其中的 `(authorization_id, delivery_id, occurrence_id)` 依次映射到 `(origin, purpose, occurrence)`。只认本地提醒分项，不能挪用外发或其他目的的机会。

- 单条无结构的提醒授权按整条原件固定一个本地目的和首次机会。多个目的只认已独立授权的 [Work](conscious-work.zh-CN.md) 汇报条件或 Master 裁定分项。此时依据须引用对应条件或分项。若有追加，原依据仍指首次，追加依据才指后继。依据无权则拒绝，不能唯一解析则暂停澄清。
- queue 在事务内重验并按三元组唯一插入。首次写入遵守 strict 审批并同笔消费。并发、重启、换键或换轮均先查已有发布。正文一致返回获权原回执，改文案返回 Conflict，均不消耗第二次批准或改变已读状态。已有发布或已用机会不得因更正、撤回或重述重复使用。

对[执行反馈](main.zh-CN.md)，身份由 Feedback 唯一键确定。系统据已登记的问题或成果直接生成本地事件，不调用模型工具，不能外发。Main 后续关联同一反馈的汇报引用原通知，禁止以 master_notify 再推一次。已撤回或过时的通知重放只返回允许披露的状态。
