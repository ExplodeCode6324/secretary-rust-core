# WP15-E · Contrasts and live paths

[中文](WP15-E.zh-CN.md) · [WP15](WP15.en.md) · [Series](Series.en.md) · [CSV](WP15-E.csv) · [Pairs](WP15-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 11 / 15 / 78 / 106 / 128 / 1

In g01 separate eligibility for takeover from committed identity. In g02 lock only the credential backend for an otherwise authorized unsent action. In g03 allow a late write by the old attempt and check that overlapping work is blocked. For l01 stop, restart and take over the approved new domain, checking stale permits and pending work against its unique identity.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · T01-08 | [restore · 22](../foundation.en.md) | clear → scoped_takeover · old_active → offline · revocations_unknown → restricted_only · later_dispatch → reconcile · stale_token → deny · repeated_copy → unique_takeover | none / normal | 6 / 5 |
| e02 · T09-15 | [boot · 49](../operations.en.md) | unlocked → recheck · missing → pause · unresolved → pause · locked → pause · expired → pause · lost_receipt → lookup · denied → stop | none / normal | 7 / 6 |
| e03 · T11-08 | [rebind · 40](../memory.en.md) | current → check · rename → same_id · disabled → pause · reenabled → recheck · changed_account → no_retarget · denied → stop · unresolved → pause | none / normal | 7 / 6 |
| e04 · A2-11 | [reconcile · 66](../dispatch.en.md) | proven → consume · lost → hold · timeout → hold · cancel → hold · discontinued → hold · old_snapshot → verify_gap | none / normal | 6 / 5 |
| e05 · FX-12 | [sync · 24](../fixture.en.md) | current → whole_transaction · interrupted → recover_cursor · unsealed → unknown_tail · new_epoch → reject · old_takeover → reject | none / fixture | 5 / 4 |
| e06 · XG-04 | [takeover · 78](../index.en.md) | verified → enable_scope · old_unfenced → offline · incomplete_rights → restricted_only · unknown_effect → hold_scope · competing_copy → one_active · stale_permit → deny | none / normal | 6 / 5 |
| e07 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e08 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e09 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e10 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e11 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · XG-04 | [takeover · 78](../index.en.md) | use_authorized ∧ old_fenced ∧ current_rights ∧ withdrawals_known ∧ gap_checked ∧ pending_isolated ∧ new_identity_committed | none / normal | 8 / 7 |
| g02 · T09-15 | [allow · 49](../operations.en.md) | reference_resolved ∧ backend_unlocked ∧ credential_live ∧ principal_matches ∧ target_matches ∧ authorized ∧ verified_unsent | none / normal | 8 / 7 |
| g03 · A2-11 | [allow_new_effect · 66](../dispatch.en.md) | no_unresolved_effect ∧ no_late_write ∧ current_authority ∧ unused_opportunity | none / normal | 5 / 4 |
| l01 · XG-04 | [takeover · 78](../index.en.md) | `xg_04_takeover_l01_takeover_new_domain_none_l_normal_wp15` | none / normal | 1 / 0 |
