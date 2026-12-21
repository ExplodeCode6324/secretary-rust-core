# WP02 v2 · Detailed design and verification

[中文](record.zh-CN.md) · [Plan](plan.en.md) · [Architecture](../../architecture/README.en.md) · [Prior evidence](../2026-12-21-issue4-wp02/record.en.md) · [#4][i] · [PR #8][p]

2026-12-21 Hong Kong. ExplodeCode6324/secretary-rust-core, codex/issue4-wp02-architecture → main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Master found 517cde48cea815d99056b0148d288b00c165b5b7 too brief, approved reorganization into decisions, system, modules and contracts, required model awareness of trimming and delegated item naming. The docs/architecture exception remains. Prior review does not cover this revision. First detailed design commit 7980380ef5375345cca8debb2b998e5be812c382.

## Execution and boundaries

- Read #4 and PR #8 via GitHub. Verified revisions via git fetch origin main, git rev-parse and gh pr view. Reused prior checks of the same archive without copying originals again. git show and git diff rechecked main-tools.ts, instructions.ts and catalogs at both revisions. Identical names imply no behavioral equivalence. An earlier shell expansion interpreted the colon as a modifier, corrected with braces around SHA. No regrading or active experiment access.
- Claude Code plan review CHANGES_REQUIRED. Added WP01 §3 row coverage, degradation entry and clearance, prohibition of mixed forced steps and recovery when safe eviction falls short. Bilingual re-review PASS. Adopted path wording suggestions. Three subagents used the Main template and shared tools to deliver history and context, items and knowledge, and delegated execution. Codex authored remaining modules, system and contracts and integrated them. Preserved local workflow edits and Finder files.
- D07 selects conscious naming with durable independent Items and optional Board. D03 delegates third-party sends to Task and retains local notices. D06 exposes current trimming and remaining gaps directly to the model. Moved old combined chapters into corresponding specifications. Changed only links in prior records. No Rust implementation or real-model instruction-following verification.

## Specification checks

| #4 decision | Principal checks |
|---|---|
| 1, 2, 9 | Dependencies, authority table, settings, Log, offline restore. N01, N02, N07, N10, N18 |
| 3, 4, 7, 10 | Requests 100–102, validation, prompts, provenance, corrections and board failure. N03–N05, N09, N14, N15, N17 |
| 5, 6, 11 | Waits, controls, dispatch, approvals, holds and release. N06–N08, N11–N13, N16, N18 |
| 8 | Client, direct administration, health and measurement. N08, N10, N11, N14 |

Python compared both source versions for 16 old tools, 26 rules and 44 states across 8 families. Checked 27 specification pairs, 16 decisions, 14 Main tools, 8 native Task tools, N01–N18 and T01–T14. Checked relative paths, pinned blobs, code blocks, JSON, numbers, headings, tables, privacy markers and git diff --check. Cross-checked terminology and behavior by chapter. Covered WP01 §3 budget and recovery, eviction, routing and receipts, usage and pages, retrieval and wire binding, and performance measurement. These are document checks and walkthroughs. WP03 retains empirical verification.

Independent review is commit-specific. Link the final revision and verdict through [PR #8][p] and [#4][i]. For Master's discussion only. No merge, deployment or issue closure authorized.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8

## Candidate review

Claude Code returned CHANGES_REQUIRED on 75a82cbae632638efb414e234c916fd3a923e73d. N12 covered parking without ownership, durable counting and authorized resumption. For WP01 arm 19, specify durable debits, grant authorities, resuming the original step and duplicate grant checks for Main, Execution and Maintenance. Separate per-call retry limits from allowances across calls and define successor maintenance jobs.

The initial push encountered an HTTP/2 transport error. The GitHub Git Data API path checks parents, trees and commit IDs and fast-forwards the existing draft branch without force.

Claude Code reviewed 06521b451bc45afba41642179663bd65edf8e349 against #4, WP01 §3, Master's requirements, first review and bilingual texts. Quota blocker resolved, PASS_PENDING_CI. The review summary's 67 refers to the diffstat from the initial draft. The input contained all 63 files changed from main. Verified no required checks on main, no Actions workflows and no candidate checks. Adopted all three nonblocking suggestions. Main represents multiple dependencies and slot waits, Allowance includes its predecessor, and Settings defines default-off preauthorization and application service command responsibilities. The delta receives separate review with exact commit and verdict on [PR #8][p].
