# Notification · 向 Master 汇报

[架构](../README.md) · [English](notification.en.md) · [D15](../decisions/architecture-decisions.zh-CN.md)

[Main](main.zh-CN.md) 的正常答复写 MainLog。主动提醒使用 master_notify，由 Notification.queue 写本地收件箱和可见事件。两者引用已发布内容，不隐式执行外部推送，也不授予访问其他资料的权限。执行回报由 [Execution](execution.zh-CN.md) 同笔请求 Main 提交 Feedback。必达反馈按下文自动发布，其余结果由 Main 另行汇报。

```rust
struct Notice { id: NoticeId, origin: SourceId, body: ObjectRef, related: Vec<VersionRef> }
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

即使未启用 Task，Main 也可经 master_notify 向本地收件箱发布。由 Core 从同一授权来源、约定目的和明确授权的次数确定唯一发布身份。改写文案、改调用 ID 或换轮不能自动增加次数。相同授权的同一通知返回原证据，已发布后正文不一致则 Conflict。无法确定是否重复时先澄清。Master 明确再次授权才可另发。两个并发请求在 queue 事务内竞争同一身份，重启查原发布回执。

对[执行反馈](main.zh-CN.md)，身份由 Feedback 唯一键确定。系统据已登记的问题或成果直接生成本地事件，不调用模型工具，不能外发。Main 后续关联同一反馈的汇报引用原通知，禁止以 master_notify 再推一次。已撤回或过时的通知重放只返回允许披露的状态。
