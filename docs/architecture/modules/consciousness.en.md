# Consciousness · Self-maintaining working memory

[Architecture](../README.en.md) · [中文](consciousness.zh-CN.md) · [Decision D07](../decisions/architecture-decisions.en.md)

Master discusses two designs, asks to revisit them next month and says “hold off on migration”. The follow-up belongs in work, the comparison in a summary and the exact quote in an excerpt. Follow-up survives without Master tending a list. If the hold restricts actual operations, preserve that constraint with the work scope too. Releasing the excerpt cannot lift it.

## Logical segments and ownership

Use independent revisions within one [store](../system/persistence.en.md). Compose on demand. Each publisher checks affected objects and dependency versions and commits changes, events and receipts together. Recompute only conflicting segments.

| Segment | Sole writer and responsibility | Inputs and fault scope |
|---|---|---|
| [Work](conscious-work.en.md) | `conscious::work` stores matters, obligations, grounds, deadlines and next attention | Acceptance, corrections, task progress and reporting. Fully queryable with semantic maintenance off |
| [Summary](conscious-summary.en.md) | `conscious::summary` publishes recent context by topic | Generated in segments from originals. Failure preserves verifiable prior versions and gaps |
| [Excerpt](conscious-excerpt.en.md) | `conscious::excerpt` selects short-lived original spans | Triggered by imminent exit or changed relevance. Read originals directly after loss |
| Metadata | `conscious::metadata` maintains attention and reverse links from sources to derivatives | Rebuild from committed events and segment evidence. Cannot change obligations or certify review coverage |

[Maintenance](maintenance.en.md) owns segmented jobs, coverage and correction. [Alignment](alignment.en.md) proposes repairs. Only segment owners publish results. [Context](context.en.md) controls actual request contents and exit. Maintenance failure cannot block ordinary exit.

## Attention state machine

```mermaid
stateDiagram-v2
    [*] --> Active
    Active --> Quiet: idle
    Quiet --> Minimal: still idle
    Minimal --> Evicted: eligible and cold
    Quiet --> Active: relevant again
    Minimal --> Active: relevant again
    Evicted --> Active: restored and verified
```

- Metadata applies versioned [settings](settings.en.md) per segment from the latest material change or real use. Step down at increasing idle thresholds only when unrelated to current work. Prefer full content in Active, a brief account in Quiet, only topic and source access in Minimal. Evicted leaves the working view. Calibrate thresholds later. Excerpts use [short retention](conscious-excerpt.en.md) with direct release.
- Count distinct committed citations in replies, decision evidence or accepted work. Injection, paging, model repetition, scans, rewriting and restarts never refresh use. Linked input or attention due can trigger targeted restoration without fabricating use. Repeated activation alone cannot extend retention.
- Recheck latest use and Work revision before demotion. Protected Open work stops at Minimal with queryable remaining obligations and attention access. Mask corrected values until repaired. Rebuild using original event times. When uncertain retain protection and flag review. Never infer completion.

## Request budget and recovery

Reserve current constraints, remaining criteria and unresolved operation identities first. Allocate targets and caps per segment, lending unused capacity until the next assembly. Within each segment prefer relevance, approaching deadlines, recent use and stable identity in order. Omit optional excerpts first on overflow, then shorten unrelated summaries and finally fold unrelated work into authorized omission counts and page access. Context pages or parks when required evidence cannot fit. Request omissions never change attention.

Validate sources, permissions and revisions per entry and record versions actually included. Flag gaps and restrict forced eviction under the [health contract](../contracts/diagnostics.en.md). After losing all derived material read Work and Log first, then rebuild by revision. [Soft reset](soft-reset.en.md) reorganizes the window without resetting decay clocks or losing pending work.

**Acceptance.** Inject background repeatedly without real use and verify decay. Replay a cited reply and count one use. Disable maintenance and clear derived segments. Restart and still enumerate next month's review and the grounds for the migration hold.
