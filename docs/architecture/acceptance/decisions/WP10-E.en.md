# WP10-E · Contrasts and live paths

[中文](WP10-E.zh-CN.md) · [WP10](WP10.en.md) · [Series](Series.en.md) · [CSV](WP10-E.csv) · [Pairs](WP10-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 6 / 7 / 35 / 63 / 77 / 1

Use conditional Work with a deadline in g01. Enqueue while eligible and move just final release to the deadline. Check that dispatch is blocked. Separately expire only approval and inspect opportunity, occupancy and receipt evidence. For l01 shut down across an actual due time, then check claim, dispatch and result.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T10-01 | [final_release · 55](../operations.en.md) | due_reached ∧ before_deadline ∧ condition_confirmed ∧ current_authority ∧ corrections_clear ∧ opportunity_free | none / normal | 7 / 6 |
| l01 · T10-01 | [trigger · 55](../operations.en.md) | `t10_01_activation_bounds_l01_trigger_restart_due_none_l_normal_wp10` | none / normal | 1 / 0 |
