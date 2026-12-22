# WP12b-E · Contrasts and live paths

[中文](WP12b-E.zh-CN.md) · [WP12b](WP12b.en.md) · [Series](Series.en.md) · [CSV](WP12b-E.csv) · [Pairs](WP12b-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 7 / 7 / 45 / 73 / 87 / 1

In g01 start with prior activity and an elapsed threshold in one generation. Add input immediately before commit to invalidate the old decision, then let reset commit first and check ordering and protocol. Record any generation/activity coupling. For l01 reschedule without a linking ID and check rescan, old target and next continuation.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T04-08 | [reset · 20](../memory.en.md) | enabled ∧ previous_activity ∧ threshold_reached ∧ elapsed_verified ∧ generation_current ∧ no_active ∧ no_unclaimed ∧ no_ready_priority ∧ waiter_safe ∧ not_already_reset ∧ maintenance_ready ∧ alignment_ready ∧ actual_read ∧ current_authority ∧ healthy ∧ continuation_fits | none / normal | 17 / 16 |
| l01 · T04-06 | [align · 18](../memory.en.md) | `t04_06_unlinked_change_l01_align_rescheduled_none_l_normal_wp12b` | none / normal | 1 / 0 |
