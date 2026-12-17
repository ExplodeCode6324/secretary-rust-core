# PR #6: Design goals and workflow corrections

## Scope and versions

- Repository: `ExplodeCode6324/secretary-rust-core`.
- Working branch: `codex/rust-workflows`; target branch: `main`.
- PR: [#6](https://github.com/ExplodeCode6324/secretary-rust-core/pull/6).
- Change baseline: `745f15b9743583fbb71a69e8fb87409462c39da7`; target branch baseline: `0c11b27f955226e97ea42adbc77a27b02ceda97c`.
- Master accepted the preceding review and authorized correcting the README wording and identified errors. WP01 will start later.

## Plan

1. Clarify capability inheritance, Main continuity, independent Context eviction, authoritative state, runtime/executor responsibilities, Rust guarantees, and model responsibilities. Add long-term control of personal data.
2. Correct resource links, add the work-record entry point, remove legacy batch requirements, fixed model matrices, and inapplicable hard-coded validation commands, and define acceptance for documentation tasks.
3. Preserve registered independent reviewers, Master's final review, and merge authorization. Do not request the same valid authorization twice. Pin historical resources to immutable commits and state their purposes.
4. Check Markdown, relative links, bilingual consistency, and scope; update the existing PR and point the WP01/WP02 product-goal references to the resulting commit.

## Implementation and validation

This round changes 10 Markdown documents: 7 existing PR files and 3 new files for the work-record entry point and this round's Chinese and English records.

- The README contains seven corresponding Chinese and English rewrite goals, preserves the AYNIX naming section, and links existing work packages as the detailed design and acceptance entry points.
- AGENTS and the development and review workflows correct resource navigation, remove obsolete batch requirements and inapplicable command prerequisites, and define documentation acceptance and continuation under valid authorization. The original Chinese coordinator/executor responsibilities are preserved verbatim.
- Resources pin the formal benchmark and historical main commits and distinguish current-state research, interpretation of historical results, and private evidence archives. The agent registry and agile workflow receive only matching English text and formatting; responsibilities, invocation methods, and agile-instance semantics retain their original meaning.
- The new `docs/fix/README.md` defines naming, status indexing, and archiving. This round's records combine the plan, implementation, validation, and review status.

Validation results:

1. Git blob hashes confirm that the original snapshot matches the remote baseline contents.
2. Temporary Python document checks cover 10 Markdown files, 36 relative links, UTF-8/LF, final newlines, trailing whitespace, obsolete references, and the change set. The final check passes. The first format check found a missing final newline in the original agile document; adding its English section also corrected it.
3. A programmatic comparison confirms that the original Chinese coordinator/executor responsibilities are unchanged. Manual and independent subagent cross-checks confirm matching goals, authorization boundaries, and acceptance semantics in both languages.
4. `git diff --no-index --stat` compares the baseline with the candidate and confirms a documentation-only change set. Extra trailing blank lines found by `git diff --no-index --check` were removed, and the repeated whitespace check passes. WP01, program compilation, and model benchmarks are outside this round's execution scope.

Publication uses the existing PR branch with a baseline SHA check, and updates the product-goal references in #3 and #4 to this commit. The final commit is identifiable in PR #6's commit history.

## Review and delivery status

Documentation changes, static checks, and content cross-checks are complete. The current working environment does not provide the registered Claude Code / agy CLIs; the subagent content cross-check does not replace a registered reviewer's formal conclusion. Formal independent review, Master's final acceptance, and merging remain governed by the [review workflow](../../../workflows/review.md). This delivery updates the existing draft PR.
