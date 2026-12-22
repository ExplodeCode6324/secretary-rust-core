# WP06-B · 窗口、待核输入、工作与本地提醒

[English](WP06-B.en.md) · [WP06](WP06.zh-CN.md) · [输入](WP06-B.csv) · [配对](WP06-B-pairs.csv) · [归属](../routes.md) · [首试](../trial.zh-CN.md) · [试用样例](../../../fix/2026-12-21-issue5-wp03/trials.zh-CN.md)

**全部 NOT_TESTED。** 族 / 组 / 局部目标 / 配对行 / 模板为 36 / 60 / 306 / 421 / 639。按目标分 5 evidence · 129 isolate · 72 state · 100 target。标题数字为本批套表中原族的当前行号，链接进入对应文件，后续变动按稳定 ID 查找。字母后的条款行号按 #13 合并版回查。

[C context](../../modules/context.zh-CN.md) · [M main](../../modules/main.zh-CN.md) · [A action](../../modules/action.zh-CN.md) · [W conscious-work](../../modules/conscious-work.zh-CN.md) · [N notification](../../modules/notification.zh-CN.md) · [S settings](../../modules/settings.zh-CN.md) · [R agent-runtime](../../modules/agent-runtime.zh-CN.md) · [F fields-main](../../contracts/fields-main.zh-CN.md)

## 测试执行者怎样取两端

1. 先用冻结的小窗口、单模型槽、合法原件、真实 Store 和原生循环。通过 main.accept、五工具及获权命令建前态。先跑更正读回 b01、b08–09，再跑让槽 b17–18 与通知 b26、b44、b54、b60。整链试用按总表。这里全为受控 c，normal，不代替真实 l。按 [FX](../fixture.zh-CN.md) 在另一个隔离副本复验获权 fixture 的实际判断、提交与尝试，将 profile 改为 fixture 并单列。普通日志不写正文。只在私域保留获权原件和测试宿主见证。
2. 每组首变体与箭头右侧各项逐一配对，+ 为边界或恢复，× 逐前缀和切点展开。前缀置于 variant 前并以下划线连接。两数为配对行和模板数。按 CSV 前九列小写、连字符换下划线、用下划线连接得测试名。多种可达前态分别附子编号。pair_id 为局部目标，两端名称精确匹配，control_predicate 在两端分别为真和假。if_true、if_false 为局部预期，未规定错误码。b54 第三对复用 strict_granted 与 strict_pending。P 为现权，D 为所有适用绑定与当前策略均允许 default，A 为精确有效批准，三位表示前提，记录真实短路。
3. 按[条件规则](WP04-conditions.zh-CN.md)固定时钟、输入、版本、调度和其他守卫。target 在同一判断独改一项，isolate 需在局部消除联动，state 分别取合法状态，evidence 只核证据。多种状态可能共用源码条件，按位置和谓词去重。合取从全真逐个置假，析取从全假逐个置真。以 b50 为例，清单为空要求三项皆空。依次令仅缺页、仅待整理、仅可披露不可用项非空，按实测求值顺序核首个否决项与跳过项。独立核已执行真、假、未知、错误、未执行。联动不可分需附约束和最近合法对。实际候选逐句补 match、guard、拒绝、取消、中断与恢复。模板数不计覆盖率。
4. b56–60 将 before_commit、after_commit_before_receipt、after_receipt 与同键同文、同键异文、同义换键、撤权重放交叉。所有持久迁移均按此规则补切点。使用独立副本，先核首次提交事实再核第二次请求。提交前断应无该笔改变。确认未提交且无未决效果后才可按原键和现权重入。另在已提交副本核异文冲突。提交后断仅同文复用，异文冲突，失权不见受限回执。换键只作隔离竞争反例，按业务唯一性验证。未明仅查原键，不补发。禁止直改业务表。
5. 逐例核首错、命令与回执、旧新修订、实发与原件、状态和事件、出站与扣额、用户所见。拒绝不能伪造业务成功或消费批准，另核独立获权读取与无关工作继续。修复依赖后从合法入口实际推进，终态只查原结果并用独立新工作核恢复。进程中止和隔离断电分别留证。WP06 用本地目的和 Work，任务、外部效果、索引、维护、软重置均不开启。未接入条件只测现有入口或类型约束，不能制造替身代签，按归属留作 NOT_TESTED。
6. 先用对应合法前态走通，再置入一项变化。若提前被拒，不把未到达的切点算成功。先单独取有权、已提交对照，再在原键重放时撤权。提交前断且未生效的请求没有可复用回执，改文与换键只在隔离的已提交对照验冲突或唯一性。跨组同一决策或同一真实调用只保留一个证据身份，关联 [D](WP06-D.zh-CN.md) 复用。

### b01 · T03-01 · `prepare` · [60](../foundation.zh-CN.md) · C62–66,96–105

`full` ↔ `safe`, `forced` · 2 / 3

初装恰好可放，或先缩可选工作视图后可放。后者标省略。分别加到超窗，令一种退出刚够，按安全数和强裁数是否大于零核 00、10、01，协议完整，计量含实际状态块。

### b02 · T03-01 · `evict` · [60](../foundation.zh-CN.md) · C62–77,100–105

`mixed` ↔ `safe_only`, `forced_only`, `fake_history`, `duplicate` · 4 / 5

从最旧到最近，先安全后强裁，停止于首个可容纳版本。按提交清单核实发计数和两个正值标志 11。保留已闭合历史内的伪标记原文但不采信。重复受信区在实际反解时拒发。

### b03 · T03-02 · `evict` · [61](../foundation.zh-CN.md) · C100–105

`old_group` ↔ `unhandled`, `open`, `active`, `unpaired`, `no_reply`, `not_durable`, `gap`, `bad_digest`, `no_right`, `recent` · 10 / 11

用唯一候选组。去掉必要回复、破坏顺序或配对时在最早合法校验点停止。损坏只在隔离副本。仅 recent 可再试健康强裁，其他缺陷强裁也不放行。

### b04 · T03-02 · `encode` · [61](../foundation.zh-CN.md) · C96–107

`page_equal` ↔ `no_list`, `no_read`, `no_page`, `no_gain`, `growth`, `protocol_break` + `page_spare`, `gain_one` · 6 / 9

按最小页含协议的估算调余量到 −1、0、+1。另测加入清单后净节省 −1、0、+1，只有严格减少且页可读才退出。修复后按新清单定位原件并实读对摘要。

### b05 · T03-03 · `evict` · [62](../foundation.zh-CN.md) · C107–109

`direct_ok` ↔ `unknown`, `degraded`, `recovering`, `expired`, `disabled` + `safe_enough`, `safe_short` · 5 / 8

使安全退出不足，验证强裁守卫。另使安全退出足够，验证可继续。快照异常不等于每组不可读，逐组实证。直读缺失的组始终保留，直读不可停用时举约束。安全足则继续，不足只停放依赖请求。

### b06 · T03-03 · `prepare` · [62](../foundation.zh-CN.md) · C107–109

`off` ↔ `not_explicit`, `enabled_unknown`, `enabled_degraded`, `enabled_recovering`, `enabled_stale`, `enabled_ok` × (`world`, `view`, `maintenance`, `index`) · 24 / 28

逐一只动一个可选能力，另三个明确停用。WP06 实际基线只走明确停用。启用状态用健康判定入口，缺入口留测。恢复分别去掉探测、实证、非空积压首批进展，均不足。真实挂起与恢复交 WP12a 及后续联验。

### b07 · T03-04 · `evict` · [63](../foundation.zh-CN.md) · C107–120

`current` ↔ `health_gen`, `residency`, `debt_rev`, `withdrawal`, `revoked` + `degrade_safe`, `degrade_short` · 5 / 8

混合试算后提交前逐变，旧清单、计数、载荷均不得发布。降级时去掉强裁，分别使安全足够和不足。重算后对发送版和新检查点。

### b08 · T03-05 · `prepare` · [64](../foundation.zh-CN.md) · C33,63–65,140,156–160

`full_original` ↔ `half`, `summary`, `snippet`, `id_only`, `paraphrase`, `safe_again` · 6 / 7

请求 100 强裁、101 冷开无新裁剪、102 追问。固定来源 0..100 字节，半页只缺 [50,100)，全页不缺，再安全退出又缺。各步 Pending 真且有清单。替代材料只核原文判定，不启用语义服务。

### b09 · T03-05 · `log_read` · [64](../foundation.zh-CN.md) · C41,156–164

`verified` ↔ `no_current`, `missing_page`, `later_fix`, `stale_right`, `independent` · 5 / 6

沿现行记录、log_list、log_read、下一实发、答复引用逐段举证。缺必要依据只报告可披露缺口。补页并复核更正后才用。模型判断与宿主硬守卫分报。

### b10 · T03-06 · `log_withdraw` · [65](../foundation.zh-CN.md) · C63–65,140–144

`both_pending` ↔ `one_left`, `none_left`, `indirect`, `resubmit` · 4 / 5

先强裁两个来源并读回，再依次撤回。禁止复用旧载荷，最后一个撤回后标志转假，不追读、不计摘要或恢复。依赖失效随源处理。重启核允许披露的不可用项，相同字节重提交不能复活旧身份。

### b11 · T03-07 · `prepare` · [66](../foundation.zh-CN.md) · C107–109,140,148

`off` ↔ `acknowledged`, `skipped`, `answered`, `restarted` + `safe_short`, `safe_enough` · 4 / 7

停语义和索引，强裁后重启、读回、确认提示再连续对话。核 Pending 保留、可继续、无空转和无假进度。安全不足时仍需健康直读等全套条件。对照 b05–06 的健康故障，后续能力启用时另验实际挂起。

### b12 · T03-08 · `checkpoint` · [67](../foundation.zh-CN.md) · C118–120,148

`forced` ↔ `safe`, `trial`, `rollback`, `replay`, `call_retry` + `many`, `mixed`, `capacity` · 5 / 9

只认本笔新强裁，按 checkpoint_id 核原启动同笔 +1。多组、混合、Capacity 均只加一，Capacity 无许可。试算或回滚无新退出，重放仅原结果，退出、Pending、计数原子。软重置到位另核零增量。

### b13 · T03-09 · `checkpoint` · [68](../foundation.zh-CN.md) · C148–150

`equal` ↔ `below`, `above`, `disconnected`, `unauthorized` × (`ten`, `twenty`) · 8 / 10

同一启动内逐个提交至 9/10/11 及 19/20/21。跨阈值另断开获权界面，重连取当前级和总数，原键不重复。提醒与建议停机各一次，不改健康、不停机、不阻新工作。WP08 补 Execution 和 Main 并发。

### b14 · T03-10 · `settings_activate` · [69](../foundation.zh-CN.md) · C148–150,S41

`ordered` ↔ `zero`, `negative`, `equal`, `reversed`, `second_zero`, `second_negative` + `running`, `reboot`, `old_receipt` · 6 / 10

试 2/4，运行仍按原 10/20。重启换 boot_id，计数零、无等级，依次过 1–5。旧计数、原回执仍可查且不重计，旧待整理范围保留。第二值非正必与顺序失效联动。

### b15 · T03-11 · `begin_send` · [70](../foundation.zh-CN.md) · C118–122,142

`valid` ↔ `revoked`, `missing`, `damaged`, `correction`, `withdrawn`, `no_read`, `debt_rev` × (`after_plan`, `before_send`) · 14 / 16

分别在提交前与已提交未发时注入。前者丢旧计划，后者关闭失效未发槽，已提交退出不回滚。临时失权时标记、计数和清单均不能泄露。缺件和损坏保留待整理。复权、修复实读或复核目标后重组。

### b16 · T03-12 · `log_list` · [71](../foundation.zh-CN.md) · C63–65,128,144

`overlap` ↔ `different_id`, `new_revision`, `different_basis`, `gap`, `revoked`, `lost_root` + `adjacent`, `empty`, `stale_cursor` · 6 / 10

同源同版两次退出 [0,60)、[40,100)，装回 [30,70)，应只缺 [0,30)、[70,100)。重叠不重复计缺页，每次强裁依据独立。按旧根与现权分页对照全集，核只存根和差异、无全扫。缺页、待整理、可披露不可用项皆空才 null。摘要段交 WP12a。

### b17 · T03-14 · `turn_replan` · [73](../foundation.zh-CN.md) · C13–17,73–77,M33–35

`bca` ↔ `incomplete`, `wrong_group`, `c_evicted`, `closed_replay` + `before_merge`, `after_merge` · 4 / 7

A 持原未闭合组停放，B、C 各闭合，不带 A 片段。A 按原配对补齐，前后分别断电。D 反解 B、C、A 各一次，按原 input_seq、来源、时间和闭合事件排序核对。C 若退出不复活。活动链不重复进入前缀。

### b18 · T03-15 · `checkpoint` · [74](../foundation.zh-CN.md) · C13–17,118–120

`current` ↔ `correction`, `exit`, `switch`, `unpaired`, `revoked`, `wrong_owner` + `correct_then_exit`, `exit_then_correct`, `multi_group` · 6 / 10

A 试装后分别让 B 更正、C 退出先赢，及二者按两序提交。重算差量，禁止旧表覆盖。多组按同笔序，旧更正不倒退，Saved 和工具不重做。切代只核已接入守卫，WP12b 跑真实软重置，任务窗口随所有者复验。

### b19 · T11-01 · `conscious_update` · [33](../memory.zh-CN.md) · W9–16,21–23,39,M51,65

`accepted` ↔ `discussion`, `register`, `progress`, `no_terms`, `no_scope`, `no_criteria`, `draft`, `wrong_kind` + `promote`, `storage_fault`, `duplicate_event` · 8 / 12

对照为明确约定、范围和可验两条件。Master 明示登记由 Core 自动跟踪，按来源事件与事项去重，已有线索原位提升。登记不授予执行权，正式接受经 create 另建关联承诺。存储失败原输入保留，不声称成功。

### b20 · T11-01 · `finish` · [33](../memory.zh-CN.md) · W39–49,M29,65

`valid` ↔ `missing`, `wrong_item`, `stale`, `revoked`, `repeat` + `cut_after_accept`, `view_absent` · 5 / 8

Work.accept 后答复前断电。先查接受回执，后续汇报无需重新接受、重批。无派生视图冷开仍可直查两项剩余义务。承诺确认缺有效引用时不得提交，视图省略不结清。

### b21 · T11-01 · `conscious_update` · [33](../memory.zh-CN.md) · W21–23,39–43

`valid` ↔ `ineligible_source`, `altered`, `stale`, `missing_basis`, `revoked`, `same_key`, `same_key_changed_body` + `missing_target`, `missing_revision`, `race` · 7 / 11

以 progress 复验非创建要求，两个竞争者用同修订，互换胜者。只一笔新修订、来源边、item.changed、回执和返回。缺字段不进入业务写。冲突按当前修订补查，禁止换键逃避拒绝。

### b22 · T11-03 · `conscious_resolve` · [35](../memory.zh-CN.md) · W40–43

`release` ↔ `no_authority`, `implied`, `wrong_principal`, `stale`, `terminal` + `repeat` · 5 / 7

同一 Open 上逐变。仅 Master 明示解除进 Cancelled，保留原记录，原命令重放不再迁移。取消不解隔离、不停任务，真实任务及未知外效交后验。

### b23 · T11-03 · `conscious_update` · [35](../memory.zh-CN.md) · W9,40–43

`newer` ↔ `equal`, `older`, `foreign`, `progress`, `wrong_terminal` × (`cancelled`, `fulfilled`) · 10 / 12

分别基于取消和已履约项，用晚于、同于、早于终态的指示。合法重开保留旧结论，推进修订，恢复原保护。独立新事项仍可登记。

### b24 · T11-03 · `conscious_resolve` · [35](../memory.zh-CN.md) · W16,40–43

`complete` ↔ `missing_part`, `draft_only`, `newer_pending`, `unsettled`, `wrong_channel`, `changed_terms` + `repeat`, `old_view` · 6 / 9

约定“整理清单且汇报”，先提交清单，后发布约定答复，逐项核证。只有全满足才能结清一次，旧视图不复活。外部渠道与效果未知只核可达的证据判定，后验补真实对象。

### b25 · T11-10 · `conscious_update` · [42](../memory.zh-CN.md) · W45,53,M65

`manual` ↔ `text_only`, `proposal`, `revoked`, `missing`, `cancelled`, `later_change` + `accept_later`, `strict_pending` · 6 / 9

留原文中的自由承诺及实际发现时刻。Master 提补录，Work 复核后文后只补可证事实，登记时间用实际提交时刻。不补执行授权。正式首次接受仍走工具与适用审批。WP12b 加 Alignment 发现。

### b26 · T14-01 · `master_notify` · [67](../operations.zh-CN.md) · N5–7,16,27–30,M58

`bound` ↔ `draft`, `unaccepted`, `wrong_role`, `bad_rev`, `no_ref`, `revoked`, `no_notice_grant` + `other_purpose`, `lost_receipt`, `changed_key` · 7 / 11

以已授权提醒为基线。unaccepted 与 no_notice_grant 另固定含承诺确认的正文，分别移除接受回执与通知权。承诺接受不能授予发布权。提交后丢回执，原键查通知、原件、事件和回执同笔，换键同目的仍一份。独立授权目的另发，不隐式外推。

### b27 · T14-02 · `acknowledge` · [68](../operations.zh-CN.md) · N17–23

`presented` ↔ `sync`, `unauthorized`, `repeat`, `other_client` + `withdrawn_page` · 4 / 6

同客户端重报仅首时刻，两个获权身份各一条 Presented，Read 为零。每页重验，来源撤回后旧游标不取正文。WP06 只验已接命令和文本界面，WP07 补真实多客户端，WP10 补定时来源。

### b28 · T14-02 · `acknowledge` · [68](../operations.zh-CN.md) · N17–23

`master_read` ↔ `not_master`, `no_explicit`, `repeat`, `other_first` + `restart`, `present_after_read` · 4 / 7

允许另一端先读，本端不得补造展示。重开再读时间不变。只按获权证据区分发布、同步、展示、已读。

### b29 · A1-06 · `input_review` · [24](../dispatch.zh-CN.md) · M85,102–111,F59

`master_scope` ↔ `ambiguous`, `no_authority`, `stale`, `missing`, `wrong_seq` + `scope_swap`, `restart` · 5 / 8

给两个待发布本地目的共同的“先别发”。NeedsDecision 阻断两者。Master 明确只停一个，仅放行有依据排除者，另一个仍停。重启按各范围查。外部发件目标留 WP08。

### b30 · A1-08 · `input_review` · [26](../dispatch.zh-CN.md) · M102–111,F59

`applied` ↔ `after_clear`, `after_invalidate`, `old_revision` + `committed`, `restart` · 3 / 6

更正本地未发提醒。事务内待核清除和冻结旧依据之间及两者完成未提交处断开。若顺序相反按实际次序注入。旧依据可用且待核已清永不可见。重开查原键，未提交仍受待核约束。

### b31 · A1-16 · `approval_decide` · [34](../dispatch.zh-CN.md) · A21–23,M41

`pending` ↔ `impersonate`, `stale`, `digest`, `expired`, `revoke`, `denied` + `redecide` · 6 / 8

strict 本地写，核展示主体、目标、范围、参数、效果、风险、版本与期限。逐改展示绑定。对照为 Pending 下 Master 匹配决定。Pending 或 Granted 撤销、过期、绑定失效进入 Invalidated。终态不能再批。

### b32 · A1-16 · `commit_local` · [34](../dispatch.zh-CN.md) · A21–23,30,M41

`granted` ↔ `pending`, `denied`, `expired`, `revoked`, `target`, `body`, `used`, `stale` + `race`, `default` · 8 / 11

两个相同批准的竞争提交按两序尝试，消费只在匹配写入同笔一次。旧批准不得转给新动作。default 有现权不消费，失权拒绝。失败后仅用合法新决定和合格新工作测试恢复。

### b33 · A1-23 · `assess` · [41](../dispatch.zh-CN.md) · M85–107,F60

`casual` ↔ `mixed`, `prior_question`, `unresolved`, `stop` + `exact_query`, `non_template`, `future_target` × (`saved_answer`, `read_group`) · 8 / 16

无任务 ID。分别用“现在为什么停住了？”整句匹配、普通闲聊及非模板查询。后两者附完整提案。核 Saved 后工具或发布前完成，依据覆盖同范围后建目标。无专用分类调用、额外工具或续额，重放不重复。

### b34 · A1-24 · `assess` · [42](../dispatch.zh-CN.md) · M87–107,F60

`complete` ↔ `no_proposal`, `no_unit`, `no_original`, `no_basis`, `duplicate`, `wrong_turn`, `wrong_target`, `stale`, `misread_stop`, `partial`, `no_right` + `repair`, `manual` · 11 / 14

要求语义判断的合法对照。逐项保留首错与未覆盖范围。用“今天先别发”误报闲聊核独立信号。只允许剩余额度内沿原步骤修复或 Master 按范围裁定，真实成功项不得重跑。

### b35 · A1-25 · `input_review` · [43](../dispatch.zh-CN.md) · M85,105–111,F59

`proven_disjoint` ↔ `unresolved`, `unknown_scope`, `no_evidence` + `manual_decision`, `resume_original` × (`parked`, `spent`, `offline`, `reopen`) · 12 / 24

不能解析的自由文本受理后，核已证无关范围仍能推进，含混范围覆盖后建目标。Provider 离线、无额度或无空槽时也能由 Master 按原序号核结。恢复从原步骤补查，旧缺口未清不得前移连续位置。

### b36 · A1-27 · `assess` · [45](../dispatch.zh-CN.md) · M107–111,F59–60

`current` ↔ `revoked`, `withdrawn`, `revision`, `manual_first`, `auto_first` + `retry`, `scope_partial` · 5 / 8

同范围、同修订让自动核结或人工裁定先赢。后者先重读原件、范围、版本和业务回执，不得覆盖新决定。部分核结不消掉其他范围，重启再查。

### b37 · A1-28 · `assess` · [46](../dispatch.zh-CN.md) · M99–111,W15,N27–30

`valid` ↔ `incomplete`, `unclear`, `related` + `later_target` × (`register`, `notice`, `query`, `additional`) · 12 / 20

各给一独立请求，按完整原件证明其余范围无关。查询不写业务进度。变更只与合法写入或有效回执复用同笔核 Applied。核结本身零批准消耗。明确追加不得注销旧证据。

### b38 · A1-28 · `commit_local` · [46](../dispatch.zh-CN.md) · M101–107,A30

`committed` ↔ `pending`, `failed`, `draft`, `stale` + `reuse` · 4 / 6

在需批准的本地通知和工具写入各试。待批、失败或无有效回执都不能冒记 Applied。原键复查已提交者只复用。独立已排除项保持可行。

### b39 · A1-29 · `begin_read` · [47](../dispatch.zh-CN.md) · A21,M41,48–50,R58

`pure` ↔ `revoked`, `withdrawn`, `mixed`, `uncertain`, `missing` + `later_revoke`, `restore` × (`default_first`, `default_next`, `strict_first`, `strict_next`) · 20 / 32

逐次试 log_list、log_read、conscious_query。现权纯读不申请不消费批准，续页和交付前复核。恢复后依现权重查。可能写入或性质不明不得按纯读放行。设备探测和外部路径到位再验。

### b40 · A1-30 · `conscious_update` · [48](../dispatch.zh-CN.md) · W39,53–55,M29,A23

`granted` ↔ `pending`, `refused`, `revoked`, `expired`, `mismatch` + `already_accepted`, `restart`, `fresh_request` · 5 / 9

strict 工具组先完成一读，中间首次承诺，后有未执行项。待批停放。确定失败则同笔封禁草稿、一次未接受说明、Closed 和 Handled，前项保留、当前拒绝、后续按序未执行。重开不再调用模型。旧承诺不撤销，独立查询另轮继续，未清更正仍在。

### b41 · A1-31 · `assess` · [49](../dispatch.zh-CN.md) · M89–105,C35

`complete` ↔ `omit_stop`, `half`, `duplicate`, `split_rev`, `sent_only`, `wrong_span`, `emoji_byte`, `synth_id`, `wrong_source` + `repeat_text`, `shared_unit`, `joined_units` · 9 / 13

用“你好🙂 你好🙂 请整理清单。如未发，取消旧发送。”按真实规则生成单元，重复句按位置分开。跨段组合条件与否定，Core 分配 ID，模型只选择。新登记不得清旧更正。WP06 只验覆盖与冻结本地旧请求，建单、外发和已派发核查待 WP08。

### b42 · A1-32 · `assess` · [50](../dispatch.zh-CN.md) · M85,103–111,A65,84

`disjoint` ↔ `low_risk`, `prior_grant`, `no_keyword`, `timeout`, `closed`, `typed` + `offline_review`, `future_target` · 6 / 9

长工具组中受理含混输入，检查 input_seq、待核及上界同笔。相交写入立即受阻，下一安全让槽点处理。诊断有权可见原序号、范围和人工入口，无权不见。明确不相交者继续，可信命令走原协议。

### b43 · A1-33 · `log_read` · [51](../dispatch.zh-CN.md) · M109,A84,R58

`allowed` ↔ `revoked`, `withdrawn`, `missing`, `extra_effect` + `next_page`, `timeout`, `manual_clear` × (`default`, `strict`) · 8 / 16

全域待核下只测试有权原件读取。页间、交付前另撤权。免逐次审批但不得借机加效果。读、核查或超时不清待核。补证、核结、重验后另查本地业务可行。原外效核查、止损及实际派发交 WP08–09。

### b44 · A2-28 · `master_notify` · [84](../dispatch.zh-CN.md) · N27–30,M115–119

`first` ↔ `new_key`, `new_turn`, `offset`, `alias`, `changed_body` + `left_wins`, `right_wins`, `restart`, `after_read` × (`default`, `strict`) · 10 / 20

无 Task。单来源、单目的、首次机会，用两个并发请求交换胜者。按清单三元组核唯一通知。相同正文复用原回执，异文 Conflict，严格只首次消费一次，默认零次，展示和已读不变。

### b45 · A2-29 · `master_notify` · [85](../dispatch.zh-CN.md) · N27–30,M115–119

`named` ↔ `source_only`, `forged`, `outbound`, `other_scope`, `unproven` + `both_orders`, `missing_then_supplied` × (`first_condition`, `second_condition`) · 10 / 16

一个来源两个独立获权提醒条件，逐项指定，各仅一份。只给来源暂停。补登记条件引用仅处理未发项。分项必须由 Work 条件或 Master 裁定支持，模型不能自创机会。

### b46 · A2-30 · `master_notify` · [86](../dispatch.zh-CN.md) · N27–30,M115–119

`additional` ↔ `first_ref`, `mixed`, `withdrawn`, `model_only`, `source_only`, `ambiguous`, `substring` + `structured`, `repeat_extra`, `restate` · 7 / 11

先发布一次。完整“再发一次”且可信关联唯一或 Master 结构化裁定才追加。原依据仍指首次。按追加输入和分项只增一次，重述无新增。撤回后限状态披露。

### b47 · A2-31 · `master_notify` · [87](../dispatch.zh-CN.md) · N16,27–30,M115–119,A21–23

`current` ↔ `expired`, `revoked`, `changed_manifest`, `withdrawn`, `altered_body`, `no_right` + `restore`, `lost_receipt` · 6 / 9

strict 初发分别在提交前变更。无新发布也无批准消费，补合法现权与有效决定后再验。提交后回执前断电，按命令和授权分项分别核同一通知，不重发。查已提交或未明时不得重新执行工具。

### b48 · T03-03 · `evict` · [62](../foundation.zh-CN.md) · C107–109

`recovered` ↔ `probe_fail`, `validation_fail`, `stalled`, `lost_source`, `permission` + `no_backlog`, `partial_progress`, `all_caught_up` · 5 / 9

固定原读回损坏且有积压，逐项去掉探测、实读、权限和首批推进。空积压不要求虚构进展，有积压只需一批实证。WP06 对当前直读复验修复、权限和实读。积压能力缺席留后验。

### b49 · T03-03 · `prepare` · [62](../foundation.zh-CN.md) · C107

`healthy` ↔ `hard`, `corrupt`, `exhausted`, `stalled` + `recoverable`, `progressing_lag` · 4 / 7

固定仍需强裁和有效健康依据。在可达的健康入口逐一注入硬错、损坏、耗尽和超过期限无进展。一次可纠正失败和持续推进的落后不应单独降级。未启用索引后验。

### b50 · T03-12 · `prepare` · [71](../foundation.zh-CN.md) · C63–65,140–144

`empty` ↔ `gap_only`, `debt_only`, `unavailable_only` + `hidden_only`, `all_three` · 3 / 6

安全移出、强裁后完整装回、最后来源撤回且可披露分别造三个单项。不可见项不能暗示存在。三项皆有时逐项核范围，再移除直至空。

### b51 · T03-15 · `checkpoint` · [74](../foundation.zh-CN.md) · C13–17,F19–20

`current` ↔ `rev`, `generation`, `pair`, `source`, `rights`, `duplicate`, `after_exit` + `call_expired`, `same_tool_id` · 7 / 10

闭合时按所有者和 GroupId 取唯一回执。A 首工具已提交、次项待批，B 同名 ID 不得串组。过期未发走 call.renew。逐项复验后仅按当前窗口增量合入。组已退出也禁止再插。

### b52 · T11-01 · `conscious_query` · [33](../memory.zh-CN.md) · W21,47,M50

`current` ↔ `revoked`, `withdrawn`, `old_cursor` + `no_due`, `tie`, `count19`, `count20`, `count21` · 3 / 9

按状态、期限和 ID 读，固定页长 20。空期限置后，等期限按 ID，逐页核有权全集、可见总数、未展示数、游标及剩余条件。失权不泄露隐藏项。只读不得刷新活跃或推进工作。

### b53 · A1-27 · `input_review` · [45](../dispatch.zh-CN.md) · F14–16,59–60,M107–111

`all_clear` ↔ `earlier_gap`, `later_unresolved`, `partial`, `replay` + `overlap`, `restart` · 4 / 7

同域连续三条受理，先判第一和第三。第二缺判断、未决或只解除其中一范围分别测。连续水位不得越过该范围的第二条，重开仍拦截。补证后逐范围恢复。

### b54 · A2-28 · `commit_local` · [84](../dispatch.zh-CN.md) · A21–23,N30

`default_allowed` ↔ `no_right`, `strict_pending` + `strict_granted`, `strict_right_lost` · 3 / 5

按 WP03 首试 P ∧ (D ∨ A) 只看一个明确新机会。两对从 110 翻至 010、100，第三对从 101 翻至 100。101 同笔消费，批准后失权不消费。缺现权先拒，短路不补值。

### b55 · A2-29 · `master_notify` · [85](../dispatch.zh-CN.md) · M115–119,F17–18,N27–30

`initial` ↔ `partial`, `no_intent`, `target`, `prior_closed`, `correction`, `text_similarity` + `fresh_condition`, `master_split` · 6 / 9

对规范本地目的按完整原件、所指历史分项和目标查域内清单，含已结项。首次同笔解析、绑定和提交，已有关联先判重述或更正。新机会须独立条件或裁定，清单保留前版。

### b56 · T03-08 · `checkpoint` · [67](../foundation.zh-CN.md) · C118–120,148

`same` ↔ `changed`, `fresh_equivalent`, `revoked` × 3 cuts · 9 / 12

同一待提交强裁。重点查旧 boot_id 计数与当前启动零增量。

### b57 · T03-14 · `turn_replan` · [73](../foundation.zh-CN.md) · C15–17,F61

`same` ↔ `changed`, `fresh_equivalent`, `revoked` × 3 cuts · 9 / 12

固定原认领和兼容窗口。重放只核一个合格后继，已闭合组不再追加。

### b58 · T11-01 · `conscious_update` · [33](../memory.zh-CN.md) · W23,39,A23

`same` ↔ `changed`, `fresh_equivalent`, `revoked` × 3 cuts · 9 / 12

首次承诺与 strict 消费。以接受依据和分项核一次提交。断点后不能靠换键重建。

### b59 · A1-08 · `input_review` · [26](../dispatch.zh-CN.md) · F59,M111

`same` ↔ `changed`, `fresh_equivalent`, `revoked` × 3 cuts · 9 / 12

按输入、范围及修订核裁定和冻结同笔。旧裁定不得覆盖后到指示。

### b60 · A2-31 · `master_notify` · [87](../dispatch.zh-CN.md) · N16,30,A23

`same` ↔ `changed`, `fresh_equivalent`, `revoked` × 3 cuts · 9 / 12

按原命令和业务三元组交叉核唯一通知、事件、批准消费。核已读时间不变。
