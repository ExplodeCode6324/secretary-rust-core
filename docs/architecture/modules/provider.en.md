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

1. Resolve unique slot by role, owner ID, step and generation. Check earlier uncertainties and saved replies. Pin native window, independent input and output ceilings, reasoning accounting, units, tool and system role support, remote truncation, lookup and cancellation capabilities. Never depend on undeclared capabilities. Require now < valid_until both at assembly and at send intent commit. Expired or unknown validity blocks dependent new sends. After refresh recheck layout, budget and wire body. Replan invalidated requests under the slot rules without extending the Call deadline or resending uncertain attempts.
2. [Context](context.en.md) supplies interactive state and rules. [Maintenance](maintenance.en.md) supplies frozen segments and coverage. Encode the full body and inspect that body to recover instructions, trusted dynamic block, tool names and schemas, roles, ranges and pairs. Compare with the plan. Never put context_status only in invisible metadata. Maintenance inherits neither Main's window nor its tools.
3. Apply the Context formula to the complete body. Record estimator, reserves, length and digest. Save immutable request body with nonsecret protocol basis. Exclude dynamic authorization headers and secrets. Send that body without further templating or tool insertion. Different body in the same slot conflicts.
4. Before committing send intent check grants, withdrawals, versions, budget and tool availability. After commit issue a single-use move-only SendPermit bound to attempt, target and body digest. Never reconstruct permits on restart, retry invisibly in the SDK or redirect to an unbound target.

### WP05 protocol validation and WP06 first trial

For each protocol version the adapter declares the trusted channel, actual position, precedence, role order, tool serialization and truncation behavior. Verify [Context partitions](context.en.md) with the real encoder for the first supported configuration. For example, a protocol supporting an instruction role after history may carry the trusted block there before current input. If only hidden metadata, arbitrary user text, fabricated results or a dynamic header are available, report Unsupported and withhold the send.

Use encode and inspect to verify visible order and boundaries for every request. Reread roles, tool definitions, history, the current trusted block and intact call groups from the actual body. Check provenance, current access and group order with WireSpan. Withhold permits on mismatch of position, precedence, source or pairing. The adapter cannot normalize away differences by reordering or stripping content for comparison, or inject dynamic wrappers.

In the first trial compare the protocol-visible sequences of two actual sends with fixed history through the end of stable history. Record common prefix length, unit, first difference and reason. Account for transport headers and invisible envelopes separately. Whole request digests may differ. Leave unobservable server tokenization, internal templates or hits unknown. Reuse inspection records. Report native cache metrics and request-to-first-byte time per [measurement](../contracts/measurement.en.md) without a separate cache state machine.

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

Stream text only as labeled draft previews. If unapproved content must remain invisible, buffer from the first frame without waiting for keywords. Separate transport completion from output validity. Distinguish normal stop, tool call, length limit, refusal, cancellation, error and unknown with native values. Never execute fragments. Use bounded [runtime](agent-runtime.en.md) repair for complete malformed responses. Confirmed cancellation ends waiting without proving absence of charges.

## Usage and acceptance

Declare deltas, cumulative snapshots or terminal values per field. Deduplicate deltas by frame identity, replace cumulative values by newer versions and interpret authoritative final frames per protocol. Mark conflicts for ambiguous identities or merge rules. Absent then 0 cache reads gives known 0. Mutually exclusive final values of 0 and 512 preserve conflict and frames. Late statistics update evidence revisions only, without resend or outcome change. See [measurement](../contracts/measurement.en.md).

Inject power loss before intent commit, after commit without response and after response save before tools. Observe no send, verification first and saved reply reuse respectively. Move trusted status to hidden fields or remove a tool definition. Require rejection before issuing a permit and successful continuation with a supported adapter.

**Two limits.** At the attempt cap or Call deadline stop new attempts. Close on that basis only with proof of no send or no acceptance. For expiry with zero sends follow the renewal rules below. Exhausting role or maintenance allowance blocks new Sending only. Keep still-valid unsent slots and saved responses. The [role owner](agent-runtime.en.md) or [maintenance](maintenance.en.md) persists the wait. Call records the grant and balance snapshot without increasing allowance. Pin the absolute deadline at first Prepared per [Settings](settings.en.md). Retries, ordinary recovery and replanning inherit consumption and the original deadline bound. An unverified Sending timeout enters Uncertain. Verification and late evidence remain possible past the send deadline.

**Parking and replanning.** Parking retains Prepared without permission to send. On resumption use the original slot if checkpoint, settings, grants, budget and tools still match. Changes prevent sending the old body. Inspect all predecessors before replanning or ending. Reconcile Sending and Uncertain first. Interpret Saved under its original version only, without a replacement request for that same step. Closed permits [replanning](main.en.md) only under the prior disposition. Atomically close stale Prepared and publish the successor binding. A racing send and replan cannot both succeed.

### Continuation after expiry without any send

1. At restart or attempted send, if the deadline has arrived and the entire step lineage through current Prepared has no committed send intent, Call closes the slot as ExpiredUnsent and records the wait reason. Verify attempts and owner debits across all generations. Missing evidence cannot establish zero. The old slot remains closed. Ordinary resume, replan, retry and allowance grants cannot refresh the deadline.
2. Only Master can request [call.renew](../contracts/client-api.en.md) with the old slot, expected owner revision and justification. The role or job owner verifies continuing intent, unique predecessor with no successor, valid grants and allowance, and an unfinished step. Reassemble from current lawful residency or the frozen maintenance segment. Keep the wait and report any unmet condition.
3. Recheck evidence, configuration, grants and request atomically. The owner retains Input, Turn or job, step ordinal, successful tool receipts and cumulative charges. Advance only the step generation. Call commits one successor per predecessor with a new logical Prepared call, checkpoint or maintenance evidence, predecessor link and receipt of Master's decision. Compute the new deadline from fresh preparation time plus valid call_timeout_ms. Never increase attempt limits. Clear only the old expiry dependency. Normal guards still govern sending. Allow one winner. Recover by original command receipt and reject duplicates under other keys.
4. Reuse Saved only. Verify Sending and Uncertain by original attempt. Any prior intent on this step excludes this path even after proven nonacceptance, abandonment of unknown results or a generation with no send. Follow existing retry, verification or terminal rules without resetting history.
