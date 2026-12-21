# Execution · Progress and settlement of one run

[Architecture](../README.en.md) · [中文](execution.zh-CN.md) · [D10–D12](../decisions/architecture-decisions.en.md)

Each immediate command or scheduled trigger maps to one execution_id. Execution stores task, scope and settings versions, fixed root reference, executor and native session, control progress, deliverables and settlement. Native session IDs are executor-local. [Action](action.en.md) owns dispatch, effects and process evidence. [Scope](scope.en.md) owns resource holds.

```rust
enum Phase { Ready, Running(StartRef), Waiting(Wait), Finished(Outcome) }
enum Next { Start, Observe(StartRef), Continue(StartRef, CheckpointRef) }
struct Wait { blockers: NonEmpty<Dependency>, next: Next }
enum Outcome { Succeeded(ProofSet), Failed(Cause), Cancelled(Proof), Discontinued(Decision) }
```

## Run states and dispatch boundary

| Execution command and edge | Evidence, commit and response |
|---|---|
| create · ∅ → Ready | [Task](task.en.md) open and trigger valid and unique. Freeze objectives, criteria, sources and root and write ExecutionCreated. A root reference implies no hold |
| dispatch · Ready → Running | Recheck current sources, corrections, target, settings, authority, capabilities, conditions and control revision. Acquire holds, advance start Action to InFlight, record StartCommitted and StartRef together. Pass the one-use permit to [Executor](executor.en.md) after commit |
| observe · Running or Waiting → same phase | Bind session, sequence, watermark and raw observation to the same attempt in TaskLog. Progress alone proves no delivery. Expose capabilities, native entry and gaps |
| wait · Ready or Running → Waiting | Record conditions, authorization, capacity, question, pause, capability gap or verification dependency and specify clearance evidence. Only Start before dispatch, only Observe or Continue afterwards |
| unblock · Waiting → Ready or Running | Recheck each blocker. Update dependencies only if some remain. Start returns to Ready, others to Running on the original session. Continue work only after confirmed continuation or a usable native checkpoint |
| finish · Nonterminal → Finished | Commit ExecutionFinished, result, evidence and TaskLog under the rules below. In the same transaction [Main](main.en.md) queues result Feedback and Scope handles holds. Terminal runs cannot restart |

Running indicates only a committed launch attempt. For external delegation move target tracking Actions from Planned to InFlight with start. They have no separate send permits. On proven launch rejection and nondelivery, check evidence of non-application per target. Native tools use their own Actions.

## Control requires receipts

`task_control` carries execution_id, expected_rev, operation and source. Execution owns intent, affected turns and disposition and emits ControlAccepted. For delivery use a separate Action for acceptance, delivery, confirmation and verification. Read-only checks never issue business work.

| Command | Allowed behavior |
|---|---|
| steer | Save guidance version. Native code rechecks at the next safe point, preventing stale responses from dispatching past new guidance. Include it in the next request and record adoption, rejection or clarification evidence. For external sessions, verified delivery suffices only for delivery-only criteria. Adoption may remain unknown |
| reply | Preserve question ID, origin and reply route while awaiting input. Surface the question via Main. Match current question and revision and check respondent authority. Reuse duplicate receipts, reject stale ones. Recheck other blockers after delivery |
| pause / resume | Park locally before dispatch or at a native safe point. External pause requires capability and confirmation, otherwise report Unsupported for missing capability. Resume removes only cleared pauses. Expose a manual route if native continuation is unavailable. Do not start another session |
| cancel | Freeze new business dispatch on acceptance. Cancel directly before launch. After launch use supported cancellation and await effect and stop checks. Without cancellation capability keep the local freeze and warn that remote work may continue. Resolve races with completion using evidence |
| verify | Locate the original session, target or Action and append authorized observations. Keep uncertainty and a next verification entry if inconclusive |

## Settlement and recovery

Normal settlement requires resolved effects, cleared process risks and no pending controls. Success requires every criterion. For questions, cite satisfactory text or an external receipt directly. Verify file location and contents and preimages and postimages per overwrite. Check recipient-side acceptance or delivery as agreed. Definite failure requires a cause and impact. Cancellation requires non-dispatch or proven stop and effective cancellation. Expiry permits direct cancellation only before dispatch. Record task outcome, Main report, presentation and read separately.

**Finalizing an artifact.** The executor may propose multiple intermediate versions in one run. Execution checks the registered criteria and final submission against the last write, current target revision and verifiable content. Only after ruling out further writes for this item can partial or finish record finalization and request [Task](task.en.md) consumption in the same transaction. A successful intermediate write, even with incidentally acceptable content, cannot finalize the artifact alone. Reuse the item receipt on restart. Other items can proceed in the same run.

On restart look up Action and native session by StartRef and check stored results first. Observe uncertain dispatches without another start. For progress gaps pin the watermark and pending set, deduplicate by session and event ID and separate newer requests. Without reliable IDs preserve reception sequence and possible duplicate markers. If results are stored and feedback remains unconsumed, consume only that feedback.

**Permanent loss of contact.** After documented exhaustion of verification paths, only Master can select Discontinued administratively, binding revision, all unresolved operations and controls, resources and risk disclosure digest. Settlement freezes continuation and Scope converts risky holds into durable fences. This establishes no success, failure, effective cancellation or fulfillment. Action continues verification of unknown effects. Main ends its turn under the same rule for administrative operations without a parent run.

**Acceptance.** Inject stale input, a disconnect after a valid reply and late completion into an external run awaiting input. Reject stale input and verify valid delivery without relaunch. Separately restart after discontinuation. Show progress on an independent target, a fence despite rekeying the same target, and late evidence updating verification without reviving execution.

**Quota waits.** Execution owns [send allowance](agent-runtime.en.md) for native work. Adding Quota to Waiting preserves checkpoint and continuation. QuotaGranted clears only this blocker. Never repeat start. Report external executor allowances only as observed.

## A1–A2 · Dispatch or wait

Validate start and every effect target against [Action final release](action.en.md) and [Task business grants](task.en.md). For unresolved checks move Ready to Waiting with input, resource or verification dependencies. Blocked native tools in Running preserve their checkpoint and wait. Recheck all conditions after proving irrelevance. Invalidated plans cannot reuse permits or resume via unblock. Handle cancellation or failure and let Task determine whether a linked replacement is needed.

## A4 · Proactive handoff during execution

Execution coordinates these transactions with [Main](main.en.md). Execution owns question revisions, item evidence and wait dependencies. Main alone owns Feedback keyed by `(execution_id, kind, subject_id, revision)`. Any write failure rolls back observation and handoff together. Never acknowledge the external cursor early. Recover from observations and receipts without requiring user polling.

| Event | Atomic decision |
|---|---|
| observe / wait | Record routine progress only. Before dispatch only Core may raise a local clarification on a missing start condition. Ready enters Waiting with Start. Record Question and its local reply path. Answering can return only to Ready after rechecking all blockers. Never create an executor session or forward a control. After dispatch a question from the bound attempt moves Running to Waiting or adds a dependency in Waiting. Record Question and its original reply path. Without reliable subject identity keep an unresolved observation and verify the session. Never merge by text or invent a reply identity |
| partial | For requested milestones, actionable partial delivery or material exceptions, record evidence, known and unknown scope by item revision and enqueue Partial. Clear satisfied conditions only. Add no wait without a question |
| replace / expire / cancel | Invalidate the question and suppress obsolete feedback together. Preserve and mark published history. A replacement gets a new revision and dependency. On expiry without a continuation basis await reissue or explicit disposition. Stop business replies upon cancellation acceptance, still checking controls and effects |
| reply / finish | Recheck question, revision and grants before handoff. Stale replies cannot advance work. Clear only the answered dependency and reconcile uncertain delivery on the original control. Enqueue Final at settlement with previously relayed items marked. Never redeliver the whole batch |

**Partial cancellation.** Keep completed evidence and spent counts. Stop confirmed unsent, cancelled remainder. Reconcile any possible effect. At normal settlement, prior fulfillment of all criteria yields success with ineffective cancellation. Show partial results and cancelled remainder explicitly. With cancelled work, close as Cancelled only if every other required item completed or was cancelled. Report independent failures and close as Failed. Ending execution cannot release [Work](conscious-work.en.md) commitments automatically.
