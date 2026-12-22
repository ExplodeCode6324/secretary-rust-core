# WP06-A · 独立原生循环、预算与同轮恢复

[English](WP06-A.en.md) · [WP06](WP06.zh-CN.md) · [CSV](WP06-A.csv) · [Pairs](WP06-A-pairs.csv) · [T02 / T05](../foundation.zh-CN.md) · [A3](../continuation.zh-CN.md) · [XG-03](../index.zh-CN.md)

**NOT_TESTED** · 50 族 · 62 / 292 / 510 / 917 · 907 c + 10 l · 240 target, 8 isolate, 31 state, 13 evidence

#13 合并版 053c49e 原行 · [R](../../modules/agent-runtime.zh-CN.md) · [P](../../modules/provider.zh-CN.md) · [S](../../modules/settings.zh-CN.md) · [M](../../modules/main.zh-CN.md) · [C](../../modules/context.zh-CN.md) · [W](../../modules/conscious-work.zh-CN.md) · [N](../../modules/notification.zh-CN.md) · [F](../../contracts/fields-runtime.zh-CN.md) · [D](../../system/dependencies.zh-CN.md)

## 执行者从哪里开始

- **最小演示先做 a51。** 在隔离新域准备一份获权随机原文，固定版本、配置、时间、角色、单模型槽和小窗口。WP05 真实调用与恢复通过后，经生产角色接口先验受控回放，再按批准范围跑真实模型和无害工具。独立验收原生循环，Runtime 不依赖 Main 策略。下一步才以真实轮接入 log_list、log_read、conscious_query、conscious_update 和 master_notify。World、索引、Task、维护停用。每个场景从独立合法副本开始，禁止直写业务表。最小循环只用获权 log_read，不以未投产的 Task 作为所有者。
- **接续入口。** [WP05 调用](WP05-A.zh-CN.md)与[预算](WP05-B.zh-CN.md)保留原协议对照。这里补带认领和额度的 Main 轮、真实工具与配置。a01–18 对 T02，a19–25 对 T05，a26–49 对 A3，a50 对 XG-03，a51–62 补独立循环、竞态和判断对。a26–40 默认沿用 [A3 初态](../continuation.zh-CN.md)。状态互斥时分别到达指定状态，不能让同一代同时有未发和已发记录。前缀用 a13–15、a50，首次接受与后续汇报用 a43、a46。三条试用及各自两种日志配置另见[首试](../trial.zh-CN.md)。
- **证据界限。** 每组都核原件、修订、接收计数、实际派发与扣额、工具回执、用户可见内容和独立输入 B 的进展。正常日志只记允许的脱敏项，其余用获权私有证据。真实服务无法独立见证的接收次数为 UNKNOWN。任何必要前提未触发都不能记通过。WP07 补客户端与长历史联验，WP08 补内置任务和外效，WP12a 补维护，WP12b 补软重置，WP14 另做获准比较。按[归属](../routes.md)只在排入阶段复验各族。按[黑盒合同](../black-box.zh-CN.md)，设施完整验收前不量化记忆。

## 逐条件与断点

1. 独立测试执行者先冻结预期。每组按局部目标、配对行、输入数列示。第一项为指定局部对照，↔ 后逐个单改，+ 后为另跑的边界或恢复。axis 是变体前缀，与各 cut 做直积。每个非空前缀以一个下划线连接变体。live 项另列，实际变体名加 live_。CSV 前九列小写，连字符换下划线，以单下划线连接为唯一测试名。c 受控，l 真实服务，本表均为 normal。live 只列真实成功或合规探测所需的输入。受控故障不得施于实服。每个模板衍生的不同子情形须加子编号，按候选、运行、测试名和尝试单独归档。不得为凑证据重投。
2. 配对表给出条件、两端精确名称和两边局部结果，按 pair_id 去重。target 是拟独立翻转，isolate 是需先隔离的联动项，state 比状态，evidence 在证据副本验判定。配对只引用受控输入。相同条件的多个边界或跨表重复只按实际源码位置计一次。受控端可控时钟、帧、顺序与故障，仍用生产入口、真实存储及持久迁移。未接入或类型约束导致不可达时留证，不能伪造合法前态。
3. 在实现单逐句对照 Rust 文件、函数、match 各臂、guard、错误传播、短路、并发、超时、取消、状态边和恢复。例 a09 的开关、进展、余批、总期限、现权合取，从 11111 分别改成 0––––、10–––、110––、1110–、11110。按真实求值顺序记，短路项为未执行，不为假。析取从全假逐项置真，混合式见 a55–56。采集不得重复求值。不重复计前置拒绝后的下层判断，先修复前置再补对。每个新增条件补对，逐项列已证、约束有据和缺测，语句、分支、路径分开统计。表内目标不代表覆盖率。
4. 凡持久命令均按 a30 的提交前、提交后回执前、回执后，交叉同键同文、同键异文、同义换键和失权重放。按真实入口给每格追加测试名，即使只列了该组特有的对照。无独立命令键的内部迁移只按真实所有者键、事件、槽或 ToolKey 验，记录不可适用格。改变键只在隔离副本验证竞争和业务唯一性。崩溃与断电分开，断电另附同步和重启证明。提交未明先查原键，证实无提交且无未决效果才可续办。已发未明只查原尝试。保留首错，逐个解除阻断并重验现权，核恢复后的唯一实际结果及无关工作仍能推进。

## T02

### a01 · T02-01 · `prepare` · R48–49 P21–24,56,58

6 / 12 / 14 · `same_current ↔ changed_body changed_binding obsolete equal later unknown` · axis `build commit`

Main 在装配和意图提交各固定 Call 截止更远，能力到期前一拍为对照。逐次比实发体、权限、次数与检查点。刷新后复验，重组不得延时或另扣。

### a02 · T02-02 · `save` · R48–53,81 P40–46,54

3 / 3 / 7 · `complete ↔ no_commit lost_reply complete_in_memory + intent_before_transport after_remote_accept after_save_before_delivery`

分别在意图提交前、提交后收齐前、收齐未存、保存后工具前断电。重开先按槽核实，再核实际发送、唯一扣额、停止原因、工具意图。只对完整 Saved 继续一次。

### a03 · T02-03 · `begin_send` · R49,60,81–82 P44–46,56

9 / 18 / 20 · `transient ↔ unknown auth permanent capacity spent equal early empty revoked` · axis `direct after_lookup`

已证未受理、退避满足、可再试一次。核原首错、尝试序号和逐次扣额。拒绝后改正配置或补额，另验到期仍不得发。传输层不得自行重试。

### a04 · T02-04 · `lookup` · R49–51,59 P45–48

5 / 5 / 10 · `matched_final ↔ stream_break missing_final cancel_no_ack no_lookup wrong_attempt + nonaccepted abandoned still_unknown late_after_abandon`

先故障后按原尝试核查。逐项提供完整匹配、确证未受理、Master 明示放弃或无结果。未明不发不执行片段，放弃不清费用或其他未知，放弃后晚到只附证。

### a05 · T02-05 · `advance` · R50–53,57–60,64 P43,48

9 / 9 / 13 · `paired ↔ duplicate_id missing_id truncated wrong_type unknown_tool revoked wrong_result reversed split_group + body_and_calls repeated_error changed_args_same_key`

从 a05 接回 WP05 的解码结果。两项同回复，逐项查 ToolKey、参数、回执、顺序和下一请求。唯一配对失败拒绝整组。可定位的错误只给类型化结果，禁止拼造成功。并存正文保持草稿。

### a06 · T02-06 · `advance` · R51–53,57–60,88–90 F40

8 / 8 / 14 · `granted ↔ pending denied expired revoked mismatch consumed source_lost grant_lost + read_receipt_only after_approval before_write after_write third_waiting`

strict 先 log_read 再 master_notify。首读完成第二项待批时重启。纯读不取批准。核首项原回执和交回现权、第二项审批消费与本地发布同笔、第三项不抢跑。终局含拒绝按序闭合一次。缺权先复核。

### a07 · T02-07 · `settings_activate` · S5–17,27,43 R49–53

5 / 5 / 11 · `activate ↔ invalid no_support stale no_admin withdrawn + tighten rollback competing_current precommit_crash postcommit_crash`

先留 A 版 Saved 与未做工具，再切 B。断点按实际提交判定唯一生效版及事件。旧响应按 A 解释，收紧后未执行项拒绝，新轮绑定当前版。回退新建版本。失败重读指针再申请。

### a08 · T02-08 · `turn_resume` · R72,81–84 M73–75

3 / 3 / 11 · `twentieth ↔ twenty_first expired replay + nineteenth debit_crash saved_crash reboot resume new_input pending_unknown`

关闭自动，限 20。从 19 到 20 再试 21，另在第 20 次提交扣额及成功保存后分别断电。重启不退款，停放保存步骤，B 可答。普通恢复不增额，显式补额见 a54。

### a09 · T02-09 · `advance` · R81–84 S34–37

10 / 10 / 15 · `preauthorized ↔ off id_only repeated_text tool_retry zero equal past revoked stale duplicate + revoke_before_commit revoke_after_commit concurrent_same concurrent_other`

以新增已消费必读区间为可证进展。下一调度机会比较批初基准，交叉撤权与提交先后。先撤不续，后撤不准再发。核 QuotaGranted、原总截止与累计实耗。

### a10 · T02-10 · `advance` · D38–44 M73–75 R82–84

4 / 8 / 20 · `at_limit ↔ empty blocked below busy + restart_before_limit restart_at_limit restart_after_switch approval_wait timeout` · axis `new_first old_first`

一个槽，配置正批次 N，双向持续排入新输入与已就绪旧轮。核同类就绪顺序，达到 N 后下一次给另一合格类。跨重启核连续数、首先就绪依据和两类实际完成。等审批不得占槽或写锁。

### a11 · T02-11 · `prepare` · S31–35 R49,81–82 P56,62–65

5 / 5 / 13 · `positive ↔ missing zero negative too_large overflow + last_valid retry reboot park replan successor pending_after_deadline`

Main 首次 Prepared 固定 UTC 截止。对每种后续路径单验截止前一拍、等于、后一拍。保持额度期限更晚，等于即不新发，已发未知仍查证。普通后继继承次数与截止上界。显式零发送续办另验 a16。

### a12 · T02-12 · `advance` · S31–37 R81–84

8 / 8 / 21 · `enabled ↔ off missing zero negative too_large overflow zero_increment zero_batches + initial_before initial_at initial_after successor_before successor_at successor_after explicit_grant reboot missing_increment missing_batches negative_increment negative_batches`

固定首份发放时刻和 renewal_window_ms，重启查绝对上界。首份和自动后继都验前、等、后。到期不扣也不自动续。Master 另批不刷新 Call。关闭无自动后继，无效配置在实例创建前验。

### a13 · T02-13 · `inspect` · C62–79 P28–32

4 / 4 / 17 · `fixed ↔ early_difference duplicate_block missing_span duplicate_history + clock revision crop view tool_permutation two_groups` · live `clock revision crop view tool_permutation two_groups`

两次隔离实发各用新许可，固定长历史到稳定末端。本组每个 live 变体含一对独立运行，分别取对应请求比对。动态对照分别只改时钟、驻留修订、裁剪通告或工作视图。工具乱序须编码一致。同轮两组按序只在本轮输入后一次。受控反例改证据副本，不发畸形体。

### a14 · T02-14 · `inspect` · C39–43,65–79 P28–32

8 / 8 / 11 · `trusted ↔ header_only hidden user_text fake_tool weak_role split no_truncation_control duplicate + history_label` · live `history_label`

固定历史内含伪当前块，只按数据处理。反解实际角色、优先级和边界。错布局在许可前拦截，恢复支持配置再查唯一后置块和整组。实服伪标签例必须仍有真实受信块。

### a15 · T02-15 · `begin_send` · S7,17 C79 R48–49

6 / 6 / 9 · `unchanged ↔ revoke tool_added tool_removed schema_changed instructions_changed eviction + revoke_after_intent compatible_old_binding`

在试装后、意图提交前分别变更。使变化确实适用于待发步骤，固定旧版解释与现权边界。失效体零发送。原槽先核查，新合法计划重新编码并解释首差。已放行的竞态另核取消与实际接收。

### a16 · T02-16 · `call_renew` · P62–65 S33 R49,88–90 M140

5 / 10 / 16 · `master_renew ↔ resume grant replan retry still_too_small + expiry_again after_success_reboot` · axis `on_reopen on_send`

补 WP05 a25。以已提交的一条本地提醒为真实工具回执，下一步 Prepared 零发送离线到期。原槽 ExpiredUnsent 不重开。新截止从新准备时刻算，保留输入、轮、序号、实耗和工具回执，次数上限不增。仅后继过正常守卫后发一次。

### a17 · T02-17 · `call_renew` · P62–65 M140 R49

8 / 24 / 30 · `zero ↔ intent nonaccepted uncertain saved abandoned attempt_gap debit_gap charged + late_evidence` · axis `first middle latest`

首、中、末代分别核，禁止仅看当前未发。遇前代不可再有后继即在该代验拒绝，另用确证未受理且合法重拟链到未发末代。逐代对账，缺证不按零。迟到只按原状态处理。

### a18 · T02-18 · `call_renew` · P62–65 R81–84 M136–140

11 / 22 / 30 · `valid ↔ not_master no_admin revoked empty changed stale ended ambiguous already_linked missing old_request + concurrent_same concurrent_other new_expiry` · axis `preflight commit`

预检与提交复验各跑。记录新检查点、代次、审批依据、回执及截止同笔。原命令重放不再延时，再次到期另请决定。同键与异键交叉三断点见 a53。

## T05

### a19 · T05-01 · `encode` · C83–96

1 / 4 / 16 · `equal ↔ above + below shrink` · axis `configured_input native_input configured_window native_window`

W=16384、I=14000、O=2048、G=S=512、R=0。输入瓶颈 U=12976。共享窗瓶颈移除独立输入限制，U=13312。其他上限更宽。每项 E=U−1、U、U+1，前二发一次，末项不可分、不可再裁时停放。缩小后重组。

### a20 · T05-02 · `limits` · C83–96 P21–24

3 / 9 / 18 · `bounded ↔ unknown invalid_fallback unsupported + validated_bound no_independent_constraint` · axis `independent shared both`

分别核独立输入输出、共享和并存。关键未知逐个替换，只在经验证的保守界内准入。核各限单位与能力依据，补有效能力，原输入不改重新计量。

### a21 · T05-03 · `encode` · C92–96

3 / 3 / 7 · `separate_bounded ↔ intensity_only required_unsupported excess + disabled included validated_intensity`

推理关闭和已含 O 时 R=0，另占且有独立可执行上限才另扣。只有强度档时若关键上限无证则停。分别核请求声明、硬限、预留和实际 usage。调整预算后重编。

### a22 · T05-04 · `encode` · C92–96,122

1 / 6 / 18 · `fits ↔ one_over + shrink_after_growth` · axis `status tool_definition tool_result attachment envelope next_page`

分别使最终编码多一单位。核同一状态块、清单、工具定义及往返、来源、包装、页与保护项随体重新计量。不得按旧估算发。用可达最近两侧复测。附件仅在支持时测，未启用登记未测。

### a23 · T05-05 · `context` · C35,96,105,122

5 / 5 / 14 · `split ↔ atomic intent_lost unsupported min_above zero + min_equal next_segment reboot_between_segments tool_ref tool_cursor missing_original tool_min_above tool_no_ref`

超大输入先存原件，逐段核意图、来源全集、目的、未读区间与中间结果。超大工具结果以原 ID 给合法引用、总量、实区间和游标。最小结构放不下不拆组不截参。重启续段或转 A3 换窗、结束。

### a24 · T05-06 · `lookup` · C124 R60 P44–46

7 / 7 / 15 · `useful_change ↔ unknown new_id unchanged restart assembly_exhausted repair_exhausted timeout + reserve page segment input protected capability health`

明确拒绝先记实发摘要和首错。逐次改变预留、分页、分段、输入、保护、能力或健康并证明有用。验原重试上界、停放原因和实际接收次数。纠错路径另固定已保存坏格式。

### a25 · T05-07 · `prepare` · C86–96

3 / 3 / 7 · `one ↔ zero minus_one overflow + one_estimate_two real_minimum first_fit`

按 WP05 b20 调预留，核 Signed 与实际估算分开。局部 E=1、2 验 U=1 的两侧。真实最小请求若仍超则保持零发送，逐减预留到首次合法。负值不截零，溢出不建伪余额。

## A3

### a26 · A3-01 · `turn_replan` · M121–140 S43

2 / 2 / 5 · `replan ↔ settings_only no_change + reboot_after_switch reboot_after_replan`

按 A3 基线，停放 A 后先切大窗，再以原轮显式重拟。比较新旧绑定、检查点、认领、累计次数。成功后才按守卫恢复，最终一次答复与 Handled。重拟本身没有发送。

### a27 · A3-02 · `turn_replan` · M136–139

5 / 10 / 12 · `bound ↔ no_admin other_turn stale wrong_claim wrong_actor` · axis `check commit`

分别更改管理身份、命令目标和当前绑定，其他条件合法。无权不得获旧回执，失败认领不动。恢复合法身份重读原轮与修订，再用获准意图。

### a28 · A3-03 · `turn_replan` · M138–139 S5,43

6 / 6 / 8 · `active ↔ staged rejected withdrawn replaced pointer_changed unsupported + replan_commits_first`

让另一激活在预检后先提交，再反序。按提交点核生效指针和唯一绑定。败者不得覆盖，重新指定当前兼容版本再试。

### a29 · A3-04 · `turn_replan` · M138–139 C96,122,124

6 / 6 / 7 · `fits ↔ small protocol_gap missing withdrawn revoked correction`

重拟仍须完整试装。核零出站、原停放、故障与下一入口。分别补窗口、协议、原件、权限或新来源并重验。撤回正文不复活。

### a30 · A3-05 · `turn_replan` · M136–139

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · axis `first_wins second_wins` · cut `before_commit after_commit_before_receipt after_receipt`

交替放行同修订竞争。先截断一方，在确有胜者时才按提交顺序命名，先放行不保证胜出。每个切点按原键查真实提交。同键同文只补缺，已有同键异文冲突，换键只作竞争不补发。核一份后继、绑定和回执。未提交且无未决效果才继续原意图。

### a31 · A3-06 · `turn_replan` · M138–140 P58–65

3 / 3 / 6 · `replan_first ↔ send_first ambiguous lost_race + proven_nonacceptance expired_unsent`

单测仍在期限内、未发且因变化失效的 Prepared。另从两条路径仍各自可行的合法前态安排竞争。重拟胜则旧槽关闭且不得取许可。发送胜则先核原尝试，失效体不得靠竞争放行。另跑确证未受理，符合处置才换代。

### a32 · A3-07 · `turn_replan` · M138–140 P45–46

3 / 3 / 6 · `eligible ↔ sending uncertain abandoned + lookup_unavailable abandoned_late`

已提交发送意图不退款。查原尝试或等待人工。明确放弃也不改未知事实。独立许可仍需按原处置与当前授权判断，不得走零发送续办。

### a33 · A3-08 · `turn_replan` · M138–140 R49–53,90 P43–46

3 / 6 / 8 · `saved ↔ late_conflict no_decoder revoked` · axis `text tools`

分别在文本和工具组已存时换配置，按原协议消费。缺兼容读取器先补支持，已做项不重跑，迟到证据不覆盖成功，未做重验权。

### a34 · A3-09 · `turn_replan` · M73–75,138–140 R84

5 / 5 / 11 · `clear ↔ b_active empty pending pending_correction revoked + slot_then_quota quota_then_slot correction_then_approval approval_then_correction restart`

区分试装失败和安装后仍受独立条件阻止。组合两项等待，分别正反序解除，最后才取槽或等 SlotAvailable。重启核实际占用，不靠旧唤醒。

### a35 · A3-10 · `advance` · M35 R88–92 C13–17

3 / 12 / 16 · `same_local_id ↔ b_response b_ordinal b_result` · cut `before_b_close after_b_close before_a_close after_a_close`

A 首项本地通知已提交，次项待批。B 同名同 ID 独立完成。重启后 A 原结果有序闭合。每种错配在交回或编码前拦截，不伪造已提交结果。逐次反解 B 无 A 孤项、A 不借 B 结果、通知仅一条。错误配对用受控副本核拒绝。

### a36 · A3-11 · `advance` · R51–53,88–92

5 / 5 / 8 · `whole ↔ missing duplicate reversed foreign shared_remote + independent_encoding_unavailable repair_complete`

以原调用和回执修复。远端不能隔离时禁用该续接方式，独立编码不可用则等待或合法结束。下一请求核组连续、顺序和 ToolKey。

### a37 · A3-12 · `turn_replan` · M35,85–111,138 R90–92 C13–17

3 / 3 / 7 · `current ↔ b_corrects b_revokes b_commits + a_wins b_wins evicted_again`

先后提交 B 与 A 恢复。不得沿用旧权限或旧窗口。以当前 Residency 重算，保留实际来源时间、缺页及原组协议，依赖解除才发。软重置真切代留 WP12b。

### a38 · A3-13 · `turn_end` · M136–141

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

仍超窗时由 Master 结束。原键复核已提交 Closed、每个输入 Handled、理由、剩余义务、事件和回执同笔。保留既有结果、撤销未发意图，无第二次处置。未提交且无未决才可按原键继续。

### a39 · A3-14 · `turn_end` · M136,141 P46

5 / 5 / 8 · `clear ↔ uncertain sending revoked stale missing_reason + verified abandoned`

分别核查后结束、按原规则放弃后结束。未知仍保留。WP06 不制造外效，缺核查所有者与缺隔离两项待 WP08 真实入口逐项翻转，当前不计通过。

### a40 · A3-15 · `turn_end` · M136–141

3 / 3 / 6 · `end_first ↔ replan_first closed_end closed_replan + reopen replay_original_end`

容量受阻时一方指定可行配置，另一方明确结束。以修订同版并发，败者重读，Closed 对新命令不再换代。旧命令重放只核原回执。

### a41 · A3-16 · `encode` · C83–96 M138–139

1 / 3 / 15 · `equal ↔ above + below raise_binding raise_nonbinding` · axis `independent shared both`

在原轮重拟重复 a19 的 U−1、U、U+1。仅独立时 U=12976 且不扣 O，仅共享时 U=13312，两者取小。各扩真正瓶颈，再验增长与安全只扣一次。

### a42 · A3-17 · `encode` · C83–96 M138–139

4 / 8 / 10 · `valid ↔ zero unknown overflow double_count` · axis `included separate`

原轮切换时分别试已含推理和另占共享窗口。双扣仅为对账反例，在判定临界处比 BudgetEvidence 及发送。补有效上限、减少输出或恢复正确算法再验。

### a43 · A3-18 · `conscious_update` · R66 M65,134 W22,39,45,51–55

7 / 7 / 14 · `approved ↔ pending denied revoked expired new_revision no_right consumed + restart_before_decision restart_after_decision default_authorized default_revoked disconnect_before_approval` · live `first`

strict 首承诺用 conscious_update，必要批准与 Work.accept 同笔。决定前后分别重启。确定未获批使草稿不可发布，原轮一次未接受说明，保留旧承诺，不重批。default 仅现权内免批。实服先查原承诺不存在再追完整往返。

### a44 · A3-19 · `master_notify` · M115–119 N27–30

4 / 12 / 30 · `identical ↔ rewrite revoked ambiguous other_item + explicit_add repeated_add ambiguous_add changed_span same_intent_new_source` · axis `new_key other_turn lost_receipt`

无 Task。固定同一已发布机会，在换键、换轮和冷开后查业务三元组。原文一致返回原获权回执，改文冲突，均不再消费或改变已读。只有明确且唯一的追加才新增机会。新机会首写见 a55。

### a45 · A3-20 · `sync` · R66 M134 P34,48 W51–55 N7

4 / 24 / 48 · `waiting ↔ denied expired interrupted reconnect + power_loss_before_saved power_loss_after_saved disconnect_before_decision` · axis `draft_early draft_middle draft_last hidden_early hidden_middle hidden_last`

strict 流式早、中、末片分别出现承诺。允许草稿从首片标识，零曝光从首帧缓存。核拒绝、过期、断电和重连各自实际可见字节与处置。无接受回执不得确认、建承诺或发对应通知。已展示预览不能收回，终局失效后清理展示，重连只恢复可见状态。

### a46 · A3-21 · `sync` · R50,66 W39,45 N7

4 / 4 / 9 · `receipt ↔ missing wrong_item invalid hidden_source + after_accept_before_reply after_publish_before_receipt already_reported` · live `existing`

接受后答复前及发布后回执前断电。重开只取原接受，不再批准或再次发布。接受回执不授予通知权限。实服既有承诺汇报查原件，比较 a43 实际往返、调用、等待、实发量和发布时点。

### a47 · A3-22 · `main_assess` · M33–35,85–111,134 W51–55

2 / 4 / 6 · `b_completed ↔ b_queued mixed_pending` · cut `before_closure after_closure`

同权限独立 B 查询在 A 待批时到达。分别让 B 先答或仍排队。在 A 拒绝结案两侧重启。核 A 只结原认领，剩余项按序记录因终止未执行。B 按独立归属继续，不清混合输入更正。

### a48 · A3-23 · `main_assess` · M85–95,105–111 C33–35

9 / 36 / 60 · `complete ↔ unsent omitted duplicate wrong_revision wrong_split foreign_object wrong_source split_utf8 ambiguous + fabricated_id partial_window overlapping_spans out_of_order duplicate_sentences` · axis `negation condition quotation reference`

中文、emoji、相同重复句和多段原件。跨单元分别置否定、条件、引述、指代。按受理全集、实发 WireSpan、单元 ID、原文字节区间逐项反查。相同句按位置分，模型不算偏移。只对有独立充分依据的范围核结。

### a49 · A3-24 · `main_assess` · M85–95,105–111 R60,64

5 / 5 / 11 · `review ↔ absent malformed exhausted partial typed + repair_then_crash repeated_error typed_no_review human_review no_free_slot`

先区分需要语义判断与可直接办理的可信类型命令。缺 review 不推定通过。Saved 格式错在原轮余量内修复，重复无进展停放。遇 exhausted 在已知格式错误的局部修复入口单验余额，不把有效提案当作修复。修复后重启保留首错、成功工具与原 Call。Master 可按原序号和范围 input.review，不能替代 strict 写批准。

## XG-03

### a50 · XG-03 · `inspect` · C68–79 P30–32

7 / 7 / 14 · `comparable ↔ model_change warmup_change cache_domain_change prefix_short bad_placement unknown_cache zero_denominator + missing_timing insufficient_sample capacity_denied retry cold warm`

复用 a13 的实发，先验位置和前缀。按实服版本、预热和缓存域分冷暖。逐对记首差、原生缓存、总输入、首字节、首可见、完成、尾延迟样本、容量拒绝与 WAL/CAS 增量。样本不足不外推，不重发。此表只用受控证据副本验判据。

## 独立循环与补充对照

### a51 · T02-05 · `advance` · R5,18,48–60,64 F40

9 / 9 / 17 · `valid ↔ stale_step wrong_role exhausted changed cancelled unlisted revoked bad_args partial_group + stale_guidance_before_commit no_progress corrected_args truncated_text refusal tool_timeout` · live `read`

独立调用生产 advance，用 Main 合法 StepRef 和最小角色合同，接真实 Call、Store 和 log_read。先受控再经授权实服读取随机原文。核 Saved → 唯一实际读页 → 有序工具结果 → 下一实发含页 → 角色结果验收。只看答案不算工具触发。不得另造持久所有者。

### a52 · T02-05 · `advance` · R51–53,88–92 C13–17

4 / 12 / 24 · `current ↔ lost_revision missing exhausted replay + other_turn_first this_turn_first evicted_replay` · cut `before_commit after_commit_before_receipt after_receipt`

提交组闭合、步骤前进和所有者修订同笔。与另一轮同修订交叉，两种顺序都验。失配重读当前 Residency 仅重算增量，核退出不复活、原件顺序、原调用与工具次数。已退出后重放也不追加。

### a53 · T02-18 · `call_renew` · P62–65 M140

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

按 a16 先完成真实工具。续办提交前、后丢回执及收到后分别重启，先按原键核决定、代次和期限。换键只用于竞争，原工具无第二次效果。禁止用过期决定继续换代。

### a54 · T02-08 · `turn_resume` · R81–84 M73–75

3 / 9 / 36 · `same ↔ changed fresh_equivalent revoked + other_predecessor stale_rev zero negative approval_wait unknown no_progress closed` · cut `before_commit after_commit_before_receipt after_receipt`

额度耗尽，Master 带预期修订、前驱和增量显式续额。重开按原键查唯一后继，保留累计值。另一前驱、旧修订、非正增量分别拒绝。续额只清对应 Quota，不得绕过剩余依赖。

### a55 · A3-19 · `master_notify` · N27–30 M115–119

7 / 7 / 10 · `strict_granted ↔ strict_pending strict_denied expired revoked mismatched consumed lost_after_grant + default_authorized default_revoked`

固定合法新机会。验证 P ∧ (D ∨ A) 的独立对见 a56。批准与通知提交同笔。先检查是否已发布再验首次写。拒绝不消费。按机会与原键核实，未授权不泄露，已发布不能因重放撤销。

### a56 · A3-19 · `master_notify` · N27–30 M115–119

2 / 2 / 3 · `default_authorized ↔ default_revoked strict_pending`

以 P、D、A 依次表示现权、default、匹配批准。新机会的授权判断 P ∧ (D ∨ A)，本组 110 对 010 验 P、110 对 100 验 D，a55 的 101 对 100 验 A。模式切换只作为独立副本的配置前态，不能覆盖既有批准。位是前态，短路项不补记求值。

### a57 · T02-11 · `begin_send` · S31–35 P56,58 R81–84

2 / 10 / 15 · `before ↔ equal after` · axis `first retry reboot resumed replanned`

固定授权和额度仍有效，对首发、重试、重启、停放后恢复及普通重拟分别偏移 UTC 一拍。记录首个 Prepared、现截止和已用次数。重拟还要核先前有发送意图时不得按零发送接续。

### a58 · T02-12 · `advance` · S31–37 R81–84

2 / 8 / 16 · `before ↔ equal after + verify_existing` · axis `initial_send successor_send initial_renew successor_renew`

首批及自动后继分别验证新发送和申请下一批，在后者使批次仍有剩余、进展已证。固定 Call 截止更晚。额度恰过期已有未明尝试照常查证。

### a59 · T02-06 · `commit_local` · R51–53,57–60 F24–30,40

3 / 9 / 12 · `same ↔ changed revoked other_call` · cut `before_commit after_commit_before_receipt after_receipt`

第一项纯读，第二项本地通知。工具重放固定原 ToolKey 映射命令，不能自选新键。另一次工具调用键只作同义业务去重。按断点查实际提交、唯一消费与原通知。未提交须重验批准再补，已提交只补协议。

### a60 · T02-05 · `advance` · R50–53,57–60,64

6 / 6 / 10 · `corrected ↔ same_error new_id_only invalid out_of_scope no_steps quota + timeout wait_approval over_capacity`

保存能定位的参数错误，查返回字段、原因、允许范围与改法。按错误指纹、对象版本与参数摘要核有用进展。新 ID 不算。原步骤纠错不重跑成功项。超时、等待批准与容量单列。

### a61 · T02-07 · `settings_activate` · S5–17,27,43

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

同一生效修订上切换设置。重开先查命令回执，核唯一指针、历史、激活事件与绑定。换键只用于竞争，回退另按新版本。

### a62 · A3-18 · `conscious_update` · W22,39,45,51–55 R66

3 / 9 / 12 · `same ↔ changed other_call revoked` · cut `before_commit after_commit_before_receipt after_receipt`

以同一承诺分项、同一接受依据的首次请求打断 Work.accept。查原工具键、提交结果、批准与接受回执。另一调用键不能伪造新接受或重复消费，批准状态后变不追溯撤销。
