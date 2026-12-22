# WP12b-A · 双向核对、空闲软重置与 M4

[English](WP12b-A.en.md) · [WP12b](WP12b.zh-CN.md) · [CSV](WP12b-A.csv) · [Pairs](WP12b-A-pairs.csv) · [Routes](../routes.md) · [FX](../fixture.zh-CN.md) · [B01 / B02](../black-box.zh-CN.md)

**NOT_TESTED** · 族 / 组 / 局部目标 / 配对行 / 输入模板 · 26 / 44 / 229 / 494 / 727 · 727 c + 0 l · 40 evidence, 20 isolate, 76 state, 93 target

行号固定在 #13 合并版 053c49e，链接进入现行文件，按 ID 定位。 [B](../../acceptance/black-box.zh-CN.md) · [C](../../modules/context.zh-CN.md) · [H](../../contracts/diagnostics.zh-CN.md) · [K](../../contracts/measurement.zh-CN.md) · [L](../../modules/alignment.zh-CN.md) · [M](../../modules/maintenance.zh-CN.md) · [N](../../modules/main.zh-CN.md) · [R](../../modules/soft-reset.zh-CN.md) · [S](../../modules/conscious-summary.zh-CN.md) · [T](../../modules/conscious-work.zh-CN.md) · [V](../../modules/consciousness.zh-CN.md) · [W](../../modules/world.zh-CN.md)

先交 a01，仅核改期发现、保护与 Work 重排，真实路径复用 E/l01。再验方向覆盖、各段恢复、等待者隔离和原子换代。真实语义故障与恢复须回跑 M1–M3。XG-02 此处只设计合成条件核对，不执行试验。M4 联验另需 WP09 的真实 M2 与 B01 任务、触发和语义扩展。

## 测试执行者用法

- 独立测试执行者从有权隔离域、实际生产入口、真实存储和原件出发，先冻结版本、角色、时钟、来源、限额、依赖、输入与预期。每组取对应套表原行的初态、保护与恢复，组名定位局部入口或检查点，不增加 API。控制只在边界提供时序、协议响应与故障，禁止直写业务表。每次从独立副本开始，固定其余前提。
- 每组数字依次是局部目标、配对行、输入数。↔ 前的对照与右侧各项逐一单改，+ 为另跑的值。axis 用下划线作变体前缀，交叉 cut 与 profile，缺省 none 与 normal。c 为受控，l 为单列的真实路径，变体前缀 live_。先受控再按授权跑真实项，实服不注错。取 CSV 前九列小写，连字符改下划线，用下划线连接测试名。多态输入、争用顺序和补测切点另加子编号。
- 按 pair_id 去重。两端的真、假结论只判所指局部谓词。target 拟独立翻转，isolate 在最近合法守卫隔离联动项，state 核状态边，evidence 核证据链。合取固定其他为真，析取固定其他为假，混合式逐层核查。实际实现逐句补文件、函数、条件、求值顺序、guard、match 各臂、超时、错误、取消和恢复。按源码位置去重。不二次求值。短路、未知、未触发与假分开。前置拒绝另补可达对照，列有据受限和缺测，模板数不是覆盖率。
- 每个持久命令按本页重放组的三断点与四重放展开。未明先查原键，确认未提交且无未决效果才可按现权重入。已提交同文复用，异文冲突，失权不泄露。换键只作隔离竞争，按业务身份判定，禁用来补发。内部迁移查实际所有者键，不适用说明原因。断点未到不记通过。进程退出与断电分证。记录事件、事务、原件、实发、权限、实际结果、用户所见、无关工作进展和首错。恢复后以合法新工作或原键回执实证。普通日志仅获准脱敏项，fixture 按权限与依赖逐页复验 FX-07–09、16、21。私有原题不脱敏，题目及证据留私域。B01 全面验收、目标范围证据、B02 适用条件、冻结版本与当轮授权齐备前不做记忆量化。

### a01 · T04-06 · `align` · [memory 18](../memory.zh-CN.md) · L35–38,52–54

5 / 10 / 12 · `complete ↔ missing_page corrupt_page stale withdrawn canceled` · axis `resident exited`

1 月 15 日约 4 月 15 日跟进，旧 Task 仅做完准备。4 月 12 日关注时查到未挂接后页改期 4 月 20 日。缺页时只答无关题。补页重启再查尾部，Work 确认后改关注。无执行许可，重复信号不重复发送。真实路径复用 E/l01。

### a02 · T04-06 · `forward` · [memory 18](../memory.zh-CN.md) · L35–38

7 / 21 / 30 · `consistent ↔ missing_request no_acceptance changed discharged no_effect report_due stale_fact + inference observation` · axis `work commitment summary`

分别从工作、承诺和摘要的同一主张出发，按身份、原文位置、时点追当前原件。Task 的验收、执行效果和所需汇报各自取证。改为推断或旁观记录时不能作原话。更正后按新依据复核。

### a03 · T04-06 · `discover` · [memory 18](../memory.zh-CN.md) · L35–42

4 / 12 / 21 · `scanned ↔ lost_page revoked omitted changed_owner + empty_page unchanged` · axis `main_log task_log linked_fact`

从空 Work、无索引命中的独立目录逆查。故意令未登记事项仅在某一来源，后续无引用地修改。逐页核首次发现、方向回执、后文以及所有者处置。换空页或无变化只推进游标。

### a04 · T04-06 · `attention` · [memory 18](../memory.zh-CN.md) · L11–15,54

4 / 16 / 36 · `new ↔ duplicate stale_revision stale_item budget_used + different_item new_revision new_cause restart_starvation` · axis `due input execution correction`

置同一事项及修订，多次投一个触发依据，再换修订、事项、依据。重启补扫到期遗漏。前台先行，临期先于一般整理，同时验证等待时间及周期份额。核 Restore 只交 Summary，不给旧计划放行。

### a05 · T04-14 · `resume` · [memory 26](../memory.zh-CN.md) · L15,40

9 / 18 / 20 · `valid ↔ changed_source uncovered restricted revoked withdrawn corrected policy_changed no_receipt unknown_origin` · axis `directed pre_reset`

令三段先核到 90，再追加到 100，重启首个请求检查实际页。断中段时只撤销受影响结论，连续边界留在缺口之前，独立第三段保留。修复后跨至有效尾。

### a06 · T04-14 · `publish` · [memory 26](../memory.zh-CN.md) · L44–48

5 / 5 / 8 · `unchanged ↔ late_change ambiguous altered_source withdrawn offline + own_progress independent_event`

冻结上界后、事务提交前分别插入新事件。自身进度不扩大上界，明确无关者独立处理。离线只查缺件，恢复接管先核作业和交接回执。补核相关尾部再提交一次。

### a07 · T04-15 · `cycle` · [memory 27](../memory.zh-CN.md) · L11–15,40–48

3 / 3 / 8 · `due ↔ early incomplete no_idle + multiple_missed restarted no_new_tail repeated_discovery`

摘要、读水位、索引已追平，旧约定被漏且无新增。错过多个周期只登一次，固定整会话上界，含已退出、任务、事项和相关有效事实。跨空闲和重启保留缺口。新代从头重扫，重复发现按因果去重。

### a08 · T04-15 · `archived` · [memory 27](../memory.zh-CN.md) · L42–48

3 / 3 / 4 · `available ↔ withdrawn revoked damaged`

只剩归档强裁记录时按现权追原件。发现漏项可请求补摘要。核 Align、后文完成、恢复或重置交接都不清待整理。重新提交同文须另核新身份。

### a09 · T11-10 · `backfill` · [memory 42](../memory.zh-CN.md) · L42 T45

6 / 24 / 32 · `proven ↔ no_original unverified revoked unchecked canceled proposal_only + new_commitment` · axis `manual alignment strict_manual strict_alignment`

从 MainLog 自由文本承诺发现漏记。核 Work 实际补录时点、原话及引用。不得倒填首次工具、批准、授权或执行。另跑新承诺 conscious_update → Work.accept，strict 查精确批准。

### a10 · T11-11 · `counterproof` · [memory 43](../memory.zh-CN.md) · L42 T57–63

5 / 15 / 33 · `confirmed ↔ rumor no_conflict wrong_subject not_delivered duplicate + before_correction after_correction before_work after_work second_proof` · axis `action task main`

从 Fulfilled 已结修订起，退回凭据由 Action、验收更正由 Task、Master 原件由 Main 复核。更正与待送同笔，交接前禁用旧结论。重启补送，按终态修订和条件只建一项核查，第二份反证并入。

### a11 · T11-11 · `resolution` · [memory 43](../memory.zh-CN.md) · T57–63

3 / 3 / 6 · `settled ↔ old_proof report_missing stale + master_release subsequent_work`

重建视图，按原修订和新争议互查。另验 Master 解除。终态不改，不重开执行、还机会或补发。后续新履约另核依据、现权、原效果、机会。

### a12 · A1-07 · `review` · [dispatch 24](../dispatch.zh-CN.md) · N85,95,102–109 L38

4 / 4 / 8 · `resolved ↔ first_pending background_only complement_unknown approval_due + new_target independent_target master_review`

同范围更正在前，无关后项已判。只完成后台核对不能跨早期缺口。后建相交目标也阻断，无关项照行。重启按原步补核或由 Master 裁定，核剩余区间和派发另验权。

### a13 · T04-01 · `validate` · [memory 13](../memory.zh-CN.md) · M30–42,65–71

7 / 21 / 24 · `valid ↔ bad_shape unknown_id bad_quote privilege contradictory duplicate oversized` · axis `discover align restore`

冻结一个合法段和独立邻段。在单个变更集中逐项注错，整份拒绝，保留首错、候选和旧有效版。只纠正坏段，依赖未齐不合并。

### a14 · T04-02 · `advance` · [memory 14](../memory.zh-CN.md) · M66–77 S21

2 / 6 / 18 · `committed ↔ not_committed unknown + after_saved before_publish after_publish` · axis `discover align restore` · cut `reopen`

在 Saved 后、发布前后中断。重开先查 Call，再核候选、段回执、指针或建议和水位。原响应只复用。确认旧事务无提交后才续原工作。

### a15 · T04-02 · `handoff` · [memory 14](../memory.zh-CN.md) · M73–77

3 / 3 / 8 · `received ↔ unreceived repeated stale + before_receipt after_receipt pending rejected`

仅在有建议交接时测。分别在接收回执前后中断，逐段查同因果键。区分待送、送达、领域采纳和后续实际实发。待审不能计生效。

### a16 · T04-03 · `freeze` · [memory 15](../memory.zh-CN.md) · M20–22,65–71

7 / 21 / 24 · `complete ↔ missing_required missing_optional no_fit revoked corrected wrong_length wrong_digest` · axis `discover align restore`

逐次破坏必读长度或摘要，另在发布前撤权或更正。核遗漏不计覆盖，只重冻受影响段。修复前前台调参和安全退出仍可行。

### a17 · T04-04 · `begin_send` · [memory 16](../memory.zh-CN.md) · M65–71,85

4 / 8 / 16 · `winner ↔ loser duplicate split reordered + before_intent after_intent unknown_result` · axis `first_wins second_wins`

两段争最后额度，两序放行。提交前断无扣减，意图后断核原尝试且不退款。拆段重排继承余额，核作业和尝试 ID 与 Sending 同笔。

### a18 · T04-05 · `correct` · [memory 17](../memory.zh-CN.md) · M65–71,85–87

6 / 18 / 21 · `repairable ↔ expired no_progress same_error exhausted quota_empty uncertain` · axis `discover align restore`

核冻结的纠错次数、总期限、剩余额度和首错。错误提示仅含允许的字段与引用。重启不补额，不借 Main 或任务额度。

### a19 · T04-05 · `maintenance_reauthorize` · [memory 17](../memory.zh-CN.md) · M69–71,85–87

8 / 8 / 10 · `repaired ↔ not_master stale no_basis unchanged uncertain invalid_limit stale_source duplicate + concurrent_successor`

从 Paused 且预算耗尽开始。核 Ended(Exhausted)、新 Frozen、回执和未完范围同笔。仅已修复的缺段继续，实进前不恢复强裁。

### a20 · T04-05 · `maintenance_reauthorize` · [memory 17](../memory.zh-CN.md) · M85–87

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

重复同一修复决定，异键争同一旧作业。查询后继、预算和已完成段，不能二次增加。

### a21 · T04-08 · `elapsed` · [memory 20](../memory.zh-CN.md) · R9–11,61

4 / 4 / 11 · `equal ↔ just_before rollback jump disabled + just_after late_yield shorter longer trusted_restart days_later`

09:00 前台让出，4h 可配置初值在 13:00 到期。另测延后让出、短长阈值、可信重开与停机跨多日。无法证明经过时长则保留活动代保守重新计时。

### a22 · T04-08 · `admit` · [memory 20](../memory.zh-CN.md) · R9–13,38

7 / 7 / 10 · `ready ↔ no_history no_group already_done offline active queued priority + boot_race new_generation`

同代到期与启动同时申请，按会话和活动代核至多一次成功。未接管还原只读，下一代可重启计时，长操作期间前台不被锁。

### a23 · A4-17 · `activity` · [continuation 64](../continuation.zh-CN.md) · R9–11,63

7 / 21 / 30 · `master ↔ progress feedback_turn timer_turn environment_turn task_only scan recall + queued_feedback actual_reply` · axis `before at after`

到期前、等于、刚过分别注入输入或后台事件。普通进展不入队，有待认领反馈先处理，完成即沿原起点重验。真实答复以受理和相关轮让出的较晚者重新计时。

### a24 · T04-07 · `prepare` · [memory 19](../memory.zh-CN.md) · R42–47

6 / 6 / 7 · `eligible ↔ partial_group unprocessed unlocatable read_denied failed_read active_group`

选两个已闭合组，单独破坏第二组，核候选、设置、活动代、驻留和可见上界。不得只清一半报成功。保护当前输入、必需指令与工具协议。修复后重新冻结。

### a25 · T04-07 · `handoff_reset` · [memory 19](../memory.zh-CN.md) · L46 R43–45

7 / 7 / 10 · `documented_rejection ↔ proposal_only missing_required gap stale_basis unresolved absent_direction unproved + effective_repair unrelated_gap`

核范围、上界、依据修订、方向、缺口与处置回执。分别验修正生效和有证驳回，unproved 从驳回路径去证。未涉接续的独立历史可后来再补。范围核过不代表整代无漏。

### a26 · T04-07 · `readiness` · [memory 19](../memory.zh-CN.md) · C107–109 R43–47,57

8 / 8 / 11 · `ready ↔ maintenance_disabled maintenance_down alignment_down read_down revoked stale no_room snapshot_expired + spare_unit capacity_minus_one`

在下一轮最小载荷恰好装下的边界各去一项，另验多一单位和少一单位。试装不调模型、不授发送权。延期不降强裁，旧窗口继续。依赖修复才重验，成功后新输入另计量。

### a27 · T04-07 · `health` · [memory 19](../memory.zh-CN.md) · C107–109 H5–10 R57

4 / 20 / 25 · `healthy ↔ degraded recovering unknown stale` · axis `world working_view maintenance index direct_read`

从同一健康快照依次改变已启用能力。只有明确停用的可选项可忽略，维护及对齐仍须可用。探针后再验实读与授权、积压首批进展，无需全追平。

### a28 · A4-18 · `defer` · [continuation 65](../continuation.zh-CN.md) · R13–15,44–47,63

3 / 3 / 10 · `isolatable ↔ conflict pending blocked + restart no_progress repaired renewed_budget backoff_elapsed new_generation`

到期有未答问题。分别加接续冲突、未核更正或不可隔离状态。延期列原因与修复步骤。重启无进展停调度，处置、额度授权、退避到期按原代重验。代次变化淘汰旧候选。

### a29 · A4-21 · `isolate` · [continuation 68](../continuation.zh-CN.md) · R13–15,42,46

10 / 80 / 88 · `intact ↔ identity_lost source_lost stale owner_lost route_lost turn_lost group_lost receipt_lost pointer_overflow basis_overflow` · axis `turn execution expired_turn expired_execution` · cut `prepare pre_publish`

多个等待者只令一个失去一项。分别在准备与发布前、轮次与执行两类等待者注入。超时单验并和每项缺口交叉，不销责。延期显示受权修复入口，原窗口、检查点、答复归属不动。

### a30 · A4-20 · `route_reply` · [continuation 67](../continuation.zh-CN.md) · R13–15 C15–17 N28

5 / 5 / 8 · `correct ↔ wrong_id old_revision revoked ambiguous closed + other_input repeated_reply`

A 停放，B、C 完成，只重置可退出闭合组，重启后投递答复。查问题身份、修订、原等待者和下一步。按当前驻留顺序装入 A，不复活 B、C 已退出组。

### a31 · T06-06 · `protocol` · [foundation 101](../foundation.zh-CN.md) · C9,15–17,77 R13

4 / 4 / 5 · `matched ↔ other_turn wrong_group revision_changed lost_receipt`

同工具组第一项已成，第二项等待。插入其他轮答复和重置，不能拆组。查原检查点、实发工具对的顺序与唯一性。修复后仅补剩余步骤，与 A3-12 联验。

### a32 · A3-12 · `resume` · [continuation 28](../continuation.zh-CN.md) · N28 C9,15–17,162 R61

3 / 3 / 5 · `current ↔ changed revoked reset + all_changed`

A 恢复前 B 改目标、撤权或换代。按当前窗口补清单与原协议，目标、原件、批准及派发权限重核，重置本身不续权。另测三者同时改变。

### a33 · T03-15 · `rebase` · [foundation 74](../foundation.zh-CN.md) · C9,15–17,118–120 R61

3 / 3 / 10 · `fresh ↔ corrected exited reset + correct_exit correct_reset exit_reset all same_commit restart`

A 试装后 B 更正、C 退出、软重置分别和交叉先提交。核同笔多组和首次闭合序，原 Call、Saved 和工具不重复。重启查唯一回执，原生 Execution 的窗口独立。

### a34 · T04-08 · `race` · [memory 20](../memory.zh-CN.md) · R38,42–47,61

4 / 20 / 30 · `idle ↔ input revision revoked degraded + power_loss` · cut `preparing maintaining aligning verifying publishing`

13:01 在各阶段让新输入抢先。立即按现窗处理，旧候选延期后失效，迟到响应归原 Call，独立有效段保留。另让交换先成，输入从新代开始。各阶段另断电重启先查同代成功。

### a35 · T04-08 · `publish` · [memory 20](../memory.zh-CN.md) · R38,46–47,61

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

Context 单写。以会话和活动代核窗口代、退出映射、接续引用、事件及唯一成功回执同成同退。交换先成则后来输入见新代。未知先查，同代不能重复退出。

### a36 · T04-13 · `continue_window` · [memory 25](../memory.zh-CN.md) · R53–59 C62–65,168–172

5 / 5 / 10 · `complete ↔ old_grant stale_work missing_pointer missing_reason hidden_pending + restart new_crop task_request second_request`

在验证及交换后首个真实请求逐项检查指令、工具、时间、来源、代次、原因、Work 目标与未展示数、待办引用、摘要和少量必要原话。完整历史按需回读，不能把旧窗口整体回灌。重启和裁剪不改代，Task 不继承。

### a37 · T04-10 · `settle` · [memory 22](../memory.zh-CN.md) · M24–28 S24 C140–142

7 / 14 / 16 · `verified ↔ required_missing wire_missing old_revision revoked no_disposition hole not_frozen` · axis `published omitted`

仅核本段受影响区间。按必读、实发映射与成功处置取交集再扣缺口。分别交 Published 与逐段有据 Omitted，后者不得制造空摘要。

### a38 · T04-10 · `settle` · [memory 22](../memory.zh-CN.md) · M13–18,24–28 L48

10 / 10 / 11 · `published ↔ empty no_change optional excluded unrelated consolidated aligned restored indexed discarded`

逐次替代合法摘要处置。其他阶段成功或泛化无变化都保留待整理。重启查待整理修订及原始退出原因。

### a39 · T04-13 · `partial` · [memory 25](../memory.zh-CN.md) · R57–59 C140–148

3 / 6 / 12 · `fresh ↔ older unrelated maintenance_off + disable_after_freeze reenable` · axis `planned_publish planned_defer`

停用维护时即使原拟发布也须延期。启用时冻结两段，只做第一段 Summarize，第二段与本轮接续无关。延期与成功分别查独立回执、活动代、窗口代、重置原因、待整理标记和本次启动强裁计数。交换不增计也不清债，重新启用逐段补做。

### a40 · T03-07 · `fallback` · [foundation 66](../foundation.zh-CN.md) · C107–109,140 R57–59

3 / 6 / 18 · `healthy ↔ hung hard_error stale + disabled acknowledged skipped progress restored_batch` · axis `safe_enough safe_short`

先明确停用可选语义与索引，强裁、重启、确认或跳过、分页读回并继续对话，再逐一启用并挂起至降级。安全退出足则发，否则只停依赖请求并显示保护范围、阻塞与修复。恢复首批只结实覆盖，停维护不重置。

### a41 · T11-09 · `recover` · [memory 41](../memory.zh-CN.md) · V39–43 W74–76 H7–10

4 / 4 / 7 · `all_available ↔ combined summary_down index_down world_down + forward reverse`

在获权域同时移除摘要、索引和 World 视图。重启由 Work 直查保护项，从 Log 取原件。语义依赖显缺口，无关对话继续。按正逆顺序恢复，查首个有效发布、实际装配、采用与剩余事项。

### a42 · FX-10 · `use` · [fixture 22](../fixture.zh-CN.md) · K13–23 C164

5 / 5 / 8 · `verified ↔ listing_only read_only sent_only stale wrong_answer + gap after_repair` · profile `fixture`

让答案依赖已退出且被纠正的原话，固定泄题检查。分别核清单、获权实读、工具结果、请求字节位置、引用版本、公开答复与实际效果。缺卷保留 UNKNOWN，另轮新问题验恢复，不补发原 Call。

### a43 · XG-02 · `eligibility` · [index 76](../index.zh-CN.md) · B32–39 K7–9

6 / 6 / 7 · `complete ↔ incomplete scope_pending missing_b02 no_freeze unauthorized expired` · profile `fixture`

只对合成证明核准入判断。B01 全设施与所需扩展、目标范围、B02 试验条件、版本与设置冻结、当轮授权缺一即不启动。M4 同版不等 WP13，正式比较另待 WP13 冻结及 WP14。

### a44 · XG-02 · `match` · [index 76](../index.zh-CN.md) · B35–39 K7–9,27–33

10 / 10 / 15 · `same ↔ different_core model budget order context tools authority work originals fixture + no_response missing_evidence reset_only segmentation_only` · profile `fixture`

先用合成配置核分组。真正对照须 a43 eligibility 通过后由 B02 在隔离副本仅切换语义维护，保留 Log、Work 和基本读取。另列不同工具的端到端组。记录覆盖、共同可判、失败归因、缺测、成本与反例。重置和分段策略各自单因素另验。
