# WP02 v6 · Revisions and review

[Plan](plan.en.md) · [中文](record.zh-CN.md) · [Architecture](../../architecture/README.en.md) · [Review and merge record][p]

[Previous primary review][r] requested changes at 92c59905df4ca17905aaaca5dd979edd2b5ef3f9. See plan for repository, branch and main base. Master confirmed five revisions and authorized merging #8 on successful review. License and workflow PR #9 awaits separate approval.

## Execution and decisions

- B1, B3 assess inputs by scope, binding upon creation. Preserve correction holds and human decisions. Ordinary input uses its existing turn. Authorization manifests supply task and notice occurrences. Convert durations to absolute deadlines at first use. Specify fairness, replanning and rejected commitment termination.
- B2 separates submission, observation, output access and control. Check dependencies across withdrawal and pagination. Hide internal sequences from restricted readers. Default normal logs redact events. Fixture can provide authorized model output. Collect replies by publication event.
- B4 exempts authorized pure reads in both modes and bounds retries outside transactions. B5 separates missing pages, pending forced spans and withdrawal. Chose 10 for warning and 20 for shutdown advice per boot to observe extended operation. Neither stops service.
- Both profiles rotate at 16 MiB encoded size, UTC day changes or new boots. Master manages originals. No expiry, quota eviction or automatic overwrite. Stream large items in pieces and report gaps on write loss.

## Verification and scope

Claude Code advisory and independent then combined agy reviews requested changes to the initial plan. Re-review passed after clarifying free-text clearance, uncommitted dependencies, restricted views and bilingual out-of-transaction reads. Master then excluded cleanup, superseding quota and retention proposals. Claude Code passed the rotation delta. agy identified confusion between physical pages and frames and variable gaps consuming fixed footer space. Separated protocol paging from physical writes, adopted fixed footers and ordinary gap frames and simplified catalogs to rebuildable memory pages.

Check the [index](../../architecture/acceptance/index.en.md) for 244 case families, 22 modules, 24 assertions and three field groups. Verify bilingual IDs, numbers, types, links, JSON, 36 Mermaid diagrams, legacy mappings and git diff --check. Initial checks found FX-24 number order drift and missing record links. Corrected and rechecked. Example arithmetic with a 512-byte header and 512-byte footer per segment and up to 64 KiB per encoded frame splits a 1 GiB plus 1 byte frame stream into 16385 frames across 65 segments. Boundary arithmetic only.

Use [PR #8][p] for the exact final revision, Claude Code advice, independent agy verdict and synthesis. Review any subsequent delta separately. Design review does not establish implementation acceptance. Product, model, storage faults and M1 trials remain NOT_TESTED. Measure language assessment accuracy, logging overhead and alert thresholds later.

[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[r]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8#issuecomment-7912340964

## Candidate follow-up

Claude Code passed e7241fd8e314aca328e87bc846bfd73a071067a4 and recommended checking English permission wording and deduplication fields. The first agy input was truncated in Context and cannot establish approval. Independent review also found the field table ambiguous for multiple reminders from one source in A2-29. Added NoticeBasis criterion or item references, argument digest coverage, view identity mappings and reconnect checks. Aligned Metadata in Working view. Split review diffs by language and verify each end marker before synthesis.
