# WP12a-A · 受保护工作、维护与分段核销

[English](WP12a-A.en.md) · [WP12a](WP12a.zh-CN.md) · [CSV](WP12a-A.csv) · [Pairs](WP12a-A-pairs.csv) · [Routes](../routes.md) · [FX](../fixture.zh-CN.md) · [B01 / B02](../black-box.zh-CN.md)

**NOT_TESTED** · 族 / 组 / 局部目标 / 配对行 / 输入模板 · 30 / 43 / 191 / 410 / 615 · 614 c + 1 l · 17 evidence, 4 isolate, 81 state, 89 target

行号固定在 #13 合并版 053c49e，链接进入现行文件，按 ID 定位。 [C](../../modules/context.zh-CN.md) · [D](../../system/dependencies.zh-CN.md) · [G](../../modules/settings.zh-CN.md) · [H](../../contracts/diagnostics.zh-CN.md) · [I](../../modules/index.zh-CN.md) · [L](../../modules/alignment.zh-CN.md) · [M](../../modules/maintenance.zh-CN.md) · [S](../../modules/conscious-summary.zh-CN.md) · [T](../../modules/conscious-work.zh-CN.md) · [V](../../modules/consciousness.zh-CN.md) · [W](../../modules/world.zh-CN.md) · [X](../../modules/conscious-excerpt.zh-CN.md)

先交 a01，验证清单验收后仍欠汇报，重开后直接查 Work。继而运行 a04–08 退档与摘录、a24–31 分段失败和重授权、a32–37 逐段核销。首个实际摘要模板为 a32。按作业封存原始响应、发布或交接回执、下一次真实装配和答复采用四份证据。定时联验接 WP10。对齐、恢复与软重置未接入时仅在受控判定中验证它们不能代替摘要回执。真实接入留 WP12b。

## 测试执行者用法

- 独立测试执行者从有权隔离域、实际生产入口、真实存储和原件出发，先冻结版本、角色、时钟、来源、限额、依赖、输入与预期。每组取对应套表原行的初态、保护与恢复，组名定位局部入口或检查点，不增加 API。控制只在边界提供时序、协议响应与故障，禁止直写业务表。每次从独立副本开始，固定其余前提。
- 每组数字依次是局部目标、配对行、输入数。↔ 前的对照与右侧各项逐一单改，+ 为另跑的值。axis 用下划线作变体前缀，交叉 cut 与 profile，缺省 none 与 normal。c 为受控，l 为单列的真实路径，变体前缀 live_。先受控再按授权跑真实项，实服不注错。取 CSV 前九列小写，连字符改下划线，用下划线连接测试名。多态输入、争用顺序和补测切点另加子编号。
- 按 pair_id 去重。两端的真、假结论只判所指局部谓词。target 拟独立翻转，isolate 在最近合法守卫隔离联动项，state 核状态边，evidence 核证据链。合取固定其他为真，析取固定其他为假，混合式逐层核查。实际实现逐句补文件、函数、条件、求值顺序、guard、match 各臂、超时、错误、取消和恢复。按源码位置去重。不二次求值。短路、未知、未触发与假分开。前置拒绝另补可达对照，列有据受限和缺测，模板数不是覆盖率。
- 每个持久命令按本页重放组的三断点与四重放展开。未明先查原键，确认未提交且无未决效果才可按现权重入。已提交同文复用，异文冲突，失权不泄露。换键只作隔离竞争，按业务身份判定，禁用来补发。内部迁移查实际所有者键，不适用说明原因。断点未到不记通过。进程退出与断电分证。记录事件、事务、原件、实发、权限、实际结果、用户所见、无关工作进展和首错。恢复后以合法新工作或原键回执实证。普通日志仅获准脱敏项，fixture 按权限与依赖逐页复验 FX-07–09、16、21。私有原题不脱敏，题目及证据留私域。B01 全面验收、目标范围证据、B02 适用条件、冻结版本与当轮授权齐备前不做记忆量化。

### a01 · T11-02 · `fulfill` · [memory 34](../memory.zh-CN.md) · T39–49

6 / 6 / 10 · `all ↔ self_report task_only partial missing_report draft uncertain + report_receipt replay old_projection`

登记整理清单并汇报两条件，断电、清除隔离副本的派生视图后直查。只交清单仍欠报告，补约定渠道回执后才结清。重放及旧视图不重复终态。

### a02 · T11-03 · `cancel` · [memory 35](../memory.zh-CN.md) · T42–43

4 / 4 / 5 · `release ↔ outsider implied disconnected stale`

先保留开放项、关联任务和未明外效。解除后仍有独立任务和核查引用，不释放占用。另做合法终态后重开。

### a03 · T11-03 · `reopen` · [memory 35](../memory.zh-CN.md) · T42–43

4 / 8 / 10 · `new_instruction ↔ older same_time unauthorized ordinary_edit` · axis `fulfilled cancelled`

按业务事件顺序核新指示晚于终态。保留前版结论和未决隔离，不得编辑终态。

### a04 · T11-04 · `decay` · [memory 36](../memory.zh-CN.md) · V33–35 G41

5 / 15 / 27 · `at_threshold ↔ before relevant fresh_use revision_changed unknown_time + after restart shorter_threshold` · axis `active quiet ordinary_minimal`

按配置递增阈值逐档测前一拍、等于和后一拍，仅无关普通项可退至退出。重建保留原时间。缩短阈值后重查，不据此销账。

### a05 · T11-04 · `protection` · [memory 36](../memory.zh-CN.md) · V33–35 T47

3 / 3 / 4 · `ordinary ↔ protected relevant evidence_lost`

同一已冷却的 Minimal 基线，移除派生投影后查保护下限、剩余条件和关注入口。修复后真实相关输入可重新激活，单次省略不改状态。

### a06 · T11-04 · `usage` · [memory 36](../memory.zh-CN.md) · V33–35

7 / 7 / 12 · `citation ↔ auto_insert page scan rewrite restatement restart repeated_event + decision accepted_work attention repeated_restore`

另核有据决定和已验收工作引用。按事件 ID 对账，关注到期和重复恢复不算真实使用。

### a07 · T11-05 · `excerpt` · [memory 37](../memory.zh-CN.md) · X16–20 V39

9 / 9 / 12 · `needed ↔ duplicate already_in_wire unrelated expired pressure changed withdrawn revoked incomplete + missing_source renewed_relevance`

摘取“先别迁移”，故意只容正文后半，不能丢否定。重开逐源检查，发送前变更使旧体失效，释放后原件与 Work 限制仍在。

### a08 · T11-05 · `assemble` · [memory 37](../memory.zh-CN.md) · V39–41 X16–18

4 / 4 / 8 · `fits ↔ drop_excerpt shrink_summary fold_work required_large + lend reclaim ties`

同等相关按时效、稳定身份排序。出借和收回空闲份额分别试。逐级记录省略数、可读入口、必要证据和真实带入，不能拆活跃协议。

### a09 · T11-11 · `dispute` · [memory 43](../memory.zh-CN.md) · T57–63

4 / 20 / 25 · `verified ↔ rumor wrong_criterion duplicate further_conflict` · cut `before_correction after_correction before_work after_work rebuild`

行动方核退回凭据，Task 核验收更正，Main 核 Master 原文。交接前显示待核。核终态与核查项双向链接。新核查结论和所需报告齐全才结或由 Master 解除，永不重开发送。

### a10 · T12-01 · `conscious_query` · [memory 49](../memory.zh-CN.md) · V39 T47

5 / 30 / 36 · `snapshot ↔ append remove reorder revoked missing_snapshot` · axis `n0 n1 n19 n20 n21 n41`

页长 20，取 0、1、19、20、21、41 个事项。核成员、总数、修订、顺序、页与全集摘要。变更在首个可达读取边界注入，单页另开新视图。UI 截断不影响合法导出。

### a11 · T02-10 · `opportunity` · [foundation 44](../foundation.zh-CN.md) · D38–44

3 / 6 / 12 · `both_ready ↔ below_limit other_empty blocked_dependency + restart backlog` · axis `new_first resumed_first`

单模型槽，连续同类到正上限，交替令旧轮和新轮排队。再让最老后台获一有界步骤。重启保留队首和计数，审批与工具等待不持槽。

### a12 · T02-11 · `prepare` · [foundation 45](../foundation.zh-CN.md) · G33–35 M85

5 / 15 / 18 · `valid ↔ missing zero negative unrepresentable addition_overflow` · axis `main native maintenance`

分 Main、内置任务、维护设置调用时限。准备时加绝对截止，重启与同一步重拟不延长。维护独立作业授权，另核总期限。

### a13 · T02-11 · `begin_send` · [foundation 45](../foundation.zh-CN.md) · G33–35 M66,85

2 / 8 / 16 · `before ↔ equal after + uncertain` · axis `main_call native_call maintenance_call maintenance_job`

一次仅压低一个实际截止。已发未明到期仍可核查，不凭时限推定未受理。

### a14 · T09-02 · `tools` · [operations 36](../operations.zh-CN.md) · M11–18,30–42

6 / 12 / 26 · `maintenance ↔ read file probe write delegate control + main_forbidden_send task_cross_scope granted_page reread granted_write denied_write` · axis `default strict`

核维护实发工具集为空。另用授权、越权和已撤回资料分别核 Main 与 Task 的工具清单，获权纯读首尾页及重读不待批。strict 内置写逐项批准或拒绝，核消费。

### a15 · T13-01 · `poll` · [memory 59](../memory.zh-CN.md) · D38–44 V33–35

2 / 2 / 5 · `unchanged ↔ cause_changed real_input + diagnostics disconnected`

长期无依赖变化，同时增长无关事件并高频只读轮询。核无派发、无活动或耗额刷新、无空转。依赖真正变化后核推进与前台等待。

### a16 · T13-04 · `queue` · [memory 62](../memory.zh-CN.md) · D38–44 M20–22

3 / 3 / 6 · `reserved ↔ foreground_full saturated background_due + release restart`

持续写、前台新旧轮、维护争单槽同时就绪。按窗口记录每队实际完成、最老等待、WAL 和 CAS 增量、用时。释放压力后追赶。禁止持锁等模型。

### a17 · T03-03 · `health` · [foundation 62](../foundation.zh-CN.md) · C107–109 H5–10

4 / 40 / 60 · `healthy ↔ unknown degraded recovering expired + disabled` · axis `direct world working_view maintenance index` · cut `safe_enough safe_short`

固定其他能力健康，逐个改变。可选项仅配置 Disabled 时忽略，必要直读故障组不能退出。安全够则继续，不够只停相关请求，修复后重组。

### a18 · T03-04 · `recheck` · [foundation 63](../foundation.zh-CN.md) · C107–120

4 / 8 / 10 · `same ↔ epoch residency withdrawn revoked` · axis `forced mixed`

对纯强裁与混合分别从试算到提交改变条件。按新依据重算，不允许混合路径附带旧强裁。提交后派发前再次验权与载荷。

### a19 · T03-05 · `history_manifest` · [foundation 64](../foundation.zh-CN.md) · C63–65,140–142 S24

5 / 5 / 6 · `full ↔ half summary hit reference reexit`

请求 100 强裁，冷开 101 无裁、102 追问。仅实发可逆原文抵扣缺页。摘要核结前清单仍有待整理，精确追问核依据，无关输入可答。

### a20 · T03-06 · `withdraw` · [foundation 65](../foundation.zh-CN.md) · C140–142 S22

3 / 3 / 7 · `one_left ↔ last_withdrawn temporary_loss damaged + indirect new_identity restored_right`

撤第一与最后来源，另撤依赖上游。旧载荷立即禁用，撤回只计不可用，权限临失仍欠。重提同文新身份。重启后只追可用依据。

### a21 · T03-07 · `mode` · [foundation 66](../foundation.zh-CN.md) · C107–109,140 G25,41

2 / 4 / 12 · `disabled ↔ hung recovering + ack skipped reenabled` · axis `safe_enough safe_short`

停用维护后制造积压再启用，另在启用后挂起。确认提示或跳过不清账。启用后只补未结部分，安全不足且故障时只停依赖请求。

### a22 · T03-12 · `history_manifest` · [foundation 71](../foundation.zh-CN.md) · C63–65,140–142

3 / 3 / 6 · `merged ↔ older_cursor revoked later_exit + empty archived`

多代同源交叠并穿插已核区间。按区间并集逐页对照全量见证，待整理优先，核根引用与差异，不能全扫复制。空清单 null。归档仍可追旧检查点。

### a23 · T03-13 · `settlement_order` · [foundation 72](../foundation.zh-CN.md) · C118–120 M28

3 / 3 / 4 · `before_plan ↔ before_commit before_send after_send`

移动摘要核结相对试算、提交、派发的位置。重算不重复强裁计数，已发体保持原版，下一请求反映新待整理状态。

### a24 · T04-01 · `validate` · [memory 13](../memory.zh-CN.md) · M30–42,65–71

7 / 21 / 24 · `valid ↔ bad_shape unknown_id bad_quote privilege contradictory duplicate oversized` · axis `summarize consolidate extract`

冻结一个合法段和独立邻段。在单个变更集中逐项注错，整份拒绝，保留首错、候选和旧有效版。只纠正坏段，依赖未齐不合并。

### a25 · T04-02 · `advance` · [memory 14](../memory.zh-CN.md) · M66–77 S21

2 / 6 / 18 · `committed ↔ not_committed unknown + after_saved before_publish after_publish` · axis `summarize consolidate extract` · cut `reopen`

在 Saved 后、发布前后中断。重开先查 Call，再核候选、段回执、指针或建议和水位。原响应只复用。确认旧事务无提交后才续原工作。

### a26 · T04-02 · `handoff` · [memory 14](../memory.zh-CN.md) · M73–77

3 / 3 / 8 · `received ↔ unreceived repeated stale + before_receipt after_receipt pending rejected`

仅在有建议交接时测。分别在接收回执前后中断，逐段查同因果键。区分待送、送达、领域采纳和后续实际实发。待审不能计生效。

### a27 · T04-03 · `freeze` · [memory 15](../memory.zh-CN.md) · M20–22,65–71

7 / 21 / 24 · `complete ↔ missing_required missing_optional no_fit revoked corrected wrong_length wrong_digest` · axis `summarize consolidate extract`

逐次破坏必读长度或摘要，另在发布前撤权或更正。核遗漏不计覆盖，只重冻受影响段。修复前前台调参和安全退出仍可行。

### a28 · T04-04 · `begin_send` · [memory 16](../memory.zh-CN.md) · M65–71,85

4 / 8 / 16 · `winner ↔ loser duplicate split reordered + before_intent after_intent unknown_result` · axis `first_wins second_wins`

两段争最后额度，两序放行。提交前断无扣减，意图后断核原尝试且不退款。拆段重排继承余额，核作业和尝试 ID 与 Sending 同笔。

### a29 · T04-05 · `correct` · [memory 17](../memory.zh-CN.md) · M65–71,85–87

6 / 18 / 21 · `repairable ↔ expired no_progress same_error exhausted quota_empty uncertain` · axis `summarize consolidate extract`

核冻结的纠错次数、总期限、剩余额度和首错。错误提示仅含允许的字段与引用。重启不补额，不借 Main 或任务额度。

### a30 · T04-05 · `maintenance_reauthorize` · [memory 17](../memory.zh-CN.md) · M69–71,85–87

8 / 8 / 10 · `repaired ↔ not_master stale no_basis unchanged uncertain invalid_limit stale_source duplicate + concurrent_successor`

从 Paused 且预算耗尽开始。核 Ended(Exhausted)、新 Frozen、回执和未完范围同笔。仅已修复的缺段继续，实进前不恢复强裁。

### a31 · T04-05 · `maintenance_reauthorize` · [memory 17](../memory.zh-CN.md) · M85–87

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

重复同一修复决定，异键争同一旧作业。查询后继、预算和已完成段，不能二次增加。

### a32 · T04-09 · `advance` · [memory 21](../memory.zh-CN.md) · M24–28,79–81

5 / 5 / 7 · `covered ↔ bad_format missing_page paused stale failed_publish` · live `summary_segment`

两源各两段，A1 成功，逐项破坏 A2。B1 与 B2 独立推进，依赖 A2 的合并等待。只补缺段，最后一个可见段结算后才清标记，核缺页与强裁次数不抵消。

### a33 · T04-10 · `settle` · [memory 22](../memory.zh-CN.md) · M24–28 S24 C140–142

7 / 14 / 16 · `verified ↔ required_missing wire_missing old_revision revoked no_disposition hole not_frozen` · axis `published omitted`

仅核本段受影响区间。按必读、实发映射与成功处置取交集再扣缺口。分别交 Published 与逐段有据 Omitted，后者不得制造空摘要。

### a34 · T04-10 · `settle` · [memory 22](../memory.zh-CN.md) · M13–18,24–28 L48

10 / 10 / 11 · `published ↔ empty no_change optional excluded unrelated consolidated aligned restored indexed discarded`

逐次替代合法摘要处置。其他阶段成功或泛化无变化都保留待整理。重启查待整理修订及原始退出原因。

### a35 · T04-11 · `freeze` · [memory 23](../memory.zh-CN.md) · M24–28 C140–142

6 / 12 / 14 · `frozen ↔ prior_summary later_exit older_rev other_owner old_receipt overlap` · axis `main native`

用同源 [0,8) 与 [4,12) 两次退出。冻结前各检查点只扣本次覆盖的交集，冻结后新增 [4,8) 另排。普通水位即使更高仍需补扫。核剩余区间与每次退出计数。

### a36 · T04-12 · `advance` · [memory 24](../memory.zh-CN.md) · M28,68 S21–24 C142

2 / 8 / 12 · `commit ↔ rollback unknown` · cut `pointer receipt pending_revision confirmation`

分别断于摘要指针、段回执、待整理修订、事务确认。按原键查全成或全退。核窗口驻留、缺页、强裁次数未因结算改变。

### a37 · T04-12 · `publish` · [memory 24](../memory.zh-CN.md) · M28 S21–24 C140–142

3 / 6 / 14 · `valid ↔ withdrawn revoked corrected + fade repair restart` · cut `before_publish after_publish`

失效先提交则旧候选不结算，后提交则立即停用旧派生。撤回与暂失权分别核对。淡出、失效修复和重启均不新增强裁。

### a38 · T13-02 · `probe` · [memory 60](../memory.zh-CN.md) · H5–10 C107–109 M79

4 / 16 / 28 · `verified ↔ stalled hard_error only_probe stalled_batch + progressing_lag restart` · axis `maintenance working_view world index`

启用各服务后分别延迟、挂起和恢复。期限内有进度的积压单报滞后。核受损功能、探针有效期、首错与独立告警。无需全追平才恢复。

### a39 · T13-03 · `swap` · [memory 61](../memory.zh-CN.md) · I30–36 M20–22

3 / 3 / 9 · `verified ↔ gap lower race + reader backup both released interrupted_batch`

索引切换与分段推进同时发生。索引批次原键恢复，坏段不能以摘要水位补齐。旧代读者、备份分别与共同持有，释放后才回收。

### a40 · T11-09 · `recover` · [memory 41](../memory.zh-CN.md) · V39–43 W74–76 H7–10

4 / 4 / 7 · `all_available ↔ combined summary_down index_down world_down + forward reverse`

在获权域同时移除摘要、索引和 World 视图。重启由 Work 直查保护项，从 Log 取原件。语义依赖显缺口，无关对话继续。按正逆顺序恢复，查首个有效发布、实际装配、采用与剩余事项。

### a41 · T04-09 · `freeze` · [memory 21](../memory.zh-CN.md) · M20–22,65–71

3 / 12 / 16 · `new_trigger ↔ duplicate unsupported newer` · axis `batch idle due explicit`

分别由批次、空闲、到期、明示触发。固定上界、可见范围、模型、提示、预算和政策。重启先续未结再补缺；撤回、失权不受上界延迟。

### a42 · T04-01 · `consolidate` · [memory 13](../memory.zh-CN.md) · S20–24 M81

4 / 4 / 6 · `matching ↔ topic_mismatch stale_input conflict_hidden earlier_gap + other_topic_progress`

沿同主题摘要追溯两组原件。合并中追加暂停指示，旧候选不得覆盖，新版保留分歧和引用。有效旧版只在新提交后退休。

### a43 · T04-02 · `extract` · [memory 14](../memory.zh-CN.md) · M18,75,79 W60–68

4 / 4 / 5 · `accepted ↔ missing_target no_basis repeated pending`

固定现有实体与有效原文。提案交给 World，按决定和来源重查。无权限变更、自动批准或跨域写入。旧摘要成功不能证明提取成功。
