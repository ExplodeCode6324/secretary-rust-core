# WP02 · Design delivery record

[中文](record.zh-CN.md) · [Plan](plan.en.md) · [Architecture](../../architecture/README.en.md) · [#4][issue]

2026-12-21 Hong Kong. ExplodeCode6324/secretary-rust-core, codex/issue4-wp02-architecture → main, base a3856e8678c4ed6a3eddd6d46796f1b7e41c2065. Master specified docs/architecture as the sole specification directory for this round, an exception to default design paths without changing project rules. Two pre-existing workflow edits and Finder files excluded. Initial design commit 88aea9d9ec912c621102e41939608f646e832f18.

## Work and evidence

1. Checked #2–5, old #150/151 and #4 comments via GitHub. git fetch, git ls-remote, git rev-parse and git merge-base confirmed [versions](../../architecture/legacy.en.md) and ancestry. The named local freeze branch was absent, so we read the remote SHA. git diff found no README changes since ee39cf39 and 27 changed old src files. git show compared transport, projection, rules, prompts, state catalogs and tests including issue24 transport and issue125 hard-cap-boundaries. Preserve durable results and remove full maintenance cycles as eviction prerequisites.
2. Checked [WP01 sealed batch](../2026-12-20-issue3-wp01/record.en.md) b8-20261216-021909-7766cead read-only. shasum -a 256 verified object archive 80a0bb7a2efd4628920785b9795779b0511f5d83d9029baa7699db9bcb6bba4d and manifest 517d2489635c8c8bebf51a5ddfdb8cd05ac3106cef9cca3045722cfaa57bdbba. Manifest runner cb4e21586cd97893950680e9f1779d3cc55f9c46, actual target 0fd78858ae022308f0870ccd94bbc67276f65e8d.
3. In an isolated temporary directory used python3, tarfile and hashlib to select static objects by manifest digest and length. Checked 216 work arms and 62528 events in plan.json order. Starting at the frozen.json digest, the first direct parent-to-digest comparison failed. Checking actual parent fields count, digest and owner through head passed. Compared first faults in 36 recovery.csv arms with G/final.jsonl. Arm 19 blocked at event 173. Reconstructed 211 transactions from event 180 native-store using object digests and journal predecessors. Last Session RECOVERY_BLOCKED, MODEL_CALL_LIMIT, 1 claimed input and 20 active MAIN requests all RESPONSE_SAVED support N12. Other batches, semantic and performance statistics rely on WP01. No full re-audit or regrading.
4. Subagents authored memory, runtime and legacy. Codex wrote storage, acceptance and the overview and integrated the set. Checked ownership, recovery and entry points against the eleven decisions and ten acceptance items of #4. Python checked paths, old blobs, bilingual structure, numbers, identifiers, 26 rules, 44 states in 8 families, N01–N13 and T01–T14, with semantic review by chapter. An initial assumption of mandatory guard fields in the 96 old transition records failed and was corrected. git diff --cached --check and file inventory passed. No Rust runs, live model tests or fault injection. Active experiments untouched.

## Independent review

Claude Code reviewed the bilingual plan, #4, WP01 feedback and review rules. First verdict CHANGES_REQUIRED. Adopted the location exception and diagnostic ownership findings, clarified responsibilities and versions. Revised bilingual plan PASS. Link candidate reviews by commit from [#4][issue] and the draft PR. gh api found no required checks on main and zero Actions workflows. For Master's discussion. Merge, deployment and closure are unauthorized.

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4

First [draft PR #8][pr] candidate d32fd4eb7cf3ccef18c17296ea2bf2ce0670ada1. Claude Code independently reviewed the text of all 17 files since base with #4 and WP01 feedback, without private originals. CHANGES_REQUIRED. Adopted both blockers and both suggestions. Scope alone acquires, fences and releases resources. Added Master-only Discontinued and N13. Permanent contact loss permits ending follow-up and continuing on independent resources while uncertainty and conflict fences survive. A manual decision alone cannot lift a fence. Clarified missed-trigger authority, cancellation waits and Aborted. Rechecked both languages within the original scope. See [PR #8][pr] and [#4][issue] for exact subsequent revisions and review verdicts.

[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
