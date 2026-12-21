# Consciousness · Items, commitments and the working board

[Architecture](../README.en.md) · [中文](consciousness.zh-CN.md) · [Decision D07](../decisions/architecture-decisions.en.md)

When Master asks “Which of your promises are still open?”, Main must be able to look up each commitment, outstanding scope and evidence even if summarization never started. The tool prefix is `conscious_`. Two components have different lifetimes and write rights.

| Owner | Exclusive writes | After loss |
|---|---|---|
| `conscious::Items` (foundation) | Identity, revisions, acceptance, scope, progress, evidence and disposition of significant items and commitments | Use [durable recovery](../system/persistence.en.md). No claims of acceptance or settlement without reliable writes |
| `conscious::Board` (optional) | Board revisions, summaries, suggestions, coverage intervals and active pointer | Discardable as a whole. Query Items, tasks and logs directly, then rebuild from authoritative revisions |

## Commands and queries

```rust
enum Kind { Matter, Commitment }
enum State {
    Open { remaining: Vec<CriterionId> },
    Fulfilled { proof: Vec<EvidenceRef> },
    Cancelled { release: SourceRef, unresolved: Vec<ActionId> },
}
struct Item {
    id: ItemId, rev: Revision, kind: Kind, accepted_at: EventId,
    basis: Vec<SourceRef>, scope: ScopeText, due: Option<InstantUtc>,
    criteria: Vec<Criterion>, state: State,
}
struct Card { subject: ObjectRef, rev: Revision, sources: Vec<SourceRef>, text: String }
```

- [Main](main.en.md) uses `conscious_query` for detail by ID or pages filtered by state and due date. Return revision, source references, outstanding criteria, task links and unresolved effects. Pin the list snapshot, sort by deadline with absent dates last and break ties by ID. Return visible count, omitted count and cursor. Recheck visibility per page without writing progress.
- `conscious_update` takes an operation, evidence and delta. All operations except creation require target and `expected_rev`. The model cites only supplied objects and original spans. Core checks origin role, text, version and availability against saved inputs and operations. Map create to Items.accept, progress and reopen to Items.revise, and fulfill and cancel to Items.resolve. In strict mode a new undertaking in the final reply also requires the same approval as a tool call. Matters can track significant leads. Commitments also require an explicit undertaking, scope and observable fulfillment criteria. Create a linked commitment for an existing matter. Progress cannot silently convert its kind.
- On success Items commits the new revision, source links, `item.changed`, command receipt and returned ID and state together with [Log](log.en.md). Replaying the command reuses its receipt. Return `Conflict` for payload mismatches or stale revisions, `MissingEvidence` for absent proof and `Denied` for insufficient rights. Return missing requirements or conflict locations to the model. Bound follow-up reads by [runtime](agent-runtime.en.md) limits. A new key cannot bypass rejection.

## Legal Items transitions

| From → To | Entry and proof |
|---|---|
| Absent → Open | `create`. A user request first exists only as Input. Commit immediately on Main acceptance. If first promised in a final reply, publish the structured acceptance and reply atomically. If a tool accepted first, reference its receipt even after restart. Previews do not confirm acceptance |
| Open → Open | `progress` adds proof, splits or amends scope, preserving prior terms. Changes to the undertaking require new Master evidence. Core derives outstanding criteria from evidence. Deadlines never implicitly [schedule wakes](scheduler.en.md) |
| Open → Fulfilled | `fulfill` checks each criterion, leaving no outstanding work or dependent unknown effects. If reporting is a criterion, check a published reply or agreed channel receipt. Task success, summaries or drafts alone do not suffice |
| Open → Cancelled | `cancel` requires explicit release by Master. Even after [Discontinued](execution.en.md) for permanent contact loss, require separate release and retain unresolved links. Cancelling a commitment cannot stop a task, resolve uncertainty or release resources |
| Fulfilled or Cancelled → Open | `reopen` requires a later Master instruction. Create a new revision preserving the old conclusion and existing fences. Reject other terminal edits |

**Request constraint.** [Context](context.en.md) retains relevant open IDs, remaining criteria or an explicit continuation entry and omission count. The instruction reads “Register commitments on acceptance, cite evidence per criterion when reporting completion. Omission from the board never establishes absence of obligations.” Master or an [alignment job](maintenance.en.md) may propose a missed free-text commitment for later registration. Preserve original identity and actual registration time. Arbitrary wording cannot always be detected. After withdrawal mask affected content and retain restricted markers for review without discharging obligations.

## Board publication and verification

Maintenance submits `publish(base_rev, cards, coverage)`. Board checks each subject revision, provenance and coverage proof. Swap the pointer and record `board.published` atomically with job progress. Start from an empty set if absent. On failure or conflict keep the previous pointer and recompute after rereading. Recover by pointer and segment receipt after a crash. Never write items back from cards.

Before injection validate each card against current tasks, [facts](world.en.md), items and withdrawals. Omit stale, unauthorized or unverifiable entries and mark gaps. On failure remove view-dependent content and apply [health limits](../contracts/diagnostics.en.md) to forced eviction. A board grants neither authority nor eviction proof.

**Acceptance.** Main promises to prepare a list and report back. Cut power after registration, remove the derived board and restart. Both criteria must be directly readable. [Task](task.en.md) creation, dispatch and executor claims add progress only. Acceptance of the list still leaves reporting open. Once the report is published, replay settlement and observe a single terminal transition. Restoring a stale board must not revive the obligation.
