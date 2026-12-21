# WP02 v6 · Primary review revisions and runtime logs

[中文](plan.zh-CN.md) · [#4][i] · [PR #8][p] · [Primary review][r]

Continue secretary-rust-core branch codex/issue4-wp02-architecture from 92c59905df4ca17905aaaca5dd979edd2b5ef3f9 against main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Master confirmed B1–B5 revisions, no per-read approval for pure reads, clearance after forced crop maintenance, relaxed per-boot alerts and tiered normal and fixture logging. Update only docs/architecture and docs/fix. Merge #8 after successful review and clean its branch. #9 awaits separate final review.

## Work and acceptance

Four packages can proceed in parallel on disjoint files. Integrate interfaces and references last. Each package covers bilingual conditions, boundaries, failures, restart and recovery cases.

1. Main, Task, Notification and dispatch cases. Resolve creating inputs and unrelated free text by scope with conservative holds and clearance when models are unavailable, retaining corrections and uncertainty. Freeze grant items and occurrences. Test concurrency, changed keys, restatements and explicit additions.
2. Context, segmented maintenance, soft reset and foundation cases. Persist pending forced spans independently of temporary inclusion. Count commits per boot with configurable initial thresholds of 10 for warning and 20 for recommended maintenance shutdown. Never stop automatically. Cover withdrawal, partial failure and disabled semantics.
3. Action, Runtime, Executor, Settings and operation cases. Authorized pure reads need no approval. Recheck each page. Only effect-free reads outside transactions qualify for safe retry. Convert relative durations into instance deadlines.
4. Contracts, fields, client and logs. Separate submission, administration and observation grants. Redact ordinary logs. Offer authorized model output in fixture, distinguishing provider results, tools and published answers. Bind Detail to source dependencies and scope. Hide detail_seq externally and deduplicate by opaque identity. Test withdrawal, deduplication, backpressure, terminal and disconnected operation. Align decisions, invariants, ownership tables and remaining findings.
   Both profiles cap each segment at 16 MiB and rotate before writes on size, UTC day or boot changes. Chunk oversized items and resume across segments. Master manages capacity. No quota eviction, expiry, automatic deletion or overwrite. Verify warnings and gaps on interruption, missing segments and full disk.

Check #4, #5, original review, changes, bilingual parity, IDs, links, Mermaid, legacy mappings and git diff --check. Obtain Claude Code advice first. Record independent agy assessment before synthesis. Review follow-up corrections incrementally. Design only, no product or live-model tests or instance changes.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[r]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8#issuecomment-7912340964
