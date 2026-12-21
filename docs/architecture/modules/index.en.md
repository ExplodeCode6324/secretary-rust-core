# Index · Rebuildable retrieval

[Architecture](../README.en.md) · [中文](index.zh-CN.md) · [Decisions D04, D09](../decisions/architecture-decisions.en.md)

Index writes search projections, progress and published generations only. [Log](log.en.md) enumeration and original pages and [World](world.en.md) lookups by fact ID or structured key require no Index. The first usable release can operate without search services. Index cannot correct facts, grant access, certify maintenance or authorize eviction.

## Visible capability and source checks

[Main](main.en.md) registers `log_recall(query, filters?, cursor?, limit?)` when a usable generation and corresponding read rights exist. Restrict search to permitted streams, sessions, tasks, executions and time ranges. Return World results only via `world_search` so unaccepted historical statements cannot appear as facts. Retrieval runs no autonomous Agent and adds no action tools.

```rust
enum Engine { Lexical, Vector }
struct Generation {
    id: GenerationId, engine: Engine, config: Revision,
    through: EventSeq, excluded: Vec<ExclusionRef>,
}
struct Hit { object: ObjectRef, rev: Revision, source: SourceSpan, rank: u32 }
struct Page {
    generation: GenerationId, through: EventSeq, requested: EventSeq,
    gaps: Vec<RangeRef>, hits: Vec<Hit>, next: Option<Cursor>,
}
```

1. Pin grants, visibility epoch, query digest, configuration, generation, processing bound and requested source bound on first query. Freeze candidate order against that snapshot. Break score ties by stable object ID, revision and span. Keep a bounded result snapshot or immutable read generation. Bind the cursor to the last scanned position. Never join generations. Mark capped result sets and suggest narrower filters.
2. Before returning hits verify identity, revision, permission and withdrawal at the source. Check current applicability for live facts. Avoid exposing stale, withdrawn, corrupt or unauthorized content through snippets, summaries, caches or counts. On changed visibility or grant scope or expired snapshot return `ResyncRequired`, clear old pages and query again. Empty pages must advance or end explicitly.
3. A hit is a locator only. Under the [Context instructions](context.en.md) the model uses `log_read` to verify required spans. With absent semantic recall, no hits or lagging coverage, use `log_list` for direct enumeration. No usable generation returns `Unavailable`. [Measure](../contracts/measurement.en.md) candidates, authorized reads, actual request inclusion and final citations separately.

## Build, catch-up and publication

Index tracks progress independently per domain, engine and source stream. Consume committed events in transaction-aligned batches. A contiguous watermark means every relevant change through that point was checked. List known exclusions separately. Scanning can advance farther than the watermark, but uncovered gaps cannot count as coverage.

| Index operation | Preconditions and commit | Recovery |
|---|---|---|
| `build` | For absence, format change or corruption, build an unpublished generation from a pinned source snapshot. Identify active and staging generations separately. Serve the old one only while verifiable and compatible | Verify source and build versions and resume committed progress. Discard and rebuild staging on uncertainty |
| `advance` | Idempotent updates by object, revision and source span. Remove superseded hits on correction, tombstone withdrawals. Atomically commit changes, watermark, exclusions, event and receipt. Reject regression | Inspect batch key and watermark on crash. Fill uncommitted batches. Damaged sources leave a gap and notify the owner. Never skip silently |
| `swap` | Check membership, revisions, gaps and sample reads through the pinned bound. Compare active revision and prevent watermark regression for the same configuration. Atomically switch the pointer, retaining old generations with readers | Resolve unclear commits by receipt and pointer. Never mutate retired generations. Collect only after readers and backups release them |

Evaluate local SQLite FTS5 first for lexical queries. Vector retrieval requires evidence on semantic coverage gains, cost and data boundaries. Compute outside write transactions. Publish any separate files as immutable objects before installing generation references in a [SQLite transaction](../system/persistence.en.md). Until cutover the active readable generation continues to serve.

**Fault and acceptance.** Advancing backlog alone is lag. A hard error or stalled deadline causes [Supervisor](../contracts/diagnostics.en.md) degradation and disables forced eviction. Keep direct reads and safe eviction. Withdraw a source after the first page and pause indexing. The old cursor must expire. Direct reads must withhold withdrawn text while unrelated originals remain available. After repair verify the failing path, advance a backlogged batch and check watermark and deduplication before restoring health under its rules. Confirm subsequent pages exclude withdrawn hits.
