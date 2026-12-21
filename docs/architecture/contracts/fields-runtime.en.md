# WP05–WP06 · Model requests, allowances and tools

[Types and transactions](fields-store.en.md) · [中文](fields-runtime.zh-CN.md) · [Main](fields-main.en.md) · [Acceptance](../acceptance/index.en.md)

## WP05 · From model capability to actual request

[Provider](../modules/provider.en.md) interprets model protocols. Call retains frozen requests, attempts, full responses and original frame evidence. References in payloads, tool definitions and checkpoints obey [Log](../modules/log.en.md) withdrawal rules. Exclude secrets and dynamic authentication headers.

| Object | Logical fields | Write constraints |
|---|---|---|
| ModelLimits | provider ID, model Text, observed_version Text?, adapter_rev Pos, unit Enum, shared_window Limit, input_cap Limit, output_cap Limit, reasoning Enum, capabilities [Capability], valid_until Utc | Limit distinguishes Known(Pos), inapplicable and unknown. Unknown cannot mean unbounded. Per capability record name, supported, absent or unknown, evidence and constraints for system roles, tools, truncation, lookup and cancellation |
| BudgetEvidence | limits Ref, policy Ref, method Text, method_rev Pos, estimate N, reserves (O,R,G,S) N, usable Signed, body_digest Digest, length N | Use one budget unit and byte length. Apply independent input caps and remaining shared capacity per [budget rules](../modules/context.en.md). Record negative signed residuals and reject without wraparound. No send permit for unknown critical limits without validated conservative bounds |
| CallSlot | role Enum, owner ID, ordinal N, generation N | Unique tuple per owner step version. Reassembly creates a new generation and retains the old one for audit. A slot accepts only its original payload and binding |
| Request | request_id ID, slot CallSlot, endpoint Ref, settings Ref, instructions Ref, tools ObjectRef, context Ref, budget Ref, wire ObjectRef, inspection ObjectRef | context references an interactive checkpoint or a separate maintenance segment. Preserve target, role, system instruction position, actual tool set, protocol pairs and inspection evidence. Measured digest must match wire |
| Call | slot CallSlot, request Ref, state Enum, attempt_count N, max_attempts Pos, prepared_at Utc, deadline Utc, current_attempt ID?, response ID?, disposition Ref? | First generation starts Prepared at 0 attempts with deadline equal to prepared_at plus call_timeout_ms. Maximum attempts include initial send plus retry_limit. Replans of the same step inherit usage and original upper bounds without extension. Sending and Uncertain require a current attempt. Only Saved carries a complete response and only Closed has a terminal disposition. Preserve attempt history |
| Attempt | attempt_id ID, slot CallSlot, number Pos, target Ref, digest Digest, committed_at Utc, grant Ref, remote_id Text?, evidence [Ref] | Unique number within slot. A late remote identity is allowed. Missing identity cannot prove nonacceptance. The permit moves once in memory after commit and cannot be reconstructed |
| Response | response_id ID, attempt_id ID, original ObjectRef, stop Enum, native_stop Text?, output ObjectRef, validation Enum | At most one per successful slot. original holds restricted frames and output excludes protocol-delimited hidden reasoning. Persist complete success before interpreting output. Truncation or invalid tool protocol must never drive partial calls. Keep late conflicts as evidence |
| Usage | attempt_id ID, metric Enum, unit Enum, merge Enum, frames [Ref], value N?, status Enum | Query by attempt, metric, unit and revision. Only Known carries a number, including 0. Preserve evidence for Unknown and Conflict. Deduplicate deltas by frame key, use newer cumulative snapshots and verify final values per protocol |

## WP06 · Recoverable native loop

| Object | Logical fields | Write constraints |
|---|---|---|
| Allowance | grant_id ID, owner ID, predecessor ID?, policy_rev Pos, limit Pos, used N, progress_at_grant Ref, issued_at Utc, expires_at Utc? | Initial grant has no predecessor. With automatic renewal, expires_at equals first issued_at plus auto_renew.renewal_window_ms. Automatic successors inherit that absolute bound. Same owner and one successor at most per predecessor. used starts at 0 and cannot exceed the limit. Unique debit per grant_id and attempt_id. No second debit under another grant |
| ToolGroup | group_id ID, owner ID, slot CallSlot, response_id ID, ordered_calls [ToolKey], results [Ref] | Saved response fixes order. Reuse confirmed results and never skip gaps. Only a closed group may carry results to the next request. No cross-owner assembly |
| ToolKey | response_id ID, ordinal N, tool_call_id Text | ordinal is position within the response, distinct from step ordinal. Reject ambiguous protocol identity as a group. Bind command key stably to this tuple |
| ToolResult | key ToolKey, action_id ID, outcome Enum, receipt Ref, payload ObjectRef, next Cursor?, unread [SourceSpan] | At most one final paired result per key. Record refusal reasons. Outstanding effects retain waits without fabricating retryable failure. A further page uses a new call key |
| LocalAction | action_id ID, key ToolKey, actor Ref, args_digest Digest, basis [SourceSpan], notice_selector Ref?, target Ref, gate Ref, approval Ref?, state Enum, evidence [Ref] | Local commands and pure reads only. Map [NoticeBasis](fields-main.en.md) sources and selector to basis and notice_selector for reminders. Digest both with arguments. Reject the selector for other operations. Unique per key. Pure reads have no approval and retain per-page access and result evidence. Consume required approval atomically with domain receipt for writes. Never commit external effects locally |
| ReadAttempt | action_id ID, number Pos, page Ref, target Ref, gate Ref, deadline Utc, max_attempts Pos, state Enum, evidence [Ref] | Outside-transaction reads are unique by operation and number. page pins filters and interval or cursor. target includes resource version or device session generation. Freeze deadline and cap on first attempt. One active attempt at most per operation. Record active, inconclusive, settled or canceled with evidence |
| Approval | approval_id ID, subject Ref, display_digest Digest, gate Ref, expires_at Utc, state Enum, decision Ref?, consumed_by ID? | Bind exact operation or proposed commitment. Pending has no decision. Granted or Denied requires a Master decision. Consumed requires the unique attempt and original decision. Retain invalidation reason |

## Interfaces and fault checks

| Call | Success and commit boundary | First response to failure |
|---|---|---|
| limits(model), encode(plan), inspect(wire) | Match limits, frozen bytes and visible input. prepare(slot, request) persists checkpoint, budget and Prepared together | Unsupported capability, Capacity overflow or stop on inspection mismatch |
| begin_send(slot, expected_rev) → send(permit, wire) | Revalidate authority, budget, deadline and remaining attempts. Debit and enter Sending atomically, then send. Preview only authorized visible output | Retain unsent request on allowance exhaustion. Verify interrupted attempt without SDK retries |
| save(attempt, response), lookup(attempt) | Commit complete response and Saved together. Lookup returns evidence, proven nonacceptance or unknown | Retain Uncertain without proof. Reuse saved responses on reopen. Retry limits still apply after proven nonacceptance |
| advance(step, role), commit_local(action, command) | Return next step, wait, output or stop reason. Validate tools under [Runtime](../modules/agent-runtime.en.md) and [Action](../modules/action.en.md), then commit results and progress | Reconstruct missing protocol result from the original domain receipt without executing again |
| begin_read(action, page), finish_read(action, number, observation) | Register ReadAttempt before bounded I/O. Settle against current number and grants and pair ToolResult | Check stored receipt first. Retry within limits only for still-eligible pure reads without results. Stale replies cannot replace results |

T02, T05, T06 and T12 check actual payload digest, attempt debits, response persistence before use, tool order and missing counts. Distinguish planning, send intent and actual transmission.
