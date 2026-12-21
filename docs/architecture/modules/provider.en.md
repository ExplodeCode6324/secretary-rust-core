# Provider and Call · Lifetime of one request

[Architecture](../README.en.md) · [中文](provider.zh-CN.md) · [D06, D13](../decisions/architecture-decisions.en.md)

Call owns logical invocations inside Core. Provider Adapter maps protocols and cannot grant access, execute business tools, retry or substitute requests. All native calls including maintenance enter here. External agent internals supply observable data only.

```rust
trait Provider {
    fn limits(&self, model: ModelRef) -> Result<ModelLimits, Unsupported>;
    fn encode(&self, plan: RequestPlan) -> Result<WireRequest, EncodeError>;
    fn inspect(&self, body: &WireRequest) -> Result<VisibleInput, EncodeError>;
    fn send(&self, permit: SendPermit, body: WireRequest) -> FrameStream;
    fn lookup(&self, attempt: AttemptRef) -> LookupResult;
}
enum Call { Prepared(RequestRef), Sending(AttemptId), Saved(ResponseId),
            Uncertain(AttemptId), Closed(Disposition) }
```

## Send boundary

1. Resolve unique slot by role, owner ID, step and generation. Check earlier uncertainties and saved replies. Pin native window, independent input and output ceilings, reasoning accounting, units, tool and system role support, remote truncation, lookup and cancellation capabilities. Never depend on undeclared capabilities.
2. [Context](context.en.md) supplies interactive state and rules. [Maintenance](maintenance.en.md) supplies frozen segments and coverage. Encode the full body and inspect that body to recover instructions, trusted dynamic block, tool names and schemas, roles, ranges and pairs. Compare with the plan. Never put context_status only in invisible metadata. Maintenance inherits neither Main's window nor its tools.
3. Apply the Context formula to the complete body. Record estimator, reserves, length and digest. Save immutable request body with nonsecret protocol basis. Exclude dynamic authorization headers and secrets. Send that body without further templating or tool insertion. Different body in the same slot conflicts.
4. Before committing send intent check grants, withdrawals, versions, budget and tool availability. After commit issue a single-use move-only SendPermit bound to attempt, target and body digest. Never reconstruct permits on restart, retry invisibly in the SDK or redirect to an unbound target.

**Response boundary.** Retain raw frames including any hidden reasoning as restricted protocol evidence with access separate from ordinary original reads. Only authorized protocol processing can read them. Never expose raw frames or hidden reasoning via previews, Log tools, exports, answers or runtime logs. Separate visible output, tool calls and internal content by protocol. Withhold ambiguous portions. Ordinary runtime logs carry redacted state and metrics only. [fixture](../contracts/fixture.en.md) can project permitted model outputs within scope, mark completeness and distinguish tool intent from published answers.

## Transitions and recovery

| Edge | Evidence and next action |
|---|---|
| New slot → Prepared | Commit verified body, instruction and policy revisions, budget proof and checkpoint or maintenance segment together. Resolve ambiguous commits by receipt |
| Prepared → Closed | Close on expiry, exhausted attempts or invalid plan only with proof of non-send or nonacceptance. New sends require now < deadline. Timeout cannot prove nonacceptance of a sent attempt |
| Prepared → Sending | Check time and attempt bounds. Record unique attempt_id, cumulative count, remaining allowance, time and request ID if available. No send before commit |
| Sending → Saved | First commit complete successful response, stop reason and request association. Saved is terminal. Reuse saved success and check tool completeness separately |
| Sending → Prepared / Closed | Only transient proven nonacceptance allows bounded backoff to Prepared under pinned limits. Close for authentication failure, definite rejection or exhausted per-call retries. Rebudget capacity rejection before any successor |
| Sending → Uncertain | Interrupted stream, missing terminal frame, post-send crash, unconfirmed cancellation or unresolved Sending on restart. Inspect the same attempt or await evidence. Offer manual disposition if lookup is unsupported |
| Uncertain → Saved / Prepared / Closed | Save matching complete response. Apply retry rules only on proven nonacceptance. Master can abandon explicitly, retaining unknown cost and outcome. Late responses then supply evidence only. Fresh authorization for new calls never clears associated Action uncertainty |

Streamed text is preview only. Separate complete transport from usable business output. Normalize end, tool call, length limit, refusal, cancellation, error and unknown while preserving raw stop reason. Never run truncated fragments. Correct complete malformed output within [native loop](agent-runtime.en.md) bounds. Confirmed cancellation ends waiting without proving zero cost.

## Usage and acceptance

Declare deltas, cumulative snapshots or terminal values per field. Deduplicate deltas by frame identity, replace cumulative values by newer versions and interpret authoritative final frames per protocol. Mark conflicts for ambiguous identities or merge rules. Absent then 0 cache reads gives known 0. Mutually exclusive final values of 0 and 512 preserve conflict and frames. Late statistics update evidence revisions only, without resend or outcome change. See [measurement](../contracts/measurement.en.md).

Inject power loss before intent commit, after commit without response and after response save before tools. Observe no send, verification first and saved reply reuse respectively. Move trusted status to hidden fields or remove a tool definition. Require rejection before issuing a permit and successful continuation with a supported adapter.

**Two limits.** Exhausting the retry count or deadline of one logical call closes it under its failure rule. Exhaustion of turn, native execution or maintenance send allowance only blocks new Sending. Keep unsent slots and saved replies and let the [role owner](agent-runtime.en.md) or [maintenance](maintenance.en.md) record the wait. Call records only the grant and balance snapshot. It cannot replenish. Pin the absolute deadline at first Prepared under [Settings](settings.en.md). Carry attempts and remaining time limits across retries, recovery and successor generations of the same step. Timed-out Sending without proof becomes Uncertain. The deadline for new sends never prevents verification or receipt of late evidence for the original attempt.

**Parking and replanning.** Parking retains Prepared without permission to send. On resumption use the original slot if checkpoint, settings, grants, budget and tools still match. Changes prevent sending the old body. Inspect all predecessors before replanning or ending. Reconcile Sending and Uncertain first. Interpret Saved under its original version only, without a replacement request for that same step. Closed permits [replanning](main.en.md) only under the prior disposition. Atomically close stale Prepared and publish the successor binding. A racing send and replan cannot both succeed.
