# WP04 · 精简前后断言对照 / Assertion mapping

[执行记录](record.zh-CN.md#tier-10) · [Record](record.en.md#tier-10) · [分层规则 / Policy](../../../workflows/testing.md) · [基线 / Baseline](https://github.com/ExplodeCode6324/secretary-rust-core/tree/77a763c8de8e3656dfb144f9adea941e53539c6d/tests/unit)

以下是测试作者预先约定的判据及其源码位置。运行和变异结果看执行记录。字段号与变体名可在对应文件中搜索。箭头表示旧断言由右侧继续检查。同一测试名可含多个变体。

These are the authors’ expected outcomes and source locations. See the record for run and mutation results. Search each linked suite for the field ID and variant. Arrows map prior checks to their replacements. One registered name can exercise several variants.

## 保留原名的合并 / Consolidation under existing names

[A · f001–047](../../../tests/unit/tests_field_a.rs) · [B · f048–087](../../../tests/unit/tests_field_b.rs) · [C · f088–124](../../../tests/unit/tests_field_c.rs) · [D · f125–144](../../../tests/unit/tests_field_d.rs)

A、B 的 13 个入口保留。删除 `Account` 的逐行标记和总数核对，保留相邻实测。C、D 删除未使用的约束表。共享变异输入构造、解码及溢出检查。保留 [d04 架构和离线边界](../../../tests/unit/tests_static.rs)。

All 13 A/B entries remain. Removing `Account` marks and totals preserves adjacent runtime assertions. C/D drop unused constraint tables. Mutation setup, decoding and overflow checks share helpers. [d04 architecture and offline boundaries](../../../tests/unit/tests_static.rs) remain independent.

| 范围 / Scope | 保留或增强的判据 / Retained or stronger checks |
| --- | --- |
| A · R0 · f001–013 | `MarkerCtl` 逐项改域、版本、目录或配置，拒绝错误开库，恢复后重读回执。无效隔离证明不得提权。 / Vary domain, versions, directory or profile. Reject invalid opens, restore and reread the receipt. Invalid isolation cannot elevate access. |
| A · R0 · f014–030 | 绑定错配拒绝，f019 同字节键与来源仍独立，同意图重放、异意图冲突。篡改回执拒绝，恢复后可验。 / Reject mismatched bindings. Keep f019 opaque keys distinct from identical source text, replay the same intent and reject conflicts. Reject edited receipts and verify restored controls. |
| A · R0 · f005–006, f031–047 | `check_manifest_head` 也用于 f042–043。真库头可开，错型、溢出及类型合法但与库不符的值拒绝。f031 仅把等内容文本的来源换成另一已签发 ID，`Backup::open` 须报 `Domain`，原备份仍可读。 / Check real heads, bad shapes, overflow and legal numbers inconsistent with the database. Swap only the source ID between identical texts. Require `Domain` and retain original backup access. |
| B · R0/R1 · f048–056 | f054 的 `correlation` 缺失、空值和数字 42 移入 `rejects::<Member>`。单个空白或混批均不得推进状态或留下回执。保留合法标签、重放、关联页及绑定篡改检查。 / Share the missing, null and numeric 42 decoder failures. Blank correlation alone or in a batch leaves state and receipts unchanged. Check valid labels, replay, filtered pages and forged bindings. |
| A/B · R0/R1 · f023, f057–068 | 拒绝模型冒充作者及越权读取。对象损坏或丢失后核无关读写、回执、备份修复及冷开。非法 UTF-8 区间或失效引用不得改变状态或出具回执。 / Reject author spoofing and unauthorized reads. After object damage or loss check unrelated work, receipts, backup repair and reopen. Invalid UTF-8 spans and stale references cannot mutate state or issue receipts. |
| B · R0/R1 · f069–087 | 核跨主体、篡改、错过滤器和错页。f073 授权变化要求重同步。f074 保留双变化，另在授权后取游标，撤回时权限修订不变、可见代次加一，旧游标 `Denied`，新页排除撤回项。 / Check principal, tampering, filters and page consistency. Grant change requires resync. Keep the combined change and separately capture a cursor after granting. Withdrawal advances visibility alone among these revisions. Deny continuation and exclude the withdrawn item from fresh pages. |
| A/D · R0 · `input_call` | D 的 `input_call_02` 保留 18 个单项篡改、拒绝后无调用或回执。D 的 `input_call_05`–`08` 共用 `sigkill_route`，保留四个子进程名及断点见证。提交前无半笔可重入，提交后回执前只提交一次，核重放、冲突及后续进展。 / Preserve 18 single mutations with no call or receipt on refusal. Four exact child names share one SIGKILL harness with cut witnesses. Check rollback and re-entry before commit, one commit before receipt, replay, conflict and subsequent work. |

## 旧名去向 / Retired registrations

C 中 31 个旧名、D 中 15 个旧名并入下列变体。C 另删 `f3_csv_309_reconciliation_and_traceability`，只核名称和固定数量。合计 47 个旧名。

31 old C names and 15 old D names merge as follows. C also drops `f3_csv_309_reconciliation_and_traceability`, which only reconciled names and fixed counts. Total retired names equal 47.

| 旧 → 新 / Old → retained | 数 / Names | 判据 / Oracle |
| --- | ---: | --- |
| C R0 · f090 constraint → `on_missing`, f092 `cross_domain`, `missing_ref`, `wrong_version_for_fixed_ref` → `wrong_ref_type` | 4 | 空与空白会话各验 Speak、Observe。四种范围标签不得越权。保留 f091 观察权改为合法管理员枚举仍拒绝、原授权仍有效。 / Reject empty and blank sessions for both capabilities and deny escalation with four scope labels. Keep f091 forged Admin denial and original-grant control. |
| C R1 · f095, f099 · `min` → `valid`, `incompatible_binding` → `min_plus_one` | 4 | 恢复代次 0、版本 1 可用，各加一拒绝。 / Accept restore epoch 0 and schema 1, reject each successor. |
| C R1 · f105 constraint → `wrong_id_type` | 1 | 有键帧拒绝异类、畸形和大写摘要，无键帧拒绝来源 ID 和其他尝试。 / Reject wrong IDs and malformed or uppercase digests on keyed frames, source IDs and other attempts on unkeyed frames. |
| C R0 · f113 `self_asserted_right` → `missing_ref`, f121 `valid`, `wrong_id_type`, `forged_binding` → f112 同名 / same, `foreign_binding` → f118 `view_mismatch` | 5 | 别人的合法授权续读须重同步。核独立视图 ID，拒绝改页和跨视图拼接，保留 f124 对照。 / Resync on another principal’s grant. Check distinct view IDs, reject edited and spliced pages and retain f124 controls. |
| C R1 · f122 → f097, f123 → f098 | 17 | 6 种启动 ID 和 11 种序号变体按原名同时验 `read.end` 与 `append.transaction`。拒绝缺失、空、错型、异域或伪造绑定，序号只接受正整数至 `u64::MAX`，核原帧与状态。 / Run six boot-ID and eleven sequence variants under their original variant names on both frames. Reject missing, null, mistyped and wrong bindings. Sequence accepts positive integers through `u64::MAX`. Recheck intact frames and status. |
| D R0 · f127 constraint → `valid`, f129/f135 constraints → 各自 / respective `wrong_id_type` | 3 | 单条追加的 subjects 精确等于该来源。空 ID 撤回和读取均拒绝，核状态、合法回读和后续操作。 / One entry has exactly its source as subject. Deny withdrawal and read with empty IDs. Check state, valid reads and continued work. |
| D R1 · f135 → f129, f140/f143 → f131 · `null`, `wrong_type`. f140_f143 constraint → f131 `null` | 7 | 共享 SourceId 和 Filter 解码器，保留数字、数组、额外字段及空输入。实际快照和同步仍验默认和变更过滤器。 / Share SourceId and Filter decoding with numeric, array, extra-field and empty inputs. Keep default and changed filter checks on snapshot and sync. |
| D R0 · f141 constraint → `missing`, f144 constraint → `other_view` | 2 | 快照往返，两种水位空值解码拒绝。空库首写前空串要求重同步，签发的空快照可同步并接收首写。另撤回筛选外来源，权限修订和筛选成员不变，旧水位失效、新水位恢复。 / Round-trip the snapshot and reject null watermarks in both decoders. On an empty domain reject a blank token, sync a signed snapshot and deliver the first write. Withdrawal outside the filter preserves grants and filtered members but invalidates the watermark. A fresh one recovers. |
| D R1 · f133/f137 `interior`, f136 `min` → 各自 / respective `valid` | 3 | 同一执行分支保留页长 16、读取上限 256 和偏移 0。 / Same branches check limit 16, read maximum 256 and offset 0. |

## 新增判据 / New checks

- **R0 · C/D `host_assigns_*`**。伪造权限和字段名的正文仍按原字节保存。核追加、输入和调用三条路线的真实作者、流、会话、关联与键，拒绝越权。观测帧不含载荷，回执匹配，授权视图中须实际出现事务行。 / Persist forged text verbatim. Check host authorship, stream, session, correlation and keys for append, input and call. Deny escalation. Trace frames omit the payload and match the receipt. The owner view must actually contain transaction rows.
- **R0 · [6741/6742](../../../tests/unit/rotation_windows.rs) · `trace_window_6741_6742_*`**。初读和续读各 11 种。只允许打开卷消失时重试对应封卷一次。其他打开错误和封卷消失均不得重试。校验替代文件、封尾、启动、身份、序号、前卷摘要、帧数及前缀。失败时初读清空并报缺，续读要求重同步。核后续观测和业务追加。 / Eleven variants per entry. Only a missing open volume permits one retry of its exact sealed successor. Check zero retries on other errors or missing sealed volumes. Validate existence, footer, boot, identity, sequence, previous digest, count and prefix. Failed initial proof returns no rows and reports loss. Failed continuation requires resync. Check subsequent observation and append.
- **R0 · [7720](../../../tests/unit/rotation_windows.rs) · `trace_window_7720_*`**。真实队列满后，轮转、停机各验收尾补记成功和失败。核收尾切点、磁盘和健康状态。成功确认缺口并封卷，失败报缺、标损、禁止正常封卷，核恢复或重开后进展。 / Fill the real queue. Exercise gap success and failure at both rotation and shutdown. Check the finalization cut, disk and health. Acknowledge and seal on success. On failure record loss, mark impairment and prevent a clean seal. Check progress after recovery or reopen.

## 类型依据和限制 / Type evidence and limits

A–D 文件头记录构造入口。必填 Rust 参数不能省略或传入异型值，`Option` 的 `None` 仍需按合同验证。宿主选择的方法、SQL 派生值、签名游标和权限不由类型证明。保留实际解码、错绑、越权与恢复检查。新增反序列化、可选字段、原始构造或其他写入入口须重审。

The module headers identify constructors. Required Rust arguments cannot be omitted or mistyped. Test permitted `None` values against the contract. Host routing, SQL derivation, signed cursors and permissions still need runtime evidence. Revisit type assumptions on new decoders, optional fields, raw constructors or alternate writers.

WP04 缺少相应入口或状态的变体仍为 `NOT_TESTED`，见各文件头的 f008、029、030、064、090、106、108、111、127、141、144。邻近拒绝用例不抵扣。 / Variants with no WP04 entry or state remain `NOT_TESTED`. See suite headers for f008, 029, 030, 064, 090, 106, 108, 111, 127, 141 and 144. Nearby refusals do not substitute.
