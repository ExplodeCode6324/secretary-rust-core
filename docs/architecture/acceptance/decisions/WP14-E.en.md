# WP14-E · Contrasts and live paths

[中文](WP14-E.zh-CN.md) · [WP14](WP14.en.md) · [Series](Series.en.md) · [CSV](WP14-E.csv) · [Pairs](WP14-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 11 / 15 / 77 / 89 / 107 / 1

Use known synthetic offline records for g01 start eligibility, g02 paired comparability and g03 individual judgment. Remove one side’s evidence or decision and preserve the unilateral result outside the pair. Check 04+ on sealed projections and controlled counterexamples, returning gaps to Core. For l01 reconcile real sealed comparisons only after acceptance of the facility and its required scope and authorization.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · T12-01 | [reconcile · 49](../memory.en.md) | twenty → exact · zero → no_rate · one → single · nineteen → complete · twentyone → two_pages · multi → full_union · revoked → incomplete | none / fixture | 7 / 6 |
| e02 · T12-02 | [reconcile · 50](../memory.en.md) | continuous → eligible · missing → unknown · duplicate → dedup · scrambled → rebuild_or_gap · stalled → incomplete · wrong_digest → reject | none / fixture | 6 / 5 |
| e03 · T12-03 | [reconcile · 51](../memory.en.md) | native → use · missing → unknown · known_zero → zero · cumulative → latest · duplicate_delta → dedup · conflict → retain · late → append_revision | none / fixture | 7 / 6 |
| e04 · T12-04 | [eligibility · 52](../memory.en.md) | frozen → eligible · missing_version → unknown · changed → separate · aborted → partial · rerun → separate · regrade → separate · judge_failure → unjudged | none / fixture | 7 / 6 |
| e05 · XG-02 | [eligibility · 76](../index.en.md) | qualified → matched_only · no_b01 → hold · missing_evidence → hold · different_scope → exclude_pair · changed_candidate → separate · no_authorization → hold · missing_control → no_claim | none / fixture | 7 / 6 |
| e06 · XG-03 | [reconcile · 77](../index.en.md) | fixed → reference · history → explain_prefix · page_size → compare · maintenance_input → compare · metric_missing → unknown | none / fixture | 5 / 4 |
| e07 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e08 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e09 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e10 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / fixture | 20 / 16 |
| e11 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · XG-02 | [start · 76](../index.en.md) | facility_accepted ∧ scope_ready ∧ frozen_candidate ∧ compatible_protocol ∧ authorized | none / fixture | 6 / 5 |
| g02 · XG-02 | [comparable · 76](../index.en.md) | applicable_both ∧ comparable_events ∧ aligned_settings ∧ evidence_both ∧ judged_both | none / fixture | 6 / 5 |
| g03 · T12-04 | [adjudicate · 52](../memory.en.md) | run_eligible ∧ observation_complete ∧ version_pinned ∧ question_linked ∧ grade_valid | none / fixture | 6 / 5 |
| l01 · XG-02 | [reconcile · 76](../index.en.md) | `xg_02_paired_ablation_l01_reconcile_sealed_comparison_none_l_fixture_wp14` | none / fixture | 1 / 0 |
