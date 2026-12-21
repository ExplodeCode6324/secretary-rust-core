# Action · Authorization, effect and verification of one operation

[Architecture](../README.en.md) · [中文](action.zh-CN.md) · [D12](../decisions/architecture-decisions.en.md)

Action is the sole Operation record. Approval owns authorization decisions. Evidence separately establishes authorization, release for delivery, known effects and process termination. [Call](provider.en.md) owns model requests. Business tools and [Executor](executor.en.md) start and control use this module.

```rust
enum Approval { Pending, Granted(Decision), Denied, Invalidated(Reason), Consumed(AttemptId) }
enum Action {
    Planned(Intent), Aborted(Reason), InFlight(Attempt),
    Reconciling(Attempt, Gap), Settled(KnownEffect, EvidenceSet),
}
enum KnownEffect { Applied, NotApplied, Partial(Coverage), NoEffectRequired }
enum Process { NotApplicable, Unknown, Running(Instance), Stopped(Proof) }
```

## Identity and authorization

`plan` binds action_id, principal, invocation identity, canonical argument digest, sources and revisions, target preimage, expected effect, checks and deadline. A model tool key is (response_id, ordinal, tool_call_id). Look up repeated keys and reject changed payloads with Conflict. Track external delegation targets by launch action and target ordinal. Query by action_id for dispatch, authorization, resource references, observed effects and process state.

- default allows operations within granted scope. Only Master enables strict, requiring a specific single-use decision per native model write, delegation, notice, control or first commitment. Authorized pure reads (including each page and demonstrably side-effect-free device probes) neither request nor consume Approval in either mode. Mechanical Core checks and direct Master queries never seek recursive approval. Models cannot approve. Record external executor approval separately.
- Approval.request creates Pending with displayed actor, target, scope, arguments, effect, risks, revisions and deadline. Only accept Master’s decision through the [client](../contracts/client-api.en.md) with matching expected_rev and display digest. decide moves Pending to Granted or Denied. Revocation, expiry or invalid binding moves Pending or Granted to Invalidated. Denied, Invalidated and Consumed are terminal. AwaitingApproval includes an ID.
- consume only moves Granted to Consumed against a unique attempt in the same transaction as tool commit, dispatch release or first commitment publication. Async delegation acceptance and subsequent start are distinct. At start revalidate the delegation receipt, frozen content and current policy. Obtain fresh authorization for expired or uncovered decisions without consuming old approval again. Authority cannot cross targets, substitute payloads or expand itself.

## Atomic boundaries

| Action command | Transitions, evidence and events |
|---|---|
| plan / abort | Create Planned with IntentSaved. Rejection, cancellation or invalidation before release permits Aborted with reason and no permit. Terminal state is read only |
| commit_local | Planned → Settled. Commit authority, domain change or authorized read reference, tool receipt and event together. Queries leave subjects untouched. Cannot apply to external effects |
| begin_read | Planned → Planned. Register a unique ReadAttempt with current access evidence per page before reading outside the transaction. Wait for commit |
| finish_read | Planned → Settled(NoEffectRequired). Accept only the current attempt. Commit authorized observation or explicit failure, receipt and event. Cancellation may use abort first |
| dispatch | Planned → InFlight. Store attempt, execution or turn, Scope claim references, available process token and DispatchCommitted together. Deliver only after commit |
| reconcile | InFlight → Reconciling with VerificationNeeded on disconnect, missing result at restart, conflicts or inadequate proof. Allow supplemental evidence, verification and separately tracked control. Timeout cannot change effects |
| settle | InFlight or Reconciling → Settled with EffectEstablished. Require proof covering the full target. Settled forbids dispatch but allows further process evidence |

All paths recheck current [settings](settings.en.md), role, sources and withdrawals, capabilities, [Scope](scope.en.md), target versions and control revision at commit. Missing required historical evidence returns MissingEvidence naming gaps and bars dispatch. Issue no permits after revocation. Separately cancel and verify released attempts. Remote preconditions require actual target support with the operation. Reject writes requiring unsupported conditional guarantees.

Only a successful commit path constructs a `DispatchPermit` bound to attempt, executor, target and payload digest. Consume once by move. No copying or reconstruction from storage. Tracking targets receive no permit. Resolve ambiguous commits by the original receipt. Never replace permits for surviving InFlight records.

## Pure reads and observations outside transactions

Core classifies actual capabilities and arguments. Require proof that the read leaves business, target and external session state unchanged. Protocol and access evidence are bookkeeping. Marking a message read, changing focus, launching a program or mixing in a write requires handling the entire effect. Refuse such requests and unproven reads on read-only interfaces without implicit escalation. Any separately authorized effect command must follow its own path.

- Use commit_local for queries completed in a local snapshot. For file pages, original bytes and device observations use begin_read to pin page, target identity and version, access, deadline and attempt number. After commit a restricted reader works outside the write transaction. Pin a positive attempt cap and absolute deadline at first registration. Start or retry only strictly before the deadline. No DispatchPermit, delivery reservation, extra exclusive hold or process. Existing holds remain unchanged.
- finish_read rechecks the active attempt and bindings. Withhold expired, revoked, withdrawn or mismatched content and keep only permitted failure evidence. On device timeout retain only still-valid observations verified within the deadline and gaps for the remainder. Recheck rights before returning to the model or client and before reuse. Repair missing protocol results from the receipt, returning only permitted reasons for invalidated results. After restart retain old device probes as history only and probe anew for live decisions.
- After a crash check the original key first. Absent a committed result mark the prior attempt inconclusive. Append a new attempt to the same Action only for a still-needed page at the same version within deadline and attempt limits after revalidation. Accept one concurrent retry and discard late superseded results. Otherwise finish with failure or cancel. turn.end may atomically abort unfinished pure reads. A failed read never enters Reconciling, creates unknown effects or quarantine, or clears other operations’ unresolved effects.

## Legal effect and process combinations

- Planned and Aborted have no outstanding effect or process. InFlight and Reconciling imply Unknown effect. Settled accepts proven full application, full non-application, partial application with proven unapplied remainder or no required effect. Keep Reconciling for any unknown portion. Read success requires separate evidence even without business effects.
- Process-free attempts stay NotApplicable. Process attempts start Unknown. Verify Running or Stopped by launch token and native instance. PID alone is insufficient. Running may return to Unknown after disconnect or reach Stopped on proof. Stopped requires non-start or termination evidence and ends that instance. Known effects can coexist with live processes, retaining conflicting holds.
- Reopen against the same attempt, target preimage and postimage and channel evidence. For dispatched business effects only proven non-application with no possible late delivery permits a reauthorized linked Action. Under actual service idempotency guarantees recover the original receipt with the same key and payload within scope and lifetime. For partial application separately arrange approved remaining work only. [Discontinuation](execution.en.md) never clears uncertainty.

**Acceptance.** Lose the receipt after a successful write and switch to strict. Fresh approval cannot substitute for verification. If restart proves application but process state remains unknown, settle only the effect. Scope can release under its guards after confirmed stop. Complete the original tool protocol without another write.

## Identity checks around sending

For the [WeChat delegation](world.en.md), Action checks current identity links, [capability evidence](executor.en.md), sender account, destination, channel, content revision and authorization before dispatch commit. Immediately before sending, the executor must verify signed-in identity and destination in the same controlled session. Nicknames, window positions or earlier screenshots alone are insufficient. Exclude routes unable to maintain target binding. If changes surface after handoff, stop subsequent actions and verify this attempt's effects.

Verification must tie channel evidence to the same attempt, both accounts and the message revision. Identical historical messages, a click or an executor claim alone cannot establish this send. After disconnect check only the original operation. Keep Reconciling while delayed effects remain possible and forbid resending through another agent.

## A1 · Accepted corrections and final release

“Do not send today” enters the decision at [Main](main.en.md) acceptance. Persist authorized source sequence `input_seq`, possible impact `potential_scope` and pending review atomically with acceptance. Without a task ID or clear meaning, conservatively include all targets and operation classes that cannot be ruled out, including future tasks. Missing keywords, an empty queue, summaries or alignment watermarks cannot rule out relevance.

1. Gather evidence outside the transaction. [Main](main.en.md) provides a contiguous review position `verified_through`, unresolved `pending_ranges` and evidence per potentially conflicting scope. Independent scopes may advance. Unrelated requires proof of exclusion. Applied atomically records an initial requirement, explicit addition or change. Invalidate superseded requirements only for revisions or withdrawals, retaining spent opportunities and prior attempts. NeedsDecision, unchecked or missing pages and uncertain scope retain dependencies. Master may decide directly.
2. In the final [write transaction](../system/persistence.en.md), read the current input boundary and affected scope and test the conjunction below for each target. Use the latest potentially related input in scope as the minimum review boundary, including unclassified inputs. Establish absence of relevant additions across the whole scope, beyond checking revisions of previously read rows. Bind the decision to requirement revision, target, acceptance boundary, scope, review position and resolutions. Preserve release or block reasons.

```text
release =
    verified_through >= latest_possible_input
    AND no_intersecting_pending_range
    AND current_sources_and_requirement_rev
    AND valid_role_settings_scope_and_approval
    AND current_target_capability_conditions_and_controls
    AND resources_available
    AND authorized_delivery_available_for_each_effect
```

3. The last predicate requires Available for each new effect. Continuing requires proof that Reserved belongs to this live attempt without retriggering it. Uncertainty permits only verification or mitigation. Never resend Spent. If accepting a delegation enables external action, decide atomically for all tracked targets at start before handoff. Check native work at launch and again at the latest boundary for each effectful tool. Revalidate continuations, steering and replies that can enable effects. In-flight targets retain their original reservations without a second effect permit. Reads, verification and mitigation consume no delivery counts and still require authorization.
4. On failure consume no approval, new resource hold or delivery reservation. Persist a dependency or explicit rejection against the original operation. Recheck from the latest snapshot after change. If release commits first, a later correction freezes subsequent effects. Prove handoff prevention when possible, otherwise stop within executor capability and reconcile. Retain uncertainty without proof of non-application and no late effects. See [dispatch cases](../acceptance/dispatch.en.md).
