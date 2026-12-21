# WP02 v7 · Architecture supplement before WP03

[中文](plan.zh-CN.md) · [#4][i] · [#5][w]

secretary-rust-core, codex/issue4-wp02-supplement → main at 8addee0316c7bff0ed76949e66a19d1e44d60270. Apply the 2026-12-21 addendum in #4 to existing bilingual architecture and acceptance candidates. Keep #4 closed and hand off scheduling to #5. Specification only, product NOT_TESTED.

## Four packages and acceptance

1. A1, A2, R2, B2, B10. Context, Provider, Runtime, Settings, runtime fields and foundation cases. Check actual visible stable prefixes, revisioned deltas on a single window, forced-trim health and disabled semantics, and explicit authorization of fresh calls after unsent expiry. Preserve group order, provenance, cumulative allowance and uncertain attempts across restarts.
2. A3, A4, R3, R5, B4, B7, B8. Main, Work, alignment, soft reset, notification, client, Main fields, continuation and memory cases. Check single acceptance, separate turns, original unit coverage, dispute review, unanswered question isolation and assessment clearance.
3. R1, B8, B12b. Task, Execution, Action, Scope, Executor, World, scheduling, dispatch and operation cases. Check repeated edits for one deliverable, one-shot effects, uncertainty isolation and headless credential recovery.
4. A5, A6, R4 and integration. Storage, logical request, paging, diagnostics, observation, measurement, first trial, decisions, invariants and index. Check low space in open segments, authoritative write failure, short reads and WAL progress, backup closure and consistent pre-upgrade backup, failure recovery and rejection of incompatible writes by old binaries. Specify protocols at WP05 and verify prefixes and commitment acceptance costs in the WP06 trial.

Work in parallel by file. Share conscious_update → Work.accept, separate turns for independent inputs and incremental changes to current Residency. Package 4 checks all interfaces and cases after integration. Assign one writer per file. Explain sole ownership, evidence, restart and recovery for any new durable fact. Avoid duplicating derivable authority.

Recheck WP01 and pinned legacy code, separating evidence, counterexamples and untested behavior. Record decisions, boundaries and recovery cases for A1–A6, the six B items and R1–R5. Check bilingual fields, links, diagrams, case IDs, legacy mappings and diffs. Obtain Claude Code advice first, then independent agy judgment and synthesis. Provide a PR and handoff references for Master review. This round has no merge authorization.

Check remote main against the stated base first. For B8 package 2 owns intake and assessment, package 3 owns dispatch and A1 cases. Recompute the subjects and denominators of 89.36%, 5.76%, 51.84% and 127×.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
