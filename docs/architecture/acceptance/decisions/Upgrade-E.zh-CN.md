# Upgrade-E · 对照与实际路径

[English](Upgrade-E.en.md) · [Upgrade](Upgrade.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](Upgrade-E.csv) · [Pairs](Upgrade-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 1 / 5 / 32 / 45 / 63 / 1

e01 逐项破坏准备条件、已发布指针或启动版本，各自在可达阶段验证。g01 指针发布前，g02 受锁重开时。e02 仅用无故障可完整升级的初态，各切点对照不中断与真实断电。同步新目录及证明后才发布。指针发布前认原域，父目录同步后核新域，两者之间重读持久指针和证明。指针存疑即停写，已切换不自动退回。l01 用真实版本升级，保留升级后新回执再复验。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · T01-11 | [activate · 25](../foundation.zh-CN.md) | verified → publish · no_space → no_switch · no_backup → no_switch · bad_pointer → stop · incompatible → refuse · dangling_reference → reject · missing_completion → no_switch · old_binary → read_only_or_refuse · wrong_version → stop · post_switch_damage → stop_no_fallback | none / normal | 10 / 9 |
| e02 · T01-11 | [interrupt · 25](../foundation.zh-CN.md) | uninterrupted → verified_new · power_cut → resolve_pointer | before_backup after_backup before_convert after_convert before_verify after_verify before_directory_sync after_directory_sync before_proof_sync after_proof_sync before_pointer after_pointer before_parent_sync after_parent_sync / normal | 28 / 14 |
| g01 · T01-11 | [prepare · 25](../foundation.zh-CN.md) | locked ∧ writes_stopped ∧ dispatch_stopped ∧ pending_boundary_checked ∧ backup_verified ∧ space_ok ∧ path_supported ∧ decoder_supported ∧ references_complete ∧ requests_rebuilt ∧ foreign_keys_valid ∧ counts_match ∧ versions_match ∧ receipts_match ∧ new_directory_synced ∧ proof_synced | none / normal | 17 / 16 |
| g02 · T01-11 | [reopen · 25](../foundation.zh-CN.md) | locked ∧ published_pointer ∧ identity_matches ∧ version_matches ∧ proof_resolves ∧ directory_verified | none / normal | 7 / 6 |
| l01 · T01-11 | [activate · 25](../foundation.zh-CN.md) | `t01_11_activation_cut_l01_activate_first_upgrade_none_l_normal_upgrade` | none / normal | 1 / 0 |
