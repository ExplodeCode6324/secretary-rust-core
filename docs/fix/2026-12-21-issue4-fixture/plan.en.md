# WP02 · Fixture observation design

[中文](plan.zh-CN.md) · [#4][i] · [PR #8][p] · [WP03][w]

Master confirmed v4 and requested fixture mode before final review. Continue secretary-rust-core branch codex/issue4-wp02-architecture from 4af399bd19ced2b820194202b8a0afadc728f20e against main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Use #4, #5 and current contracts. Only bilingual specifications and records under docs/architecture and docs/fix.

1. Define the fixture contract first. Use normal input, answer delivery and read-only tracing in an isolated domain. Reconnect by causal keys and watermarks. Specify authority, permissions, gaps, withdrawal, backpressure and non-interference. Separate runner, host and grading.
2. With that contract, draft module logs and WP03 candidate cases in parallel. Cover 22 modules and infrastructure, protection and recovery, measurement and gaps. Expand by condition including the earliest path. One editor integrates entry points, measurement, decisions, index and records serially.
3. Check sources, bilingual parity, modules and case IDs, diagrams, links, sensitive data and diff. Claude Code independently reviews plan, candidate and deltas. Correct errors in follow-up documentation commits. Update PR and #5 for Master’s final review. No implementation, experiment, instance or data changes, benchmark repository edits, merge or closure.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5

**Boundary.** The WP03 shared Fixture Helper serves isolated module tests only. Fixture mode forbids direct state writes, special business branches and private read interfaces. Follow authorized logs only through existing protocols. Filter sensitive material first, bound buffers, expose gaps on overflow and avoid waiting for observers. WP02 proposes cases only. #5 references the same set and owns finalization.
