# Notification · Reporting to Master

[Architecture](../README.en.md) · [中文](notification.zh-CN.md) · [D15](../decisions/architecture-decisions.en.md)

Ordinary [Main](main.en.md) replies enter MainLog. Proactive master_notify uses Notification.queue to commit a local inbox entry and visible event. Both reference published content without implicit external push or grants to other material. [Execution](execution.en.md) requests Main to commit Feedback atomically. Required notices publish automatically as specified below. Main reports other results separately.

Keep streamed drafts and unaccepted commitments out of notifications. Confirm commitments only against a committed [Work](conscious-work.en.md) acceptance receipt, scope and current visibility. The receipt grants no notice rights. Verify confirmation display, proactive publication and Master read separately.

```rust
struct Notice { id: NoticeId, origin: Ref, purpose: Ref, occurrence: Ref, body: ObjectRef, related: Vec<VersionRef> }
enum Receipt { ChannelAccepted(ChannelId, Proof), Presented(ClientId), Read(PrincipalId) }
```

| Command or evidence | Sole write and subsequent lookup |
|---|---|
| queue | Validate role, versions and references. Commit ID, original, event and command receipt together. No durable publication before commit. Retry by original ID |
| acknowledge · Presented | Authorized client reports actual presentation. Deduplicate per notice and client. Cache sync is insufficient. Return original time on repeats |
| acknowledge · Read | Only a read action under Master's identity sets the first read time. Another client may read first without implying local display |
| ChannelAccepted | If external push is enabled later, register only on the matching [Action](action.en.md) channel receipt. Retain uncertainty on loss and never resend automatically from local publication |

Page by ID or unread filter. Return origin, protected content, publication and individual receipts. Recheck withdrawals and access before display. A superseded notice links to its replacement without overwriting evidence. For a reporting obligation use local publication or specific channel proof as agreed. [Work](consciousness.en.md) evaluates fulfillment. Execution success alone cannot prove reporting.

**Acceptance.** Disconnect after commit and resume at the [transaction watermark](../contracts/client-api.en.md). Show one message. Duplicate presentation from two clients yields two presentations and zero reads. Restart after Master's read and verify the original read time. Old cursors cannot retrieve withdrawn content.

## Deduplicating local publication

No Task is required. For `master_notify(message, basis)`, Main follows `basis` to the authorized original and [authorization list](main.en.md). Core maps its `(authorization_id, delivery_id, occurrence_id)` to `(origin, purpose, occurrence)` respectively. Accept local reminder items only. Never borrow an occurrence for external delivery or another purpose.

- A single unstructured reminder grant fixes one local purpose and first occurrence for the whole original. Multiple purposes require independently authorized [Work](conscious-work.en.md) reporting criteria or items decided by Master. Evidence must then reference the specific criterion or item. After an addition, original evidence still selects the first occurrence. Only additional evidence selects its successor. Deny unauthorized evidence and pause for clarification if resolution is ambiguous.
- In the queue transaction recheck and insert uniquely by tuple. In strict, consume approval atomically on first write. On races, restart, new keys or turns check prior publication first. Return the authorized receipt for identical body or Conflict for rewording. Neither consumes another approval or changes read status. Correction, withdrawal or restatement cannot reuse a published or spent occurrence.

For [execution feedback](main.en.md), the unique Feedback key determines identity. The system generates a local event directly from the registered question or result, without invoking a model tool or authorizing external delivery. Later Main reports concerning that feedback cite the original notice. Do not push it again via master_notify. Replayed withdrawn or obsolete notices return only permitted status.
