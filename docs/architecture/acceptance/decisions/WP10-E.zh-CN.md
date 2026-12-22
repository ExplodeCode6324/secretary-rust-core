# WP10-E · 对照与实际路径

[English](WP10-E.en.md) · [WP10](WP10.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP10-E.csv) · [Pairs](WP10-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 6 / 7 / 35 / 63 / 77 / 1

g01 用带条件和截止的 Work。先令条件成立并入队，仅将最终放行推进至截止，核不得派发。另一次仅让批准失效，核机会、占用和接收证据。l01 取真实停机跨应到点的单次工作，再核认领、实际派发和结果。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T10-01 | [final_release · 55](../operations.zh-CN.md) | due_reached ∧ before_deadline ∧ condition_confirmed ∧ current_authority ∧ corrections_clear ∧ opportunity_free | none / normal | 7 / 6 |
| l01 · T10-01 | [trigger · 55](../operations.zh-CN.md) | `t10_01_activation_bounds_l01_trigger_restart_due_none_l_normal_wp10` | none / normal | 1 / 0 |
