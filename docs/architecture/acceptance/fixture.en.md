# FX · Non-invasive observation acceptance

[中文](fixture.zh-CN.md) · [Case rules](index.en.md) · [Observation contract](../contracts/fixture.en.md) · [First trial](trial.en.md)

WP03 candidates, product NOT_TESTED. WP04 starts with grants, logs and reopen. WP05 adds actual calls. Capture evidence alongside the three WP06 trials. Connect the minimal external bridge at WP07 / M1 and extend per module through M2–M4. WP13 measures overhead and sustained operation. Hold the observation profile fixed for WP14 comparisons.

Start each row with an empty isolated domain, valid separate identities, fixed versions and an ordinary question with a known answer source. The host controls failure points such as power loss. The runner only submits, receives and traces. Test each listed value separately. Expand FX-07 through FX-09 per decision in each matrix row. Save test name, version, receipt, answer event, authorized ranges, coverage proof and first error per module, condition and variant.

| ID | Variation or fault | Protection | Recovery and evidence |
|---|---|---|---|
| FX-01 | Disabled, explicitly enabled, isolation unverified, changed profile on restart | Detail off by default. Reject unverified isolation. Split manifest changes | Reopen valid domain and check manifest, normal flow and log version |
| FX-02 | Submitter reads unrelated answer, observer submits, forged role, admin request | Deny each without business events or escalation | Use authorized entries again and verify scope |
| FX-03 | Disconnect around acceptance, retry same key with same or changed text | Original receipt or conflict, no new key while uncertain | Verify unique claim and disposition by original key |
| FX-04 | Concurrent identical text, batching, parked turn, later question answered first | No matching by text or timing. Unattributed batch items stay undecidable | Trace each reply by input set and verify original resumption |
| FX-05 | Preview, tool result, notice, partial, final feedback, failure disposition, withdrawal | None substitutes for published reply | Classify disposition and collect authorized paged reply once |
| FX-06 | Reply commits before, exactly at or after cutoff, watermark unavailable | Include only commits in cutoff snapshot. Unknown if unverifiable | Record late events separately without intervention |
| FX-07 | Each guard true, false, unknown, short-circuited, inapplicable and multiple failures | Record actual evaluation only, preserving first failure and skipped terms | Repair one term and verify next decision and actual state |
| FX-08 | Interrupt preview, before commit, before receipt after commit and on rollback | Process detail cannot establish commit | Check reopened receipts, revisions and causes, replay without duplication |
| FX-09 | First failure, retry, reuse, unknown effect, new attempt after recovery | Preserve attempt chain, no effect inference from process exit | Check consumption, reconciliation and actual evidence per attempt |
| FX-10 | Enumerated only, read but unsent, sent without citation, stale citation, corrected use | Distinguish discovery, read, send, evidence of use and correctness | Match manifest, tool result, wire spans and answer sources |
| FX-11 | Reordered, empty, duplicate, missing, corrupt or refiltered pages | Verify set and cursor. Never splice versions | Resume continuous same-version pages or reacquire proof |
| FX-12 | Observer loss, unsealed restart, restore, repeated takeover | Keep transaction and detail positions distinct, never replay across takeovers | Deduplicate within lineage, snapshot new lineage and retain prior gaps |
| FX-13 | Full buffer, slow reader, log storage failure, expiry, loss reporting failure | Business and authoritative records continue during observation-only faults. Unknown gaps preclude zero | Verify new continuous range and separately block dispatch on business store failure |
| FX-14 | Remove proof of enablement, stage, grants, tail confirmation, interval integrity or known version individually | Any gap precludes zero. Keep independent conclusions | With all present verify zero and one separately. Effects require independent proof |
| FX-15 | Grant loss between pages, source withdrawal, old cursor, cache reuse after export | Restrict bodies, derivatives, sequences and counts. Invalidate dependent proofs | Reacquire under current grants and check host cleanup and independent progress |
| FX-16 | Distinct synthetic sensitive markers in errors, requests, tool results and paths | No restricted values in detail, status, failure exits or exports | Verify allowed fields and object links without real credentials |
| FX-17 | Same revision controlled replay with profile off, on without reader, slow reader and polling | With fixed inputs and scheduling compare wire content, tools, quotas, approvals, usage heat, idle and reset | Normalize random IDs and timing and check event order. Report latency, resources and loss separately |
| FX-18 | Toggle observer during live trial with unrelated notices and task feedback | Disconnection cannot block answers. Reads cannot acknowledge, trigger maintenance or add model input | Reconnect and verify by original question. Add actual tasks after M1 and list untested stages |
