# WP15-E · 对照与实际路径

[English](WP15-E.en.md) · [WP15](WP15.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP15-E.csv) · [Pairs](WP15-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 11 / 15 / 78 / 106 / 128 / 1

g01 分开验可接管和新身份已提交。g02 取尚未派发且其余条件满足的授权动作，单独锁后端。g03 让旧尝试仍可迟写，确认相交范围无新放行。l01 在批准的新域实际停启和接管，按唯一身份查旧许可失效及未决项。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · T01-08 | [restore · 22](../foundation.zh-CN.md) | clear → scoped_takeover · old_active → offline · revocations_unknown → restricted_only · later_dispatch → reconcile · stale_token → deny · repeated_copy → unique_takeover | none / normal | 6 / 5 |
| e02 · T09-15 | [boot · 49](../operations.zh-CN.md) | unlocked → recheck · missing → pause · unresolved → pause · locked → pause · expired → pause · lost_receipt → lookup · denied → stop | none / normal | 7 / 6 |
| e03 · T11-08 | [rebind · 40](../memory.zh-CN.md) | current → check · rename → same_id · disabled → pause · reenabled → recheck · changed_account → no_retarget · denied → stop · unresolved → pause | none / normal | 7 / 6 |
| e04 · A2-11 | [reconcile · 66](../dispatch.zh-CN.md) | proven → consume · lost → hold · timeout → hold · cancel → hold · discontinued → hold · old_snapshot → verify_gap | none / normal | 6 / 5 |
| e05 · FX-12 | [sync · 24](../fixture.zh-CN.md) | current → whole_transaction · interrupted → recover_cursor · unsealed → unknown_tail · new_epoch → reject · old_takeover → reject | none / fixture | 5 / 4 |
| e06 · XG-04 | [takeover · 78](../index.zh-CN.md) | verified → enable_scope · old_unfenced → offline · incomplete_rights → restricted_only · unknown_effect → hold_scope · competing_copy → one_active · stale_permit → deny | none / normal | 6 / 5 |
| e07 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e08 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e09 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e10 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e11 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · XG-04 | [takeover · 78](../index.zh-CN.md) | use_authorized ∧ old_fenced ∧ current_rights ∧ withdrawals_known ∧ gap_checked ∧ pending_isolated ∧ new_identity_committed | none / normal | 8 / 7 |
| g02 · T09-15 | [allow · 49](../operations.zh-CN.md) | reference_resolved ∧ backend_unlocked ∧ credential_live ∧ principal_matches ∧ target_matches ∧ authorized ∧ verified_unsent | none / normal | 8 / 7 |
| g03 · A2-11 | [allow_new_effect · 66](../dispatch.zh-CN.md) | no_unresolved_effect ∧ no_late_write ∧ current_authority ∧ unused_opportunity | none / normal | 5 / 4 |
| l01 · XG-04 | [takeover · 78](../index.zh-CN.md) | `xg_04_takeover_l01_takeover_new_domain_none_l_normal_wp15` | none / normal | 1 / 0 |
