# WP11-A · 实体、事实与可重建索引

[English](WP11-A.en.md) · [WP11](WP11.zh-CN.md) · [CSV](WP11-A.csv) · [Pairs](WP11-A-pairs.csv) · [Routes](../routes.md) · [FX](../fixture.zh-CN.md) · [B01 / B02](../black-box.zh-CN.md)

**NOT_TESTED** · 族 / 组 / 局部目标 / 配对行 / 输入模板 · 11 / 21 / 108 / 161 / 236 · 234 c + 2 l · 15 isolate, 33 state, 60 target

行号固定在 #13 合并版 053c49e，链接进入现行文件，按 ID 定位。 [C](../../modules/context.zh-CN.md) · [E](../../modules/executor.zh-CN.md) · [H](../../contracts/diagnostics.zh-CN.md) · [I](../../modules/index.zh-CN.md) · [W](../../modules/world.zh-CN.md)

先交 a01，按两个时间独立读回一项更正，索引关闭仍能核实。再交 a07–13 关系及授权，a16–21 索引离线重建与回源。实际设备联验须 WP09 具备对应环境，真实项只验获权只读探测与所选后端启动，不试发。部署侧未满足的验证转 WP15。

## 测试执行者用法

- 独立测试执行者从有权隔离域、实际生产入口、真实存储和原件出发，先冻结版本、角色、时钟、来源、限额、依赖、输入与预期。每组取对应套表原行的初态、保护与恢复，组名定位局部入口或检查点，不增加 API。控制只在边界提供时序、协议响应与故障，禁止直写业务表。每次从独立副本开始，固定其余前提。
- 每组数字依次是局部目标、配对行、输入数。↔ 前的对照与右侧各项逐一单改，+ 为另跑的值。axis 用下划线作变体前缀，交叉 cut 与 profile，缺省 none 与 normal。c 为受控，l 为单列的真实路径，变体前缀 live_。先受控再按授权跑真实项，实服不注错。取 CSV 前九列小写，连字符改下划线，用下划线连接测试名。多态输入、争用顺序和补测切点另加子编号。
- 按 pair_id 去重。两端的真、假结论只判所指局部谓词。target 拟独立翻转，isolate 在最近合法守卫隔离联动项，state 核状态边，evidence 核证据链。合取固定其他为真，析取固定其他为假，混合式逐层核查。实际实现逐句补文件、函数、条件、求值顺序、guard、match 各臂、超时、错误、取消和恢复。按源码位置去重。不二次求值。短路、未知、未触发与假分开。前置拒绝另补可达对照，列有据受限和缺测，模板数不是覆盖率。
- 每个持久命令按本页重放组的三断点与四重放展开。未明先查原键，确认未提交且无未决效果才可按现权重入。已提交同文复用，异文冲突，失权不泄露。换键只作隔离竞争，按业务身份判定，禁用来补发。内部迁移查实际所有者键，不适用说明原因。断点未到不记通过。进程退出与断电分证。记录事件、事务、原件、实发、权限、实际结果、用户所见、无关工作进展和首错。恢复后以合法新工作或原键回执实证。普通日志仅获准脱敏项，fixture 按权限与依赖逐页复验 FX-07–09、16、21。私有原题不脱敏，题目及证据留私域。B01 全面验收、目标范围证据、B02 适用条件、冻结版本与当轮授权齐备前不做记忆量化。

### a01 · T11-06 · `world_search` · [memory 38](../memory.zh-CN.md) · W50–52,76

4 / 4 / 8 · `at90 ↔ before90 before40 revoked withdrawn + at40 at60 after90`

一月起地址 A 于事件 40 登记。90 追溯纠正为 B。问二月，取 39、40、60、89、90、91，按已提交决定重建后再问。撤回 B 绝不回选 A，补新依据再决定。

### a02 · T11-06 · `world_search` · [memory 38](../memory.zh-CN.md) · W50–52,72

3 / 3 / 9 · `at_start ↔ before_start at_end after_end + after_start before_end unbounded clock_jump appended`

另以三月实际迁移区分追溯纠错。A 在三月交界前一拍有效，交界归 B。无结束另试。翻页期间改变时钟和追加事实，不漂移已固定的两个上界。

### a03 · T11-07 · `admission` · [memory 39](../memory.zh-CN.md) · W60–68

10 / 20 / 22 · `ordinary ↔ policy_missing policy_off no_master_quote bad_quote wrong_scope stale overlapping_exclusive inference report_only route` · axis `default strict`

固定新普通事实、准确作用域和可用原文。strict 工具批准仅准提交。区分有效但依据不足的提案、伪引文及版本冲突。无效项不生成当前事实，补证后重验。

### a04 · T11-07 · `world_decide` · [memory 39](../memory.zh-CN.md) · W60–68

5 / 5 / 8 · `accept ↔ denied stale revoked withdrawn terminal + accept_first deny_first`

取 Pending。批准与拒绝对同一修订按两序竞争。核提案事件、决定者、来源、当前行、回执及实际可见状态。冲突重审，终态另建关联提案。

### a05 · T11-07 · `compensate` · [memory 39](../memory.zh-CN.md) · W62–68

5 / 5 / 8 · `automatic ↔ other_session no_new_text manual dependent partial + master_valid master_conflict`

由 Main 对本会话自动批次追加补偿，逐项去掉前提。另测 Master 补偿可逆完整批次。核原文及所有后继，不删除旧版本。

### a06 · T11-06 · `world_decide` · [memory 38](../memory.zh-CN.md) · W62–68

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

更正与撤销分跑。重开核批内无半份事件，按原序离线重建，禁模型重裁。

### a07 · T11-08 · `entity` · [memory 40](../memory.zh-CN.md) · W9,33,74

5 / 5 / 9 · `rename ↔ same_name disabled reenable_old rebind_no_prior rebind_no_basis + reactivated historical old_task`

登记同名两人并绑定不同账户。逐跳锁定快照重验权限。停用需 Master，重启用须新决定并复核关系。旧任务不得移挂。

### a08 · T09-01 · `route` · [operations 35](../operations.zh-CN.md) · W66 E9

5 / 5 / 8 · `registered ↔ strong_control explicit no_registration category_mismatch world_down + strong_plus_external stale_registration`

固定精确登记，分别加明示指定、缺登记和强控制。强控制与指定外部冲突时澄清。未验证的登记不能借历史，恢复后重读现版，批准档不变。

### a09 · T09-08 · `world_search` · [operations 42](../operations.zh-CN.md) · W9,82–85

5 / 5 / 6 · `unique ↔ alias_collision more_pages no_link expired hidden_hop`

同一外号沿人物到账户，另一候选放次页。排名和窗口标题不作证明。复权后重查全部跳和授权机会，不以命中直接派发。

### a10 · T09-08 · `task_query` · [operations 42](../operations.zh-CN.md) · E78–83 W82–85

11 / 22 / 25 · `verified ↔ unregistered wrong_device no_computer_use no_desktop no_app sender_changed ambiguous no_receipt timeout unsafe no_scope` · axis `default strict` · live `authorized_probe`

先查设备触手，再查同设备另一实例。纯读逐页登记、事务外限时查询、返回前再核。断网仅显示仍有效部分。两档零消费、无试发或切账号。路由仍需决定与实际授权。

### a11 · T09-09 · `revalidate` · [operations 43](../operations.zh-CN.md) · E80–83 W17–19,85

8 / 8 / 9 · `current ↔ reconnect switched expired core_restart challenge stale_approval wrong_target old_text`

分开核验派发、发送、送达、已读与汇报。验证码由 Master 在受信设备处理，处理后重验全链。敏感测试标记不入模型、任务或日志。

### a12 · A1-19 · `dispatch` · [dispatch 36](../dispatch.zh-CN.md) · W33,82–85 E80–81

4 / 8 / 12 · `current ↔ recipient_changed sender_changed session_changed revoked + after_dispatch` · cut `after_selection before_dispatch`

更换收件与发件关系分别在选路后、实际派发前生效。重探并核原授权，必要时另请决定。派发后发生变化只核原操作。

### a13 · A2-25 · `items` · [dispatch 80](../dispatch.zh-CN.md) · W82–85

5 / 5 / 6 · `one_to_one ↔ missing_item wrong_account many_matches split shared_condition`

同源双收件人各有独立条件。去掉一项匹配，歧义未清不得部分入队。Master 指明分项后重验两项，各核自己的机会与凭据。

### a14 · T09-15 · `credentials` · [operations 49](../operations.zh-CN.md) · W15–19

4 / 8 / 11 · `usable ↔ missing unresolved locked invalid` · axis `cold_start restored` · live `selected_backend`

逐个受限引用核无交互启动与还原。依赖调用和发送暂停，获权本地历史与诊断仍可用，只显示可披露原因。后端未选留未测。

### a15 · T11-08 · `credentials` · [memory 40](../memory.zh-CN.md) · W17–19,33

4 / 16 / 20 · `revalidated ↔ revoked wrong_login wrong_target unknown_attempt` · axis `missing unresolved locked invalid`

与 T09-15 每个故障交叉。解锁不触发补发，丢回执保留未知。逐次核恢复后的当前关系和实际能力，部署时 WP15 重做。

### a16 · T13-02 · `health` · [memory 60](../memory.zh-CN.md) · I40 H5–9 C107–109

4 / 4 / 8 · `advancing ↔ stalled hard_error expired exhausted + before_limit equal_limit correctable`

留积压，分别试无进展期限前、等、后，按超过期限才降级。失败代禁强裁。记录首错和去重次数，仍能按 ID 读 Log 与 World。

### a17 · T13-02 · `recover` · [memory 60](../memory.zh-CN.md) · H7–9 I40

3 / 3 / 6 · `probe_read_batch ↔ probe_failed read_failed batch_stuck + empty_backlog relapse`

恢复探测后先见 Recovering。积压存在须有一批实进，无积压免批次条件。复发重新降级。

### a18 · T13-03 · `advance` · [memory 61](../memory.zh-CN.md) · I30–36

4 / 4 / 9 · `contiguous ↔ missing corrupt rollback backwards + excluded replay correction withdrawal`

按事务成批，缺中段但后段已扫描时水位停在缺口前。修复后按批键补齐，核更正移除旧命中及撤回删除标志。

### a19 · T13-03 · `swap` · [memory 61](../memory.zh-CN.md) · I34–38

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · cut `before_commit after_commit_before_receipt after_receipt`

在用代和待建代分开。按实际批键或修订查原指针，切换只一次，退役代不可写。

### a20 · T13-03 · `swap` · [memory 61](../memory.zh-CN.md) · I34–38

6 / 6 / 12 · `checked ↔ bad_member bad_version unexplained_gap bad_sample stale_active lower_bound + reader backup both neither concurrent`

冻结上界，分别令旧读者或备份持有旧代，切换后保持旧代直至都释放。换代竞争败者重读。

### a21 · T13-03 · `log_recall` · [memory 61](../memory.zh-CN.md) · I24–26 W72–76

7 / 7 / 16 · `fresh ↔ no_generation revoked lost_snapshot visibility_changed stale withdrawn corrupt + ties empty_middle capped no_hits changed_query changed_config changed_scope changed_upper`

构造同分与空中页，核稳定次序和前进游标。旧代不得拼新代。逐一改查询摘要、配置、范围、上界，拒绝错绑。无命中、超限、不可用分别回到 log_list、log_read，确认真实原文及答案采用。
