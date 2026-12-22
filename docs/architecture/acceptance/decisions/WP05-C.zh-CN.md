# WP05-C · 获权日志与整系统故障

[WP05](WP05.zh-CN.md) · [English](WP05-C.en.md) · [CSV](WP05-C.csv) · [Pairs](WP05-C-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 29 / 175 / 349 / 497 分组 / 本地目标 / 配对行 / 执行输入 · 94 normal + 403 fixture

独立测试执行者先按合同固定可观察结果。受控接收端和真实服务分开归档。真人核验从下表第 1 行开始，故障只用可控测试域。每个对照从同一基线独立重建，固定构建、域、配置、角色、输入、预算、调度、权限、截止、采集和分卷，只改变指定事实。

- [输入](WP05-C.csv) 前九列小写，连字符改下划线，再按列用下划线连接为测试名。[配对](WP05-C-pairs.csv) 在同一组、切点、模式中由首个变体指向单项变化。逐对核同一局部判断的真值、假值和两端效果。target 保持其他适用条件成立。isolate 在最近的合法判断处隔离联动变化。state 比可达状态。evidence 只判证据。切点可为观察位置，重复执行不重复计目标。
- 未配对变体仍须执行。OR 先清空阻断再单独启用一项。逐原子记录原始求值、次序和次数。短路标未执行，修复前项才核下一项。未知、不适用、不可达和未接入不得折算假值。按 Rust 候选逐语句登记分支、原子条件、双端用例、独立变化、约束和缺口，含新增判断。表中数量不代表实测覆盖率。
- 宿主独占隔离、故障注入、计数和封存。用真实存储、Provider、日志和已接入的授权边界。normal 只准白名单状态和计量，fixture 另验详情。保留原键、首错、前后版本、证据修订和恢复动作。在私域按候选、运行、测试名和尝试归档，报告卷数、字节、积压、延迟、丢失和可证范围。每条断言记支持、反证或 UNKNOWN。拒绝不改变业务或权限。修复后再做一次获权读取和独立健康调用。
- 未接入的投题、管理、重连、导出、续办所有者、维护、采纳和发布只核现有权限、编码或合成反例，缺入口明确留空。WP06 核 Main 受理与发布，WP07 核客户端分权、续页和导出，其他角色到位时复跑。WP05 不执行真实工具，不验收完整客户端，不运行 benchmark，不量化记忆。后续黑盒执行器只投题和读取获权日志中的系统状态及正式输出。私有题库原文仅存私域，禁止公开。

## 整系统路径

路径 1 只用 [a01](WP05-A.zh-CN.md) 的真实测试名 `t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05`。c01、c10、c12、c21、c22 仅指检查点，按 normal 可见范围核证。不得在这些 c 模板下登记真人结果或另发请求。C 表 497 行全为受控输入，路径 2–6 也走受控对端。

| 顺序与用例 | 操作和故障 | 可核结果与恢复 |
|---|---|---|
| 1 · a01 · c01 c10 c12 c21 c22 | 获批真实服务流式发送一个无工具请求。记请求模型和可得实返身份、载荷引用、原生停止、用量和首末帧。Saved 提交后停进程，冷开按原槽复用两次 | 一个槽、一次意图、一次实际请求、一份已存响应，复用指向原成功。接收侧总数 1，复用新增 0。用接收侧记录独立证明，缺证则接收次数 UNKNOWN。原文和摘要一致，无工具或公开答复 |
| 2 · c19 c21 c23 | 受控进程分别在意图提交前、意图后传输前、接收后保存前、保存后回执前断电。重开用原键 | 截至故障接收计数依次为 0、0、1、1。第二种即使宿主知为零，业务仍先查原尝试。第二、三种结论不清进入 Uncertain，不重发。第一种确证无意图才重新过守卫，第四种只复用。不得重造发送许可 |
| 3 · c09 c12 c22 c23 | A 收到一次后断流，另试缺终帧和取消未确认。等过新发送期限。资源独立的 B 正常完成一次请求。重开核 A | A、B 各收到一次，A 不触发替代请求、工具或重复扣额。查询单列。晚到完整匹配结果只存一次。无查询待人工，明确放弃后晚证只追加。另起基线，确证瞬时未受理且其余条件全满足才允许同槽新增一次尝试 |
| 4 · c03–c08 c15–c20 | 意图前撤发送权限，另在已存输出跨页时撤间接来源、只读权或输出权。并发查无关 U | 前者收到 0 次，恢复重验配置和守卫。后者仍收到 1 次，停止后续披露，旧证明失效。U 可读。重新获权后重取新视图，无额外请求。核已交付副本隔离 |
| 5 · c18 c19 c24 c27 | 观察者断开、队满、日志失写后重连。另使权威写失败 | 仅观测丢失时业务继续，独立核无重复，缺证项未知。权威失写阻断新派发，日志恢复不能解除。修复存储后先查原回执，再用新工作核推进 |
| 6 · c20 c21 c22 | 截止前、恰好截止和截止后核发送，另使祖先有意图或扣额证明缺失 | 仅截止前且通过全部守卫才可能发送。整链确证零意图且扣额记录完整才按 ExpiredUnsent 等待。普通恢复不续期。仅明确续办且所有者验证通过才可有一个后继，原槽不重开 |

分别计槽、尝试、意图、实发、收到、查询、保存、复用和工具外效。逐尝试记录耗额与用量来源，未提供、不支持、冲突、待核和零分列。迟到证据只增修订，不因缺计量重发。

**c02 合成台账。** 同一候选各取 complete、known_fail、judge_error、invalid、unobserved、aborted、preflight_rejected 一行。执行即已发起尝试，完成指得到完整结果，可观察要求目标事实可读，有效要求证据链可核。累计筛选得到计划 7、执行 6、完成 5、可观察 4、有效 3、可判 2、通过 1、明确失败 1。已执行未判 4，未执行 1，按计划未判合计 5。另一版本和补跑各加一行，原七行和各分母不变。真实评分与比较后置。

## 每个模块的复跑规则

把 c20–c23 的决策、事务和尝试分别套用到 WP05 各组实际入口，包括 A、B 和字段用例。在每个产生日志的模块追加 c13–c16 的标记及依赖对照，按 c25–c28 核对原件关联。按原测试名记录入口、模块、语句、条件和切点映射。一个模板展开后的实际用例逐项计数，不重复认领同一条件。无适用事务、重试或前驱须保留理由。

c07 和 c08 联读。c08 的 allowed、denied、unknown 默认采集开且持输出授权，其他组合由前缀指明。开关和授权、来源分别按 2 × 2 × 3 核对。只有 on_granted 且来源允许并满足只读和安全条件才投影。禁止用观察权代替输出权。撤销采集影响新采集，撤销读取影响后续交付。

c12 和 c29 各按中断前已知事实核对。首帧及中间片只能标部分。拒绝只证明实际拒绝，解析或策略失败不抹掉已观察的传输。保存前中断无已存证明，保存后中断仅复用。后续在采纳前后和发布提交前后分别中断，只有已提交 Main 公开答复能计答案，M1-01 接入后验证仅正确会话可达。

## 分组和来源

按 v7 及合并后 `45470b6` 行号查源。S51 对应整系统路径，B 限定黑盒边界。

[T](../memory.zh-CN.md) · [FX](../fixture.zh-CN.md) · [P](../../modules/provider.zh-CN.md) · [F](../../contracts/fixture.zh-CN.md) · [M](../../contracts/measurement.zh-CN.md) · [S51](../system-tests.zh-CN.md) · [B](../black-box.zh-CN.md)

### c01 · T12-04 · `candidate` · T52 M5–9 F80 P52

目标 / 配对行 / 输入 · 8 / 16 / 18 · cut `none` · profile `normal` `fixture`

`matched` `no_identity` `no_version` `switched_model` `switched_version` `other_protocol` `other_role` `rerun` `late`

固定请求模型和版本。只按实返标识及其证据分组。缺失不得用请求值补齐，改变版本、协议、运行条件或补跑另列，保留旧首错及截止。

### c02 · T12-04 · `counts` · T52 M5–9,19–23 F57–58

目标 / 配对行 / 输入 · 6 / 12 / 14 · cut `none` · profile `normal` `fixture`

`complete` `preflight_rejected` `aborted` `unobserved` `invalid` `judge_error` `known_fail`

用上方合成台账逐格核分母。只对相关判断扣除缺证项，明确失败仍可判。未知不能转失败、通过或零。

### c03 · FX-19 · `isolation` · FX38 F14–16 P34

目标 / 配对行 / 输入 · 4 / 8 / 10 · cut `startup` `access` · profile `fixture`

`isolated` `storage_shared` `delivery_shared` `storage_unknown` `delivery_unknown`

启动时分别撤去独立存储和投递证明。拒开 fixture，不隐式升级 normal。运行中再使隔离失效，停止依赖该证明的后续访问。恢复须重新核验并分开启动段。

### c04 · FX-19 · `scope` · FX38 F14–16,101–103

目标 / 配对行 / 输入 · 6 / 18 / 21 · cut `submit` `observe` `manage` · profile `fixture`

`bound` `no_grant` `wrong_actor` `wrong_channel` `other_domain` `revoked` `stale_generation`

对已接入的授权判定分别固定投题、观察和管理身份。在同一受限域逐项改变授权、主体、连接、域、权限代。观察连接不派生投题或管理能力。管理动作本身留到其真实入口。

### c05 · FX-19 · `submit` · FX38 F14–16

目标 / 配对行 / 输入 · 2 / 2 / 6 · cut `none` · profile `fixture`

`speaker` `other_session` `no_speaker` `observer_only` `output_only` `admin_only`

仅检查已存在的投题授权边界。越会话、仅观察、仅输出、仅管理均不能代表 Master，更不能代批。换回正确授权后只恢复原范围。

### c06 · FX-19 · `privileges` · FX38 F14–16,62

目标 / 配对行 / 输入 · 1 / 1 / 6 · cut `none` · profile `fixture`

`admin` `no_admin` `speaker_only` `reader_only` `output_only` `reader_output`

同一主体明确持有所需授权或只持投题、观察、输出中的其一，逐项核管理越权。观察者加输出权限仍不得写入、补工具、调时或改维护。

### c07 · FX-20 · `visibility` · FX39 F10,15,62–64 P34

目标 / 配对行 / 输入 · 2 / 2 / 4 · cut `source_allowed` · profile `fixture`

`on_granted` `off_granted` `on_denied` `off_denied`

固定 fixture、只读授权和安全白名单。每个来源状态跑开关×输出授权四格。仅全真可见。采集关时即使获权也没有输出，开而无读权不外显。来源不明与禁止均封闭。

### c08 · FX-20 · `source` · FX39 F10,15,55,62–64

目标 / 配对行 / 输入 · 3 / 3 / 10 · cut `none` · profile `fixture`

`allowed` `denied` `unknown` `no_read` `off_granted_denied` `on_denied_denied` `off_denied_denied` `off_granted_unknown` `on_denied_unknown` `off_denied_unknown`

对 c07 四格逐一注入来源拒绝及未知，两种结果在受限视图中都不可见。固定开且授权时再单独移除只读权。单独恢复一个前置条件不能绕过另一个失败。

### c09 · FX-20 · `fragment` · FX39 F55,62–64 P34,48

目标 / 配对行 / 输入 · 6 / 12 / 14 · cut `first` `middle` · profile `fixture`

`safe` `unapproved` `unbound` `denied` `not_listed` `mixed` `uncertain`

未保存的授权测试片段逐项改变输入许可、来源界定、字段许可与分离可靠性。可见项按原顺序切片，安全不明整项抑制，安全可界定的部分显式标记，不补终帧。

### c10 · FX-20 · `saved_ref` · FX39 F62–64 M17–23

目标 / 配对行 / 输入 · 9 / 9 / 10 · cut `none` · profile `fixture`

`bound` `other_call` `other_attempt` `other_role` `other_item` `other_kind` `stale` `outside` `missing` `replaced`

已存结果只按不可变响应引用和获准区间投影。跨调用、尝试、角色、项、种类、版本、范围和缺件不得拼接，缺件修复后用原引用再查，不重发。

### c11 · FX-20 · `visible_set` · FX39 F58,64 M23

目标 / 配对行 / 输入 · 8 / 8 / 12 · cut `none` · profile `fixture`

`complete` `mixed_revision` `gap` `duplicate` `reversed` `length` `digest` `set_digest` `no_end` `partial` `masked` `unavailable`

固定可见全集为三片。逐片和整集核修订、序号、长度、摘要和结束标志。单独改元数据，等长替换测摘要。缺片或乱序不能报完整，补齐复验。合法遮蔽只证明获权部分。

### c12 · FX-20 · `disposition` · FX39 F62–64 P42–48

目标 / 配对行 / 输入 · 2 / 6 / 24 · cut `text` `proposal` `structured` · profile `fixture`

`saved` `middle` `before_save` `first` `refused` `parse_failed` `policy_rejected` `after_save_restart`

在各实际协议输出处分开正常结束、工具提议及维护结构化结果。断于首帧、中间、终帧后保存前和保存后。缺失未观测阶段，拒绝、解析失败和策略失败均保留原生事实。保存不代表采纳或公开。

### c13 · FX-16 · `markers` · FX28 F9–10,62–64 P34

目标 / 配对行 / 输入 · 4 / 32 / 40 · cut `detail` `status` `exception` `export` · profile `normal` `fixture`

`safe_reference` `error` `request` `tool_result` `path`

四处分别插入不同合成标记，另用允许字段和无敏感值的关联引用做阳性对照。每个出口检查正文、嵌套错误、键名、编码变体及跨片拼接。工具结果只作合成输入。

### c14 · FX-16 · `output_safety` · FX28 F9,62–64 P34

目标 / 配对行 / 输入 · 6 / 12 / 14 · cut `saved` `unsaved` · profile `fixture`

`public_item` `reasoning` `key` `credential` `verifier` `private_path` `raw_frame`

即使全权且开启采集，隐藏推理、密钥、凭据、验证值、私有路径与未过滤原帧仍不可见。用独立安全邻项验证正常可读，无法分隔时整项抑制。

### c15 · FX-21 · `closure` · FX40 F55,101–104

目标 / 配对行 / 输入 · 6 / 12 / 14 · cut `trial` `rollback` · profile `fixture`

`proved` `direct_revoked` `parent_revoked` `ancestor_revoked` `missing_edge` `stale_version` `absent_scope`

为试算及回滚建 A→B→C 和独立 U。分别撤 A、B、C，去边、改修订、缺作用域。仅依赖链全可证且当前获权才可读。U 不变。恢复后按新视图取证。

### c16 · FX-21 · `independent` · FX40 F55,101–104

目标 / 配对行 / 输入 · 3 / 6 / 8 · cut `trial` `rollback` · profile `fixture`

`proved` `absent` `invalid` `contradicted`

无来源记录必须有显式无依赖依据。删除、失效、与真实依赖矛盾均拒绝。不能把空列表当证明。

### c17 · FX-21 · `recheck` · FX40 F55,58,101–104

目标 / 配对行 / 输入 · 4 / 16 / 20 · cut `page` `reconnect` `export` `cache` · profile `fixture`

`current` `revoked` `transitive_revoked` `changed_view` `lost_mapping`

在首读后、下次放行前改变现权或间接依赖。失权立即拒绝，失效缓存与证明。原日志不删，已交付副本由宿主保管。新获权后重取，旧令牌不可复活。

### c18 · FX-21 · `opaque` · FX40 F58,101–104

目标 / 配对行 / 输入 · 4 / 12 / 15 · cut `hidden_zero` `hidden_one` `hidden_many` · profile `fixture`

`resumable` `stale_grant` `lost_tail` `cursor_mismatch` `discontinuity`

受限视图只给不透明身份、水位和可见集边界。对相同可见集隐藏零条、一条和多条，禁止数量、内部序号、空洞、位置或过滤事实旁漏。仅同视图可按稳定 detail_id 去重。

### c19 · FX-21 · `zero` · FX40 F58,102–108

目标 / 配对行 / 输入 · 13 / 13 / 14 · cut `none` · profile `fixture`

`proved` `disabled` `unsupported` `missing_stage` `missing_declaration` `version_mismatch` `missing_watermark` `missing_bound` `pending` `filtered` `dropped` `ambiguous` `process_lost` `one_observed`

用已知无派发区间逐一损坏完备性前提。冻结事务水位、各启动上界后仅观测端等写出。阶段缺口仅使相关次数未知，不能推断外部收到。修复可补证，永久缺口单列。

### c20 · FX-07 · `decision` · FX19 F56,80 P21–24,41–46,56–65

目标 / 配对行 / 输入 · 4 / 24 / 42 · cut `prepare` `permit` `save` `retry` `recover` `renew` · profile `fixture`

`true` `false` `unknown` `skipped` `inapplicable` `two_failures` `repaired_first`

逐项比真实求值轨迹。让一个前置守卫先失败，再修复它暴露下一失败。未执行、未知、不适用分列。记录版本、对象、前后态、预期与实际修订、依据、分支、依赖和下一入口。日志不得触发额外求值。

### c21 · FX-08 · `commit` · FX20 F54–57 P40–46,54

目标 / 配对行 / 输入 · 1 / 6 / 24 · cut `prepare` `intent` `save` · profile `normal` `fixture`

`after_commit_before_receipt` `before_commit` `trial` `rollback`

在 Prepared、发送意图、Saved 三笔事务逐一中断。以冷开原回执和完整事件为准，核域、恢复代、接管、事务与事件序、对象、修订、关联和原因。无提交的尝试痕迹不能替代事件，重放不重复生效。

### c22 · FX-09 · `attempt` · FX21 F57,80 P40–46,52–56

目标 / 配对行 / 输入 · 8 / 16 / 22 · cut `none` · profile `normal` `fixture`

`eligible` `unproved` `permanent` `exhausted` `deadline` `backoff` `budget` `capacity` `authentication` `recovered_success` `reused`

固定首次瞬时且确证未受理。逐一去掉重试条件，保留首错、原键、代次、尝试号、前驱、耗时、计数、原因和逐次用量。恢复后新尝试走同槽冻结上限，复用另指原成功。

### c23 · FX-09 · `uncertain` · FX21 F57,80 P44–48,54–56

目标 / 配对行 / 输入 · 5 / 40 / 56 · cut `disconnect` `missing_final` `restart` `cancel_unconfirmed` · profile `normal` `fixture`

`matched` `wrong_attempt` `incomplete` `no_lookup` `no_proof` `abandoned` `confirmed_nonacceptance`

发送后断流、缺终帧、重启发现 Sending 或取消未确认。先查原尝试，匹配完整响应只存一次。无查询能力显式待人工。放弃保留未知费用和结果，迟到只附证，不能驱动工具或重发。

### c24 · FX-09 · `pressure` · FX21 F50,57–58,101–108 M9

目标 / 配对行 / 输入 · 3 / 6 / 14 · cut `none` · profile `normal` `fixture`

`drained` `queue_drop` `write_loss` `delayed` `observer_offline` `slow_reader` `recovered`

同一业务调用并发观察者离线、缓读、队满和失写。业务不持观测锁、不等待、不递归记日志。保留积压、缺口和可证尾，重连按现权核对实际覆盖，恢复正常写出不能补造旧记录。

### c25 · FX-07 · `decision_link` · FX19 F56,80

目标 / 配对行 / 输入 · 11 / 11 / 12 · cut `none` · profile `fixture`

`linked` `bad_rule_version` `bad_object` `bad_before` `bad_expected_revision` `bad_actual_revision` `bad_predicates` `bad_basis` `bad_branch` `bad_after` `bad_blocker` `bad_next`

从一次阻断和恢复的轨迹中逐个移除依据或换成另一判断的引用。无变化和不适用须可解释。验证者不能重算缺失结果。

### c26 · FX-08 · `commit_link` · FX20 F54,80

目标 / 配对行 / 输入 · 10 / 10 / 11 · cut `none` · profile `fixture`

`linked` `bad_domain` `bad_restore_epoch` `bad_takeover_id` `bad_tx_seq` `bad_event_seq` `bad_correlation` `bad_causes` `bad_subject` `bad_source` `bad_revision`

从同一原槽的完整提交链逐项错接另一槽或另一代。只有受影响的关联失去证明。颠倒墙钟仍按因果还原。

### c27 · FX-09 · `attempt_link` · FX21 F57,80 M5

目标 / 配对行 / 输入 · 18 / 18 / 19 · cut `none` · profile `fixture`

`linked` `bad_original_key` `bad_generation` `bad_ordinal` `bad_duration` `bad_count` `bad_reason` `bad_first_error` `bad_retry_parent` `bad_reuse_parent` `bad_model` `bad_payload` `bad_intent` `bad_send` `bad_first_frame` `bad_last_frame` `bad_save` `bad_stop` `bad_usage`

用首错、合法重试、成功和复用链，逐个去掉适用阶段的依据。意图不能补实发，首帧不能补末帧，缺实返身份不得借用另一尝试。保留其他结论。

### c28 · FX-21 · `detail_link` · FX40 F55,80,101

目标 / 配对行 / 输入 · 16 / 16 / 17 · cut `none` · profile `fixture`

`linked` `bad_domain` `bad_restore_epoch` `bad_takeover_id` `bad_boot_id` `bad_detail_seq` `bad_scope` `bad_dependencies` `bad_schema_version` `bad_module` `bad_kind` `bad_stage` `bad_observed_at` `bad_elapsed` `bad_correlation` `bad_parent` `bad_committed_reference`

分别破坏已提交记录的内部关联。跨启动复用序号不能合并。依赖或范围不明另按 c15 拒绝，交付视图永不暴露物理键。回滚无提交引用合法。

### c29 · FX-20 · `stage_evidence` · FX39 F62–64 P34,42,48

目标 / 配对行 / 输入 · 2 / 2 / 6 · cut `none` · profile `fixture`

`with_evidence` `no_adoption` `no_main_commit` `proposal_only` `maintenance_only` `saved_only`

用合成反例检查阶段。去掉明确采纳或 Main 公开提交证据，任何提议、维护结果或已存可见正文都不能补足。真实采纳、公开与逐阶段故障留在对应后续实现。
