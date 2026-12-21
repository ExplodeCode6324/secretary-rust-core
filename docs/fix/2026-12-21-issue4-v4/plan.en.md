# WP02 v4 · Audit revisions, initial interfaces and early acceptance

[中文](plan.zh-CN.md) · [#4][i] · [PR #8][p] · [WP03 #5][w]

secretary-rust-core, codex/issue4-wp02-architecture continues from 914f527809cf0deb3ca83d767f669c7a2c996864 targeting main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Under Master's latest approval of audit follow-up 1–3 plus annotation of point 4 with expanded acceptance scenarios in #5, draft bilingual design, initial fields and acceptance in docs/architecture with docs/fix records. Annotate #5 with sequencing and case requirements as candidates for WP03. Defer built-in benchmark, fix and test modes. No implementation issues, code, merge or closure.

## Scope, order and acceptance

Check Master's 914f527 audit and follow-up, #2, #4, #5, WP01 and v3. Work concurrently with shared identity and ownership rules in disjoint files. E integrates after all packages.

- A · A1/A2 revise Task, Execution, Scope, Action and Scheduler. Cover unlinked corrections, final release, business authorization deduplication, concurrency, completed, unknown, partial fulfillment and fresh authorization. Clarify clocks and first occurrence.
- B · A3/A4 revise Main, Runtime, Context, settings and notifications. Check rebinding or normal end, cross-turn exchanges, nonterminal questions and partial feedback, denied approval, idle and independent limits. A writes shared Execution. E checks the handoff.
- C · WP04–WP07 initial fields and interfaces with real read/write boundaries, types and nullability, keys and revisions, ownership, transactions, errors, pagination, invalidation, recovery and minimal Work. Match A/B semantics without freezing later storage implementation.
- D · Stage #5 candidate cases separately in docs/architecture/acceptance for WP03 to finalize. Issues link to the same bilingual set. WP02 decides only behavior and assertions. Cover the acceptance entry, three trial paths, T01–T14, N01–N24 and audit counterexamples. Map stable cases to candidate packages. Specify initial state, predicates, independent true and false cases, boundaries, injection, restart, replay, recovery, assertions and evidence. A covers A1/A2 and B covers A3/A4, aiming to cover each condition of every decision. Include repeated takeover, slot fairness and quota contention.
- E · Sync decisions, contracts, diagrams, authority and links. Check bilingual structure and meaning, field references, unique scenarios and branch coverage, versions, links, Mermaid, privacy and git diff. Claude Code reviews plan, exact candidate and subsequent deltas. Link PR and #5, notify Master. Correct via follow-up commits without runtime changes. Tests are proposed requirements, not empirical passes.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
