# WP09-E · 对照与实际路径

[English](WP09-E.en.md) · [WP09](WP09.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP09-E.csv) · [Pairs](WP09-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 6 / 7 / 37 / 65 / 79 / 1

g01 用可接续的真实外部平台作为试用资格样本。逐一撤掉能力证明，缺项时不宣称已具备完整试用条件。已启动但句柄未知的尝试仅核查。l01 核实原平台处置、原生会话及真实目标，受控回包另计。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T09-04 | [external_trial · 38](../operations.zh-CN.md) | authorized_choice ∧ isolation_proven ∧ version_known ∧ start_supported ∧ handle_durable ∧ status_available ∧ answer_route ∧ resume_supported | none / normal | 9 / 8 |
| l01 · T09-04 | [delegate · 38](../operations.zh-CN.md) | `t09_04_start_outcome_l01_delegate_external_task_none_l_normal_wp09` | none / normal | 1 / 0 |
