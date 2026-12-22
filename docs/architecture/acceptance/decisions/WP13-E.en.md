# WP13-E · Contrasts and live paths

[中文](WP13-E.zh-CN.md) · [WP13](WP13.en.md) · [Series](Series.en.md) · [CSV](WP13-E.csv) · [Pairs](WP13-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 17 / 25 / 101 / 178 / 228 / 1

For e12 fix one slot, an unresolved effect and a backlog. Release the combination in both orders. Use no-op checkpoints at the same times in single-fault and clear controls. In g01 a working read without backlog movement cannot prove catch-up. Pin the last backup in g02 and check that the old generation remains. Hold freeze for missing evidence in g04. Use real combined load over time in l01.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

For FX-17 change only the switch first, then add a slow reader or continuous polling while enabled. In FX-32 set F − W to L+1, L and L−1 at five write sites. In the first FX-33 group start with ample room and vary batch budget, sampling, queue and competing writer separately. In the last three groups start stopped with F at H−1, H and H+1. Below H no probe is allowed even with an affordable next batch. At or above H a failed preflight forbids probing. Test probe success and failure only after preflight passes.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · T13-01 | [diagnose · 59](../memory.en.md) | idle → stable_activity · poll → zero_extra_write · diagnostic → zero_debit · unchanged_trigger → no_dispatch · became_due → one_progress | none / normal | 5 / 4 |
| e02 · T13-02 | [health · 60](../memory.en.md) | progressing → lag_only · stagnant → degraded · hard_error → degraded · probe_without_read → still_blocked · real_read → no_false_catchup | none / normal | 5 / 4 |
| e03 · T13-03 | [index · 61](../memory.en.md) | contiguous → advance · gap → hold · batch_interrupted → recover_key · race → single_swap · reader_pin → retain · backup_pin → retain | none / normal | 6 / 5 |
| e04 · T13-04 | [queue · 62](../memory.en.md) | baseline → all_progress · saturated_writer → receipt_progress · one_slot → fair · new_flood → old_progress · old_ready → new_progress · cancellation → release_checked | none / normal | 6 / 5 |
| e05 · T13-05 | [checkpoint · 63](../memory.en.md) | progressing → reclaim · busy → retry_bounded · same_generation_stuck → limit_read · generation_changed → rebase · slow_reader → bound_wait | none / normal | 5 / 4 |
| e06 · FX-13 | [observe · 25](../fixture.en.md) | normal → continuous · buffer_full → gap · slow → bounded · unwritable → alert · loss_report_failed → independent_exit | none / normal fixture | 10 / 8 |
| e07 · FX-17 | [observe · 29](../fixture.en.md) | off → baseline · no_reader → measure · slow → measure · polling → measure | none / normal (off), fixture (no_reader slow polling) | 4 / 3 |
| e08 · FX-29 | [observe · 48](../fixture.en.md) | healthy → progress · queue_full → gap · read_only → alert · no_space → gap · store_lost → stop_dispatch · both_lost → independent_alert · status_lost → unknown | none / normal fixture | 14 / 12 |
| e09 · FX-32 | [observe · 51](../fixture.en.md) | above_if_budget → allow_write · equal → stop · below → stop | open append gap seal directory_sync / normal fixture | 30 / 20 |
| e10 · FX-33 | [observe · 52](../fixture.en.md) | exact_budget → append · over → stop · sampling_failed → stop · full → gap · competed → verify_final_write | none / normal fixture | 10 / 8 |
| e11 · FX-34 | [checkpoint · 53](../fixture.en.md) | fast → progress · slow → bounded_wait · revoked → deny · overlap → measure_wal · same_epoch_stall → limit_read | none / fixture | 5 / 4 |
| e12 · XG-01 | [release · 75](../index.en.md) | clear → all_progress · slot_blocked → queue · pending_effect → quarantine · backlog → bound · combined → unrelated_progress | release_forward release_reverse / normal fixture | 20 / 16 |
| e13 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e14 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e15 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e16 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e17 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| e18 · FX-33 | [resume_below_h · 52](../fixture.en.md) | fresh_pass → no_probe · fresh_fail → no_probe | none / normal fixture | 4 / 2 |
| e19 · FX-33 | [resume_at_h · 52](../fixture.en.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| e20 · FX-33 | [resume_above_h · 52](../fixture.en.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| g01 · T13-02 | [recovered · 60](../memory.en.md) | dependency_probed ∧ functional_read ∧ actual_progress ∧ no_hard_fault | none / normal | 5 / 4 |
| g02 · T13-03 | [retire · 61](../memory.en.md) | switched ∧ no_reader ∧ no_backup ∧ no_other_hold | none / normal | 5 / 4 |
| g03 · FX-33 | [resume · 52](../fixture.en.md) | high_water_reached ∧ measurable ∧ budget_fits ∧ residual_above_low ∧ probe_passed | none / fixture | 6 / 5 |
| g04 · XG-01 | [freeze · 75](../index.en.md) | build_pinned ∧ config_pinned ∧ model_recorded ∧ evidence_complete ∧ residual_risks_disposed | none / normal | 6 / 5 |
| l01 · XG-01 | [soak · 75](../index.en.md) | `xg_01_combined_faults_l01_soak_combined_none_l_normal_wp13` | none / normal | 1 / 0 |
