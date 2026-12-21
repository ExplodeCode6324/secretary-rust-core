# Work · Follow-ups, open questions and commitments

[Working memory](consciousness.en.md) · [中文](conscious-work.zh-CN.md) · [D07](../decisions/architecture-decisions.en.md)

## What must survive

Work owns durable records of non-task matters and commitments. Protection governs eviction from working memory, fulfillment determines what remains due and [attention](consciousness.en.md) governs presentation.

- **Protected.** Explicit Master requests for registration, accepted commitments and outstanding parts after splitting. Silence, overdue status, restricted sources and lost executors cannot remove protection or evict them. Allow decay to eviction only after settlement. Restore protection on reopening.
- **Ordinary.** Leads and open questions without obligations. They may fade and remain historically addressable by ID. Eviction never implies completion or cancellation. Upgrade an existing lead in place after verifying Master's explicit registration request. A new undertaking creates a linked commitment.
- Only identity and protection recorded here govern these transitions. Independent [Task](task.en.md) execution and acceptance retain their own state.

## Automatic follow-up

1. When handling saved input, Core consumes explicit registration and accepted scope identified by Main. Deduplicate by source event and matter linkage and write Work before confirmation without requiring a separate tool call. Registration requests establish tracking only. On approval or storage failure retain pending input and reason without claiming registration.
2. The application delivers linked progress, corrections, acceptance and reporting events. Work deduplicates by source event and target, checks current revisions, attaches evidence and recomputes remaining criteria. Resume unconsumed events by receipt. Hold settlement for newer relevant input awaiting review, then revalidate. Automatic settlement requires all criteria. Missing links or semantic questions go through [alignment](alignment.en.md). Involve Master for ambiguity or missing authority. Automation cannot bypass strict or create authority from feedback.
3. Work stores links to original requests and amendments, open criteria, task links, due time and next attention. [Scheduler](scheduler.en.md) signals attention. Approaching deadlines or renewed relevance request [targeted restoration](alignment.en.md) against the latest revision. Retain prior evidence and gaps until verified. Recheck overdue unprocessed attention on restart, coalesce duplicates and invalidate stale signals on rescheduling or settlement. Background restoration cannot dispatch tasks.

## On-demand Main access

- [Main](main.en.md) uses `conscious_query` for detail by ID or pages filtered by state and due date. Return revision, source references, outstanding criteria, task links and unresolved effects. Pin the list snapshot, sort by deadline with absent dates last and break ties by ID. Return visible count, omitted count and cursor. Recheck visibility per page without writing progress.
- `conscious_update` takes an operation, evidence and delta. All operations except creation require target and `expected_rev`. The model cites only supplied objects and original spans. Core checks origin role, text, version and availability against saved inputs and operations. Map create to Work.accept, progress and reopen to Work.revise, and fulfill and cancel to Work.resolve. In strict mode a new undertaking in the final reply also requires the same approval as a tool call. Matters can track significant leads. Commitments also require an explicit undertaking, scope and observable fulfillment criteria. Create a linked commitment for an existing matter. Progress cannot silently convert its kind.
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
| Absent → Open | `create`. A user request first exists only as Input. Commit immediately on Main acceptance. If first promised in a final reply, publish the structured acceptance and reply atomically. If a tool accepted first, reference its receipt even after restart. Previews do not confirm acceptance |
| Open → Open | `progress` adds proof, splits or amends scope, preserving prior terms. Changes to the undertaking require new Master evidence. Core derives outstanding criteria from evidence. Attention signals never implicitly [schedule Main wakes](scheduler.en.md) |
| Open → Fulfilled | `fulfill` checks each criterion, leaving no outstanding work or dependent unknown effects. If reporting is a criterion, check a published reply or agreed channel receipt. Task success, summaries or drafts alone do not suffice |
| Open → Cancelled | `cancel` requires explicit release by Master. Even after [Discontinued](execution.en.md) for permanent contact loss, require separate release and retain unresolved links. Cancelling a commitment cannot stop a task, resolve uncertainty or release resources |
| Fulfilled or Cancelled → Open | `reopen` requires a later Master instruction. Create a new revision preserving the old conclusion and existing fences. Reject other terminal edits |

**Request constraint.** [Context](context.en.md) retains relevant open IDs, remaining criteria or an explicit continuation entry and omission count. The instruction reads “Register commitments on acceptance, cite evidence per criterion when reporting completion. Omission from the view never establishes absence of obligations.” Master or an [alignment job](alignment.en.md) may propose a missed free-text commitment for later registration. Preserve original identity and actual registration time. Arbitrary wording cannot always be detected. After withdrawal mask affected content and retain restricted markers for review without discharging obligations.

**Acceptance.** Main promises to prepare a list and report back. Cut power after registration, remove the derived view and restart. Both criteria must be directly readable. [Task](task.en.md) creation, dispatch and executor claims add progress only. Acceptance of the list still leaves reporting open. Once the report is published, replay settlement and observe a single terminal transition. Restoring a stale view must not revive the obligation.

## First promise without approval

Under strict, tool and final-answer acceptance use the same authority source and promise identity. Mark unapproved content as draft only. Denial, revocation, expiry or revision mismatch prevents Work acceptance. Main atomically marks the draft unpublishable and records one durable nonacceptance explanation keyed by acceptance intent. Display resumes from that record only. After a crash check approval and acceptance receipts first. Never resubmit the same denied content through another tool. Preserve existing valid promises and identify only the rejected addition. A fresh explicit Master request follows current approval rules.

The turn waits in Parked for approval. On definitive nonapproval, [Main](main.en.md) moves Active or Parked to Closed and claimed inputs to Handled in the same transaction as the explanation, disposition and remaining work. No model rewrite is needed. Keep committed group results, record denial for the current tool and mark remaining unexecuted calls in order as skipped on termination. Close the protocol without further dispatch. Original owners retain independent delegations, pending corrections and unknown effects. Replay after restart retrieves only this disposition.
