# WP02 v3 · Working memory and entity review record

[中文](record.zh-CN.md) · [Plan](plan.en.md) · [Design](../../architecture/README.en.md) · [Previous round](../2026-12-21-issue4-detail/record.en.md) · [#4][i] · [PR #8][p]

2026-12-21 Hong Kong. ExplodeCode6324/secretary-rust-core, codex/issue4-wp02-architecture continues from 36717b633eaf43b041c8cb7ebb98929bf4d13b6c targeting main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Master requested automatic working memory, alignment with originals, segmented maintenance, soft reset and World entity routing in docs/architecture. Detailed field design awaits Master's confirmation.

## Evidence and ownership

- gh pr view, gh issue view, git status and git rev-parse checked the PR, #4 and worktree. Reused the [audit](../../audit/README.md) and previous archive checks. Compared old main 6b12f725 and freeze 0fd78858 via git show and git grep. Legacy [projection][projection], [alignment][alignment] and [scheduling][idle] support tiers and independent sweeps. The inspected paths did not establish a complete automatic near-empty reset after 4 hours. Treat reset, early restoration, decay and live discovery as target specifications.
- Claude Code plan review returned CHANGES_REQUIRED. Added live discovery, unknown handling, scenarios and bidirectional wording. Second CHANGES_REQUIRED resolved by matching authority and permissions, then PASS. Three subagents wrote A, B and C. Codex wrote D, integrated E and checked callers. Local workflow edits and Finder files preserved.

## Specification checks

| Scenario | Contracts and fault walkthrough |
|---|---|
| Restore after three months | D07, D09, N19–N21. Separate protection and attention. Outstanding items, missing segments, unlinked date change, independent alignment and revalidation |
| Idle reset | D05, D06, D17, N14–N15, N22. Input races, power loss at switch, no forced eviction during degradation and actual request gaps |
| Academician Chen on WeChat | D08, D18, N23–N24. Ambiguity, custody, failed probes, account changes, unknown effect and original target verification |

Python checks legacy tools, rules, states, references, bilingual structure, code, numbers and privacy markers. Mermaid 11 parses diagrams. git diff --check checks whitespace. The first link pass found both pending record files, rechecked after writing. WP01 §3 budget and recovery, receipts, usage and paging, actual request evidence and measurement boundaries still apply. Document walkthroughs only. No product model runs, device or account operations, Rust tests or fault injection. WP03 verifies effectiveness.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[projection]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/memory-state.ts#L94-L154
[alignment]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md#L106-L136
[idle]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/memory-maintenance.ts#L241-L264

## Candidate acceptance

Claude Code reviewed 247e7bb56c69faba97bc7eb4ea0387d2311ec49d against #4, WP01 §3, the 57-file diffstat from 36717b6 and all 77 files changed from main. Reviewed state diagrams and guards, language parity, protection, alignment, reset interruption, probing, authorization and recovery with no blockers. Verdict PASS_PENDING_CI. No required checks on main and zero Actions workflows. The reviewer did not independently execute tool checks.

During a source recheck zsh interpreted a colon after a revision variable as a modifier. Rechecked both versions using braces. Replaced a stale client operation name with conscious.resolve and documented work and entity access. Final checks covered 32 bilingual architecture pairs, 22 module specifications, 18 decisions, 24 assertions, 26 Mermaid blocks, 950 relative paths and 14 legacy file references with no errors. Used the prior Git Data API path with verified trees and commits and a non-force fast-forward. See [PR #8][p] and [#4][i] for independent incremental review and final SHA. Hold the draft for Master.
