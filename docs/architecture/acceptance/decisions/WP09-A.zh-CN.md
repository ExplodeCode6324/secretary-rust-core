# WP09-A · 外部委托与原会话恢复

[English](WP09-A.en.md) · [WP09](WP09.zh-CN.md) · [CSV](WP09-A.csv) · [Pairs](WP09-A-pairs.csv) · [Routes](../routes.md) · [Series](Series.zh-CN.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 · 36 / 63 / 326 / 674 / 808 · 13 evidence · 6 isolate · 95 state · 212 target

先跑 a01 和外部 start 的成组提交。选一个明确允许的实例、固定目录、两个独立测试目标和一个可核关联。任一目标待核就不交付。提交时同笔取得全部占用与预占，逐目标追踪 Action 进入 InFlight，仅 start 有一份许可。按原会话观察。恢复不向外补发。以 WP08 内置路径为对照，不能把内置逐步控制假定为外部能力。真实类别登记和实体解析到 WP11，周期到 WP10。设备、平台审批、消息、编辑和取消能力按实际接入独立验证，明确拒绝仅证明拒绝路径。

示例以 a27 的两个目标为起点。分别从两者均可放行，改单侧为待核，再令两者均待核。拆到每目标的要求修订、现权、机会、前像、持有者、冲突和追踪提交。逐项观察先后顺序与未求值项。对有效续办还要逐项核原预占、身份、仍在途及不会重复，分开验证两个阻断顺序。平台回执与实际采纳分判，某项证据缺失不可转为全组成功。

## 复现和判断

1. 独立测试作者先锁期望。用正式命令建立等价隔离副本，固定授权、修订、时钟、输入顺序、能力、实例、窗口和初始占用。c 仅控制对端、时序及故障，使用真实所有者、存储、程序入口和目标见证。禁止直写业务表。此表为 normal，真机和隔离 fixture 另见 E。普通日志只留获准摘要，原件和敏感证据按权限私存。
2. 组内数字依次为本地目标、配对行、输入。↔ 左侧逐一对照右侧，每个前缀加下划线接变体，再与每个切面交叉。CSV 前九列小写、横线转下划线并用下划线连接即测试名。入口是测试定位。配对表 control_predicate 以基准相对变化项命名，if_true 和 if_false 为各侧局部判据。按本单 pair_id 去重。场景变化或需补前置状态时加子键。
3. 按 [WP04 条件规则](WP04-conditions.zh-CN.md) 把目标对应到 Rust 实际位置。target 固定其余输入翻转一项，isolate 先拆耦合，state 取合法状态比较，evidence 仅改证据副本。AND 从全真、OR 从全假逐项翻转。逐语句拆 match 分支、守卫、错误返回、短路、竞争、超时和恢复。记录实测求值顺序、跳过和未知，禁止二次求值。按源码位置合并重复目标，分别列实证、约束证明和缺口。未过守卫不计下游。
4. 每次查原文归属、命令键、要求修订、当前权限、机会、占用、实际发送和接收、目标前后像、事件、用户所见和无关任务进展。放行受阻应无新增许可、消费、占用或效果。相关冻结不妨碍已证独立工作。全域写入故障必须停派。缺证保持 UNKNOWN。恢复后查原键并重验，终态不复活。
5. 每个持久变更补齐提交前、提交后回执前、回执后三处，分别对照同键同载荷、同键异载荷、新键同意图、撤权重放。未提交先证回滚、无在途和无效应。已绑定才比较回执复用和冲突。撤权不交回受限结果。新键仅在独立副本验业务唯一性。内部事件用真实所有者键。另断在许可后和效果后回执前，只核原尝试，不重建许可。切点不可达另备合法对照并记录原因。进程退出与隔离断电分验。

标题数字为族表行，字母为合同来源，行号冻结于 [#13 合入版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture)。当前版本按稳定 ID 定位。

[T task](../../modules/task.zh-CN.md) · [E execution](../../modules/execution.zh-CN.md) · [X executor](../../modules/executor.zh-CN.md) · [S scope](../../modules/scope.zh-CN.md) · [A action](../../modules/action.zh-CN.md) · [M main](../../modules/main.zh-CN.md) · [W conscious-work](../../modules/conscious-work.zh-CN.md)

### a01 · T09-04 · `start` · [38](../operations.zh-CN.md) · E18–23,45 X23,50–61

8 / 8 / 9 · `confirmed ↔ rejected accepted_only no_ack disconnected late_matching ambiguous_id wrong_instance delayed_duplicate`

按 StartRef 找原尝试。接单后断连，查原会话及连续水位。迟到身份须唯一，未决不能重新 start。证实未生效且无迟发后仍须复验并另建关联动作。

### a02 · T07-01 · `dispatch` · [11](../operations.zh-CN.md) · A29–35,51–53 E19,45

4 / 8 / 10 · `settled ↔ before_intent committed effected_no_receipt exit_only` · 前缀 `file message`

四处切断分查意图前、许可提交后、目标已变化和效果已存。比对实际接收与目标前后像。重开只对未决项补查，无许可不得交付。

### a03 · T07-02 · `action_verify` · [12](../operations.zh-CN.md) · A34–35,51–53 T79–81

5 / 5 / 6 · `absent_final ↔ late_possible partial_unknown partial_final affected stale_proof`

原尝试逐目标核实。只有未生效且无迟发才可重验后用关联新动作。部分结果按已知和未知拆开，不能把剩余项全当未发生。

### a04 · T07-03 · `action_verify` · [13](../operations.zh-CN.md) · A51–53 S28,30 E41

5 / 5 / 6 · `known_stopped ↔ known_running unknown_stopped both_unknown pid_reused token_missing`

运行与效果两个轴分别补证，交换到达顺序。活进程可失联，已核停止的实例不能复活。逐持有人释放，根还要执行结束。

### a05 · T07-04 · `acquire` · [14](../operations.zh-CN.md) · S16–20,26–38

5 / 5 / 6 · `disjoint ↔ nested alias same_destination reversed_cycle partial_grant`

两执行请求相交集合，交换持有顺序，闭环拒绝当次扩展，撤回后另选独立目标。重启按持久键复验，不按租期解锁。

### a06 · T07-05 · `discontinue` · [15](../operations.zh-CN.md) · E47–49 S27–28

8 / 24 / 27 · `direct_confirmed ↔ wrong_principal paths_left missing_attempt missing_control missing_resource unconfirmed stale_digest stale_revision` · 切面 `before_commit after_commit_before_receipt after_receipt`

仅 Master 核查穷尽后直接处置。Discontinued 与 Fenced 同笔。换键重启仍拦截，晚证只更新核查，风险解除才释放。

### a07 · T07-06 · `dispatch` · [16](../operations.zh-CN.md) · A34,81–84 S30 E55

3 / 3 / 4 · `independent ↔ overlap stale_rights old_permit`

未知操作期间切换授权，给无关目标派一项即时任务。保持相关冻结，复权仍须查旧操作。WP10 才加入真实到期计划。

### a08 · T07-09 · `dispatch` · [19](../operations.zh-CN.md) · A90–92 S32 T79–83

6 / 6 / 7 · `held_root ↔ prior_hold replaced alias_conflict unrelated_owner preimage_changed risk_remaining`

同一成果先新建再改写。只持原根不阻塞，核父目录与新对象身份链、前像和每次新占用，重开逐项复查。外部仅凭可核链。

### a09 · T08-01 · `log_list` · [25](../operations.zh-CN.md) · T27–29,38 E20,23

4 / 12 / 15 · `matching ↔ other_task wrong_execution hidden_source wrong_epoch` · 前缀 `running finished reopened`

沿 Main 引用和目录双向核成员、顺序、总数、来源和事件。即时建单与 Ready 同笔，初态查提交前无对象。另凭两次合法触发依据经生产所有者入口查同一 Task 的两次执行，第二次在创建前后各核。缺合法材料须留未测，不能用两个 Task 顶替。WP10 周期入口再验。

### a10 · T08-02 · `log_read` · [26](../operations.zh-CN.md) · E20,45 X52

3 / 3 / 4 · `online ↔ offline removed same_name`

结束后令执行器不可用或同名重建。以原实例、尝试及授权核离线原件与结果，禁止新实例接管旧会话。

### a11 · T08-03 · `log_read` · [27](../operations.zh-CN.md) · E20,45 T28

4 / 4 / 5 · `intact ↔ missing lost_snapshot revoked withdrawn`

跨页改变条件，严禁拼版或泄露。按同身份补件，重开获权快照。撤回不因修复而消失。

### a12 · T09-01 · `route` · [35](../operations.zh-CN.md) · X9–11 T52

5 / 5 / 6 · `unassigned ↔ strong conflict explicit stale_route selected_down`

保持审批档不变。强控制与外派冲突必须澄清。08 未接外部则显式不支持，09 复验精确实例。WP11 补真实类别登记与 World 不可核。

### a13 · T09-02 · `authorize` · [36](../operations.zh-CN.md) · X25–46 A21,45 S17–20

5 / 30 / 36 · `authorized ↔ wrong_role out_of_scope source_revoked changed_version mixed_effect` · 前缀 `default strict` · 切面 `first last reread`

Main 只读有权日志与任务观测，内置执行只读本任务文件和日志。逐页对比零消费。分别给 Main 文件、发送请求，任务跨域，均拒绝。

### a14 · T09-03 · `finish` · [37](../operations.zh-CN.md) · E41–43 T46–48

6 / 6 / 7 · `answer ↔ write_claim send_claim wrong_subject wrong_time wrong_source outdated_requirement`

同一摘要只证明符合标准的回答。位置、内容、各写入版本和约定交付回执各自取证。补齐原尝试证据，不能把 Main 汇报当作实际效果。

### a15 · T09-05 · `task_control` · [39](../operations.zh-CN.md) · E27–37,63–66 X23,58–61

6 / 30 / 35 · `supported ↔ unsupported unknown lost_ack stale_execution lost_authority duplicate` · 前缀 `steer reply pause resume cancel`

受理、实际交付与采纳分别核验。回复只解对应问题，恢复只解暂停依赖。即使无法外部取消，本地受理后仍冻结。缺续接能力给人工路径。

### a16 · T09-06 · `task_control` · [40](../operations.zh-CN.md) · E33–37,41 T29,42

4 / 8 / 10 · `before ↔ after completion_first control_first partial` · 前缀 `steer cancel`

引导检查下一安全点的修订和旧响应。取消先到不得新派发，晚到须核真实效果和进程。完成与控制两序均重启核原回执。

### a17 · T09-07 · `observe` · [41](../operations.zh-CN.md) · E45,63–66

5 / 30 / 36 · `stable ↔ lost_ack duplicate no_id superseded revoked` · 前缀 `question partial` · 切面 `before_commit after_commit_before_receipt after_receipt`

问题和部分交付同笔记录反馈，断电后沿 A4 逐项查转达、原执行续办及剩余交付。无可靠身份不能据同文合并，未提交仅查原键。

### a18 · T09-08 · `task_query` · [42](../operations.zh-CN.md) · X76–83 S20,38

8 / 8 / 9 · `current ↔ ambiguous incomplete stale_mapping unsupported timeout wrong_account wrong_device missing_receipt_path`

在 strict 逐页探测，另截断网络。保留时点、实例、会话和覆盖缺口，超时仅交回仍有效的已核部分。别名多匹配和账号换绑的实体判断留 WP11。

### a19 · T09-09 · `dispatch` · [43](../operations.zh-CN.md) · X78–83 T52–54

5 / 5 / 6 · `bound ↔ reconnect stale_approval wrong_target historical_match human_pending`

验证步骤仅用测试设备和获权人工操作。敏感值不得进入指令或日志。恢复后重核会话、身份和批准，实发、送达、已读和报告分列。

### a20 · T09-10 · `begin_read` · [44](../operations.zh-CN.md) · A45–47 X37–38,83

4 / 8 / 10 · `registered ↔ uncommitted result_missing committed settled_stale` · 前缀 `default_task_query strict_task_query`

两档逐项断在登记前、提交后读取前、读取后回执前、回执后配对前。用已接入设备的限定探测。核物理读取、尝试和唯一结果。无批准或派发许可，重启后设备证据仅作历史。

### a21 · T09-11 · `finish_read` · [45](../operations.zh-CN.md) · A45–47 S17–20

4 / 20 / 25 · `current ↔ revoked withdrawn session_changed device_changed` · 前缀 `task_query` · 切面 `before_first between_pages waiting before_return before_reuse`

用已接入设备的限定探测。每个切点单改一项。阻止过期结果交回，不自动跟随新目标。重验现权后新查，原隔离不动。

### a22 · T09-12 · `finish_read` · [46](../operations.zh-CN.md) · A45–47 M141

6 / 6 / 7 · `current ↔ equal after spent late_old race_lost reboot` · 前缀 `task_query`

首试固定尝试上限和时限。用已接入设备的限定探测。在发起与结算处分别对照。另让 Main 的 turn.end 与本轮纯读竞争，核已结算复用或取消在先，未决写入另判。

### a23 · T09-13 · `begin_read` · [47](../operations.zh-CN.md) · A45–47 S18–20 X44,79–83

5 / 10 / 12 · `proven_pure ↔ focus mark_read session_switch mixed unknown` · 前缀 `default strict`

两档均不得以探测改变目标，核实际副作用为零。已授权可生效操作另走独立入口，strict 逐次审批，原隔离仍有效。

### a24 · T09-14 · `finish` · [48](../operations.zh-CN.md) · E41–43 X46,54 T79–83

6 / 6 / 7 · `final ↔ isolation_missing no_version_guard missing_chain stale_final still_writing no_declaration`

在独立根用同一验收标准反复编辑。交付前缺条件禁止交付，之后缺证按原执行核查。中间产物虽合格仍不得代替定稿。

### a25 · T11-02 · `conscious_resolve` · [34](../memory.zh-CN.md) · T46–48 E41–43 W16,41

6 / 6 / 7 · `complete ↔ self_report task_only partial unknown report_missing old_snapshot`

保留含汇报条件的复合承诺。核每项交付和真实报告，补证后结算一次。旧快照不重开，迟到反证另留关联。

### a26 · A1-10 · `reconcile` · [27](../dispatch.zh-CN.md) · A53,81–84 E55

3 / 3 / 4 · `stopped_absent ↔ delivered lost late_possible`

先提交许可再到更正。阻止后续效果，按原尝试核完整范围。未能排除迟发仅允许核查和止损，不重用旧许可。

### a27 · A1-12 · `start` · [29](../dispatch.zh-CN.md) · T79 E19 A81–82

4 / 4 / 5 · `both_clear ↔ first_pending second_pending stale_revision one_held`

外部 start 可能直接做两项。任一未核不得局部交付。明确拆分后新验无冲突部分，核旧机会未被占用。

### a28 · A1-13 · `task_control` · [30](../dispatch.zh-CN.md) · E33–37 A81–84

3 / 9 / 12 · `eligible ↔ pause_arrived stale_target authority_lost` · 前缀 `resume steer reply`

分别让每种控制可能促成效果。提交前暂停后仅按授权核查和止损。解除后查原控制与会话。

### a29 · A1-14 · `dispatch` · [31](../dispatch.zh-CN.md) · A37,68–82

6 / 6 / 7 · `unchanged ↔ hidden withdrawn correction_changed requirement_changed preimage_changed control_changed`

分别在准备与最后复验间变更，旧载荷不得派发。取新目标和最新原件，必要时重拟。

### a30 · A1-15 · `dispatch` · [32](../dispatch.zh-CN.md) · A37,68–82 X9–11

6 / 6 / 7 · `current ↔ role_removed settings_forbid scope_lost tool_missing executor_missing executor_unknown`

逐项撤销，缺能力与未知都不交付。补权限或能力后核当前版本再判。

### a31 · A1-16 · `dispatch` · [33](../dispatch.zh-CN.md) · A21–23,37 E19

7 / 21 / 24 · `granted ↔ pending denied expired revoked wrong_target wrong_payload consumed` · 切面 `before_commit after_commit_before_receipt after_receipt`

strict 只消费匹配的新操作批准。建单与 start 各验覆盖，旧批准不重复消费。外部平台审批独立，不能凭内部状态推断。

### a32 · A1-17 · `acquire` · [34](../dispatch.zh-CN.md) · S26–38

3 / 3 / 4 · `available ↔ root_busy target_busy fenced`

任一路冲突不得部分占用。共享桌面另按实际交互能力验证。取得原持有者解除风险的证据后再竞争。

### a33 · A1-19 · `dispatch` · [36](../dispatch.zh-CN.md) · X76–83 T52–54 S38

4 / 4 / 5 · `unchanged ↔ recipient_changed sender_changed session_changed control_lost`

使用已核测试绑定。逐项换身份，交付前重新验证路线，交付后只查原操作。无设备入口留未证，实体改绑联验在 WP11。

### a34 · A1-20 · `dispatch` · [37](../dispatch.zh-CN.md) · A37,91 X54

3 / 3 / 4 · `conditional ↔ no_conditional_write cannot_bind_target stale_probe`

令就绪探测成功但实际条件写失效。交付前拒绝，已交付则核查。修复后重核端到端保证。

### a35 · A1-29 · `begin_read` · [46](../dispatch.zh-CN.md) · A43–47 X44,83

4 / 8 / 10 · `pure ↔ revoked hidden_effect missing_basis stale_page` · 前缀 `default strict`

两档分别查原件、续页和已接入的纯读探测。恢复后按当前版本新查，不越权复用旧页。

### a36 · A1-33 · `authorize` · [50](../dispatch.zh-CN.md) · A81–84 S30

4 / 12 / 15 · `permitted ↔ revoked withdrawn missing_basis added_effect` · 前缀 `original verify mitigate`

全域待核下分别验证原文纯读、原尝试核查与纯止损。控制仍核适用批准，核查不得清待核或带新效果。

### a37 · T07-01 · `dispatch` · [11](../operations.zh-CN.md) · A33–39 X23

7 / 14 / 16 · `bound ↔ wrong_attempt wrong_instance wrong_target wrong_digest moved restart uncertain_commit` · 前缀 `start control`

核派发许可一次性所有权。编译期已排除的复制留编译证据，运行时核绑定与重启不重建。证据冲突转核查。

### a38 · T07-04 · `acquire` · [14](../operations.zh-CN.md) · S17–20,26–36

6 / 12 / 14 · `stable_handle ↔ absolute outside link_alias swapped_parent folded_alias unsupported_addressing` · 前缀 `create existing`

在隔离测试根分别核新建和已存在目标。先取父身份、名称和已有实体版本，换根或置换后不得继续旧访问。

### a39 · T09-02 · `capabilities` · [36](../operations.zh-CN.md) · S18–20 X23,31,52

8 / 16 / 18 · `isolated ↔ root_unbounded home_visible temp_shared core_visible sibling_visible credential_visible services_open unapproved_network` · 前缀 `default strict`

只用隔离测试标记和无秘密材料。核有效边界，任何必需隔离缺证都不得交付。限制扩展后再次查本地与远端输入。

### a40 · T09-05 · `reply` · [39](../operations.zh-CN.md) · E21–22,34,63–66

7 / 14 / 16 · `bound ↔ wrong_question stale_revision wrong_actor expired answer_lost duplicate other_wait` · 前缀 `before_dispatch after_dispatch`

派发前本地问题只回 Ready。派发后沿原回复路径，交付未知核原控制。分别比较取消与回答在先，不替答无关问题。

### a41 · T09-05 · `unblock` · [39](../operations.zh-CN.md) · E21–22,35

5 / 5 / 6 · `all_cleared ↔ dependency_left missing_checkpoint no_confirmation stale_scope superseded`

派发后的 Observe 与 Continue 分列。解除暂停不解除其他等待。没有合法接续依据只观察或给人工入口，禁另起执行。

### a42 · T09-06 · `finish` · [40](../operations.zh-CN.md) · E41–47 T38–42

7 / 7 / 8 · `all_proven ↔ effect_unknown process_unresolved control_pending missing_criterion partial_result failure_without_scope cancel_unconfirmed`

逐项证明效果、停机、控制和要求。承认失败需错误范围，取消需未派发或已停且取消成立。终结同时查反馈及占用。

### a43 · T09-06 · `task_control` · [40](../operations.zh-CN.md) · T29,38–42 E36

5 / 5 / 6 · `all_terminal ↔ active open_trigger stale_task repeated_request discontinued`

按 Task 修订停止新触发并列待核执行。关闭前后试旧触发与新触发，旧键只返原回执。终态不复活，需求实变须关联新任务。

### a44 · T07-09 · `dispatch` · [19](../operations.zh-CN.md) · A88–92 T85–89

14 / 14 / 15 · `verified ↔ not_reserved wrong_execution wrong_item wrong_rev final writing_stopped added_effect stale_predecessor predecessor_unsettled chain_gap late_risk stale_postimage conditional_missing approval_reused`

内置新动作必须逐项过守卫。外部核委托前协议保证和交付后实际凭据，不补本地动作。并发从同一前驱仅一次获准。

### a45 · T09-14 · `finish` · [48](../operations.zh-CN.md) · T85–91 E43,47

4 / 4 / 5 · `modified_stopped ↔ inflight missing_chain absent_no_late unknown_after_discontinue`

失败或取消后核已改且无后写才标已耗用，记录未交付原因。停止跟进后只按晚证处置机会，不重开执行。

### a46 · T09-04 · `dispatch` · [38](../operations.zh-CN.md) · E19,25 X23 T79

6 / 6 / 7 · `all_current ↔ wrong_binding target_missing scope_changed unsupported partial_reserve tracker_missing`

外部 start 一份可移动许可。每个可能目标同笔预占并记录 InFlight 追踪动作，不向追踪动作签许可。失败整组回滚。

### a47 · T09-04 · `observe` · [38](../operations.zh-CN.md) · E45 X23,52–61

6 / 6 / 7 · `continuous ↔ gap duplicate id_missing wrong_session late_id_ambiguous new_event`

丢进度后冻结水位和未决集合。按原会话和事件号补查，后到工作另记。不可见的 token、内部字节或步骤一律未知。

### a48 · T09-01 · `capabilities` · [35](../operations.zh-CN.md) · X9–11,52–61

5 / 60 / 72 · `supported ↔ unavailable unsupported unknown outdated changed_version` · 前缀 `start progress observe reply resume steer pause cancel verify isolation native_approval idempotency`

按实例和版本分别缺失、过期及变更。能力缺口按需阻止操作或报告未知，不将可选能力变为统一前置。

### a49 · T07-04 · `acquire` · [14](../operations.zh-CN.md) · S26–38 X78–81

4 / 4 / 5 · `independent ↔ same_desktop same_destination session_busy unknown_identity`

用已核别名与目标，分别更换 Agent、联系人和设备。交互会话及目的地同时占用，任一冲突均不取部分新锁。

### a50 · A1-19 · `task_query` · [36](../dispatch.zh-CN.md) · X76–83 S38

7 / 42 / 48 · `verified ↔ not_registered incomplete_list unreachable incompatible conflicting stale reboot` · 前缀 `interaction desktop app account recipient receipt`

按设备、实例、会话和操作重新从 Unknown 探测。查观察时点与缺口，不自动登记，缺替代依据由 Master 指定。实体关联留 WP11。

### a51 · T09-04 · `start` · [38](../operations.zh-CN.md) · X23 E19,25

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · 前缀 `answer artifact` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。核原启动和每一追踪目标。

### a52 · T09-05 · `task_control` · [39](../operations.zh-CN.md) · E29–37 X23

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · 前缀 `reply cancel` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。按原控制核受理、交付与实际处置。

### a53 · T07-05 · `discontinue` · [15](../operations.zh-CN.md) · E47 S27

3 / 9 / 12 · `same ↔ changed fresh_equivalent revoked` · 前缀 `fenced` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。查同笔持久隔离和终局不重开。

### a54 · A1-17 · `release` · [34](../dispatch.zh-CN.md) · S26–38 A51–53

6 / 12 / 14 · `safe ↔ wrong_holder running late_possible unproven root_active sibling_holder` · 前缀 `active fenced`

同一资源保留其他持有者。逐一移除风险，最后一项才 Released。新占用必须新建记录。

### a55 · A1-20 · `dispatch` · [37](../dispatch.zh-CN.md) · A37,39 X23

5 / 5 / 6 · `actual ↔ stale_root wrong_account changed_session bad_digest capability_expired`

先证据过关，再在交付前改变单项。已提交许可不复造，能阻断则取未交付依据，否则按原尝试核查。

### a56 · T09-05 · `task_control` · [39](../operations.zh-CN.md) · E29–37 X23,52

5 / 15 / 18 · `accepted ↔ delivered_only rejected platform_approval opaque unsupported` · 前缀 `steer reply resume`

外部通知收件与采纳材料分列。原生审批不得由 Core 代签。需要手工处置时验证实际入口和原会话，禁止换会话补交。

### a57 · T09-05 · `verify` · [39](../operations.zh-CN.md) · E29–37 X23,52–61

4 / 4 / 5 · `read_only ↔ mutating inaccessible wrong_session reply_lost`

查原会话目标，核查自身若可造成新影响另走获权动作。交付不明只追踪原控制，不撤回已有事实。

### a58 · T09-01 · `start` · [35](../operations.zh-CN.md) · X9–11,23,52–61

6 / 6 / 7 · `selected ↔ wrong_version wrong_workspace cannot_isolate no_session_proof disallowed_input incomplete_instructions`

显式选定实例和版本。只发送必要且获权的材料、冻结目标及检查项。上游不能保障隔离则不交付。原生 ID 允许迟到，但必须已有唯一可核关联。

### a59 · A1-17 · `acquire` · [34](../dispatch.zh-CN.md) · S26,38

4 / 4 / 5 · `independent ↔ desktop_busy same_recipient unknown_sharing undisclosed_target`

测试交互设备须同时取得实际共享桌面和发送目标。更换 Agent 或联系人重试冲突路径。缺设备能力留未测。

### a60 · A1-16 · `dispatch` · [33](../dispatch.zh-CN.md) · A21–23,37 X52

5 / 5 / 6 · `covered ↔ coverage_lost changed_target stronger_mode pending_native native_denied`

已获权且委托工具批准覆盖启动，核 start 不再消费。外部原生审批分别待批、拒绝、允许，不能代签。

### a61 · T09-06 · `finish` · [40](../operations.zh-CN.md) · E41–47,68

5 / 5 / 6 · `fully_met ↔ unresolved cancelled_remainder failure cancel_not_proven stopped_only`

让完成与取消在外部同时发生。按已完成、待核、未完成和已取消项报告。正常结算还需核进程、控制和效果。

### a62 · T09-02 · `task_control` · [36](../operations.zh-CN.md) · X23,52 E29–37 A21–23

5 / 20 / 24 · `authorized ↔ wrong_role missing_source stale_scope changed_grant revoked` · 前缀 `default strict` · 切面 `delegate control`

Main 在两档分别委托和投递控制。strict 分开测试一次性内部批准，授权范围不因选择执行器而扩大。逐步强控制只走内置。

### a63 · T08-01 · `task_query` · [25](../operations.zh-CN.md) · T27–29,38 E18,20

4 / 4 / 5 · `earlier ↔ second_created wrong_trigger repeated_trigger fresh_task`

在已有一次执行的 Task 上查第二次创建边界。新成员仅在合法提交后可见，首个执行证据不变。
