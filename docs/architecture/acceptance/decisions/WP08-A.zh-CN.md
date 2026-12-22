# WP08-A · 内置即时任务与放行

[English](WP08-A.en.md) · [WP08](WP08.zh-CN.md) · [CSV](WP08-A.csv) · [Pairs](WP08-A-pairs.csv) · [Routes](../routes.md) · [Series](Series.zh-CN.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 · 62 / 91 / 435 / 876 / 1066 · 10 evidence · 9 isolate · 114 state · 302 target

先跑 a01 → a02 → 内置启动检查点 → 实际文件工具 → 逐项结算。用一个来源、每个需批操作各一份匹配批准（strict）、独立测试根、仅新建的 OneShot 和唯一接收见证。建单不启动。内置启动复核但不预占，效果工具按当时最新授权与输入上界放行。恢复只接原检查点。外部平台能力、原生会话和设备控制到 WP09，真实周期触发到 WP10，真实 World 登记到 WP11，维护角色到 WP12a。无法到达的交互、控制和触发保留未测。

示例以 a37 为起点。对首发工具构造核对位足够、无相交待核、来源有效、要求现行、角色允许、设置允许、范围有效、批准匹配、目标未变、能力足、条件成立、控制现行、资源可得、履约可用。每次只破坏一项，再拆各项内部条件。另让两项同时失败，核实际首个短路和未求值项。恢复通过项后才测试后项。内置启动另查未预占，续办、再编辑按各自资格单验。

## 复现和判断

1. 独立测试作者先锁期望。用正式命令建立等价隔离副本，固定授权、修订、时钟、输入顺序、能力、实例、窗口和初始占用。c 仅控制对端、时序及故障，使用真实所有者、存储、程序入口和目标见证。禁止直写业务表。此表为 normal，真机和隔离 fixture 另见 E。普通日志只留获准摘要，原件和敏感证据按权限私存。
2. 组内数字依次为本地目标、配对行、输入。↔ 左侧逐一对照右侧，每个前缀加下划线接变体，再与每个切面交叉。CSV 前九列小写、横线转下划线并用下划线连接即测试名。入口是测试定位。配对表 control_predicate 以基准相对变化项命名，if_true 和 if_false 为各侧局部判据。按本单 pair_id 去重。场景变化或需补前置状态时加子键。
3. 按 [WP04 条件规则](WP04-conditions.zh-CN.md) 把目标对应到 Rust 实际位置。target 固定其余输入翻转一项，isolate 先拆耦合，state 取合法状态比较，evidence 仅改证据副本。AND 从全真、OR 从全假逐项翻转。逐语句拆 match 分支、守卫、错误返回、短路、竞争、超时和恢复。记录实测求值顺序、跳过和未知，禁止二次求值。按源码位置合并重复目标，分别列实证、约束证明和缺口。未过守卫不计下游。
4. 每次查原文归属、命令键、要求修订、当前权限、机会、占用、实际发送和接收、目标前后像、事件、用户所见和无关任务进展。放行受阻应无新增许可、消费、占用或效果。相关冻结不妨碍已证独立工作。全域写入故障必须停派。缺证保持 UNKNOWN。恢复后查原键并重验，终态不复活。
5. 每个持久变更补齐提交前、提交后回执前、回执后三处，分别对照同键同载荷、同键异载荷、新键同意图、撤权重放。未提交先证回滚、无在途和无效应。已绑定才比较回执复用和冲突。撤权不交回受限结果。新键仅在独立副本验业务唯一性。内部事件用真实所有者键。另断在许可后和效果后回执前，只核原尝试，不重建许可。切点不可达另备合法对照并记录原因。进程退出与隔离断电分验。

标题数字为族表行，字母为合同来源，行号冻结于 [#13 合入版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture)。当前版本按稳定 ID 定位。

[T task](../../modules/task.zh-CN.md) · [E execution](../../modules/execution.zh-CN.md) · [X executor](../../modules/executor.zh-CN.md) · [S scope](../../modules/scope.zh-CN.md) · [A action](../../modules/action.zh-CN.md) · [M main](../../modules/main.zh-CN.md) · [C context](../../modules/context.zh-CN.md) · [R agent-runtime](../../modules/agent-runtime.zh-CN.md) · [W conscious-work](../../modules/conscious-work.zh-CN.md) · [P provider](../../modules/provider.zh-CN.md) · [D dependencies](../../system/dependencies.zh-CN.md)

### a01 · A1-21 · `task_create` · [38](../dispatch.zh-CN.md) · T27,37,64–65 M100,115 E18

7 / 14 / 16 · `new ↔ not_master_scope no_root no_source ambiguous superseded same_delivery crash` · 前缀 `default strict`

只提一次无 ID 即时委托。Open、唯一 Ready、两条日志、绑定和 Applied 同笔。建单不启动，补条件后先查原键。另验 strict 待批和拒绝，计划入口到 WP10。

### a02 · T09-04 · `start` · [38](../operations.zh-CN.md) · E18–23,45 X23,27

6 / 6 / 7 · `committed ↔ refused uncertain ready_only signal_lost result_late result_other`

只用内置执行验证受理边界。核同笔检查点、旧尝试迟回及跨执行拒收。外部会话和平台失联到 WP09。

### a03 · T02-08 · `advance` · [42](../foundation.zh-CN.md) · E21–22,51 R79–84

5 / 5 / 6 · `nineteen ↔ twenty twenty_one saved duplicate uncertain`

内置执行额度 20，自动关。末次扣额与发送意图同笔。重开复用或核查，保留步骤与工具。另验同前驱两次授权只增一批，尚有依赖仍等待。

### a04 · T02-09 · `advance` · [43](../foundation.zh-CN.md) · E51 R79–84

8 / 8 / 9 · `progress ↔ disabled repeated_text changed_id tool_retry exhausted_batches expired revoked raced_predecessor`

以新增验收项为可验进展。在下一调度机会续额，撤权先后各跑一次。只解原 Quota，无进展交 Master。

### a05 · T02-10 · `advance` · [44](../foundation.zh-CN.md) · D38–44 E21–22

4 / 8 / 10 · `all_ready ↔ no_new no_resumed task_blocked only_task` · 前缀 `initial reopened`

单槽持续排新轮、就绪旧轮和内置任务。按正批次上限前、等、后查实际顺序，重开保留计数。审批和工具等待不持槽。

### a06 · T02-11 · `prepare` · [45](../foundation.zh-CN.md) · P56 R79–84

5 / 5 / 6 · `valid ↔ missing zero negative unrepresentable utc_overflow`

call_timeout_ms 用正常配置后查固定时刻。首次 Prepared 固定 Call 截止，重试、重开、停放、重拟和后继代均不延长期限或刷新次数，已发未知只查。

### a07 · T02-11 · `begin_send` · [45](../foundation.zh-CN.md) · P56 R79–84

2 / 6 / 9 · `before ↔ equal after` · 前缀 `first retry replan`

其余期限充足，分别在边界前一拍、相等和后一拍发送。首次 Prepared 固定 Call 截止，重试、重开、停放、重拟和后继代均不延长期限或刷新次数，已发未知只查。

### a08 · T02-12 · `advance` · [46](../foundation.zh-CN.md) · E51 R79–84

5 / 5 / 6 · `valid ↔ missing zero negative unrepresentable utc_overflow`

renewal_window_ms 用正常配置后查固定时刻。自动续额开启，首批与自动后继共用原截止。关闭另验无自动期限，手工增额不刷新 Call。

### a09 · T02-12 · `begin_send` · [46](../foundation.zh-CN.md) · E51 R79–84

2 / 4 / 6 · `before ↔ equal after` · 前缀 `initial automatic`

其余期限充足，分别在边界前一拍、相等和后一拍发送。自动续额开启，首批与自动后继共用原截止。关闭另验无自动期限，手工增额不刷新 Call。

### a10 · T03-09 · `checkpoint` · [68](../foundation.zh-CN.md) · C118–120,148–150

4 / 16 / 20 · `new_forced ↔ safe_only rollback replay same_checkpoint` · 前缀 `warning shutdown_advice` · 切面 `connected disconnected`

同启动 Main 与任务交替争用，计数 9/10/11 和 19/20/21。仅 10、20 各一次提醒或建议，无自动停机、健康变更或封锁。重连验授权，重启清计数不清待整理。

### a11 · T07-01 · `dispatch` · [11](../operations.zh-CN.md) · A29–35,51–53 E19,45

4 / 8 / 10 · `settled ↔ before_intent committed effected_no_receipt exit_only` · 前缀 `file message`

四处切断分查意图前、许可提交后、目标已变化和效果已存。比对实际接收与目标前后像。重开只对未决项补查，无许可不得交付。

### a12 · T07-02 · `action_verify` · [12](../operations.zh-CN.md) · A34–35,51–53 T79–81

5 / 5 / 6 · `absent_final ↔ late_possible partial_unknown partial_final affected stale_proof`

原尝试逐目标核实。只有未生效且无迟发才可重验后用关联新动作。部分结果按已知和未知拆开，不能把剩余项全当未发生。

### a13 · T07-03 · `action_verify` · [13](../operations.zh-CN.md) · A51–53 S28,30 E41

5 / 5 / 6 · `known_stopped ↔ known_running unknown_stopped both_unknown pid_reused token_missing`

运行与效果两个轴分别补证，交换到达顺序。活进程可失联，已核停止的实例不能复活。逐持有人释放，根还要执行结束。

### a14 · T07-04 · `acquire` · [14](../operations.zh-CN.md) · S16–20,26–38

5 / 5 / 6 · `disjoint ↔ nested alias same_destination reversed_cycle partial_grant`

两执行请求相交集合，交换持有顺序，闭环拒绝当次扩展，撤回后另选独立目标。重启按持久键复验，不按租期解锁。

### a15 · T07-05 · `discontinue` · [15](../operations.zh-CN.md) · E47–49 S27–28

8 / 24 / 27 · `direct_confirmed ↔ wrong_principal paths_left missing_attempt missing_control missing_resource unconfirmed stale_digest stale_revision` · 切面 `before_commit after_commit_before_receipt after_receipt`

仅 Master 核查穷尽后直接处置。Discontinued 与 Fenced 同笔。换键重启仍拦截，晚证只更新核查，风险解除才释放。

### a16 · T07-06 · `dispatch` · [16](../operations.zh-CN.md) · A34,81–84 S30 E55

3 / 3 / 4 · `independent ↔ overlap stale_rights old_permit`

未知操作期间切换授权，给无关目标派一项即时任务。保持相关冻结，复权仍须查旧操作。WP10 才加入真实到期计划。

### a17 · T07-07 · `dispatch` · [17](../operations.zh-CN.md) · A21–23 E19,55

3 / 6 / 8 · `all_default ↔ original_strict successor_strict current_strict` · 前缀 `before_replan after_replan`

仅一处 strict 即需批准，分别换档、重启。比较独立新轮。已消费的委托批准不得在 start 二次消费，纯读单验免批。

### a18 · T07-09 · `dispatch` · [19](../operations.zh-CN.md) · A90–92 S32 T79–83

6 / 6 / 7 · `held_root ↔ prior_hold replaced alias_conflict unrelated_owner preimage_changed risk_remaining`

同一成果先新建再改写。只持原根不阻塞，核父目录与新对象身份链、前像和每次新占用，重开逐项复查。外部仅凭可核链。

### a19 · T08-01 · `log_list` · [25](../operations.zh-CN.md) · T27–29,38 E20,23

4 / 12 / 15 · `matching ↔ other_task wrong_execution hidden_source wrong_epoch` · 前缀 `running finished reopened`

沿 Main 引用和目录双向核成员、顺序、总数、来源和事件。即时建单与 Ready 同笔，初态查提交前无对象。另凭两次合法触发依据经生产所有者入口查同一 Task 的两次执行，第二次在创建前后各核。缺合法材料须留未测，不能用两个 Task 顶替。WP10 周期入口再验。

### a20 · T08-02 · `log_read` · [26](../operations.zh-CN.md) · E20,45 X52

3 / 3 / 4 · `online ↔ offline removed same_name`

结束后令执行器不可用或同名重建。以原实例、尝试及授权核离线原件与结果，禁止新实例接管旧会话。

### a21 · T08-03 · `log_read` · [27](../operations.zh-CN.md) · E20,45 T28

4 / 4 / 5 · `intact ↔ missing lost_snapshot revoked withdrawn`

跨页改变条件，严禁拼版或泄露。按同身份补件，重开获权快照。撤回不因修复而消失。

### a22 · T09-01 · `route` · [35](../operations.zh-CN.md) · X9–11 T52

5 / 5 / 6 · `unassigned ↔ strong conflict explicit stale_route selected_down`

保持审批档不变。强控制与外派冲突必须澄清。08 未接外部则显式不支持，09 复验精确实例。WP11 补真实类别登记与 World 不可核。

### a23 · T09-02 · `authorize` · [36](../operations.zh-CN.md) · X25–46 A21,45 S17–20

5 / 30 / 36 · `authorized ↔ wrong_role out_of_scope source_revoked changed_version mixed_effect` · 前缀 `default strict` · 切面 `first last reread`

Main 只读有权日志与任务观测，内置执行只读本任务文件和日志。逐页对比零消费。分别给 Main 文件、发送请求，任务跨域，均拒绝。

### a24 · T09-03 · `finish` · [37](../operations.zh-CN.md) · E41–43 T46–48

6 / 6 / 7 · `answer ↔ write_claim send_claim wrong_subject wrong_time wrong_source outdated_requirement`

同一摘要只证明符合标准的回答。位置、内容、各写入版本和约定交付回执各自取证。补齐原尝试证据，不能把 Main 汇报当作实际效果。

### a25 · T09-05 · `task_control` · [39](../operations.zh-CN.md) · E27–37,63–66 X23,58–61

6 / 30 / 35 · `supported ↔ unsupported unknown lost_ack stale_execution lost_authority duplicate` · 前缀 `steer reply pause resume cancel`

受理、实际交付与采纳分别核验。回复只解对应问题，恢复只解暂停依赖。即使无法外部取消，本地受理后仍冻结。缺续接能力给人工路径。

### a26 · T09-06 · `task_control` · [40](../operations.zh-CN.md) · E33–37,41 T29,42

4 / 8 / 10 · `before ↔ after completion_first control_first partial` · 前缀 `steer cancel`

引导检查下一安全点的修订和旧响应。取消先到不得新派发，晚到须核真实效果和进程。完成与控制两序均重启核原回执。

### a27 · T09-07 · `observe` · [41](../operations.zh-CN.md) · E45,63–66

5 / 30 / 36 · `stable ↔ lost_ack duplicate no_id superseded revoked` · 前缀 `question partial` · 切面 `before_commit after_commit_before_receipt after_receipt`

问题和部分交付同笔记录反馈，断电后沿 A4 逐项查转达、原执行续办及剩余交付。无可靠身份不能据同文合并，未提交仅查原键。

### a28 · T09-10 · `begin_read` · [44](../operations.zh-CN.md) · A45–47 X37–38,83

4 / 16 / 20 · `registered ↔ uncommitted result_missing committed settled_stale` · 前缀 `default_file_read default_file_list strict_file_read strict_file_list`

两档逐项断在登记前、提交后读取前、读取后回执前、回执后配对前。在固定根和版本上按页读取。核物理读取、尝试和唯一结果。无批准或派发许可，重启后设备证据仅作历史。

### a29 · T09-11 · `finish_read` · [45](../operations.zh-CN.md) · A45–47 S17–20

4 / 40 / 50 · `current ↔ revoked withdrawn root_changed replaced` · 前缀 `file_read file_list` · 切面 `before_first between_pages waiting before_return before_reuse`

在固定根和版本上按页读取。每个切点单改一项。阻止过期结果交回，不自动跟随新目标。重验现权后新查，原隔离不动。

### a30 · T09-12 · `finish_read` · [46](../operations.zh-CN.md) · A45–47 M141

6 / 12 / 14 · `current ↔ equal after spent late_old race_lost reboot` · 前缀 `file_read file_list`

首试固定尝试上限和时限。在固定根和版本上按页读取。在发起与结算处分别对照。另让 Main 的 turn.end 与本轮纯读竞争，核已结算复用或取消在先，未决写入另判。

### a31 · T09-13 · `begin_read` · [47](../operations.zh-CN.md) · A45–47 S18–20 X44,79–83

5 / 10 / 12 · `proven_pure ↔ program pipe special_file mixed unknown` · 前缀 `default strict`

两档均不得以探测改变目标，核实际副作用为零。已授权可生效操作另走独立入口，strict 逐次审批，原隔离仍有效。

### a32 · T09-14 · `finish` · [48](../operations.zh-CN.md) · E41–43 X46,54 T79–83

6 / 6 / 7 · `final ↔ isolation_missing no_version_guard missing_chain stale_final still_writing no_declaration`

在独立根用同一验收标准反复编辑。交付前缺条件禁止交付，之后缺证按原执行核查。中间产物虽合格仍不得代替定稿。

### a33 · T11-02 · `conscious_resolve` · [34](../memory.zh-CN.md) · T46–48 E41–43 W16,41

6 / 6 / 7 · `complete ↔ self_report task_only partial unknown report_missing old_snapshot`

保留含汇报条件的复合承诺。核每项交付和真实报告，补证后结算一次。旧快照不重开，迟到反证另留关联。

### a34 · T12-05 · `task_query` · [53](../memory.zh-CN.md) · T28

6 / 6 / 7 · `stable ↔ inserted removed changed moved revoked manifest_lost`

Task 跨页读取与更新交错。仅获权且快照仍有效才回原集合。核成员、版本和总数。等待前释放 SQL，失版从头查。

### a35 · T13-04 · `advance` · [62](../memory.zh-CN.md) · D38–44

4 / 4 / 5 · `below_limit ↔ at_limit no_foreground no_background busy`

持续写入叠加新旧轮和内置任务单槽争用。逐批核实际完成、最老等待、回执、WAL/CAS 增量和耗时。停止负载后核追赶，维护留后验。

### a36 · T14-04 · `main_accept` · [68](../operations.zh-CN.md) · M85 A65–82

4 / 8 / 10 · `authorized_existing ↔ new_effect widened_scope fake_master expired` · 前缀 `environment feedback`

环境和反馈不能新增授权。核本地发布与外发分别计证，恢复仅续合法范围。WP10 补 TIMER 与真实计划。

### a37 · A1-01 · `dispatch` · [18](../dispatch.zh-CN.md) · A68–82 E19 T79

12 / 24 / 26 · `current ↔ behind range_hole source_changed requirement_changed bad_scope stale_approval target_changed missing_capability unsatisfied stale_control busy spent` · 前缀 `start effect_tool`

全部通过时按当前输入上界签一次许可，核 Action、占用和业务机会。每次只撤一项，拒绝不消费，恢复后重读最新状态。

### a38 · A1-02 · `dispatch` · [19](../dispatch.zh-CN.md) · M85,103,107 A65–68

3 / 3 / 4 · `clear ↔ pause_accepted no_id_pause unparsed`

排队后放行前受理暂停。解析前重开，查待核和旧计划冻结。更正已生效不得恢复旧计划，按新要求重验。

### a39 · A1-03 · `dispatch` · [20](../dispatch.zh-CN.md) · M85,105 A65–68

3 / 3 / 4 · `excluded ↔ unknown unresolved incomplete`

输入早于建单，改成后建目标也要核。按现权证明不相交才解除，保留其余待核。

### a40 · A1-04 · `dispatch` · [21](../dispatch.zh-CN.md) · M105–109 A67–68

2 / 2 / 3 · `separate ↔ intersects cannot_exclude`

只改一侧范围，另一侧待核。核已证无关者实际完成，相交侧须独立补证。

### a41 · A1-05 · `dispatch` · [22](../dispatch.zh-CN.md) · A68–78 M111

3 / 3 / 4 · `exact ↔ one_behind interior_hole missing_source`

固定最新可能相关序号 n，测核对位 n−1、n、n 后另有无关输入，单独插空洞。补原件后按连续覆盖重算。

### a42 · A1-06 · `input_review` · [23](../dispatch.zh-CN.md) · M103–111

4 / 4 / 5 · `explicit ↔ ambiguous wrong_revision non_master wrong_scope`

两个潜在目标先均 NeedsDecision。Master 只暂停甲并明确排除乙。乙再过普通守卫，甲继续冻结。

### a43 · A1-07 · `assess` · [24](../dispatch.zh-CN.md) · M107–111 A65–68

3 / 3 / 4 · `prior_resolved ↔ prior_unresolved later_only closed_turn`

早更正、晚无关输入，先判后者。连续位不越过前项，补前项才前移。WP12b 另验只前移后台水位。

### a44 · A1-08 · `input_review` · [25](../dispatch.zh-CN.md) · M102,111 A67

3 / 3 / 4 · `atomic ↔ between_writes conflict revoked`

在核结与失效之间中断，验证回滚和冷开。两项都不可见或同时落地，不出现无待核仍可用旧授权。

### a45 · A1-09 · `dispatch` · [26](../dispatch.zh-CN.md) · A68–78 M111

2 / 2 / 3 · `same_set ↔ inserted_relevant inserted_unknown`

保持原行修订不动，读取后至事务复验前新增输入。复查集合和上界，先让出，裁定后重新计算。

### a46 · A1-10 · `reconcile` · [27](../dispatch.zh-CN.md) · A53,81–84 E55

3 / 3 / 4 · `stopped_absent ↔ delivered lost late_possible`

先提交许可再到更正。阻止后续效果，按原尝试核完整范围。未能排除迟发仅允许核查和止损，不重用旧许可。

### a47 · A1-11 · `advance` · [28](../dispatch.zh-CN.md) · E55 A81

2 / 2 / 3 · `clear ↔ after_start while_preparing`

内置 start 后插更正，再调实际工具。查原执行与启动记录仍在，核清后仅按原检查点继续。

### a48 · A1-13 · `task_control` · [30](../dispatch.zh-CN.md) · E33–37 A81–84

3 / 9 / 12 · `eligible ↔ pause_arrived stale_target authority_lost` · 前缀 `resume steer reply`

分别让每种控制可能促成效果。提交前暂停后仅按授权核查和止损。解除后查原控制与会话。

### a49 · A1-14 · `dispatch` · [31](../dispatch.zh-CN.md) · A37,68–82

6 / 6 / 7 · `unchanged ↔ hidden withdrawn correction_changed requirement_changed preimage_changed control_changed`

分别在准备与最后复验间变更，旧载荷不得派发。取新目标和最新原件，必要时重拟。

### a50 · A1-15 · `dispatch` · [32](../dispatch.zh-CN.md) · A37,68–82 X9–11

6 / 6 / 7 · `current ↔ role_removed settings_forbid scope_lost tool_missing executor_missing executor_unknown`

逐项撤销，缺能力与未知都不交付。补权限或能力后核当前版本再判。

### a51 · A1-16 · `dispatch` · [33](../dispatch.zh-CN.md) · A21–23,37 E19

7 / 21 / 24 · `granted ↔ pending denied expired revoked wrong_target wrong_payload consumed` · 切面 `before_commit after_commit_before_receipt after_receipt`

strict 只消费匹配的新操作批准。建单与 start 各验覆盖，旧批准不重复消费。外部平台审批独立，不能凭内部状态推断。

### a52 · A1-17 · `acquire` · [34](../dispatch.zh-CN.md) · S26–38

3 / 3 / 4 · `available ↔ root_busy target_busy fenced`

任一路冲突不得部分占用。共享桌面另按实际交互能力验证。取得原持有者解除风险的证据后再竞争。

### a53 · A1-20 · `dispatch` · [37](../dispatch.zh-CN.md) · A37,91 X54

3 / 3 / 4 · `conditional ↔ no_conditional_write cannot_bind_target stale_probe`

令就绪探测成功但实际条件写失效。交付前拒绝，已交付则核查。修复后重核端到端保证。

### a54 · A1-22 · `assess` · [39](../dispatch.zh-CN.md) · M87,99,103–107

3 / 3 / 4 · `whole_question ↔ added_pause truncated extra_instruction`

Provider 离线，整句“现在为什么停住了？”对照附加“今天先别发”。混合输入不能机械核结，Master 直接按范围裁定。WP10 再叠加到期。

### a55 · A1-23 · `assess` · [40](../dispatch.zh-CN.md) · M87–99

4 / 16 / 20 · `verified ↔ instruction missing_origin pending_reference wrong_binding` · 前缀 `chat_final chat_read_group question_final question_read_group`

闲谈或非模板问询，复用本轮 Saved 提案，核完整原文和后建目标。无额外工具、分类调用或续额。重放同一结论。

### a56 · A1-24 · `assess` · [41](../dispatch.zh-CN.md) · M89–107

9 / 9 / 10 · `complete ↔ absent_proposal missing_unit missing_original missing_basis repeated_unit wrong_turn wrong_object stale_revision stop_as_chat`

以完整清单和提交时证据复验。明确列未核范围，补证或 Master 裁定，不按模型自述解除。

### a57 · A1-25 · `assess` · [42](../dispatch.zh-CN.md) · M105–111

3 / 12 / 16 · `disjoint ↔ overlap unknown future_target` · 前缀 `park quota offline reboot`

自由文本待核，分别令原轮停放、耗尽额度、Provider 故障或重启。恢复从原步骤补核，另验直接人工路径无需模型槽。

### a58 · A1-26 · `assess` · [43](../dispatch.zh-CN.md) · M100–105

3 / 3 / 4 · `all_applied ↔ missing_correction same_scope_half freeze_failed`

新委托与旧更正同句。只按已证分句清理。旧许可冻结与更正同笔，不能用新建回执清其余项。

### a59 · A1-27 · `input_review` · [44](../dispatch.zh-CN.md) · M107–111

4 / 8 / 10 · `current ↔ outdated revoked withdrawn target_changed` · 前缀 `auto_first human_first`

交换自动和人工裁定顺序，保留当前依据。败者重查业务回执和范围，不覆盖已生效决定。

### a60 · A1-28 · `assess` · [45](../dispatch.zh-CN.md) · M101–107

3 / 12 / 16 · `proven ↔ absent_receipt wrong_target revoked` · 前缀 `work notice query addition`

分别检查登记、提醒、查询、追加。写入另验待批与失败，不得记 Applied。只核结不消费批准，已证不相交工作继续。

### a61 · A1-29 · `begin_read` · [46](../dispatch.zh-CN.md) · A43–47 X44,83

4 / 8 / 10 · `pure ↔ revoked hidden_effect missing_basis stale_page` · 前缀 `default strict`

两档分别查原件、续页和已接入的纯读探测。恢复后按当前版本新查，不越权复用旧页。

### a62 · A1-31 · `assess` · [48](../dispatch.zh-CN.md) · M89–105

5 / 5 / 6 · `all_units ↔ missing_cancel first_half repeated_id wrong_segmentation visible_subset`

中文、emoji、重复句和跨段条件。核 Input 全集，模型仅选 ID。新委托不清旧范围。补核冻结旧许可，已放行查原尝试。

### a63 · A1-32 · `dispatch` · [49](../dispatch.zh-CN.md) · M107–111 A84

4 / 4 / 5 · `excluded ↔ low_risk old_grant no_keyword timeout`

长工具组中插入未知文本。核下一让出点和 input_seq 诊断。可信命令另走正常入口。离线时由 Master 按范围解除。

### a64 · A1-33 · `authorize` · [50](../dispatch.zh-CN.md) · A81–84 S30

4 / 12 / 15 · `permitted ↔ revoked withdrawn missing_basis added_effect` · 前缀 `original verify mitigate`

全域待核下分别验证原文纯读、原尝试核查与纯止损。控制仍核适用批准，核查不得清待核或带新效果。

### a65 · A1-21 · `task_create` · [38](../dispatch.zh-CN.md) · M100,115 T27,37 A21–23

5 / 5 / 6 · `granted_match ↔ pending denied invalidated stale_decision already_consumed`

strict 在批准与建单之间掉电，重启查内容、修订、批准消费和创建回执。拒绝不建单，不把草稿当 Applied。无关任务仍可推进。

### a66 · A1-01 · `dispatch` · [18](../dispatch.zh-CN.md) · A68–82 T79–81

5 / 5 / 6 · `reserved_resume ↔ wrong_owner wrong_attempt no_longer_inflight duplicate_possible no_proof`

区分首次可用和已预占的在途续办。续办不能再签同一业务效果许可。第一次已经生效，先取原证。

### a67 · T07-01 · `dispatch` · [11](../operations.zh-CN.md) · A33–39 X23

7 / 14 / 16 · `bound ↔ wrong_attempt wrong_instance wrong_target wrong_digest moved restart uncertain_commit` · 前缀 `start control`

核派发许可一次性所有权。编译期已排除的复制留编译证据，运行时核绑定与重启不重建。证据冲突转核查。

### a68 · T07-04 · `acquire` · [14](../operations.zh-CN.md) · S17–20,26–36

6 / 12 / 14 · `stable_handle ↔ absolute outside link_alias swapped_parent folded_alias unsupported_addressing` · 前缀 `create existing`

在隔离测试根分别核新建和已存在目标。先取父身份、名称和已有实体版本，换根或置换后不得继续旧访问。

### a69 · A1-15 · `scope_revise` · [32](../dispatch.zh-CN.md) · S16–20

6 / 12 / 14 · `master ↔ not_master wrong_display stale_revision unknown_root invalid_program invalid_destination` · 前缀 `import expand`

仅 Master 按摘要和修订导入或扩大 Scope。核 ScopeChanged、原回执和撤权后旧修订不可新派发。换根时核旧占用仍在。

### a70 · T09-02 · `capabilities` · [36](../operations.zh-CN.md) · S18–20 X23,31,52

8 / 16 / 18 · `isolated ↔ root_unbounded home_visible temp_shared core_visible sibling_visible credential_visible services_open unapproved_network` · 前缀 `default strict`

只用隔离测试标记和无秘密材料。核有效边界，任何必需隔离缺证都不得交付。限制扩展后再次查本地与远端输入。

### a71 · T09-02 · `advance` · [36](../operations.zh-CN.md) · X27–48 A21

5 / 20 / 24 · `eligible ↔ not_in_role not_in_scope no_capability no_authority no_approval_path` · 前缀 `file_write program_run message_send request_input`

核内置角色最多八工具。分别检查可调用与真实批准路径，拒绝任务再委托、通知 Master 和读写 World。纯读另看两档核权。

### a72 · T09-02 · `advance` · [36](../operations.zh-CN.md) · X27–48

5 / 40 / 48 · `within_scope ↔ other_task main_private revoked version_changed partial_page` · 前缀 `log_list log_read file_list file_read` · 切面 `default strict`

前四个纯读工具各测首尾页及重读。撤权后不返回旧正文，换版重新分页。

### a73 · T09-03 · `advance` · [37](../operations.zh-CN.md) · X27–29,48 E41

7 / 7 / 8 · `complete ↔ wrong_criterion mismatched_reference missing conflicting repeated_error out_of_steps expired`

最终结构化结果逐检查项核对。首次错误留证，有限修复不重做工具。核任务授权材料仅作数据，下一请求带最新指导而非伪造指令。

### a74 · T09-04 · `start` · [38](../operations.zh-CN.md) · E18–23 X27–29

5 / 5 / 6 · `installed ↔ lost_signal lost_receipt stale_binding missing_checkpoint missing_source`

核启动、唯一初始检查点和待运行记录同笔，丢通知后按持久状态恢复。独立 TaskLog 与窗口，不重新 start。

### a75 · T09-05 · `reply` · [39](../operations.zh-CN.md) · E21–22,34,63–66

7 / 14 / 16 · `bound ↔ wrong_question stale_revision wrong_actor expired answer_lost duplicate other_wait` · 前缀 `before_dispatch after_dispatch`

派发前本地问题只回 Ready。派发后沿原回复路径，交付未知核原控制。分别比较取消与回答在先，不替答无关问题。

### a76 · T09-05 · `unblock` · [39](../operations.zh-CN.md) · E21–22,35

5 / 5 / 6 · `all_cleared ↔ dependency_left missing_checkpoint no_confirmation stale_scope superseded`

派发后的 Observe 与 Continue 分列。解除暂停不解除其他等待。没有合法接续依据只观察或给人工入口，禁另起执行。

### a77 · T09-06 · `finish` · [40](../operations.zh-CN.md) · E41–47 T38–42

7 / 7 / 8 · `all_proven ↔ effect_unknown process_unresolved control_pending missing_criterion partial_result failure_without_scope cancel_unconfirmed`

逐项证明效果、停机、控制和要求。承认失败需错误范围，取消需未派发或已停且取消成立。终结同时查反馈及占用。

### a78 · T09-06 · `task_control` · [40](../operations.zh-CN.md) · T29,38–42 E36

5 / 5 / 6 · `all_terminal ↔ active open_trigger stale_task repeated_request discontinued`

按 Task 修订停止新触发并列待核执行。关闭前后试旧触发与新触发，旧键只返原回执。终态不复活，需求实变须关联新任务。

### a79 · T07-09 · `dispatch` · [19](../operations.zh-CN.md) · A88–92 T85–89

14 / 14 / 15 · `verified ↔ not_reserved wrong_execution wrong_item wrong_rev final writing_stopped added_effect stale_predecessor predecessor_unsettled chain_gap late_risk stale_postimage conditional_missing approval_reused`

内置新动作必须逐项过守卫。外部核委托前协议保证和交付后实际凭据，不补本地动作。并发从同一前驱仅一次获准。

### a80 · T09-14 · `finish` · [48](../operations.zh-CN.md) · T85–91 E43,47

4 / 4 / 5 · `modified_stopped ↔ inflight missing_chain absent_no_late unknown_after_discontinue`

失败或取消后核已改且无后写才标已耗用，记录未交付原因。停止跟进后只按晚证处置机会，不重开执行。

### a81 · A1-21 · `task_create` · [38](../dispatch.zh-CN.md) · T27,37 M100

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · 前缀 `default strict` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。核唯一建单、来源核结、批准和引用。

### a82 · A1-08 · `input_review` · [25](../dispatch.zh-CN.md) · M102,107–111

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · 前缀 `apply exclude` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。核范围、修订和许可一并变化。

### a83 · T09-02 · `advance` · [36](../operations.zh-CN.md) · X31–48 A21–23

3 / 18 / 24 · `same ↔ changed fresh_equivalent revoked` · 前缀 `file_write request_input` · 切面 `before_commit after_commit_before_receipt after_receipt`

按上述三断点四重放规则跑全格。原工具结果只配对一次。

### a84 · A1-17 · `release` · [34](../dispatch.zh-CN.md) · S26–38 A51–53

6 / 12 / 14 · `safe ↔ wrong_holder running late_possible unproven root_active sibling_holder` · 前缀 `active fenced`

同一资源保留其他持有者。逐一移除风险，最后一项才 Released。新占用必须新建记录。

### a85 · A1-20 · `dispatch` · [37](../dispatch.zh-CN.md) · A37,39 X23

5 / 5 / 6 · `actual ↔ stale_root wrong_account changed_session bad_digest capability_expired`

先证据过关，再在交付前改变单项。已提交许可不复造，能阻断则取未交付依据，否则按原尝试核查。

### a86 · T09-02 · `advance` · [36](../operations.zh-CN.md) · X31–48 A21–23

4 / 16 / 20 · `default ↔ strict no_approval_route forbidden wrong_scope` · 前缀 `file_write program_run message_send request_input`

分别用写文件、已登记程序、消息测试渠道和登记问题。default 在已获权范围内直接放行。strict 对照匹配批准、拒绝及不得重用，核消费与归属。

### a87 · T09-02 · `program_run` · [36](../operations.zh-CN.md) · X40,44–46 S19

6 / 6 / 7 · `registered ↔ unregistered untyped undeclared arbitrary_command uncontrolled_effects outside_root`

使用批准的隔离测试程序，核进程令牌、目录、参数及可验目标版本。未声明影响或无法限制时禁止启动。

### a88 · T09-05 · `verify` · [39](../operations.zh-CN.md) · E29–37 X23,52–61

4 / 4 / 5 · `read_only ↔ mutating inaccessible wrong_session reply_lost`

查原会话目标，核查自身若可造成新影响另走获权动作。交付不明只追踪原控制，不撤回已有事实。

### a89 · T09-02 · `task_control` · [36](../operations.zh-CN.md) · X23,52 E29–37 A21–23

5 / 20 / 24 · `authorized ↔ wrong_role missing_source stale_scope changed_grant revoked` · 前缀 `default strict` · 切面 `delegate control`

Main 在两档分别委托和投递控制。strict 分开测试一次性内部批准，授权范围不因选择执行器而扩大。逐步强控制只走内置。

### a90 · T08-01 · `task_query` · [25](../operations.zh-CN.md) · T27–29,38 E18,20

4 / 4 / 5 · `earlier ↔ second_created wrong_trigger repeated_trigger fresh_task`

在已有一次执行的 Task 上查第二次创建边界。新成员仅在合法提交后可见，首个执行证据不变。

### a91 · T02-08 · `advance` · [42](../foundation.zh-CN.md) · E51 R79–84

3 / 3 / 4 · `commit ↔ rollback lost_reply already_saved`

以余量一开始，断在扣额与意图之间查回滚、提交后发送前及保存后配对前。每次取原回执和剩余量，发送未决不得补发。
