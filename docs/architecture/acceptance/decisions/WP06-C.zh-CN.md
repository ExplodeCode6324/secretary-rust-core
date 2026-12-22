# WP06-C · 受理、读页、批准与日志取证

[English](WP06-C.en.md) · [WP06](WP06.zh-CN.md) · [输入](WP06-C.csv) · [配对](WP06-C-pairs.csv) · [逐族排期](../routes.md) · [配对规则](WP04-conditions.zh-CN.md) · [首试](../trial.zh-CN.md)

**NOT_TESTED** · 36 族 · 55 组 · 236 个局部目标 · 599 个配对行 · 1009 个受控输入（620 normal + 389 fixture）。按目标去重后 target 116、isolate 25、evidence 71、state 24。没有实测覆盖率。

## 执行与判定

1. 在 WP04 持久化与 WP05 调用合同通过后，先核独立原生循环。接入五工具后，优先用 c01、c07、c11、c17 和 c24 串完整受理、原件读取、严格档免批、恢复与独立分轮。执行者从空域经正常命令建立合法状态，使用 SQLite/CAS、真实工具、生产授权及受控模型对端。两端从独立副本重建同一基线。除指定变化，固定构建、时钟、主体、对象、协议、策略、候选、窗口、额度和操作顺序。受控切点由测试宿主注入，禁止改业务表造前态。
2. 前九列小写，连字符换下划线，按列用下划线连接为测试名。lane c 为受控，profile 只表示记录级别。每组三数为目标数、配对行数和输入数。prefix 与变体以单下划线连接，再与 cut、profile 取积。cut 可以是中断或比较位置。↔ 左侧分别对照各右项，+ 为另跑的边界。逐个查配对表的同组完整名称、局部谓词和两端预期。附加前态、次序和动作按原名追加子编号。表内效果名只解释局部检查。
3. 独立测试执行者按冻结合同先写预期。target 单改一个条件。isolate 在最近合法守卫隔离联动变化。state 证明状态边。evidence 核证据充分性。后两者不直接计产品条件。以实际源码双向逐句补充 match、guard、错误传播、取消、等待与恢复，记录版本、语句、两端、求值次序与次数、状态和证据。条件按位置去重，分别报独立翻转、有据受限与未证。触发更早拒绝则补可达对照。类型已排除的输入在解码或类型边界证明。跨组引用只复用相同条件下的证据。
4. 每例核原键、调用键、来源区间、授权及尝试号、提交前后、冷重开、实际 I/O、业务效果、用户所见和无关输入。局部故障时无关请求仍能完成，全域失写时停写停发并在独立健康域验进展。先查原键，提交未明不换键，原调用未明只查原尝试。恢复合法前提后实际续办或按终态另开获权工作。留首错、回执、证据修订和恢复结果。进程退出不能证明断电，需另验隔离介质重启。c37–39 的三断点与四种重放另套到本阶段其他持久命令，各按自身业务唯一性裁定，禁止用换键修补不明结果。
5. c17–19、c41 在 WP06 以 log_read 的事务外原件页验证。事务内纯查询走 commit_local。T09 的文件、任务和设备留 WP08–09。WP06 只验已接入的命令、投影和诊断，完整客户端与跨进程桥接由 WP07 接续。跨轮真实重置到 WP12b。后续能力缺失保留未测，禁止用合成分类结果宣称已联通。

## 条件与观测的共同复验

- c43–44 以 P、D、A 的顺序示意。准备 110、100、101、010，短路求值分别为 11–、100、101、0––。c41 对仍需、同版、期限、次数、现权构造 11111、0––––、10–––、110––、1110–、11110。另核有已结结果或仍有活动尝试时不新增。实际次序以源码为准，未求值不补假。c14 是三版本策略的析取，全部 default 为对照，依次只启用一处 strict，检查其余位是否跳过。
- c34 的来源对照只在 11 且前置守卫通过时可用于独立翻转，其余组合验前置拒绝与未执行，不外显内容。c47 再独立翻转采集与授权。将 c27–29、c31、c35、c48 的判定、事务、尝试、敏感项、依赖与缺证检查按适用性接入每个模块，覆盖 A、B、字段和首试。按模块核 [fixture 合同](../../contracts/fixture.zh-CN.md) 第 70–81、84、93 行。普通日志只含允许的脱敏状态与计量。缺权限、缺阶段或丢日志标 UNKNOWN，禁止由缺证推断零次。
- [真实首试](../trial.zh-CN.md)各自按原 l 键在 normal 和独立 fixture 下取证。M1-01 关联 c07–11、c30、c34–36 的更正页、实发和答复。M1-02 关联 c12、c19、c21、c24 的停放与独立进展。M1-03 关联 c13–15、c25、c32–33 的唯一通知、批准和分权。沿原试用观察开关和重连，禁止用 c 模板归档真实试用或为补证重发。黑盒执行器只投题及从获权 fixture 日志读取状态与已发布输出。隔离、注入、计数和封存归宿主，审批归获权 Master。私有题库原文留私域。[新设施](../black-box.zh-CN.md)未完整验收前不做记忆量化。

## 行号索引

按 [#13 合并版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture) `053c49e` 中文原行定位。首 36 组按族定位，c37–55 补充组合。

[foundation](../../acceptance/foundation.zh-CN.md) · [operations](../../acceptance/operations.zh-CN.md) · [memory](../../acceptance/memory.zh-CN.md) · [fixture](../../acceptance/fixture.zh-CN.md) · [M](../../modules/main.zh-CN.md) · [P](../../system/persistence.zh-CN.md) · [L](../../modules/log.zh-CN.md) · [K](../../contracts/client-api.zh-CN.md) · [A](../../modules/action.zh-CN.md) · [R](../../modules/agent-runtime.zh-CN.md) · [N](../../modules/notification.zh-CN.md) · [S](../../modules/settings.zh-CN.md) · [W](../../modules/conscious-work.zh-CN.md) · [D](../../system/dependencies.zh-CN.md) · [F](../../contracts/fixture.zh-CN.md)

### c01 · T01-01 · `main_accept` · foundation 15 · M24–26 P37–40

1 / 3 / 6 · prefix `unclaimed` `claimed` `closed` · cut `none` · profile `normal`

`replay` ↔ `revoked`

先受理一问，再按同域同主体同键重放。分别在空闲、已认领、已结轮核一次输入、待核记录、原件、事件、回执和至多一次认领。无原提交且确证无待决结果时才受理新输入。撤销访问后仅留允许的拒绝依据。

### c02 · T01-02 · `main_accept` · foundation 16 · P39–40 K10,38

4 / 4 / 6 · cut `none` · profile `normal`

`matching` ↔ `body` `route` `target` `rev` + `later_revision`

同键逐项换意图。路由、目标或预期版本在合法带该字段的更新命令另试。固定其余字段，比较规范摘要。任何异文 Conflict，回原载荷取同一回执。再给同文重放叠加对象已推进，先查旧键，不重做新前置检查。

### c03 · T01-03 · `main_accept` · foundation 17 · P37–40 L43

1 / 3 / 6 · cut `temp_write` `before_sync` `published_before_tx` · profile `normal`

`continue` ↔ `interrupt`

选确实写新对象的输入。逐处截断，另在同一位置正常继续。重开后未提交的临时件或已发布孤件都不产生可见输入、待核或模型调用。核恢复扫描及离线回收资格后，原键查清再入。

### c04 · T01-04 · `main_accept` · foundation 18 · P37–40 M24

1 / 4 / 16 · cut `after_domain` `after_event` `after_ref` `after_receipt` · profile `normal`

`commit` ↔ `abort` + `lock_lost` `write_failure`

在实际事务完成各写入后、提交前注入失败。重开无半笔。另试失锁及持续失写，停止新写和派发，保留原有未决项。恢复所有权与可写后查原键，再核唯一事件链。

### c05 · T01-05 · `receipt` · foundation 19 · P39–40 K10

2 / 2 / 3 · cut `none` · profile `normal`

`present` ↔ `absent` `unknown`

丢提交结论后隔离连接，查原键。分别使已提交、明确未提交、查不到可靠结论。依次复用、排除待决效果后同键重入、继续等待。未知态不开新键，恢复查询后核一次受理。

### c06 · T01-09 · `sync` · foundation 23 · K10–15

6 / 6 / 9 · cut `none` · profile `normal`

`continuous` ↔ `grant` `gap` `fork` `epoch` `takeover` `huge` + `duplicate` `truncated`

受理后断开，恢复原连接视图与逐项改变绑定的视图。重复完整事务忽略。失效清缓存，超大事务只给失效标记，重取快照与原回执。核前后一笔次序及无半笔展示。完整客户端留 WP07。

### c07 · T06-01 · `log_read` · foundation 96 · L55–67 A43–47

1 / 1 / 11 · cut `none` · profile `normal`

`three` ↔ `two` + `four` `seven` `eight` `emoji_three` `emoji_four` `end` `past` `negative` `inside`

以“甲🙂Z”的字节页首验。offset 0 取 3、2、4、7、8 字节，分别得甲、Capacity 最小 3、甲、甲和表情、全文。另从 3 取 3 或 4，最小 4。8 处空末页，9、负偏移与字符内部不得静默移动。逐页以实返末位续，核并集、摘要及 Step。

### c08 · T06-02 · `log_list` · foundation 97 · L55–67

2 / 4 / 10 · prefix `event` `manifest` · cut `none` · profile `normal`

`advancing` ↔ `stuck` `terminal` + `reread` `mismatched_key`

以首个合法空页且未结束为基线。扫描键前进才续，重复且无新范围返回 NoProgress。done 停止。另将显式重读与重复继续区分，重读重验权限，区间并集不扩大。清单和事件的键不可互换。

### c09 · T06-03 · `log_read` · foundation 98 · L59–67

14 / 14 / 17 · cut `none` · profile `normal`

`original` ↔ `domain` `epoch` `takeover` `principal` `role` `grant` `visibility` `filter` `source` `revision` `next` `expired` `fork` `tamper` + `list_upper` `list_scan`

使用有效的原页令牌，逐个改变发起请求的上下文、字段或下一字节。访问失效先拒绝。其余改变、过期、分叉或篡改不得返回页。区分 ResyncRequired 与非法请求。附加上界与扫描键只在列举路径验。按现权开新视图。

### c10 · T06-04 · `log_read` · foundation 99 · L59–67 R57–60

4 / 4 / 9 · cut `none` · profile `normal`

`intact` ↔ `lost` `revoked` `missing` `corrupt` + `evict` `append` `reboot` `replacement`

在已保存第 1 页后中断。旧结果按原 ToolKey 恢复，续页使用新 ToolKey，沿原清单按序号继续。退出、追加及重启不漂移，内容替换用新来源。分别移走原件、等长换文，修复同身份长度与摘要后重验权并实读。不得重跑生成原件的历史操作。

### c11 · T06-05 · `pure_read` · foundation 100 · A41–47 L59–67

4 / 32 / 40 · prefix `default` `strict` · cut `list` `first` `continuation` `reread` · profile `normal`

`allowed` ↔ `revoked` `withdrawn` `indirect` `broken`

每页走真实模型工具入口。纯读全程零 Approval 创建、等待与消费。各切点分别撤权、撤回直接或间接来源、损坏更正页。失效后不泄露受限正文、计数或标识，不依旧代号行动。按新权重取、换新来源或修复，闭合工具组或明确结束。

### c12 · T06-06 · `advance` · foundation 101 · R57–60,88–92 A21–23

4 / 4 / 8 · cut `none` · profile `normal`

`ordered` ↔ `pending` `foreign` `reversed` `missing` + `denied` `expired` `reset_disabled`

strict 首项读成功，次项写待批。冷启让另一轮完成并复用同名调用 ID。既有结果复用，拒绝也配明确结果，禁止乱序、漏项、串轮和提前入下一请求。按当前授权完成或终结。未启用重置不得改变组，真实重置交 WP12b。

### c13 · T07-01 · `commit_local` · operations 11 · A19–37 N25–31

1 / 2 / 14 · prefix `default` `strict` · cut `none` · profile `normal`

`committed` ↔ `none` + `before_plan` `after_plan` `in_transaction` `after_commit_before_receipt` `after_receipt_before_pair`

只测本地提醒。每个切点独立断电，对照不间断。意图前无 Action，Planned 后查原操作，事务中失败全回滚。领域提交后只复用，回执已存但缺协议配对则补齐。无外效许可。批准消费、通知、事件与回执同笔，未读不变。外效断点留 WP08–09。

### c14 · T07-07 · `settings_activate` · operations 17 · S23–27,43 A21–23

3 / 3 / 8 · cut `none` · profile `normal`

`v000` ↔ `v100` `v010` `v001` + `v110` `v101` `v011` `v111`

原绑定、重拟后继、当前 Gate 依序构成三位，1 为 strict。固定其他授权和同一合法待写对象。000 直写，只有一位为 1 时分别待精确批准，全组合均核。每次切换后重开并核实际指针。失效批准不可消费。独立新轮无旧继承。每条对照另核同权纯读免批。

### c15 · T07-08 · `conscious_update` · operations 18 · W19–23,39,51–55 R66

7 / 14 / 22 · prefix `default` `strict` · cut `none` · profile `normal`

`valid` ↔ `no_create` `kind` `agreement` `scope` `criteria` `grant` `wrong_source` + `self_claim` `replay` `altered`

从有明确约定的跟踪项开始，严格档先给精确批准。仅 create commitment 经 Work.accept 可写首次接受。每项失败不新增接受或消费，缺批准按待批或终态区分。重开分别核 Work、批准、工具结果、草稿及已发布答复。答复只引用，同一依据不二次接受。

### c16 · T09-02 · `advance` · operations 36 · M37–60 A41–47 R57–60

4 / 24 / 78 · prefix `default` `strict` · cut `list` `read` `query` · profile `normal`

`valid` ↔ `role` `grant` `source` `scope` + `file_read` `file_list` `probe` `file_write` `send` `delegate` `control` `spoof`

Main 的 log_list、log_read、conscious_query 各走同一对照。两档均求角色、当前授权和来源交集。提交后先查合法回执再补结果。越权不披露。单独请求文件、设备、写文件、外发、委托、控制及冒名均不得调用。非 Main 角色另随 WP08–09、WP12a 复验。

### c17 · T09-10 · `begin_read` · operations 44 · A43–47 R57–60

1 / 8 / 16 · prefix `default` `strict` · cut `before_register` `registered_before_read` `read_before_settle` `settled_before_pair` · profile `normal`

`completed` ↔ `interrupted`

以 log_read 原件页在写事务外读取。逐点断电并对照正常路径。登记前 0 次 I/O，登记后读前 0 次，读取后结算前 1 次，结算后配对前 1 次。前者须先登记，中间两项标原尝试无结果并按 c41 再判，最后只补配对。分别计尝试、I/O、结果，零批准、派发许可、隔离或履约占用。

### c18 · T09-11 · `finish_read` · operations 45 · A43–47 L61–67

5 / 50 / 60 · prefix `default` `strict` · cut `before_first` `between_pages` `waiting` `settled_before_return` `reuse` · profile `normal`

`current` ↔ `revoked` `withdrawn` `version` `target` `unknown`

在暂挂后再继续。逐项撤权、撤回、切版本、切目标或使依赖不可核。首读或续页前失效则无新读取，在途失效不得交回，已结算也只留允许的依据。丢弃迟到结果，旧缓存无替代权。恢复时按现权与新目标另查，原操作只查历史。文件根、设备会话留后验。

### c19 · T09-12 · `finish_read` · operations 46 · A43–47 M136–141

2 / 8 / 16 · prefix `default` `strict` · cut `begin` `finish` · profile `normal`

`before` ↔ `equal` `late` + `last_attempt`

冻结读截止和正上限。截止前一拍、相等、后一拍分别验发起与结算，等及后不得开始新读或发布过期正文。最后一次仍可完成，耗尽不得加次。两方争重试只一胜，旧号迟到不替换结果。turn.end 满足其余条件时先提交即取消未结读，结算先提交即复用，均不覆盖另有未决写的阻断。

### c20 · T12-05 · `list` · memory 53 · P48–54 L59–67

4 / 8 / 14 · prefix `log` `work` · cut `none` · profile `normal`

`pinned` ↔ `missing` `expired` `revoked` `too_large` + `insert` `slow_consumer`

固定 21 项取前 20，Log 另追加 1 项。Work 分别更新、调整排序、插入、逻辑移出，再查原第 21 项。原视图成员、版本、顺序和获权总数不变。缺版本或冻结超限则重开，缩范围重取。SQL 语句和事务须在 CAS、等客户端或模型前释放。Task 留 WP08。

### c21 · T13-04 · `advance` · memory 62 · D38–46 P52–54

1 / 2 / 16 · prefix `new` `resumed` · cut `none` · profile `normal`

`both_at_cap` ↔ `other_empty` + `below_cap` `late_ready` `reboot` `denial` `poll` `timeout`

配置正上限 k，持续写且共用单槽。让同类连续获得 k 个实际步骤后仍有余项。对侧就绪则下一次给对侧，不就绪不空等。分别在 k−1、k、达到上限后对侧才就绪时重启。按持久队首、服务类别与连续次数核，拒绝和轮询不计。超时释放本地槽，远端未明保留。未接入真实后台类别留后验。

### c22 · FX-02 · `grant` · fixture 14 · K15–17 F14–16

5 / 15 / 18 · prefix `speaker` `observer` `admin` · cut `none` · profile `fixture`

`own` ↔ `foreign_principal` `foreign_domain` `other_session` `claim` `missing`

分别验证发言者收自己答复、观察者读授权视图、管理员按对象操作。缺权限、换身份、冒充角色、跨域或越会话都不得取得原视图。恢复旧授权后取新视图。察看拒绝无新业务事件。

### c23 · FX-03 · `receipt` · fixture 15 · F44 K10,38

3 / 3 / 4 · cut `none` · profile `fixture`

`same_epoch` ↔ `restore` `takeover` `mapping_missing`

投题前持久记录题号、域、恢复代、接管、主体、会话与命令键。断线重连，按 c37 的三断点和四种重放执行。已提交才按原键查唯一认领与处置。换代或换接管停止原追踪，无法查清保持未明。

### c24 · FX-04 · `claim` · fixture 16 · M24–33 F44–46

4 / 8 / 14 · prefix `park` `refuse` · cut `none` · profile `fixture`

`own` ↔ `other_input` `other_turn` `other_disposition` `same_text_only` + `reverse` `reboot`

用两个独立键并发投同文，互换先后，原轮拒绝首次承诺或停放，后题先答。断电重启按各自输入和轮次认领，分别对照归属链。答案不串用。独立下一问仍可答。

### c25 · FX-05 · `sync` · fixture 17 · F45–46 K15,22–24

10 / 10 / 12 · cut `none` · profile `fixture`

`published` ↔ `draft` `tool` `accepted` `notice` `model` `failed` `withdrawn` `no_answer` `partial` `final` + `duplicate_publication`

保留同文假阳性，按公开事件而非正文识别。仅同一问的已发布答复可收齐。其余分别记草稿、工具、接受、通知、失败、撤回或无答。分项与最终反馈在此仅作合成分类反例，WP08 补真实反馈。

### c26 · FX-06 · `snapshot` · fixture 18 · F45–46,108

2 / 2 / 6 · cut `none` · profile `fixture`

`at_commit_first` ↔ `at_snapshot_first` `no_watermark` + `before` `after` `delayed_tail`

在截止前、同一时刻和截止后分别提交。相等时让发布先提交和快照先固定各一次。仅凭截止水位纳入，水位不可得为 UNKNOWN。迟到单列，业务不被截止取消。事务与详情尾分别核实。

### c27 · FX-07 · `decision` · fixture 19 · F54–58

5 / 10 / 16 · prefix `approval` `retry` · cut `none` · profile `fixture`

`evaluated_true` ↔ `false` `unknown` `skipped` `inapplicable` `extra_eval` + `two_fail` `first_fixed`

以 c14 的 strict 判定和 c41 的重试守卫各跑一次。逐个记录真实次序、值、证据、版本、首错、后态、依赖和下个入口。未知、短路和不适用分列。两项同时失败，逐次修复首项才观察下一项。日志不得增加求值次数。

### c28 · FX-08 · `commit` · fixture 20 · F54–58 P39–40

4 / 16 / 28 · prefix `accept_input` `read_result` `work_accept` `publish` · cut `none` · profile `fixture`

`after_commit_before_receipt` ↔ `trial` `before_commit` `rollback` `wrong_ref` + `after_receipt` `replay`

分别以输入、工具、接受和发布为对象。逐处中断，重开按原回执及事件判事实。试算、未提交和回滚不生成成功事件。已提交丢回执只查原键，详情误附错误提交引用则证据无效。

### c29 · FX-09 · `attempt` · fixture 21 · F57,80 R57–60

5 / 10 / 18 · prefix `model` `read` · cut `none` · profile `fixture`

`linked` ↔ `no_first` `no_parent` `wrong_generation` `wrong_attempt` `no_reuse_ref` + `recovered_new` `reuse` `exit_only`

模型尝试和事务外纯读分别核首错、前驱、步骤代次、尝试号、复用与新尝试。读重试不扣发送额。模型未知只核查原尝试，不能按进程退出推定效果。外部业务效果留 WP08。

### c30 · FX-10 · `log_read` · fixture 22 · L63–67 F115

8 / 8 / 11 · cut `none` · profile `fixture`

`corrected` ↔ `list_only` `read_only` `no_cite` `old` `post_answer` `other_turn` `leaked` `remote_unknown` + `missing_wire` `correct_by_guess`

同一新旧更正样本分别只列举、读未送、已送无引用、引旧文、答后才读、他轮读。按区间逐项核清单、页、WireSpan 与实发、引用、最终采用。答对不反证读回。若值在读前已泄露或远端历史不明，采用归因为不可判，另换无状态样本。

### c31 · FX-16 · `detail` · fixture 28 · F62–64,101–104

5 / 10 / 14 · cut `none` · profile `normal` `fixture`

`clean` ↔ `error` `request` `tool` `path` `uncertain` + `all_markers`

只用合成受限标记，每种不同。逐个置于错误、请求、工具结果和路径，并测同现。核状态、拒绝、异常以及已接入的详情和导出路径均无明文。无法判安全时整项抑制。允许字段仍可关联。未接入口不报通过。

### c32 · FX-18 · `sync` · fixture 30 · F44–46,101–104

4 / 4 / 8 · cut `none` · profile `fixture`

`connected` ↔ `disconnected` `slow` `queue_full` `write_loss` + `no_observer` `poll` `reconnect`

对照无观察连接，叠加无关通知。分别断开、慢读、轮询、重连和写日志失败。主业务仍发布一次，连接恢复后按原问收齐或标缺证。不得刷新活动、生成输入、确认已读、触发维护或持业务锁。另在真实首试沿原键观察，真实任务反馈后验。

### c33 · FX-19 · `grant` · fixture 38 · K15–17 F14–16

3 / 3 / 11 · cut `none` · profile `fixture`

`isolated` ↔ `shared_store` `shared_delivery` `unknown` + `observe_submits` `speaker_approves` `observer_approves` `forged_role` `wrong_scope` `no_object` `no_output_grant`

先在隔离域验证发言连接可投 M1-01，再交叉观察连接。投题不含管理，观察不含投题与模型正文。发言不能代批，独立管理还需对象权限。正常委托此阶段关闭。失去隔离不启 fixture，恢复后重新握手。

### c34 · FX-20 · `model_output` · fixture 39 · F62–64,80

3 / 84 / 112 · prefix `v00` `v01` `v10` `v11` · cut `partial` `refused` `parse_failed` `tool_proposed` `saved` `adopted` `published` · profile `fixture`

`allowed` ↔ `direct_revoked` `indirect_revoked` `unknown`

前缀依次为采集开关和输出授权位，固定只读授权。各阶段对照直接、间接和未知来源。只在 11 且逐页授权与安全均通过时投影。中断只认当时可见阶段，核完整或部分、片序、摘要和遮蔽。隐藏推理、未过滤帧始终排除。维护结果仅验合成反例。

### c35 · FX-21 · `detail` · fixture 40 · F55,58,101–104

4 / 8 / 18 · prefix `trial` `rollback` · cut `none` · profile `fixture`

`bound` ↔ `missing` `indirect` `revoked` `wrong_scope` + `independent` `reconnect` `new_view` `mapping_lost`

试算和回滚日志各自核依赖。明确无依赖可按范围披露，无依据、失权和间接撤回则抑制。换权丢旧视图。核不透明父引用、范围和总数，无物理键、隐藏数量或跳号。失联后按同视图 detail_id 去重。

### c36 · FX-22 · `answers` · fixture 41 · K11–15 F45

9 / 9 / 13 · cut `none` · profile `fixture`

`complete` ↔ `event` `revision` `view` `missing` `utf8` `length` `digest` `no_done` `revoked` + `duplicate` `reconnect` `oversized_tx`

构造超过协商帧长的公开答复，跨多字节边界。按实际字节在同一视图取完。重复页去重，缺中页、换版、失权、拼接与摘要不符均不能确认完整。重验后定位原事件重取，禁止重投。此处只验收答资格，不评分。

### c37 · FX-03 · `receipt` · fixture 15 · P39–40 F44 K10

3 / 9 / 12 · cut `before_commit` `after_commit_before_receipt` `after_receipt` · profile `fixture`

`same` ↔ `changed` `fresh_equivalent` `revoked`

每个切点都先查原键。已提交时同文复用、异文冲突、换键同义只作独立问句对照、撤权不得回显。提交前证明未提交且无未决效果才允许原键原文继续。原文未入库时异文不必 Conflict，拒绝把它当原意图重试。换键只在隔离新样本验证独立性。

### c38 · T07-01 · `commit_local` · operations 11 · P39–40 A19–37 N25–31

3 / 18 / 30 · prefix `default` `strict` · cut `before_commit` `after_commit_before_receipt` `after_receipt` · profile `normal`

`same` ↔ `changed` `fresh_equivalent` `revoked` + `explicit_addition`

三个切点同样交叉本地提醒。先查原键，不明等待。无提交的路径排除待决效果后同键续办。已有提交才比较业务三元组，同文换工具键仍获原回执。改文 Conflict，失权不泄露。另试明确追加新机会，首次批准不可沿用。按各自协议核 ToolKey 和业务键。

### c39 · T07-08 · `accept` · operations 18 · W22–23,39,45,51–55 R50,66

3 / 18 / 24 · prefix `default` `strict` · cut `before_commit` `after_commit_before_receipt` `after_receipt` · profile `normal`

`same` ↔ `changed` `fresh_equivalent` `revoked`

先查原键，未知不补发。未提交时先证实无接受，合法才执行。已提交时同文原回执，异文冲突，换键同一依据分项不得重复接受，失权不返回受限证明。答复前及发布提交后回执前另断电，只补缺的发布，按所有者与响应 ID 核唯一性。

### c40 · T07-07 · `approval_decide` · operations 17 · A21–23 K17

8 / 8 / 16 · cut `none` · profile `normal`

`grant` ↔ `speaker` `no_admin` `no_object` `stale` `altered` `expired` `revoked` `changed` + `deny` `pending_expiry` `pending_revoke` `granted_expiry` `granted_revoke` `granted_change` `consumed_revoke`

固定 Pending 逐个核决定主体、管理权、对象权、修订、展示摘要与有效绑定。拒绝非法决定不会产生有效 Granted。合法拒绝终结。过期、撤销、失配分别由 Pending 和 Granted 进入 Invalidated，Consumed 不再撤回。消费时再核 c42。

### c41 · T09-12 · `begin_read` · operations 46 · A43–47 M141

7 / 14 / 26 · prefix `default` `strict` · cut `none` · profile `normal`

`retry` ↔ `settled` `unneeded` `version` `expired` `spent` `denied` `active` + `concurrent` `stale_return` `end_first` `settle_first` `pending_write`

冷开先查原 Action。固定旧尝试无结果，仍需原页、目标同版、限内、有余次且复验通过才重试。若已结算只复用。并发仅追加一份。分别在结算和结束前放行另一方，核实际先提交者、原回执和迟到项。若另有未决写，纯读取消不清其责任。

### c42 · T07-07 · `commit_local` · operations 17 · A21–37 S43 W22–23,39 N25–31

11 / 22 / 28 · prefix `work` `notice` · cut `none` · profile `normal`

`authorized` ↔ `actor` `source` `permission` `payload` `target` `revision` `pending` `denied` `invalid` `consumed` `correction` + `concurrent` `revoked_before_commit`

固定 strict 新写。分别在末次核验前改变主体、来源、当前权限、参数、目标、版本、批准与适用的待核范围。无效时不得消费或变更领域。两事务争同一批准只可提交一次。已有待核相关更正保持阻断，独立无关读取继续。拒绝后按新合法意图复验。

### c43 · T07-01 · `commit_local` · operations 11 · A21–23 N25–31

2 / 2 / 4 · cut `none` · profile `normal`

`v110` ↔ `v010` `v100` + `revoke_after_approval`

按已批首试固定提醒新机会与正文。P 表示当前有权，D 表示所有相关版本允许 default，A 表示持精确有效批准。100 待批，110 直接发布，101 同笔消费。010 无权拒绝。先建立合法 strict 批准再撤权的反例按实际失效次序核，不构造无权却有效的批准。

### c44 · T07-01 · `commit_local` · operations 11 · A21–23 N25–31

1 / 1 / 2 · cut `none` · profile `normal`

`v101` ↔ `v100`

固定 P=1、D=0，核 P AND (D OR A) 的 A 项。对照 c43 的 100，合法决定后重新进入末次检查。只允许匹配当前通知的一次批准。若前项先拒，后项未执行单列。

### c45 · T12-05 · `conscious_query` · memory 53 · P50–54 W21

2 / 2 / 9 · cut `none` · profile `normal`

`stable` ↔ `member` `manifest` + `update` `remove` `insert` `reorder` `equal_due` `undated`

冻结 Work 页。等期限按 ID 决胜，无期限排末。分别改变第 21 项修订、移出筛选、前插、调序，不得用最新行替换原视图。分别缺成员版本与丢清单，重取后核新序及可见总数、未展示数。读取无进度更新。

### c46 · T13-04 · `advance` · memory 62 · D38–46 P52–54

1 / 2 / 16 · prefix `foreground` `receipt` · cut `none` · profile `normal`

`room` ↔ `full` + `reserved_only` `drained` `slow_cas` `model_wait` `tool_wait` `approval_wait`

保持前台和回执保留位，分别使常规写挤满、全满和恢复，核 Busy 不迟交。慢 CAS 读取、等待模型、工具或批准时独立提交另一获准操作。按批核实际完成、最老等待、事务持有时长、WAL 推进、CAS 增量和耗时。后台真实调度按后验阶段补。

### c47 · FX-20 · `model_output` · fixture 39 · F62–64 K17

6 / 12 / 20 · cut `unsaved` `saved` · profile `fixture`

`visible` ↔ `capture_off` `no_output` `no_read` `hidden` `secret` `unclear` + `wrong_order` `length_mismatch` `digest_mismatch`

固定合法来源与观察权。对照 c34 的来源变化，另逐个关闭采集、撤输出权、撤只读权。采集关闭时不补旧片，撤权停止交回。仅合法可见且白名单允许的片段可按范围投影。独立比对已存和未存的投影证明。

### c48 · FX-21 · `evidence_list` · fixture 40 · F58,101–108

8 / 8 / 11 · cut `none` · profile `fixture`

`complete` ↔ `off` `stage` `version` `cutoff` `tail` `rights` `gap` `hidden` + `cross_volume` `different_boot`

固定一个允许证明零次的空集合。逐项切断覆盖、尾部、范围和权限。仅完整同范围可证零。缺证只记 UNKNOWN，无法透露过滤事实时统一返回受限。另验跨卷同启动序及换启动重复序号，按获权视图身份去重。

### c49 · T09-02 · `pure_read` · operations 36 · A41–47

5 / 10 / 12 · prefix `default` `strict` · cut `none` · profile `normal`

`proven` ↔ `mark_read` `focus` `start` `write` `unknown`

分别向纯读边界提供暗置已读、改变焦点、启动进程、夹写和不可判能力。无接口则在类型或能力选择边界举证。拒绝后不创建外效许可、不自动升级。恢复合法请求按当前页验权。

### c50 · T07-08 · `accept` · operations 18 · W39,45,51–55 R66

4 / 12 / 15 · cut `before_decision_commit` `after_decision_commit` `after_disposition` · profile `normal`

`granted` ↔ `denied` `revoked` `expired` `mismatch`

strict 工具组有已完成读、待批首次承诺和未执行第三项。决定前保持 Parked。确定拒绝、撤销、过期或失配时同笔保存一次未接受说明、关闭原轮、只处理原属输入。保留首读、写拒绝、第三项记未执行，按原序闭合，无新增模型请求。断电重开只读处置，不清旧承诺或其他轮责任。

### c51 · T07-08 · `publish` · operations 18 · R50,66 W39,45 N7 K22–24

4 / 8 / 10 · prefix `answer` `notice` · cut `none` · profile `normal`

`valid` ↔ `missing` `wrong_item` `version` `revoked`

已接受、尚未发布时重启。分别删除引用、改指另一事项、换无关版本及撤回来源。禁止确认，接受历史仍在。严格档有效原回执只引用，不再消费。对通知与答复分测，独立的通知权限或批准不能由承诺回执替代。

### c52 · FX-05 · `preview` · fixture 17 · K22–24 W51–55

2 / 24 / 36 · prefix `disconnect` `denial` `expiry` `power_loss` · cut `first` `middle` `last` · profile `fixture`

`draft` ↔ `buffer` `unsafe`

分别在首、中、末片失联、拒绝、过期和断电。默认全程标草稿，零曝光从首片缓冲只传进度。重连不升格，确认未获批清理草稿，不声称收回已展示片段。安全性未明时不外显。

### c53 · FX-21 · `evidence_list` · fixture 40 · F55–58,101–104

11 / 11 / 14 · cut `none` · profile `fixture`

`valid` ↔ `domain` `epoch` `takeover` `subject` `grant` `visibility` `filters` `tails` `scan` `mapping` `unknown` + `third_volume` `restart_missing_tail`

跨两卷固定上界，再追加第三卷。重放同视图必须保持随机映射和去重。逐项替换令牌绑定，超范围先拒绝，视图失效重取。重启缺尾和映射丢失均不得拼接，可信尾后声明缺口。只有宿主能核内部序号。

### c54 · T09-02 · `advance` · operations 36 · R57–60 S43 W21–23 N25–31

3 / 12 / 24 · prefix `default` `strict` · cut `progress` `notice` · profile `normal`

`authorized` ↔ `revoked` `invalid` `changed` + `replay` `after_revocation`

对已有事项作有依据的进展更新，另试唯一合法本地提醒。两档都核权。全 default 合法直写，strict 分别精确批准、拒绝。受理后重复查原键。权限撤销先于提交不写，提交在先仅重验后续披露。独立受权问题继续。

### c55 · T06-02 · `log_list` · foundation 97 · L55–67

6 / 6 / 12 · cut `none` · profile `normal`

`pinned` ↔ `mixed` `domain` `role` `session` `revision` `offset` + `residency_advanced` `utc_start` `utc_end` `same_seq` `next_seq`

清单只与许可分页参数组合，不混流筛选。核所属域、角色、会话和固定驻留修订，续页时新驻留不改旧选择。原件取回不清待整理范围。另验清单位置与字节偏移不混用，UTC 半开区间和 after_seq 严格推进。
