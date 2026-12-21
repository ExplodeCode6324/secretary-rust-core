# Notification · Reporting to Master

[Architecture](../README.en.md) · [中文](notification.zh-CN.md) · [D15](../decisions/architecture-decisions.en.md)

Ordinary [Main](main.en.md) replies enter MainLog. Proactive master_notify uses Notification.queue to commit a local inbox entry and visible event. Both reference published content without implicit external push or grants to other material. [Execution](execution.en.md) submits Feedback before Main decides when to report to the user.

```rust
struct Notice { id: NoticeId, origin: SourceId, body: ObjectRef, related: Vec<VersionRef> }
enum Receipt { ChannelAccepted(ChannelId, Proof), Presented(ClientId), Read(PrincipalId) }
```

| Command or evidence | Sole write and subsequent lookup |
|---|---|
| queue | Validate role, versions and references. Commit ID, original, event and command receipt together. No durable publication before commit. Retry by original ID |
| acknowledge · Presented | Authorized client reports actual presentation. Deduplicate per notice and client. Cache sync is insufficient. Return original time on repeats |
| acknowledge · Read | Only a read action under Master's identity sets the first read time. Another client may read first without implying local display |
| ChannelAccepted | If external push is enabled later, register only on the matching [Action](action.en.md) channel receipt. Retain uncertainty on loss and never resend automatically from local publication |

Page by ID or unread filter. Return origin, protected content, publication and individual receipts. Recheck withdrawals and access before display. A superseded notice links to its replacement without overwriting evidence. For a reporting obligation use local publication or specific channel proof as agreed. [Items](consciousness.en.md) evaluates fulfillment. Execution success alone cannot prove reporting.

**Acceptance.** Disconnect after commit and resume at the [transaction watermark](../contracts/client-api.en.md). Show one message. Duplicate presentation from two clients yields two presentations and zero reads. Restart after Master's read and verify the original read time. Old cursors cannot retrieve withdrawn content.
