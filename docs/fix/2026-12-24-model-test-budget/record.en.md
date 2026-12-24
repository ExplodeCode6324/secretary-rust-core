# Model testing budget

[中文](record.zh-CN.md) · [Workflow PR](https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fmodel-test-budget+base%3Amain) · `ExplodeCode6324/secretary-rust-core` · `codex/model-test-budget` → `main`

## Plan and execution

Master requested uncapped budgets for authorized model testing and notification of actual quota shortages. Two commits start from `main@2514818c41257ff872f3a94f1d3b49d8cd256cfc`.

1. Verified the merge commit for [PR #29](https://github.com/ExplodeCode6324/secretary-rust-core/pull/29) and [main CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51485551740) through the GitHub API. Ubuntu and macOS both passed. Commit `0a5cd541` updates only the #14 WP05 status in the [index](../README.md).
2. Defined the budget rule in [Risk-based testing](../../../workflows/testing.md). Step 5 of [Regular development](../../../workflows/development.md) links to it. The isolated benchmark paragraph clarifies experiment limits and quota reporting. Added and indexed this record.

## Clause checks

Line numbers refer to the revised Chinese / English text. Development lines 23 / 58 retain the authorization requirement for live calls. All five checks agree with the isolated benchmark requirements on lines 34 / 69.

| Case | Testing lines | Decision and isolated benchmark check |
| --- | --- | --- |
| Authorized debugging or reruns | 24 / 55 | No budget cap on cost, calls or total tokens, no per-call approval and no reduction in coverage. Check business and experiment limits before running. |
| Insufficient provider quota | 24 / 55 | Notify Master and record actual runs, available usage and reasons for missing coverage. |
| In-flight or uncertain request | 26 / 57 | Check the original attempt by request ID. The budget rule does not authorize resending. Retest fixes in a fresh isolated run. |
| Unauthorized calls or model changes | 26 / 57 | Keep the approved model matrix and live scope. Default tests and CI make no live calls. |
| Per-case limits | 26 / 57 | Keep context, output and retry limits and requirements to send once and reuse the result. |

## Review and rollback

Claude Code reached its quota. Gemini App supplied read-only advice. Local agy assessed each draft independently before checking the advice point by point. SHA-256 prefixes below identify the Chinese / English drafts.

- `57fc7d06` / `27c6eeba` · `CHANGES_REQUIRED`. Clarified authorization, quota notification and uncertain attempts, separated the closeout commit and expanded the checks to five cases.
- `59bed2ec` / `1f0319f7` · `CHANGES_REQUIRED`. Corrected the baseline WP05 row to line 43 and covered adjacent-line conflicts on rollback.
- `104e6feb` / `dd13f6b6` · `PASS_PENDING_CI`. The reviewer verified the revisions against both workflows, the index and the bilingual plan.

Checked bilingual consistency, relative links and the scope of each commit. `git diff --check` passed. This documentation change required no model experiment or data migration. The workflow PR carries the candidate SHA, independent report and CI results.

If approved for merge, keep both commits without squashing. Use `git revert` on the second commit alone to preserve the WP05 status. If reverting only the first causes an adjacent-line conflict, restore only the original WP05 status cell, keep the new entry and verify both rows.
