# Upgrade-E · Contrasts and live paths

[中文](Upgrade-E.zh-CN.md) · [Upgrade](Upgrade.en.md) · [Series](Series.en.md) · [CSV](Upgrade-E.csv) · [Pairs](Upgrade-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 1 / 5 / 32 / 45 / 63 / 1

In e01 break a prerequisite, published pointer or startup version separately at its reachable stage. Check g01 before publication and g02 on locked reopen. In e02 use an otherwise successful upgrade and compare uninterrupted operation with actual power loss at each cut. Sync the new directory and proof before publication. Before publication use the old domain, after parent sync verify the new one, and in between recheck the durable pointer and proof. Stop writes on ambiguity and never automatically revert a switch. In l01 upgrade actual versions and recheck with a new post-switch receipt.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · T01-11 | [activate · 25](../foundation.en.md) | verified → publish · no_space → no_switch · no_backup → no_switch · bad_pointer → stop · incompatible → refuse · dangling_reference → reject · missing_completion → no_switch · old_binary → read_only_or_refuse · wrong_version → stop · post_switch_damage → stop_no_fallback | none / normal | 10 / 9 |
| e02 · T01-11 | [interrupt · 25](../foundation.en.md) | uninterrupted → verified_new · power_cut → resolve_pointer | before_backup after_backup before_convert after_convert before_verify after_verify before_directory_sync after_directory_sync before_proof_sync after_proof_sync before_pointer after_pointer before_parent_sync after_parent_sync / normal | 28 / 14 |
| g01 · T01-11 | [prepare · 25](../foundation.en.md) | locked ∧ writes_stopped ∧ dispatch_stopped ∧ pending_boundary_checked ∧ backup_verified ∧ space_ok ∧ path_supported ∧ decoder_supported ∧ references_complete ∧ requests_rebuilt ∧ foreign_keys_valid ∧ counts_match ∧ versions_match ∧ receipts_match ∧ new_directory_synced ∧ proof_synced | none / normal | 17 / 16 |
| g02 · T01-11 | [reopen · 25](../foundation.en.md) | locked ∧ published_pointer ∧ identity_matches ∧ version_matches ∧ proof_resolves ∧ directory_verified | none / normal | 7 / 6 |
| l01 · T01-11 | [activate · 25](../foundation.en.md) | `t01_11_activation_cut_l01_activate_first_upgrade_none_l_normal_upgrade` | none / normal | 1 / 0 |
