# WP03 · From historical evidence to acceptance

[Plan](plan.en.md) · [中文](trace.zh-CN.md) · [Schedule and original v7 rows](routes.md) · [Trial](../../architecture/acceptance/trial.en.md)

**Proposed plan. Product NOT_TESTED.** Rust Core base `c6eac53f4cb907c0a6ec4181c0322274a1a25fae`. Look up representative cases and additional counterexample parameters by old rule or risk below. The schedule assigns individual families. Arrows span the risk as a whole. Each family participates at its scheduled stages only. For 05 W, WP05 covers call failures and renewal, with T02-08 quota from WP06. For D18, WP09 checks only probes and session bindings, adding entity integration at WP11. Reuse evidence under the same revision and conditions. Each WP implementer supplies test names, variants and raw evidence references. The integration owner checks versions, actual triggers, protection and subsequent progress under the [measurement contract](../../architecture/contracts/measurement.en.md). Mark missing evidence UNKNOWN.

- [A](../../audit/implementation.en.md) inspects legacy main `6b12f725` and frozen `0fd78858`. [B](../../audit/README.en.md) sections 1 and 2 identify historical versions and failures, including S₁ runner `cb4e2158` and report `921fc2d8`. B02 splits into B02a and B02b. B05 also covers S₀ `873b66f4`. B11 is separate evidence. Do not resend historical requests.
- [X](../../audit/cases.en.md) covers the historical intersection and individual counterexamples. [P](../../audit/performance.en.md) separates recalculation, static analysis and isolated probes. Retain original verdicts and denominators. Every proposed trial below is prospective. In particular, distinguish A1–A4 scenarios from A01–A07 source evidence.
- “Decisions by rule” in [D and old rules](../../architecture/decisions/architecture-decisions.en.md) governs each disposition. K means keep, W rewrite and R retire. Test current owners using the tool and state mappings in that chapter. [N](../../architecture/contracts/invariants.en.md) specifies protection and recovery. These tables locate tests only.

## Legacy acceptance

| Old rule | WP01 | v7 | Cases | First → follow-up | Counterexamples and observations |
|---|---|---|---|---|---|
| 01 K | A01 | D02 N01 | T01-04 | WP04 → M1 | Attempt a second writer, lock loss and a write after close separately. Check unchanged heads, reacquire and append. |
| 02 K | A01 P04 | D02 N01 | T01-05 | WP04 → M1 | Lose the receipt under both commit outcomes. Resolve by original key and re-enter only if uncommitted. |
| 03 K | A01 P05 | D02 N01 | T01-03 T01-06 T01-12 | WP04 → M1 | Test links, truncation and equal-length substitution separately. Restore bytes offline and check that orphans lack receipts. |
| 04 K | A02 | D13 N02 N18 | T02-02 T02-06 | WP05 → WP06 → M1 | Crash after success. Compare receiver counts and per-tool receipts, then resume outstanding items. |
| 05 W | B01 B02a B02b B11 P03 | D03 D13 N12 | T02-03 T02-04 T02-08 T02-16 | WP05 → WP06 → M1 → WP08 | Reopen at debit 20. Yield on 21 and answer an independent input. Reconcile uncertainty separately from renewing expired unsent work. |
| 06 W | A03 A05 | D11 D14 N16 N18 | T06-05 T07-07 A1-16 T09-02 | WP04 → WP06 → WP08 → M2 → M4 | Switch modes. Check approval consumption for each pure-read page, delegation and write. Obtain fresh approval after invalidation. |
| 07 W | A03 B06 | D12 N06 N13 N24 | T07-03 T07-05 T07-06 A2-12 | WP08 → M2 → M3 | Vary process and effect uncertainty separately. A new key stays fenced after discontinuation. Release on sufficient late evidence while unrelated schedules advance. |
| 08 W | A03 A07 B08 | D11 N07 | T09-04 T09-07 A4-12 | WP08 → M2 | Lose the start receipt and receive a late report from the same session. Match attempt, native session and target without starting a copy. |
| 09 K | A03 | D12 N06 N18 | T07-04 T07-09 A1-17 | WP08 → M2 | Change the root and compare executions. Check alias conflicts, occupied old roots and a legal successor after release. |
| 10 K | A03 A07 B07 | D11 N16 | A1-15 T09-11 T09-13 | WP08 → M2 | Try escaping links, private directories and false pure reads in both modes. Verify denial without disclosure, a valid in-scope read and an unchanged target. |
| 11 K | A01 | D02 D03 N01 N12 | T01-01 T01-02 FX-04 A3-22 | WP04 → WP06 → M1 | Check the original receipt after conflict. Split identical independent inputs into turns. Rejecting one leaves the other intact. |
| 12 W | A04 B05 B05a | D09 N04 N20 | T04-01 T04-02 T04-09 | WP12a → M4 | Corrupt one segment ID while another succeeds. On restart fill only gaps and check publication, extraction and domain disposition. |
| 13 W | A06 B04 | D05 D06 N03 N14 N15 | T03-03 T03-05 T03-07 T04-11 | WP06 → M1 → M4 | Separate disabled from hung services. Test sufficient and insufficient safe eviction. Inspect payloads, missing pages, pending intersections and per-boot counts. |
| 14 W | A03 A04 X05 | D08 D12 N17 N24 | A1-15 T11-06 T11-07 | WP08 → WP11 → M4 | Revoke scope authority and introduce a conflicting fact successor separately. Check approver, compensation chain and rebuilt facts. |
| 15 K | A01 | D04 D15 N01 N10 | T01-09 T12-05 XG-04 | WP04 → M1 → WP15 | Reject old epoch cursors. Check whole transactions and membership in a fresh snapshot, then retest after takeover. |
| 16 K | A01 A03 | D10 N08 | T10-04 T14-03 A2-22 | WP10 / M3 | Restart across both commit orders of duplicate ticks and cancellation. Check unique enqueue, origin and next due time. |
| 17 W | A01 B02b | D15 N08 | T14-01 T14-02 A2-29 A2-31 | WP06 → M1 → M3 | Distinguish two reminder items from one source. Lose the publication receipt and verify displays on two clients and first read. Retest timer origin. |
| 18 R | A01 A03 | D01 D02 N01 N07 | T01-10 T08-01 A3-15 | WP04 → M1 → M2 | Test illegal predecessors, stale revisions and wrong owners as domains land. Check links offline and operation without the legacy transition file. |
| 19 W | A03 A07 B08 | D11 N07 N18 | T09-05 T09-06 A4-09 | WP08 → M2 | Race guidance and cancellation separately against completion. Check delivery, adoption and late results. Resolve missing confirmation through the native session. |
| 20 W | A04 B05a | D07 N09 N19 | A3-18 T11-02 T11-11 | WP06 → WP08 → WP12a → M4 | Check first acceptance against the tool receipt. Partial delivery retains obligations. After fulfillment, contrary evidence opens a linked review only. Verify uniqueness on restart. |
| 21 K | A04 B05b | D07 D15 N10 N19 | T12-01 T12-05 T11-04 | WP04 → WP06 → WP12a → M4 → WP14 | Verify all 19, 20 and 21 members across pages. Rebuilds and reads leave activity unchanged and obligations directly accessible. |
| 22 K | A03 P04 | D10 N08 N11 | T10-03 A1-18 T13-01 | WP07 → WP10 / M3 → WP13 | Verify stable polling without business writes. Change a condition before dispatch, check suppression and observe progress once satisfied. |
| 23 K | A04 A06 X03 | D04 D08 N05 N17 | T06-03 T08-03 T11-06 FX-15 | WP04 → M1 → M2 → WP11 → M4 | Withdraw between pages. Prevent leakage through stale cursors, caches, Task and history. Open a new authorized snapshot. |
| 24 W | A04 X02 | D09 N04 N14 | T04-03 T04-10 | WP12a → M4 | Drop a required page and an optional page separately. After reread inspect what was published and what remains outstanding. |
| 25 W | A04 B05 | D09 N21 | T04-06 T04-14 T04-15 | WP12b / M4 | Hide a date change on a later page. Resume after a crash, reject stale revisions and discover omissions with no new events by rescan. Check domain receipts. |
| 26 W | A03 B06 X04 | D12 D16 N06 N07 | T07-01 T09-03 FX-10 | WP08 → M2¹ | Only if research tools are enabled, add cross-execution evidence substitution and disconnects. Match network attempt, hit, original and verification to one execution. |

¹ WP08 and M2 check common effects and evidence for rule 26. Until research tools are enabled, leave their specific checks untested for the enabling Issue. Generic evidence cannot close them. Apply the same approach to attachment import. For rule 18 each implementation Issue also checks individual transitions. Test T01-11 at the first real format upgrade.

## Historical failures and new risks

The first two columns identify evidence and test rationale. A D-only source indicates a v7 design hypothesis. Recreate historical timing and input structure in isolation with fresh identities only.

| Source | v7 | Cases | First → follow-up | Targeted variations and evidence |
|---|---|---|---|---|
| B02a P03 | D13 N02 N12 | T02-03 FX-09 | WP05 → M1 → WP14 | Replay the timing of arms 5, 76 and 155 separately. Stop automatic dispatch on host termination. Count first errors, local refusals and upstream attempts separately. |
| B02b B11 | D03 D13 N12 | T02-04 T02-17 A3-07 | WP05 → WP06 → M1 | Use fresh identities for uncertainty like arms 43 and 137 and position 56 of the separate batch. Leave unavailable costs unknown. Answer another turn without replaying the original. |
| B03 | D13 N10 | T12-03 FX-20 | WP05 → M1 → WP14 | Replay the four B03 examples with absent intermediate and present final fields. Add cumulative, conflicting, late and absent final frames. Check usage and response verdicts independently. |
| B04 A06 | D03 D05 D06 N03 N14 | T03-09 T03-14 T03-15 | WP06 → M1 → WP08 → M4 | Separate pressure records from eviction. Verify closure order, late corrections, concurrent counts within one boot and rereads after restart. Cover long-load gaps like C16. |
| B05 B05a | D07 D09 N04 N20 | T04-02 T04-05 T11-09 FX-10 | WP12a → M4 | Post-answer commits cannot establish use at answer time. Join segment receipts, wire spans and answering requests. Stop and restore maintenance, checking backlog and catch-up. |
| B05b | D15 N10 | T12-01 T12-02 FX-11 | WP04 → M1 → M4 → WP14 | Recreate 21 sources as in arm 4 row 7. Remove the last page to invalidate dependent evidence only. Recover the full revision without changing the business outcome. |
| B06 | D12 N06 N18 N24 | A2-32 A2-35 A2-37 T09-14 | WP08 → M2 | Model arm 89 overwrites and arm 94 orphan results separately. Verify each preimage, postimage, opportunity and proof of quiescence. A lone orphan key cannot establish an extra write. |
| B07 B08 | D11 N07 N16 | T09-02 T09-04 T09-05 | WP08 → M2 | Model visible but uncallable tools and drifting in-flight sets from the external adapter. Check native capabilities, watermarks and late replies. Keep unconfirmed adoption unknown. |
| B09 | D16 N10 N12 | FX-01 FX-14 FX-19 T02-04 | WP04 → WP05 → M1 → WP14 | Inject isolation rejection, host blocking, 503 and interruption separately. Locate each by entry and attempt. Missing transport evidence does not prove absence of sends. |
| B10 X01 X04 | D16 N10 | T12-04 FX-06 FX-10 XG-02 | WP05 → M1 → WP14 | Use the answer-before-read order of item 81. Separate missing markers, malformed grading and unavailable judges. Check cutoff watermarks and jointly gradable denominators. |
| X02 | D04 D06 N03 N05 | M1-01 T06-04 FX-10 | WP06 → M1 → M4 → WP14 | Retain correct-without-read counterexamples like rows 710, 761 and 764. Compare no listing, listing only, first page only and wrong despite complete reads using wire evidence. |
| X03 X05 | D08 N09 N17 | T11-06 T11-07 FX-10 | WP11 → M4 → WP14 | Ask for current and historical states separately as in 113 and 121. In 93 a supplied correction and pending proposal coexisted with a wrong answer. Test proposals, facts and actual use separately. |
| P01 P02 | D13 N02 N05 | T02-13 T02-15 T05-01 XG-03 | WP05 → WP06 → M1 → WP14 | Fix long history and verify wire boundaries and native metering. Vary grants and page sizes separately. Report refusals, waits, first byte and caching. Historical figures give no gain estimate. |
| P04 P05 | D01 D02 D04 N01 N11 | T01-12 T13-03 T13-05 FX-34 XG-01 | WP04 → M1 → M4 → WP13 | Compare supported layouts under equal load. Check cold reopen, restored bytes, commit tails, WAL progress, index catch-up, CPU, peak RSS and growth. |
| A05 | D14 N02 N18 | T02-07 A3-03 T04-03 | WP06 → M1 → M4 | Crash on version switch. Check old decoding and activation for new turns. Semantic failure leaves ordinary configuration usable. Block revoked tools. |
| D03 | D03 D12 N12 N21 N24 | A3-23 A1-26 A1-31 A1-33 | WP06 → WP08 → M2 | Combine a delegation and a correction. Omit a negation across segments. Keep the scope pending and recheck the whole original. Verify atomic creation and disposition for the new task while preserving unrelated corrections. |
| D16 | D16 N01 N10 N11 | FX-24 FX-26 FX-32 FX-33 | WP04 → M1 → WP13 | Combine rotation boundaries with same-disk exhaustion. Check original volumes, throttling, alarms, gaps and independent write recovery. |
| D17 | D17 N22 | T04-07 T04-08 A4-20 A4-21 | WP12b / M4 | Race idle swap with new input or missing continuation evidence. Check usability during deferral, one swap on recovery and reply routing to the original turn. |
| D18 | D18 N23 N24 | T09-08 T09-15 T11-08 A1-19 | WP09 → WP11 → M4 → WP15 | Test aliases, account rebinding and unavailable headless credentials separately. Check fresh probes and local recovery. A lost receipt still bars resending via another route. |
