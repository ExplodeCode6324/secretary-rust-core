# Summary · Recent context and incremental consolidation

[Working memory](consciousness.en.md) · [中文](conscious-summary.zh-CN.md) · [D07](../decisions/architecture-decisions.en.md)

“Two migration options discussed, decision pending” merits retention without creating accepted work or facts. Preserve topic, scope, differing views and access to originals. Distinguish hypotheses, conclusions and open questions. Route missed commitments or facts through [alignment](alignment.en.md) as proposals to [Work](conscious-work.en.md) or [World](world.en.md).

## One summary version

```mermaid
stateDiagram-v2
    [*] --> Candidate: saved response
    Candidate --> Published: validated swap
    Candidate --> Omitted: verified no retention
    Candidate --> Discarded: rejected or stale
    Published --> Invalid: source changed
    Published --> Retired: replaced or evicted
    Invalid --> Retired: repaired or withdrawn
```

- At batch completion, imminent exit or idle, [Maintenance](maintenance.en.md) selects new and invalidated ranges. Prefer work before exit. Retain unfinished ranges for catch-up while allowing [Context](context.en.md) to exit safely. Supply only the current segment, essential prior context on this topic and verifiable references. With nothing worth retaining commit just a segment disposition.
- A saved response defines the Candidate. Summary checks topic boundaries, citations, permissions, current revisions and size, then swaps the pointer with the segment receipt atomically. Trace combined summaries back to original spans, preserving disagreements and gaps. Retire predecessors only upon successful replacement. Maintenance handles bounded format repair. Recompute only conflicting segments. Valid prior versions remain available on failure.
- Withdrawal, correction or dependency mismatch immediately blocks affected versions even before invalidation events are consumed. Repairs create new candidates. Never revive terminal versions. On restart check pointers, originals and segment receipts. Rebuild missing material from [Log](log.en.md). Resummarization cannot reinstate expired constraints.

**Forced segment receipts.** Published identifies processed ranges, source revisions, request mapping and summary version. If segment review establishes that no background needs retention, commit Omitted with its specific evidence and skip creating an empty summary. Both outcomes must pass the same original, grant, coverage and gap checks before [Context](context.en.md) settles the corresponding ranges atomically. Empty results without scope, consolidation, Restore output and Discarded never qualify. Determine missing pages independently from each actual payload.

**Acceptance.** Receive a migration hold during consolidation. The old candidate cannot overwrite the new revision. Another topic can publish independently. After repair distinguish the initial discussion, subsequent instruction and actual task progress.
