# WP10-B · 发生项、时钟与漏触发

[English](WP10-B.en.md) · [WP10](WP10.zh-CN.md) · [CSV](WP10-B.csv) · [Pairs](WP10-B-pairs.csv) · [Routes](../routes.md)

**全部 NOT_TESTED。** 族 / 组 / 局部目标 / 配对行 / 输入为 22 / 34 / 136 / 189 / 274 · 7 evidence · 32 isolate · 77 state · 20 target

最先走 b01 的单次 Wake 和 b02 的入队后重启。冻结 UTC、时区规则版本、偏移和实际可表示的最小时间步 δ。取 D 到期、H 截止且 H−D 大于两步。用合法配置令条件可控，观察同一生产扫描、持久游标、回执和入队。另设不相交的计划与独立前台提问。持久 UTC 与真实停机恢复另跑，逻辑时钟不代断电。内置执行可独立验收。语义维护、软重置和外部推送不作前置。

## 复现与取证

1. 设计已定优先独立分派测试。用实际命令构造相同合法前态的独立副本，固定域、授权、时钟、版本、窗口、协议、可见范围与顺序。禁止改业务表或调用私有旁路。每行均为受控 c 和 normal，实试由总表另列。另在隔离获权 fixture 按[观测](../fixture.zh-CN.md)复核已接入判断，派生模板修改 profile 并另记测试名。普通日志不写正文。只在私域归档原件和实际效果证据。
2. 三数为局部目标 / 配对行 / 输入。CSV 前九列小写，连字符换下划线，再以下划线连接为测试名。↔ 左端逐个对照右项，+ 另跑。prefix 置于 variant 前加下划线，与 cut 全交叉。cut 指中断或观察点。entry 是测试定位符，不新增 API。不同合法前态或恢复步骤另附子编号。pair_id 在本 WP 内去重，control_predicate 表示局部谓词。if_true、if_false 只给局部结果，不规定产品错误码。
3. [条件规则](WP04-conditions.zh-CN.md)适用于每组。target 固定其他条件独改一项，isolate 在可达局部判断隔离联动，state 比实际可达状态，evidence 只看证明充分性。按各项真实语义建正例，合取从全真逐项置假，析取从全假逐项置真。记录首拒、求值次序、跳过项、未知和错误，禁止复算取证。逐句补 match、guard、错误传播、超时和恢复。按源码位置与谓词去重，分别列已证独立变化、有据受限和缺测。未接入、未到达的切点均不代证。
4. 每次核原命令、业务身份、目标、来源、修订、事件、授权、批准、占用、实际收发、旧新状态和用户可见结果。局部拒绝验无额外许可、消费、预占或效果，独立获权读与不相交工作可继续。全域失写须停派发。证据缺失记 UNKNOWN。修复后查原键，复验现权和全部守卫，仅沿仍合法路径实际推进。终态不复活，另验独立工作。
5. 重放矩阵扩展到每项持久变更。提交前、提交后回执前、回执后各试同键同文、同键异文、同义换键、撤权重放。提交前断先核完整回滚，已证无提交与未决效果才可按现权原键续办。配对中的回执复用和异文冲突只在有原绑定的对照核验，未到达的提交另取合法对照。提交后仅同文复用，失权不见受限回执。换键只在隔离副本测业务唯一性。内部迁移按真实事件身份比对，不引入虚构命令。外效发生后回执前另断，未明只查原尝试，禁止补发和重建许可。强退和隔离掉电分别取证。

标题内的数字链接定位原族，字母后为合同条款。所有行号按 [#13 合入版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture) 查找，当前文件按稳定 ID 查。

[T task](../../modules/task.zh-CN.md) · [E execution](../../modules/execution.zh-CN.md) · [M main](../../modules/main.zh-CN.md) · [A action](../../modules/action.zh-CN.md) · [N notification](../../modules/notification.zh-CN.md) · [S scheduler](../../modules/scheduler.zh-CN.md) · [R soft-reset](../../modules/soft-reset.zh-CN.md) · [D dependencies](../../system/dependencies.zh-CN.md)

### b01 · T14-03 · `wake` · [67](../operations.zh-CN.md) · S17–19,33–35 M85

`due ↔ early cancelled delivered stale_revision forged_master + cancel_wins fire_wins` · 5 / 5 / 8

建已授权单次 Wake，分别在到期、尚早、已取消、已触发、过时修订查记录。取消与到期按同修订竞争，互换先后。重启核唯一 TIMER 原来源与一次入队，伪造角色不增授权。

### b02 · T10-04 · `enqueue` · [58](../operations.zh-CN.md) · S23–35,39–41

`new ↔ same_event same_due cursor_conflict stopped + distinct_source left_first right_first before_enqueue after_enqueue before_dispatch` · 4 / 4 / 11

重复事件按来源与事件 ID 去重。不同来源同 ID 仍按发生项键复核。两时钟并发，分别在入队前、后回执前、派发前中断。重开只补缺失事务，核游标、事件、执行身份及真实尝试次数。入队不证效果。

### b03 · T10-01 · `admit` · [55](../operations.zh-CN.md) · S49–53

`at_due ↔ before_due at_deadline after_deadline deadline_equal deadline_early + after_due before_deadline no_deadline` · 5 / 5 / 9

一次性计划固定 D 到期、H 截止，分别在 D−δ、D、D+δ、H−δ、H、H+δ 登记或扫描。有效区间 [D,H)，逾期暂停并保留待决依据。无截止另测。周期首次与修订见 A2-18。

### b04 · T10-02 · `calendar` · [56](../operations.zh-CN.md) · S23,39,51–53

`valid ↔ nonleap missing repeated mismatch untrusted + leap_day jump rollback` · 5 / 5 / 9

冻结日历、偏移、时区数据版本与预期 UTC 清单。核闰日与无闰日、春缺秋重，跳过不存在的当地时刻，歧义按实际 UTC 区分。规则无法解释先暂停，恢复后从原游标核前跳、回拨。

### b05 · T10-03 · `condition` · [57](../operations.zh-CN.md) · S23–25,53

`met ↔ not_met unknown expired changed wrong_scope disabled` × cut `before_enqueue before_release` · 6 / 12 / 14

在事务外检查冻结范围、修订和有效期。分别在入队和最后放行前变一项。稳定观察不更改业务修订、活动、事件或通知。仍在有效期且证据更新后核原发生项只推进一次。

### b06 · T10-05 · `resolve` · [59](../operations.zh-CN.md) · S19,30–35,51–53

`makeup ↔ not_master stale_plan wrong_id already_resolved overlap target_changed scope_lost no_window window_closed + skip` × prefix `missed overlap_resolved` · 9 / 18 / 22

令前次未结或到期未入队已过截止。核 OccurrenceMissed、待决 ID 和独立计划进展。Master 分别选择跳过和有效时段内补办。复用旧裁定不能再入队。先修复条件后只允许原发生项一次。

### b07 · T10-05 · `schedule_control` · [59](../operations.zh-CN.md) · S19,29–35

`manual ↔ missed invalid_rule ended revision_mismatch + cancel_armed cancel_paused cancel_inflight revise_missed` · 4 / 4 / 9

分别暂停、漏触发、无效规则及结束后请求继续。改版不清漏触发。取消只结束未来，保留旧记录并单验在途处置。后续漏过各期需逐项决定。

### b08 · T07-06 · `dispatch` · [16](../operations.zh-CN.md) · A65–84 S25,53

`independent ↔ same_target old_authority unknown_scope` · 3 / 3 / 4

保留一个未知效果并改授权，启动另一项已核无交集的到期计划。受影响目标不签新许可。恢复现权后先查原尝试，核独立触发、收件和实际效果。

### b09 · T13-01 · `diagnose` · [59](../memory.zh-CN.md) · S18,23–25,39

`changed_to_met ↔ stable_not_met stable_unknown diagnostics polling` · 4 / 4 / 5

固定长时间 NotMet，再单测 Unknown。叠加高频只读与诊断及无关事件增长。按来源分列事件、模型额度、活动代、前台延迟。只在真实条件更新后核单次推进。

### b10 · T14-02 · `acknowledge` · [66](../operations.zh-CN.md) · N16–23 S33–35

`master_read ↔ cache_sync presented unauthorized repeated withdrawn` · 5 / 5 / 6

到期合法通知在两客户端重复同步和展示。分别核每客户端一个展示、零自动已读、Master 首次已读时间跨重启不变。撤回后旧游标不给正文。

### b11 · T14-04 · `accept` · [68](../operations.zh-CN.md) · M85 S33–35 A68–82

`within_plan ↔ new_effect outside_scope revoked stale_requirement` × prefix `environment feedback timer` · 4 / 12 / 15

环境、反馈、TIMER 均保留真实生产者，不能因输入新授权。已有计划仅按原授权与守卫推进。分别核本地发布和外部交付证据，各自未知不补零。

### b12 · A1-02 · `dispatch` · [19](../dispatch.zh-CN.md) · A65–84 M85,102–111 S53

`unrelated ↔ pending no_task_id misclassified superseded` · 4 / 4 / 5

排队后放行前受理“今天先别发”，解析前重启。无任务 ID 或模型误判也阻断。已证无关任务可推进。更正生效后旧计划不能恢复，按新要求重验。

### b13 · A1-18 · `dispatch` · [35](../dispatch.zh-CN.md) · S24–25,53 A68–82

`still_met ↔ not_met unknown expired rule_disabled proof_changed deadline` · 6 / 6 / 7

到期已验 Met，入队后最后放行前变更。重获有效证据且时段仍开放才派发；跨截止保留入队事实，未派发执行过期收尾，不补造漏触发。

### b14 · A1-21 · `assess` · [38](../dispatch.zh-CN.md) · M99–111 T62–65 S17

`granted ↔ pending denied bad_source commit_failed + default` × prefix `immediate scheduled` · 4 / 8 / 12

无任务 ID 的首次明确委托，strict 分待批、拒绝和批准，另测 default。核 Applied、清单、归属与即时建单或计划登记同笔。首个执行无额外人工核结，拒绝后无关计划可继续。

### b15 · A1-22 · `assess` · [39](../dispatch.zh-CN.md) · M87–111 A65–84

`exact_query ↔ mixed missing_original extra_clause` · 3 / 3 / 4

Provider 离线。到期前分别受理完整“现在为什么停住了？”及追加“今天先别发”。前者无模型核结，混合输入保留相交等待，Master 可直接按范围裁定。

### b16 · A2-16 · `enqueue` · [71](../dispatch.zh-CN.md) · S23–35,51–53 T62–65

`fresh ↔ duplicate concurrent restart overlap + next_valid_period` · 4 / 4 / 6

周期计划重复通知、并发扫描、入队后断电分别重开。核同一期各授权分项只有一个机会及关联执行。前期已结的新合法周期取得独立机会。

### b17 · A2-17 · `resolve` · [72](../dispatch.zh-CN.md) · T62–65 S51–53

`new_cycle ↔ immediate_to_plan two_plans repeated_makeup revised_rule` · 4 / 4 / 5

固定授权、分项与对应机会，换入口、计划、补办命令或规则版本。触发键可有差别，旧机会仅沿原身份继续，未具备新授权不增加次数。核认领和效果数。

### b18 · A2-18 · `activate` · [73](../dispatch.zh-CN.md) · S19,23,51

`equal ↔ before + after` · 1 / 1 / 3

首次周期激活以提交 UTC 为界，候选在前一拍、相等、后一拍分别试。后两者可入选，早于激活不得补造。核下一项与冷开游标。

### b19 · A2-18 · `revise` · [73](../dispatch.zh-CN.md) · S19,23,51

`after ↔ equal before` · 2 / 2 / 3

同样三点换规则。切换点仍归旧版，只有更晚才属新版。核旧遗漏证据与原触发键不改。重扫不重领。

### b20 · A2-19 · `schedule_create` · [74](../dispatch.zh-CN.md) · S17,30–35,52

`at_due ↔ just_before at_cutoff past_cutoff cutoff_equal cutoff_earlier + between skip makeup_explicit` · 5 / 5 / 9

分别在 D 前、D、D 与 H 之间、H、H 后提交登记，核首个扫描结果与截止。漏触发不能重复派发，跳过或另取 Master 明示有效时段补办。

### b21 · A2-20 · `enqueue` · [75](../dispatch.zh-CN.md) · S24–35,52–55

`met ↔ unknown not_met overlap expired + no_deadline_unknown approval_crosses_deadline edit_crosses_deadline` · 4 / 4 / 8

无截止条件未知时保持等待，不视为满足。有截止且条件不明直至到期未入队记漏触发，重叠同样。已入队审批越过截止则执行过期收尾，改稿也不得再写。

### b22 · A2-21 · `scan` · [76](../dispatch.zh-CN.md) · S23–25,39,53

`trusted ↔ clock_untrusted tz_changed rollback gap repeated + jump multi_batch_restart` · 5 / 5 / 8

冻结计算规则与时钟。回拨不退，快进分批有界轮转。时钟不可信或时区数据变化先停。核春缺记录及秋重两个不同 UTC，恢复后仅从持久游标补扫。

### b23 · A2-22 · `wake` · [77](../dispatch.zh-CN.md) · S19,33–35,52 M85

`late_first ↔ cancel_first replay on_time` · 3 / 3 / 4

迟到 Wake 与取消同修订竞争。分别先提交两方并冷开重放。只见取消成功或一条迟到 TIMER。另测恰好到期不标迟到。触发不授权，独立请求可继续。

### b24 · A4-17 · `activity` · [64](../continuation.zh-CN.md) · S33–35 M145–149 R9,63

`master_reply ↔ heartbeat feedback_turn timer environment` × cut `before_idle at_idle after_idle` · 4 / 12 / 15

在空闲阈值的前一拍、等于及后一拍核活动代与起点。只有真实 Master 交互及其前台轮让槽刷新，普通进度不建输入。待认领反馈优先处理及原起点重验在 WP12b 联验，不在此执行软重置。

### b25 · T10-04 · `event` · [58](../operations.zh-CN.md) · S23–25,39

`same ↔ origin id + unknown_origin` · 2 / 2 / 4

单变来源或事件 ID 核外部输入去重，均映到同一期再验证 occurrence 层唯一性。缺合法来源另拒绝，不能当作不同授权。

### b26 · T10-04 · `enqueue` · [58](../operations.zh-CN.md) · S23–29,39

`same ↔ plan rule due + row_revision_only` · 3 / 3 / 5

按合法历史分别换计划、规则修订、应到 UTC。规则版本变化必须符合切换边界，旧时点身份不得改写。不能从合法状态独立变化时在键比较层证明，并给最近合法对。普通行修订不改变触发身份。

### b27 · T10-05 · `resolve` · [59](../operations.zh-CN.md) · S19,30–35,52

`eligible ↔ before at_end after condition_unknown correction cancelled + at_start interior` · 6 / 6 / 9

已补足前次结算与原目标授权，冻结补办窗口。分别测窗口前、起点、中间、末端和之后。补办仍复验条件和当前更正，取消终态不重开。

### b28 · A1-18 · `edit` · [35](../dispatch.zh-CN.md) · A88–92 S55

`before ↔ at after earlier_unknown` · 3 / 3 / 4

同一发生项和已验证草稿，允许截止前合法改稿一次。到截止仍保留既有版本，停止新增写入，核查已发生效果和未交付范围。不得为改稿生成新触发。

### b29 · T10-02 · `resume` · [56](../operations.zh-CN.md) · S39,51–53

`reconciled ↔ gap bad_time stale_zone` · 3 / 3 / 4

恢复备份后单独核实快照后是否已执行。缺证隔离相交目标，先查原触发与原尝试。规则、时间与水位恢复后从已证边界有界扫描。

### b30 · T13-01 · `schedule` · [59](../memory.zh-CN.md) · S24–25,39 D39–44

`limit ↔ below no_background no_main + restart_at_limit after_background` · 3 / 3 / 6

单槽前台持续到达。连续前台批次在上限前、到限、重启仍到限时核下一项。到限且两边有工作让最老合格后台走一个有界步骤，再回前台。等待条件或审批不得占模型槽。

### b31 · T10-04 · `diagnose` · [58](../operations.zh-CN.md) · S25,39 E45,55

`ready ↔ attempt_unknown occupied pending_review stale_lease` · 4 / 4 / 5

入队后暂停派发，重启扫描定位到期、Ready 及未明。看门检查只能报告或唤起原所有者复核。超时、租期或查不到回执均不证明未发送。解除阻塞后由原路径继续。

### b32 · T10-04 · `enqueue` · [58](../operations.zh-CN.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b33 · T10-05 · `resolve` · [59](../operations.zh-CN.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。

### b34 · A2-22 · `wake` · [77](../dispatch.zh-CN.md) · S19–35

`same ↔ changed fresh_equivalent revoked` × cut `before_commit after_commit_before_receipt after_receipt` · 3 / 9 / 12

按上文重放矩阵，在每个切点查原提交后再测本地命令或业务身份。仅已提交的对照有旧回执。未明确认前不重试。
