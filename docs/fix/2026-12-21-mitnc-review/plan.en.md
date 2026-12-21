# Project license and primary review process

Master requested MITNC-1.0 for secretary-rust-core and an advisory Claude Code pass followed by independent local agy review and point-by-point synthesis. Branch codex/mitnc-review-policy targets main, initially a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Separate from PR #8. Open a PR and await Master’s final review. No product architecture changes or merge of this PR.

1. Add the [MITNC-1.0 template][lic] at the root replacing only The Shop with secretary-rust-core contributors and retaining Copyright (c) 2026. Link LICENSE in both README languages. Verify pinned upstream, exact text and existing notices.
2. The workflow package touches separate files and can run in parallel with licensing. Update AGENTS.md, workflows/agent-registry.md and workflows/review.md. Check that Claude is advisory, agy independently reviews before synthesis and reports evidence and disagreements for each item, deltas return to review and Master controls acceptance and merge. Edit the public baseline and preserve private local overrides.
3. Check both packages together for bilingual consistency, links, privacy and git diff. Record under docs/fix. For plan and candidate, run Claude first, then agy and retain an independent finding before disclosing Claude’s notes. Keep exact commit and full report with the PR. Correct through subsequent commits. Documentation only, no runtime data recovery or model experiment.

[lic]: https://github.com/the-shop/mitnc/blob/c60939f0d38bcd3368c16680de33d2cf96adb87a/LICENSE
