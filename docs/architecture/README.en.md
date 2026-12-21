# Secretary · Rust Core architecture

[中文](README.md) · [Design issue #4][issue] · [Evidence WP01](../audit/README.en.md) · [Work record](../fix/2026-12-21-issue4-wp02/record.en.md)

**WP02 v1 · Design specification.** The revision merged into main establishes the formal baseline. Cite commit SHA, chapter and assertion ID together. This document defines intended behavior. [WP03][wp3] will schedule verification of implementation and effectiveness.

**Main preserves conversational identity, traceable history and outstanding obligations.** Each model request carries the material needed now. Even if a task loses contact, maintenance stalls or a window fills, Master can inspect what Secretary accepted, how far it got and what evidence is missing.

| Start with a question | Specification and #4 decisions |
|---|---|
| Which record is authoritative across power failure or replacement? | [Authority, transactions, history, settings and restore](storage.en.md) · 1, 2, 9 |
| When can originals leave a request and who keeps commitments? | [Memory, residency and request budget](memory.en.md) · 3, 4, 7, 10 |
| How does a call, delegation or wake complete? | [Runtime, state machines and evidence](runtime.en.md) · 5, 6, 11 |
| What still works during faults and how is recovery proven? | [Faults, clients and N01–N12](acceptance.en.md) · 5, 8, 11 |
| Which guarantees carry forward? | [26 legacy rules and 8 machine families](legacy.en.md) |

## Process and dependencies

```mermaid
flowchart TD
  UI["TUI / Local API"] --> App["Application commands & queries"]
  App --> Main
  App --> Scheduler
  Scheduler --> Work["Task / Execution / Schedule"]
  Main --> Runtime["AgentRuntime"]
  Work --> Executor["Executor port"]
  Executor --> Runtime
  Executor --> External["External agent / program"]
  Runtime --> Context
  Runtime --> Provider["Provider port"]
  Runtime --> Action
  Main --> Ledger
  Context --> Log
  Context -.-> Views["World / Consciousness / Index"]
  Views -.-> Log
  App --> Unit["UnitOfWork"]
  Unit --> Store["SQLite WAL + CAS"]
```

Arrows show calls or data needs on major paths. Dashed edges indicate optional reads. All writes follow the [ownership table](storage.en.md).

| Layer | Allowed direction and exclusions |
|---|---|
| Composition and application | Inject ports, coordinate domain commands and assemble UnitOfWork. UI, automation, maintenance and Scheduler enter through commands. Independent project, build, CI, settings and data domains. Separate development and production. Old system for offline reference only |
| Domain | Depend on types, pure rules and explicit snapshots. Exchange IDs, revisions and evidence through application commands. No cross-writes, adapter dependencies or callbacks awaited in transactions |
| Runtime | Requires direct Log reads, Context, Call, Settings and controlled tool interfaces. Inference requires a working Provider. Native Executor reuses runtime, which has no Main or scheduling dependency. External launch and control require Action |
| Infrastructure | SQLite, CAS and adapters implement inward-defined ports. Store never calls a model. Optional maintenance consumes committed changes independently. Startup does not await views, indexes, executor registration or external services |

Rust uses data-bearing enums for waits and continuations, with private constructors guarding transitions. Rebuildable projections may be discarded. Recover from current rows, outstanding indexes and references without replaying history before every action. One writer orders acceptance and dispatch. External execution remains outside local atomicity.

## A path across modules

1. Master asks to send a list to a named recipient tomorrow morning and report back. Acceptance returns the Input ID. When Main commits, Ledger records delivery and reporting separately. Schedule registers the due action. A promise alone cannot establish scheduling.
2. Main delegates preparation. Task records list criteria and Execution defaults to the native executor. For a designated external agent a satisfactory list can complete preparation. TaskLog keeps the artifact and MainLog references the result. After eviction Main can still locate the original recipient instruction through Ledger and Log.
3. The due trigger creates one input. Main checks subsequent corrections and current authority. Persist the send Action before delivery. On disconnect Main can answer other questions and explain uncertainty. It cannot repeat delivery or claim fulfillment.
4. After restart use the original operation to check channel evidence, recipient and content. If accepted under the agreed terms, record effect and publish the report to Master. Ledger settles against both proofs. If the channel cannot establish the outcome, preserve uncertainty and the verification entry. These steps survive permanent board loss.

## How evidence changes the decisions

[WP01](../audit/README.en.md) separates old main, the tested freeze and other historical results. See [legacy rules](legacy.en.md) for exact sources. Carry measurable costs and reliability from [old plan #150][old] into acceptance. Retire renaming, migration and old entry sequencing from [#151][split].

| Observation | Decision |
|---|---|
| B01–B02b, B11 · 36 blocked arms have different first causes. Other batches stay separate | Split quota yield, uncertain transport and uncertain effects, N02, N06, N12 |
| B04, B05, B05a · 28 of 29 evictions mixed both modes. Summary commits and answer-time use differ | Forced eviction relaxes only recent-history protection. Recompute on health change. Evidence maintenance and requests separately, N03–N05 |
| B03, B05b, B09, B10 · Cache statistics, truncation, host and judge gaps | Per-field provenance, complete snapshot paging and independent grading, N10 |
| B06–B08 · Repeated targets, mismatched tool permissions and in-flight drift | Verify per target, declare real capabilities and separate requests by watermark, N06–N07 |
| [X01–X05](../audit/cases.en.md) · Discovery, reads and correct answers have distinct counterexamples | Separate exposure from reads and check corrections as of the relevant time. N03 and N09 do not guarantee answer quality |
| [P01–P05](../audit/performance.en.md) · Service waits, estimation gaps, retries and local amplification | Put stable instructions and tools before changing views and turn content subject to protocol. Share immutable sources and measure actual prefixes and writes, N05, N11, N12 |

## Open evidence needs

These do not change initial ownership, ports or recovery. [WP03][wp3] schedules implementation and experiments. Revisit only affected decisions if later evidence contradicts a guarantee.

| Scope | Owner and evidence needed |
|---|---|
| First model and external executor | Provider / Executor implementers select versions after verifying wire payloads, stopping, permissions, native continuation and lost-contact checks |
| Recent protection, segmentation, health deadlines and queue shares | Runtime / Context owners calibrate against small windows, long backlogs and Main wait distributions. Preserve protocol and degraded-mode limits |
| Retrieval and memory benefit | Memory and benchmark owners compare same-version direct reads, correction counterexamples and incremental cost before selecting FTS5, vector or summary strategies |
| Storage optimization and peripheral workflows | Storage owner uses cold reopen, restore and write amplification to choose checkpoint granularity. Client owner schedules attachments, push and GUI against actual use and permission checks |

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[old]: https://github.com/ExplodeCode6324/Secretary/issues/150
[split]: https://github.com/ExplodeCode6324/Secretary/issues/151
