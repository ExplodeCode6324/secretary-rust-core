# Work · Follow-ups, open questions and commitments

[Working memory](consciousness.en.md) · [中文](conscious-work.zh-CN.md) · [D07](../decisions/architecture-decisions.en.md)

## What must survive

Work owns durable records of non-task matters and commitments. Protection governs eviction from working memory, fulfillment determines what remains due and [attention](consciousness.en.md) governs presentation.

- **Protected.** Explicit Master requests for registration, accepted commitments and outstanding parts after splitting. Silence, overdue status, restricted sources and lost executors cannot remove protection or evict them. Allow decay to eviction only after settlement. Restore protection on reopening.
- **Ordinary.** Leads and open questions without obligations. They may fade and remain historically addressable by ID. Eviction never implies completion or cancellation. Upgrade an existing lead in place after verifying Master's explicit registration request. A new undertaking creates a linked commitment.
- Only identity and protection recorded here govern these transitions. Independent [Task](task.en.md) execution and acceptance retain their own state.

## Automatic follow-up

1. While processing saved input, Core checks Master's explicit registration against the original. Deduplicate by source event and item. Work records tracking automatically without another model tool. Registration proves tracking only and cannot confirm a promise to execute. On storage failure retain the input and reason without claiming success.
2. The application delivers linked progress, corrections, acceptance and reporting events. Work deduplicates by source event and target, checks current revisions, attaches evidence and recomputes remaining criteria. Resume unconsumed events by receipt. Hold settlement for newer relevant input awaiting review, then revalidate. Automatic settlement requires all criteria. Missing links or semantic questions go through [alignment](alignment.en.md). Involve Master for ambiguity or missing authority. Automation cannot bypass strict or create authority from feedback.
3. Work stores links to original requests and amendments, open criteria, task links, due time and next attention. [Scheduler](scheduler.en.md) signals attention. Approaching deadlines or renewed relevance request [targeted restoration](alignment.en.md) against the latest revision. Retain prior evidence and gaps until verified. Recheck overdue unprocessed attention on restart, coalesce duplicates and invalidate stale signals on rescheduling or settlement. Background restoration cannot dispatch tasks.

## On-demand Main access

- [Main](main.en.md) uses `conscious_query` for detail by ID or pages filtered by state and due date. Return revision, source references, outstanding criteria, task links and unresolved effects. Pin the list snapshot, sort by deadline with absent dates last and break ties by ID. Return visible count, omitted count and cursor. Recheck visibility per page without writing progress.
- `conscious_update` takes operation, kind, evidence and delta. Require target and `expected_rev` outside creation. Core checks references, origin role, text, revisions and access. Route create to Work.accept, progress and reopen to Work.revise, fulfill and cancel to Work.resolve. First commitments require create with kind commitment, an explicit agreement, scope, verifiable criteria and any original tracking link. Progress cannot confer commitment.
- On success Work commits the new revision, source links, `item.changed`, command receipt and returned ID and state together with [Log](log.en.md). Replaying the command reuses its receipt. Return `Conflict` for payload mismatches or stale revisions, `MissingEvidence` for absent proof and `Denied` for insufficient rights. Return missing requirements or conflict locations to the model. Bound follow-up reads by [runtime](agent-runtime.en.md) limits. A new key cannot bypass rejection.

## Legal Work transitions

```mermaid
stateDiagram-v2
    [*] --> Open: register or accept
    Open --> Open: evidence or revision
    Open --> Fulfilled: all criteria proven
    Open --> Cancelled: Master releases
    Fulfilled --> Open: Master reopens
    Cancelled --> Open: Master reopens
```

| From → To | Entry and proof |
|---|---|
| Absent → Open | Explicit tracking, review duty or `create`. Commit first promises only via conscious_update → Work.accept, unique by acceptance basis and item. Check current rights in default. In strict also consume exact approval atomically. Formal replies cite valid acceptance receipts without creating commitments |
| Open → Open | `progress` adds proof, splits or amends scope, preserving prior terms. Changes to the undertaking require new Master evidence. Core derives outstanding criteria from evidence. Attention signals never implicitly [schedule Main wakes](scheduler.en.md) |
| Open → Fulfilled | `fulfill` checks each criterion, leaving no outstanding work or dependent unknown effects. If reporting is a criterion, check a published reply or agreed channel receipt. Task success, summaries or drafts alone do not suffice |
| Open → Cancelled | `cancel` requires explicit release by Master. Even after [Discontinued](execution.en.md) for permanent contact loss, require separate release and retain unresolved links. Cancelling a commitment cannot stop a task, resolve uncertainty or release resources |
| Fulfilled or Cancelled → Open | `reopen` requires a later Master instruction. Create a new revision preserving the old conclusion and existing fences. Reject other terminal edits |

**Confirmation and correction.** After a crash between acceptance and reply, check the original receipt first. Core may display confirmation from it. Later reports neither reaccept nor reapprove the commitment. Reject confirmations with missing, invalid or unrelated receipt references. A model may still promise something in ordinary prose. Text cannot create a record or grant. Master or [Alignment](alignment.en.md) can propose a correction with originals. Work verifies subsequent evidence and current rights and records only proven tracking facts. Formal acceptance still requires the same tool and original authorization conditions. Record actual registration time without backdating. Mask withdrawn content while retaining unresolved duties.

[Context](context.en.md) retains pending IDs, outstanding conditions or readback routes and omitted counts. Cite completion evidence by criterion. Omission from a view cannot prove settlement.

**Acceptance.** Main promises to prepare a list and report back. Cut power after registration, remove the derived view and restart. Both criteria must be directly readable. [Task](task.en.md) creation, dispatch and executor claims add progress only. Acceptance of the list still leaves reporting open. Once the report is published, replay settlement and observe a single terminal transition. Restoring a stale view must not revive the obligation.

## First promise without approval

For the same commitment strict consumes that approval only on first acceptance tool commit. Denied, revoked, expired or mismatched approval creates no acceptance. Main atomically bars the draft from publication and records one nonacceptance explanation per intent. Restore only that disposition without resubmitting under another key. Later approval invalidation cannot undo prior accepted work. Report only rejected additions. Apply current approval to a genuinely new request from Master.

The turn waits in Parked for approval. On definitive nonapproval, [Main](main.en.md) moves Active or Parked to Closed and claimed inputs to Handled in the same transaction as the explanation, disposition and remaining work. No model rewrite is needed. Keep committed group results, record denial for the current tool and mark remaining unexecuted calls in order as skipped on termination. Close the protocol without further dispatch. Original owners retain independent delegations, pending corrections and unknown effects. Replay after restart retrieves only this disposition.

## Counterevidence after fulfillment

For example, a channel reports a return after verified delivery. [Action](action.en.md) checks channel evidence, [Task](task.en.md) validates acceptance corrections and Main verifies Master as source. Summaries, unverified claims and alignment proposals are leads only. When the owner confirms conflict with a fulfilled criterion, atomically record the source, correction and linked event awaiting delivery. Until Work receives it, surface the pending correction and withhold the former proof as a current conclusion.

Work reuses event handoff and the Open transition to create a linked Protected review duty for the terminal revision and criterion. It records the unresolved question, evidence and actual disposition that the closed item cannot reconstruct. Deduplicate source events and attach further contrary evidence to the same open review. Commit with the receipt. Redeliver unacknowledged events on restart. Query both directions across view rebuilds.

Keep the original Fulfilled revision. Settle the review with the domain finding and required report or release by Master. Old proof alone cannot settle it. Counterevidence never reopens Execution, restores an occurrence or triggers redelivery. Recheck Master's basis, current rights, original effects and available occurrences for any further delivery.
