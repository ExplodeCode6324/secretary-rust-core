# WP08-B · 即时交付、改稿与执行中转达

[English](WP08-B.en.md) · [WP08](WP08.zh-CN.md) · [CSV](WP08-B.csv) · [Pairs](WP08-B-pairs.csv) · [Routes](../routes.md)

**全部 NOT_TESTED。** 族 / 组 / 局部目标 / 配对行 / 输入为 46 / 57 / 218 / 310 / 439 · 21 evidence · 42 isolate · 114 state · 41 target

最先走 b01。用正常入口登记一份明确 OneShot，在授权隔离根完成有见证的一次写。按原授权清单、Ready、内置 start、效果工具、前后像与终态顺序核对。另备两目标和可反复改稿的成果。内置启动不扣次数，工具按本步权限与批准逐次放行。用真实内置任务入口和受控依赖。外部委托的成组预占与原生控制待 WP09。周期边界待 WP10。

## 复现与取证

1. 设计已定优先独立分派测试。用实际命令构造相同合法前态的独立副本，固定域、授权、时钟、版本、窗口、协议、可见范围与顺序。禁止改业务表或调用私有旁路。每行均为受控 c 和 normal，实试由总表另列。另在隔离获权 fixture 按[观测](../fixture.zh-CN.md)复核已接入判断，派生模板修改 profile 并另记测试名。普通日志不写正文。只在私域归档原件和实际效果证据。
2. 三数为局部目标 / 配对行 / 输入。CSV 前九列小写，连字符换下划线，再以下划线连接为测试名。↔ 左端逐个对照右项，+ 另跑。prefix 置于 variant 前加下划线，与 cut 全交叉。cut 指中断或观察点。entry 是测试定位符，不新增 API。不同合法前态或恢复步骤另附子编号。pair_id 在本 WP 内去重，control_predicate 表示局部谓词。if_true、if_false 只给局部结果，不规定产品错误码。
3. [条件规则](WP04-conditions.zh-CN.md)适用于每组。target 固定其他条件独改一项，isolate 在可达局部判断隔离联动，state 比实际可达状态，evidence 只看证明充分性。按各项真实语义建正例，合取从全真逐项置假，析取从全假逐项置真。记录首拒、求值次序、跳过项、未知和错误，禁止复算取证。逐句补 match、guard、错误传播、超时和恢复。按源码位置与谓词去重，分别列已证独立变化、有据受限和缺测。未接入、未到达的切点均不代证。
4. 每次核原命令、业务身份、目标、来源、修订、事件、授权、批准、占用、实际收发、旧新状态和用户可见结果。局部拒绝验无额外许可、消费、预占或效果，独立获权读与不相交工作可继续。全域失写须停派发。证据缺失记 UNKNOWN。修复后查原键，复验现权和全部守卫，仅沿仍合法路径实际推进。终态不复活，另验独立工作。
5. 重放矩阵扩展到每项持久变更。提交前、提交后回执前、回执后各试同键同文、同键异文、同义换键、撤权重放。提交前断先核完整回滚，已证无提交与未决效果才可按现权原键续办。配对中的回执复用和异文冲突只在有原绑定的对照核验，未到达的提交另取合法对照。提交后仅同文复用，失权不见受限回执。换键只在隔离副本测业务唯一性。内部迁移按真实事件身份比对，不引入虚构命令。外效发生后回执前另断，未明只查原尝试，禁止补发和重建许可。强退和隔离掉电分别取证。

标题内的数字链接定位原族，字母后为合同条款。所有行号按 [#13 合入版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture) 查找，当前文件按稳定 ID 查。

[T task](../../modules/task.zh-CN.md) · [E execution](../../modules/execution.zh-CN.md) · [M main](../../modules/main.zh-CN.md) · [A action](../../modules/action.zh-CN.md) · [N notification](../../modules/notification.zh-CN.md) · [X executor](../../modules/executor.zh-CN.md)

### b01 · A2-01 · `dispatch` · [56](../dispatch.zh-CN.md) · T58–65,79–81 A68–82

`available ↔ reserved spent wrong_owner stale_rev no_authority` · 5 / 5 / 6

从获权 OneShot 建单，核同笔认领与归属。内置启动不耗次。效果工具放行同笔预占，核原尝试和唯一目标后像，证明发生才耗用。旧机会只查证，新独立授权另测。

### b02 · A2-02 · `create` · [57](../dispatch.zh-CN.md) · T62–65,93

`first ↔ claim_exists result_exists revoked` × prefix `left_first right_first` · 3 / 6 / 8

同一原始授权两条同义委托换命令键并发。两种先后各验唯一 Ready、同一分项和机会。败者只读已有引用。撤权后不泄露，复权再查。

### b03 · A2-03 · `create` · [58](../dispatch.zh-CN.md) · T62–65,93

`same ↔ changed revoked fresh` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

原命令已提交才比回执。换键仅验机会认领。提交前断且查明未提交、无未决效果后按原键续办，不用新键补发。

### b04 · A2-04 · `create` · [59](../dispatch.zh-CN.md) · T58–65,81,93

`fresh_grant ↔ call_key task_id wording native_session` · 4 / 4 / 5

先证成功且解除占用。独立授权对照下，改原调用键、任务、文案或内置会话仍沿原授权。只读原证明，换外部 Agent 留 WP09。

### b05 · A2-05 · `revise` · [60](../dispatch.zh-CN.md) · T62–65,79–81

`unused ↔ dispatched completed withdrawn stale_target` · 4 / 4 / 5

同一授权不增次，仅升要求修订。旧计划失效。确证未发且新绑定核准后才原子转移余项，预占中先核查。逐阶段重启查关联。

### b06 · A2-06 · `resolve` · [61](../dispatch.zh-CN.md) · M115–119 T58–65

`independent ↔ restated ambiguous same_hash_only` · 3 / 3 / 4

固定同文核两份明确独立条件各一次。仅哈希不证明同一或独立。归属模糊时请 Master 裁定后再查已结历史。

### b07 · A2-07 · `append` · [62](../dispatch.zh-CN.md) · M115–119 T62–65

`explicit ↔ replayed third self_claim` · 3 / 3 / 4

首次已耗用。明确追加一次，重放同一追加来源。核后继指前驱与原件，第二次效果另有证明，第三次无授权拒绝。

### b08 · A2-08 · `resolve` · [63](../dispatch.zh-CN.md) · M115–119 T58–65

`mapped ↔ forged_item forged_count absent_source extra_target` · 4 / 4 / 5

逐项替换模型给出的身份、次数、原件和目标，零新增认领。还原清单，核经 Core 解析到原机会，不采用模型自授。

### b09 · A2-09 · `dispatch` · [64](../dispatch.zh-CN.md) · T79–81,93 A68–82

`no_race ↔ other_reserved other_spent` × prefix `left_first right_first` · 2 / 4 / 6

两方先读可用，在放行提交前插入另一方获准派发，分别保持在途、确认成功。交换顺序验单胜，败者仅核原尝试。

### b10 · A2-10 · `dispatch` · [65](../dispatch.zh-CN.md) · A68–82 T79 E25

`commit ↔ after_hold after_reserve failed_receipt` · 3 / 3 / 4

在内置效果工具事务内分点失败，无占用、预占、批准消费或许可残留。成功对照中启动本身不预占。完整回滚后重验现权。

### b11 · A2-11 · `verify` · [66](../dispatch.zh-CN.md) · T79–81,93 E45–49

`confirmed ↔ lost_receipt timeout cancel_accepted discontinued restored_gap` · 5 / 5 / 6

先有预占。回执丢失、超时、取消受理、停止跟进及还原空档均不得退款。核同目标阻断，补原渠道已发生证明后耗用。迟证不复活终态。

### b12 · A2-12 · `verify` · [67](../dispatch.zh-CN.md) · T80,87,93 A81–82

`both ↔ chain_incomplete late_possible observed_write` · 3 / 3 / 4

全链无效果且无迟发才可退回。分别缺历史、留迟发或证实写入仍有迟发风险。双证恢复后另测授权有效、撤回及失效，退款不自动派发。

### b13 · A2-13 · `verify` · [68](../dispatch.zh-CN.md) · T79–81,91 E41

`clear ↔ proven unknown late_possible mixed` × prefix `abc bca cab` · 4 / 12 / 15

三目标同一委托，依次成功、双证未生效、未知。交换目标角色。只给已证且可独立安排的未发生项重验，未知隔离到核清。

### b14 · A2-14 · `settle` · [69](../dispatch.zh-CN.md) · T81,91 E41 N16–21

`proof ↔ sent_only delivered_only unreported` · 3 / 3 / 4

按三种验收条件分别取有对应证明的正例。已发不推送达，送达不推已读，业务成功不推已报告。只补证或报告，已用机会不重发。

### b15 · A2-15 · `finish` · [70](../dispatch.zh-CN.md) · E41,68 T81

`all_met ↔ cancelled failed pending control_pending process_live` · 5 / 5 / 6

保留已成功分项。分别令余项明确取消、独立失败、可能生效，另测控制未决和进程风险。核清后按实际范围结算。全部满足先于取消则记录取消未生效。

### b16 · A2-23 · `continue` · [78](../dispatch.zh-CN.md) · A81–84 T80 E55

`all_proven ↔ owner_unknown owner_wrong stopped flight_unknown duplicate trigger_unknown` · 6 / 6 / 7

只续原尝试。预占归属、仍在途、不会重复触发三项分别取缺证与明确不符。全证仍重验现权与更正。重启核原许可与唯一效果，禁止签发替代业务许可。

### b17 · A2-24 · `create` · [79](../dispatch.zh-CN.md) · M115–119 T58–65

`new_item ↔ offset alias wording tool_key split` × prefix `original_wins changed_wins` · 5 / 10 / 12

取同一未结构化授权并发提交。换定位范围、别名、文案或工具键均复用同一规范目标。拒绝额外拆项。重开核完整来源及唯一认领。

### b18 · A2-25 · `create` · [80](../dispatch.zh-CN.md) · M115–119 T60–65

`bijection ↔ missing_item wrong_account multiple split` · 4 / 4 / 5

同源多收件人分别登记独立条件。一项不匹配则不部分入队。Master 明确各分项后重验全组，按账户、实际收件人与检查项逐一核证。

### b19 · A2-26 · `resolve` · [81](../dispatch.zh-CN.md) · M115–119 T62–65

`independent ↔ restated target_correction model_addition missing_source` · 4 / 4 / 5

原项成功后换输入，核重述与改目标保留已耗用身份。模型自称追加无效，重联原件后核历史，只有可区分的新授权才可独立执行。

### b20 · A2-27 · `append` · [82](../dispatch.zh-CN.md) · M119 T64–65

`one_predecessor ↔ none multiple repeated` × prefix `race restart` · 3 / 6 / 8

同一“再发一次”按唯一历史分项解析，分别并发换键、重启重放。指向不明不增加，裁定后仅一份后继，保留原追加依据与已耗用首项。

### b21 · A2-32 · `edit` · [87](../dispatch.zh-CN.md) · T85–89 E43 A88–92 X54

`verified ↔ no_image no_stop no_criteria no_declaration + after_v1 after_v2 after_v3 before_final after_final` · 4 / 4 / 10

在授权根创建 v1，读回，再改 v2、v3 后定稿，逐写中断并重开。对照每次可核前后像，读不耗次。定稿前后另断。终验撤掉停写证明、检查项或定稿声明时保留 Reserved。链完整且终验通过才一次 Spent。

### b22 · A2-33 · `edit` · [88](../dispatch.zh-CN.md) · A88–92 T85–89 X54

`valid ↔ execution target revision root item preimage predecessor authority correction cancel final terminated` · 12 / 12 / 13

在 v1 后单改每个前提，均无后续写。修复可逆条件后按同一执行重验，前像变更不得自动采纳，终态或已定稿只查结果。跨计划截止在 WP10 验。

### b23 · A2-34 · `edit` · [89](../dispatch.zh-CN.md) · A88–92 T85–89 X54

`current ↔ other_edit final_wins write_wins` × prefix `left_first right_first` · 3 / 6 / 8

同一前驱并发编辑、编辑与定稿交错，交换提交次序。败者重验最新前像，核目标仅一个获准后像或原定稿。内置逐步留 Action，外部按已约定的逐步保障核证。

### b24 · A2-34 · `edit` · [89](../dispatch.zh-CN.md) · A90–92 T86

`fresh_approval ↔ old_approval old_tool_key changed_payload missing_rights + default_allowed default_revoked` · 4 / 4 / 7

内置 strict 逐写新批准。重复旧 ToolKey 仅复用回执，异载荷冲突，default 另测权限变化。拒绝不消费、不写入。按现权另取有效批准。

### b25 · A2-35 · `verify` · [90](../dispatch.zh-CN.md) · A90–92 T80,85–89 X54

`no_second_write ↔ unknown process_live late_possible prior_gap + second_write_proven` · 4 / 4 / 6

草稿已证。第二次改稿未生效且排除迟发时仍保持 Reserved，以 v1 重验。其他情况先停止新写并核查。若证实 v2 已生效，核清全链后基于 v2。

### b26 · A2-36 · `finish` · [91](../dispatch.zh-CN.md) · E41–47 T87–91

`changed_stopped ↔ late all_absent unknown + failed_after_draft cancelled_after_draft` · 3 / 3 / 6

已证草稿后失败或取消，排除迟发与后续写才耗用且列未交付。另取首写失联后由 Master 终止跟进的独立基线，按迟证区分已改且停写、全无修改且无迟发、仍未知。迟证不重开。

### b27 · A2-37 · `dispatch` · [92](../dispatch.zh-CN.md) · A86–92 T81–91 X54

`edit ↔ send payment publish one_shot bundled repeated_final + separate_authorized_send stale_final` · 6 / 6 / 9

把发送、付款、发布、一次写交付与捆绑工具分别提交为改稿。只验类别拒绝，不使用真实付款。定稿后独立发送须另有授权和当前定稿版本。已耗用发送不能借新修订重发。

### b28 · A2-33 · `edit` · [88](../dispatch.zh-CN.md) · A88–92 T85–89 X54

`valid ↔ resource scope prior_unsettled older_unknown risk no_condition overwrite extra` · 8 / 8 / 9

另将直接前驱置未结、更早一笔置未决或移除条件写能力。逐项停发，不替换旧草稿。在可达边界核能力、前像与资源，修复后只按最新合法基准继续。

### b29 · A3-14 · `turn_end` · [30](../continuation.zh-CN.md) · M141 E47

`contained ↔ call_unknown no_owner no_isolation unauthorized` · 4 / 4 / 5

受阻原轮关联已创建外效任务。调用未明须先核或显式放弃。独立归属与隔离成立才可带残余范围结束，不清 task、承诺或未知。核原键重开回执。

### b30 · A3-23 · `assess` · [39](../continuation.zh-CN.md) · M83–111 A63–68

`mapped ↔ omitted missing_selection repeated stale wrong_object` × prefix `negation condition quotation pronoun` · 5 / 20 / 24

重复中文与 emoji 跨段输入分别加入否定、条件、引述、指代。按受理全集、原件修订、LocatorUnit 和 wire 反查，模型不造偏移。缺证冻结相关任务，补证仅核结对应范围。

### b31 · A3-24 · `assess` · [40](../continuation.zh-CN.md) · M83–111 A65–68

`valid ↔ missing decode exhausted crash_after_repair + trusted_command master_review` · 4 / 4 / 7

语义待核不自动通过。恢复原轮使用 Saved 与原回执，核首错、修复限额与未结区间。Master 可直接裁定。独立基线核可信结构命令无需模型提案。

### b32 · A4-01 · `wait` · [48](../continuation.zh-CN.md) · E59–66 M145–149

`delivered ↔ accepted_only other_wait permission_lost` · 3 / 3 / 4

同一执行在 Waiting 产生一个问题和一个可交付分项。无人轮询也各转达一次。只受理答复不解除，已交付只移除该依赖。其余解除且现权有效才续原执行。

### b33 · A4-02 · `observe` · [49](../continuation.zh-CN.md) · E59–64 M145

`question ↔ progress heartbeat refresh poll` · 4 / 4 / 5

先观察普通进度、重复心跳、刷新或轮询。只查 TaskLog，无问题输入、通知或前台活动。随后真实问题须能转达。

### b34 · A4-03 · `observe` · [50](../continuation.zh-CN.md) · E59–66 M145

`committed ↔ observation_failed feedback_failed + before_commit after_commit_before_receipt after_receipt no_source` × prefix `question partial final` · 2 / 6 / 21

分别在问题、分项、最终结果提交前失败，核业务观察和 Queued 共同回滚且外部水位未确认。另在提交后断电，启动自动补关联。未提交无重放来源时标缺口待核。

### b35 · A4-04 · `link` · [51](../continuation.zh-CN.md) · M145–149 E59 N16–18

`committed ↔ not_committed notice_failed + before_link after_link before_notice_receipt` × prefix `question partial` · 2 / 4 / 12

问题与分项分别在关联前、关联后、通知回执前中断。查同一 Feedback、一个非 Master 输入和一份应发通知。重启后按原键去重。展示与已读分开。

### b36 · A4-05 · `observe` · [52](../continuation.zh-CN.md) · M145–149 E65

`new_revision ↔ refresh push reconnect + reply_old` · 3 / 3 / 5

同键同文的刷新、推送、重连各不增输入或通知。合法修订变更产生新关联，保留旧版但不可回答。按原修订拒绝迟到答复。

### b37 · A4-06 · `observe` · [53](../continuation.zh-CN.md) · M145–149 E59

`duplicate ↔ different_question different_execution different_kind different_revision` · 4 / 4 / 5

固定内容的合法事件逐一换问题、执行、种类或真实修订。核四元键逐项区分，只有 Question 可绑定问题答复，非问题不得转成提问。

### b38 · A4-07 · `reply` · [54](../continuation.zh-CN.md) · M145–149 E63–66

`identified ↔ key_conflict unstable_subject route_lost` · 3 / 3 / 4

同一问题键冲突或原生身份不明时保留原始观察，禁止猜测答复目标。原执行补稳定证据后重验真实路径，缺路径显示人工入口。

### b39 · A4-08 · `link` · [55](../continuation.zh-CN.md) · E65 M147

`current ↔ replaced cancelled expired` · 3 / 3 / 4

Queued 尚未关联，分别替代、取消、过期使旧项无需转达。核 Suppressed 理由和零旧通知，替代版本独立入队。过期无继续依据则等待。

### b40 · A4-09 · `reply` · [56](../continuation.zh-CN.md) · M147–149 E65–66

`current ↔ replaced cancelled expired + already_dispatched` × cut `after_link before_delivery` · 3 / 6 / 10

分别在已关联后、受理答复后交付前变更。留历史与失效标记，旧控制不派发。已发分支只查原结果。新问题以新修订重新受理。

### b41 · A4-10 · `reply` · [57](../continuation.zh-CN.md) · E34,63–66 M149

`match ↔ other_execution other_question stale unauthorized unrelated not_waiting` × cut `admit deliver` · 6 / 12 / 14

受理和实际交付前两次复核。只发无关消息不解除等待。修复绑定后显式答复，核已交付证据与其余等待项。

### b42 · A4-11 · `reply` · [58](../continuation.zh-CN.md) · E29–37 M149

`replay ↔ different_answer changed_key` × prefix `left_wins right_wins` · 2 / 4 / 6

同问题修订并发不同答复，交换提交次序，只有一份有效答复。相同命令重放仅查同一控制及回执。提交未明先查证。

### b43 · A4-12 · `reply` · [59](../continuation.zh-CN.md) · E29–37,63–66 M149

`delivered ↔ lost pause stale quota + route_lost` · 4 / 4 / 6

内置答复已发但断线，核原控制和步骤。另有暂停或额度等待时仅移除已交付依赖。无继续路径只示人工处置，不得重复 start，外部能力留 WP09。

### b44 · A4-13 · `link` · [60](../continuation.zh-CN.md) · M147–149 N16–21

`visible ↔ revoked withdrawn invalid_receipt` · 3 / 3 / 4

在关联前撤权、展示前撤回、重放时回执失效三处各取合法对照。旧正文不泄露。恢复权利后重验依据，撤回原文仍不可恢复访问。

### b45 · A4-14 · `partial` · [61](../continuation.zh-CN.md) · E41,64,68 T44–48

`verified ↔ claim_only wrong_target + other_unknown remainder_cancelled` · 2 / 2 / 5

分别取分项证据和整任务口径。自述不证明写入。已证部分不因其余未知或取消而抹除，保留条件与余项。交付后再查最终结算。

### b46 · A4-15 · `finish` · [62](../continuation.zh-CN.md) · E66 M149

`new_final ↔ replay partial_known missing_link + restart_after_final` · 3 / 3 / 5

先关联部分交付，再重复提交引用它的最终结果。核最终输入恰一，不重复发布旧分项。缺关联先核历史，不用重发补证。

### b47 · A4-16 · `link` · [63](../continuation.zh-CN.md) · M147–149 E63–66

`idle ↔ slot_busy parked` · 2 / 2 / 3

占满模型槽或停放主轮。无需模型即可关联、通知和通过管理入口回答。恢复后处理原输入一次。分别核本地交付、确认与后续处理。

### b48 · A4-19 · `wait` · [66](../continuation.zh-CN.md) · E55,63–66 M147

`core_question ↔ executor_claim other_dependency all_clear` · 3 / 3 / 4

Ready 且本地启动条件缺失，由 Core 澄清，一份通知、零外部控制和零启动。对照真实答复后依赖全清仅回 Ready，尚有阻塞则继续 Waiting。重启后重过最后放行才启动一次。

### b49 · A2-03 · `create` · [58](../dispatch.zh-CN.md) · T62–65,79–87

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b50 · A2-10 · `dispatch` · [65](../dispatch.zh-CN.md) · T62–65,79–87

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b51 · A2-32 · `finalize` · [87](../dispatch.zh-CN.md) · T62–65,79–87

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b52 · A4-04 · `link` · [51](../continuation.zh-CN.md) · E59–66 M145–149

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b53 · A4-11 · `reply` · [58](../continuation.zh-CN.md) · E59–66 M145–149

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b54 · A2-23 · `continue` · [78](../dispatch.zh-CN.md) · A81–84 T80

`proof_111 ↔ proof_011 proof_101 proof_110` · 3 / 3 / 4

固定其他放行条件为真。三位为归属、仍在途和不会再触发。每次只改一项，对照第一处阻断和实际跳过项。即使为 111 也不给原目标第二份许可。

### b55 · A2-12 · `verify` · [67](../dispatch.zh-CN.md) · T80,87–91

`proof_11 ↔ proof_01 proof_10 + proof_00 revoke_after_refund` · 2 / 2 / 5

两位为全链无效果证明与排除迟发证明。01 只缺全链证明，10 只缺停发证明。00 单独验双缺。11 退回后另撤授权确保不派发。

### b56 · A4-10 · `reply` · [57](../continuation.zh-CN.md) · M149 E63–66

`current ↔ wrong_execution wrong_subject wrong_revision unauthorized stale expired cancelled already_replied + before_expiry at_expiry after_expiry` · 8 / 8 / 12

独立构造仍待答的合法原问题。受理前和交付前重验权限与身份。先触发拒绝时后层不算已验，另在受理后只改可变守卫。过期前、等于、过期后以协议时间判，不凭刷新续期。

### b57 · A2-33 · `edit` · [88](../dispatch.zh-CN.md) · A90–92 T86 X54

`permitted ↔ wrong_owner no_reservation finalized preimage_drift pending` · 5 / 5 / 6

内置对当前编辑逐个核放行谓词。外部只在实际可控的委托边界复查，不代填内部步骤。每个反例查目标零新增写。
