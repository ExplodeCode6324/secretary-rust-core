# World · Durable facts and corrections

[Architecture](../README.en.md) · [中文](world.zh-CN.md) · [Decision D08](../decisions/architecture-decisions.en.md)

World owns proposals, acceptance decisions and fact revisions. It answers both “What did the system know then?” and “What do we now believe applied then?” [Log](log.en.md) records that a statement occurred. [Items](consciousness.en.md) own commitments and [Execution](execution.en.md) owns outcomes. Restating any of these cannot establish an accepted fact.

## Identity and time

```rust
struct FactVersion {
    id: FactId, rev: Revision, key: ScopedKey, value: Assertion,
    valid: Interval, recorded: EventSeq, basis: Vec<SourceRef>, decision: DecisionId,
}
enum Decision {
    Accept(FactVersion),
    Correct { prior: FactRef, replacement: FactVersion },
    Retract { prior: FactRef, reason: Reason },
}
enum Admission { Master(DecisionRef), Policy(PolicyRev, EvidenceSet) }
```

`ScopedKey` binds subject, predicate, scope and exclusivity. Validity intervals include the start and exclude the end, which may be unbounded. Transaction events order recordings. First resolve decisions known through a committed `as_of` bound, then select intervals covering `valid_at`. Defaults are the current committed snapshot and query time, pinned across pages. Neither axis overrides current access or withdrawals.

Suppose Master confirms address A from January at event 40 and corrects it at event 90 to B from January. For February return A as of event 60 and B as of event 90. For an actual move in March instead, end A's validity at March and accept B in one batch. February still returns A.

## Proposals and admission

[Main](main.en.md) offers `world_propose` with `accept / correct / retract / compensate`, source spans, candidate content and valid time. Existing targets also require a target or batch reference and `expected_rev`. Referencing a pending `proposal_id` only adds evidence or requests review. It cannot approve itself. [Maintenance](maintenance.en.md) submits candidates through the same domain validator. Core distinguishes Master, environment or timer input, model inference, tool observation and executor report in [Log](log.en.md). Keep original and quoting authors separately. The model never sets source roles.

| World command | Preconditions, successor and refusal |
|---|---|
| Submit candidate | After validating structure, references and access, return Applied when admitted or Pending with the missing decision. Invalid citations yield MissingEvidence without fact mutation. Verify originals within [runtime](agent-runtime.en.md) limits. Never invent proof |
| Review Pending | Master accepts or rejects exact content and revision via [administration](../contracts/client-api.en.md). Recheck version, rights, sources and policy. Conflict requires renewed review. Applied and Rejected are read-only. Amendments need a linked proposal |
| Accept | Allocate ID on first admission. After changes no exclusive key may have overlapping current values. Reinstatement after retraction needs a new decision |
| Correct / Retract | Append a successor or retraction against a current version. Preserve originals and old validity intervals. A stale revision returns Conflict. Retraction leaves no current assertion |
| Compensate | Check the whole batch, successors and dependent versions. Master may compensate any conflict-free batch. Main needs fresh Master text from the same session and may compensate only that session's automatic admissions. Append inverse decisions and preserve history. Escalate conflicts to Master |

A strict tool approval permits submission only. World decides admission independently. Automatic admission requires an ordinary conflict-free fact allowed by [versioned policy](settings.en.md) with verbatim Master support. Inferences, ambiguities, observations or executor reports alone remain pending. Register or change an external executor for an exact task class only on an explicit Master decision naming both. Revalidate registration on each [routing decision](executor.en.md). Historical snapshots grant no dispatch rights. Registration cannot switch approval mode.

Each batch atomically commits complete decision content, sources, decider, proposal disposition, current rows, `world.changed` and receipt in one [UnitOfWork](../system/persistence.en.md). Pending submissions and rejections also emit proposal events and receipts. Resolve lost acknowledgements by original command key. Rebuild current rows offline from ordered committed decisions without asking a model to decide again.

## Queries and invalidation

`world_search` reads by ID or query with the two time axes and a cursor. Return assertion, ID, revision, validity, decision, source references, continuation and coverage gaps. Proposals appear only in explicitly labeled proposal queries. [Index](index.en.md) failure preserves direct ID or structured key lookups. Unsupported-at-runtime semantic requests return Unavailable. An empty list cannot stand in for failure.

Check current source visibility on reads, tool result replay, suggestion adoption and actual dispatch. Withdrawal immediately masks related text and derivatives and suspends dependent use including routing. Enforce this even with World offline. Keep restricted identity and issue a new decision after receiving legitimate support. During faults use verifiable versions only, otherwise omit and show a gap. Verify the decision chain and current projection on recovery.

**Acceptance.** Restart after committing a correction while the index and board still hold the previous value. Direct lookup returns the correction. An old page cannot supply current truth. Withdrawing the new support cannot revive the old value. Supply evidence, rebuild and verify historical and current results independently against time and access.
