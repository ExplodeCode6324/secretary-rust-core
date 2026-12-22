# WP05-A · Call 派发、恢复与用量

[WP05](WP05.zh-CN.md) · [English](WP05-A.en.md) · [Runs](WP05-A.csv) · [Pairs](WP05-A-pairs.csv) · [WP04](WP04-conditions.zh-CN.md) · [WP03](../../../fix/2026-12-21-issue5-wp03/trials.zh-CN.md) · [T01–T05](../foundation.zh-CN.md) · [T12](../memory.zh-CN.md)

**NOT_TESTED** · 39 / 171 / 319 / 567 · 分组 / 局部配对目标 / 配对行 / 运行行 · evidence 2, isolate 99, optional 7, state 53, static 1, target 9

按 Core 45470b6 的原文行号查 · [P](../../modules/provider.zh-CN.md) · [F](../../contracts/fields-runtime.zh-CN.md) · [D](../../system/persistence.zh-CN.md) · [R](../../system/recovery.zh-CN.md) · [C](../../modules/context.zh-CN.md) · [S](../../modules/settings.zh-CN.md) · [A](../../modules/agent-runtime.zh-CN.md) · [K](../../contracts/client-api.zh-CN.md) · [M](../../contracts/measurement.zh-CN.md)

独立测试执行者先在受控端核 b07、b26、b31、b34 和 a12–a13，再经授权演示真实 a01，随后核 a17–a18、a25 和 a31–a32。按 WP03 第 7–8、17–20 行，lane 为 l 的 a01 走真实服务，其余 c 走受控对端。均经生产 Call、适配器、真实 Store 与冷开。只验协议与系统行为，不做记忆量化。测试宿主准备合法前态、时钟、故障、隔离副本及接收见证。fixture 须已获准、隔离并分权。benchmark 执行器只投题和从授权日志读取状态及已发布答复。

- 各组三数为局部目标、配对行、运行行。variant 前缀、cut、profile 取笛卡尔积，缺省无前缀、none、normal。cut 在帧例表示位置。↔ 依次单改，+ 为边界或复验。按 WP04 规则由前九列生成测试名，两端须同组、同维度、不同变体。按 pair_id 去重，分类沿用 WP04，状态、取证与静态对照不直接计运行期条件。a06 分块和 a08 仅在生产支持时适用。
- 独立副本固定授权、有效窗口、工具和计量，交互用检查点，维护用冻结段。默认 retry_limit=1，初始可发两次，UTC 准备时刻 t，截止 t+1000 ms，能力比截止更晚到期。单测能力时将截止移远。每个边界用可表示的一拍。受控对端记请求体、顺序和次数，另核本地发送。实服远端不可见项标 UNKNOWN，不能用许可数代收件数。私有证据保存首错、原槽、原件、修订、尝试、扣额、余额、用量与停止原因，普通日志不写正文和认证。
- 每次对照操作前、提交后与冷开状态。当前尝试在 Sending 和 Uncertain 必有，仅 Saved 有成功引用，仅 Closed 有处置。局部故障保留人工查询并让独立合法步骤实际完成。全域失写停新派发，在独立健康域核可用。提交未明隔离原连接，先查原键或槽和尝试，证实未提交且无未决外效才可重入。修复后实际走可行恢复到可见结果，终态仅复用、附证或另立获准工作。进程退出不代断电，后者须隔离设备、同步与重启证据。
- P21–32 的布局、预算与 inspect 细项由并列清单验证。P34 的投影细项随观测检查。WP05 只核现有生产边，未接入留 NOT_TESTED。WP06 补真实轮、工具与发布，WP07 补离线恢复与应用入口，内置任务与维护等所有者接入时再跑。P5 的外部 Agent 内部调用不可推断。不得为制造合法前态绕过生产约束。

## 拿两端核实际求值

a14 取 `proven ∧ transient ∧ attempts_left ∧ before_deadline ∧ backoff_elapsed`，固定其余守卫通过。对照 transient 为 11111。no_proof、auth、spent、late、too_early 分别预期 0––––、10–––、110––、1110–、11110。a04 与 a05 各固定另一个期限有效，双过期另记实际短路。a26 对每代查 `attempt_history_complete ∧ debit_history_complete ∧ no_intent ∧ zero_debit`，前两项缺证不能推导后两项。a28 任一阻断都不换代，先固定全无阻断再逐一置位。

记录实际文件、函数、语句、分支、求值顺序、跳过项、状态边和测试名。短路的 – 不算假，错误、未知与未接入分列。联动时在真实局部守卫另找合法独立翻转，否则留约束依据或缺测。逐句反查未列判断补对，不以输入数代替覆盖率。独立校验时从 routes 重取词根，重建唯一测试名，查每个配对的两端和每组计数，再用接收端、私有原件与重开回执交叉核实。

## 先给 Master 看一次真实保存与复用

### a01 · T02-02 · `save` · P21–24,42–43,54 R23 F14–18 M5

`live` × cut (`after_save`) · 0 / 0 / 1

获准后用真实服务、真实编码和流式端点发一条无工具短问。核出站一份、完整帧、原停止原因、可见输出和逐字段用量。Saved 提交后、交付前杀进程，冷开按原槽取回同一响应。出站与扣额都不再增加。非成功走 a14、a17–a20，禁止为补成绩重发。

## 槽、期限与原件

### a02 · T02-01 · `prepare` · P5,21–24,40 F13–16,36

`same` ↔ `wire`, `endpoint`, `settings`, `instructions`, `tools`, `context`, `budget`, `inspection` · + `new_role`, `new_owner`, `new_ordinal`, `new_generation`, `first` · 8 / 8 / 14

冻结同槽，逐一换有效绑定，另测等长异文。仅全同命中旧请求，零新增扣额。首次同笔落检查点或维护段、策略、计量与请求。分别变角色、所有者、步号、代次核不同合法槽和前驱，不允许从新 ID 绕过旧槽。

### a03 · T02-11 · `prepare` · P56 S33 F15

`valid` ↔ `missing`, `zero`, `negative`, `unrepresentable`, `overflow` · + `exact_fit` × variant (`main`, `task`, `maintenance`) · 5 / 15 / 21

以 1000 ms 为有效例，测试值依次为省略、0、−1、目标类型上限加一、距 UTC 上限只剩 999 ms。精确可加到上限也核。记录首次准备时间、上限与 0 次。

### a04 · T02-11 · `begin_send` · P41–42,56,62 S33 F15

`before` ↔ `equal` · + `after`, `unresolved_timeout` × variant (`main`, `task`, `maintenance`) · 1 / 3 / 12

从未派发，依次用 deadline −1、0、+1 ms。等于和之后均关旧槽，登记等待，保留认领。另用已提交未明的尝试超时，转核查。

### a05 · T02-01 · `limits` · P21,28 F36

`before` ↔ `equal`, `unknown`, `unsupported` · + `after`, `missing_required`, `optional_unknown`, `refreshed_ok`, `refreshed_layout`, `refreshed_budget`, `refreshed_wire` × variant (`assembly`, `commit`) · 3 / 6 / 22

分别在装配与发送事务内测 valid_until −1、0、+1 ms 和缺失。发送检查在试装成功后推进时钟。未声明所需能力停，未知可选能力不用。刷新后重过布局、预算、原件，失配按原槽处置重拟，不重置尝试或期限。

### a06 · T01-12 · `read` · P23–24 D44–46,58–61 F14

`pinned` ↔ `changed_template`, `shared` · + `offline_copy`, `offline_gc` × variant (`whole`, `chunks`) · 2 / 4 / 10

固定模板后另改默认模板，保留原绑定。重开逐字节核长度、摘要、计量、Span 与实际许可。另查共享引用、独立新增字节与读时。合法脱机清理保留在用件；备份副本只读不发。

### a07 · T01-13 · `read` · P23–24 D44–46 R11 F14

`intact` ↔ `missing_object`, `length`, `digest` · + `repair_revoked`, `repair_authorized` × variant (`whole_unsent`, `whole_committed`) · 3 / 6 / 12

只损坏隔离副本。改长度声明，摘要试等长异文。缺件列反向边，不标完整备份，不先发头部。按原身份修复复验；未发重核现权，已提交先查原尝试，均不因修复恢复权利。

### a08 · T01-13 · `read` · P23–24 D44–46 R11 F14

`intact` ↔ `missing_part`, `missing_manifest`, `order`, `part_length`, `part_digest`, `total_length`, `total_digest` · + `repair_revoked`, `repair_authorized` × variant (`chunks_unsent`, `chunks_committed`) · 7 / 14 / 20

只损坏隔离副本。改长度声明，摘要试等长异文。缺件列反向边，不标完整备份，不先发头部。按原身份修复复验；未发重核现权，已提交先查原尝试，均不因修复恢复权利。

## 派发与提交

### a09 · T02-01 · `begin_send` · P21–24,56,58 F37

`eligible` ↔ `stale_rev`, `unauthorized`, `withdrawn`, `changed_version`, `changed_budget`, `missing_tool`, `checkpoint`, `settings`, `parked`, `earlier_pending`, `earlier_saved` · + `resume_match`, `closed_allows`, `closed_forbids` · 11 / 11 / 15

试装至提交间单改。逐项核旧体零发送、零扣额。停放原槽禁止许可，合法恢复才推进。已存按原版本解释。变化时复验完整前驱和原处置。

### a10 · T02-03 · `begin_send` · P41,56 F15,37

`room` ↔ `no_owner_credit`, `no_attempts` · + `both_empty`, `saved_no_credit`, `replenish` × variant (`main`, `task`, `maintenance`) · 2 / 6 / 18

单次上限与所有者额度独立耗尽。前者须有未受理证明；后者保留有效 Prepared 与 Saved，Call 不补额。核授权、余额、实耗，合法续额只解除额度等待。

### a11 · T02-02 · `send` · P5,23–24,42 F16,37

`bound` ↔ `other_attempt`, `other_target`, `other_body`, `reused`, `restarted` · + `redirect`, `sdk_drop`, `before_commit` · 5 / 5 / 9

许可只在提交后移交一次，核尝试、目的地和字节。重复消费用真实类型的编译拒绝或实际守卫。注入重定向和 SDK 瞬断，核第二目标及重复包为零；动态认证不落日志。

### a12 · T02-02 · `commit` · P40–46,54 D40 R9,22–23 F36–38

`confirmed` ↔ `ambiguous` × variant (`prepare`, `begin_send`, `save`) × cut (`before_commit`, `after_commit`) · 1 / 6 / 12

对照在指定边已知提交结果，另造结果不明。分别断在提交前、提交后回执前。重开核原槽、尝试或响应。准备同笔查引用，发送同笔查扣额与唯一序号，保存同笔查响应与停止原因。已提交未传输也不能重造许可，保存前已送达先核查。

### a13 · T02-02 · `recover` · P42–46,54 R23 F16–17

`saved` ↔ `sent`, `intent_only` · + `before_intent`, `received_unsaved` · 2 / 2 / 5

意图前断电零出站。意图后在交付前、已送出、收到完整响应但未保存、保存后工具前分别断电。判据为零、核查或复用，核原尝试号、远端 ID 可缺、扣额和原工具意图。

## 失败证据、竞争和恢复

### a14 · T02-03 · `begin_send` · P41–46,56 F15–16,37–38 R12

`transient` ↔ `no_proof`, `auth`, `refusal`, `capacity`, `too_early`, `late`, `spent`, `revoked`, `no_credit` · + `past_backoff`, `past_deadline`, `retry_zero`, `second_failure` × variant (`direct`, `reconciled`) · 9 / 18 / 28

唯一正例在确证瞬时未受理且退避届满时以同体发第二次，另测刚过退避。到期相等和之后均禁发。核第二次的新尝试号、原首错、上界及剩余额度。失败后修凭据不复活终态。

### a15 · T05-06 · `lookup` · P44–46 C124 R12

`capacity` ↔ `ambiguous` · + `reserve_repaired`, `segment_repaired` · 1 / 1 / 4

保留拒绝原件与实发摘要。单独调预留或分段使瓶颈解除，复验计量及授权后才允许合法新槽。未明先核原尝试，不得以换体绕过。

### a16 · T05-06 · `prepare` · C124 P56

`improved` ↔ `unchanged`, `id_only`, `reboot`, `no_fit`, `exhausted`, `corrections_spent`, `wait_expired` · + `input`, `protections`, `capability`, `health`, `budget`, `segment`, `page` · 7 / 7 / 15

冻结版本化装配、纠错和等待限额，核重启与无关 ID 不重置。逐项制造真正可用的新输入修订、保护集、能力、健康、预算、分段、页位，再试装；仍超限不发。

### a17 · T02-04 · `save` · P45–48,56 F16–17,38 R12

`complete` ↔ `broken`, `missing_end`, `cancel_unconfirmed`, `timeout`, `restarted` · + `before_frame`, `mid_text`, `mid_args`, `confirmed_cancel` · 5 / 5 / 10

已送达，分别在首帧前、文本中、参数半截和等待终帧时断开。禁止执行片段和自动重发。确认取消可结束等待，费用未证仍未知。重开见 Sending 先核查。

### a18 · T02-04 · `lookup` · P21,45–46,56 F16–17,38

`matched` ↔ `wrong_attempt`, `incomplete`, `ambiguous`, `unavailable`, `query_failed` · + `missing_remote`, `after_deadline`, `no_credit`, `proven_unaccepted`, `duplicate`, `conflict` · 5 / 5 / 12

从 Uncertain 查询同一次。缺查询能力展示人工处置。缺远端 ID 不等于未受理。过期或额度耗尽仍收匹配证明，只有确证未受理回 a14 检查。重复成功复用，冲突只留证。

### a19 · T02-04 · `abandon` · P46 R12,16

`explicit` ↔ `implicit`, `other` · + `late_response`, `independent_grant`, `save_first` · 2 / 2 / 6

仅 Master 明示放弃未知才关槽。保留未知费用、结果和关联 Action 未决，后到响应只附证，独立新授权不清旧依赖。另让保存先胜竞争，不覆盖 Saved。

### a20 · T02-04 · `preview` · P34,48 F17,37

`visible` ↔ `hide_all`, `hidden`, `ambiguous`, `revoked` · + `partial`, `original_reader`, `protocol_reader` × profile (`normal`, `fixture`) · 4 / 8 / 16

先发无敏感词首帧，再混入内部推理与可见帧。逐帧查预览标签与权限。普通原件权不含原帧；预览、Log 工具、导出、答复和日志均不得泄露。fixture 另核获权投影、缺口及工具意图与发布之别。

### a21 · T02-01 · `replan` · P56,58 F13–15 S33

`replace` ↔ `send_wins`, `uncertain`, `saved`, `closed_blocked` · + `before_commit`, `after_commit`, `same_window`, `changed_window`, `parked_reboot`, `prior_rejection` · 4 / 4 / 11

令发送和重拟争同一 Prepared。仅一胜，关闭旧槽与后继绑定同笔，提交前中断全无，提交后重开只见一份后继。重试、换窗、停放、重启与重拟均不延长期限或抹去已耗次数。

## 完整传输和协议配对

### a22 · T02-02 · `save` · P43,46,48 F17,38

`normal` ↔ `tool`, `length`, `refusal`, `cancelled`, `error`, `unknown` · + `native_absent`, `complete_bad_format` · 6 / 6 / 9

按支持协议分别提供原生停止码，另缺原生值。查归一类别及原值。完整成功先存后解释，长度截断不可执行，明确请求拒绝走 a14。完整终帧不单独证明成功。

### a23 · T02-05 · `save` · P43,48 F17 A51,57,60

`two_calls` ↔ `duplicate`, `missing_id`, `partial`, `bad_schema`, `unknown_tool` · + `same_bad_new_id`, `corrected_new_response` · 5 / 5 / 8

完整 Saved 带正文和两个工具意图 A、B，正文仅草稿。核响应、序号、调用 ID 与冻结 schema。不能唯一配对整组拒绝，截断不执行，完整格式错只交有界修复。重开复用原件，不能重写 Saved。

### a24 · T02-05 · `inspect` · P22,30 A57,88–90

`paired` ↔ `missing`, `extra`, `duplicate`, `swapped`, `wrong_id`, `wrong_response`, `wrong_ordinal`, `other_turn` · + `corrected` · 8 / 8 / 10

用真实协议编码 [A,B] 及其两份合法已存结果。每次仅破坏一个关系。不得伪造补齐，不发下一请求。补齐原回执后核有序整组及下一请求一次。WP06 再核真实工具、权限、修复上限和步骤。

## 仅零发送过期可续办

### a25 · T02-16 · `renew` · P56,62–65 F15,39 R13 K46,56

`master_renew` ↔ `resume`, `quota`, `replan`, `retry`, `window` · + `renew_then_revoked`, `renew_other_wait`, `renew_smaller_cap`, `renew_larger_policy` × variant (`on_reopen`, `on_send`) · 5 / 10 / 20

WP05 从无工具的合法首步 Prepared 离线到期开始。重开及尝试发送分别核 ExpiredUnsent。仅在合法所有者依据齐备时核 Call 侧唯一前驱、决定回执、新 Prepared 和截止同笔，保留原步骤和累计实耗，仅代次推进，新截止取新准备时刻加有效时长，次数上限不扩大。后继经正常守卫只发一次。缺所有者时记录未测，不造回执。WP06 必须另用前一步已有真实成功工具回执的下一步重跑，核 Input、Turn、认领、回执和扣额，原工具零重跑。作业按所有者接入复验。

### a26 · T02-17 · `renew` · P62–65 F15–16,39 R13

`zero` ↔ `intent`, `nonaccepted`, `uncertain`, `saved`, `abandoned`, `no_attempt_evidence`, `no_debit_evidence`, `debit` · + `late_success` × variant (`first`, `middle`, `latest`) · 8 / 24 / 30

从第 1 到第 3 代逐代查。前两代出现未决或终态而依法不能再建后继时，停在该代即测拒绝；不可伪造合法链。另用允许重拟的已证未受理前驱接最后未发代。缺证按隔离副本故障测，补回对账后再判；迟到成功不生成新代。

### a27 · T02-18 · `renew` · P63–64 K17,46 F39

`authorized` ↔ `not_master`, `no_admin`, `no_object`, `no_decision`, `no_command`, `no_slot`, `wrong_slot`, `no_basis`, `no_revision` · + `speaker`, `observer`, `proposed_tool`, `text_claim` · 9 / 9 / 14

直接管理身份为对照。发言者、只读观察者、模型提议与文字冒充不得管理。拒绝不泄露旧回执。修复后按原键先查，依真实受理状态决定是否另需新决定。

### a28 · T02-18 · `renew` · P62–64 F39 K46

`eligible` ↔ `stale_rev`, `invalid_basis`, `intent_changed`, `ambiguous_chain`, `successor`, `revoked`, `exhausted`, `ended`, `not_closed`, `other_disposition`, `no_fit`, `invalid_config`, `changed_body`, `overflow` × variant (`preflight`, `commit`) · 14 / 28 / 30

分别于预检和提交前变更可变条件。不可从合法状态并发改变的条件在真正检查点核约束。用当前合法交互窗口或冻结维护段重新试装；拒绝不得偷换授权、延时或解除其他依赖。逐项恢复，只有仍有效且获准的原意图才继续。

### a29 · T02-18 · `renew` · P64 F15,39 D39–40 R22

`same` ↔ `different_text`, `different_key` · + `replay_revoked` × variant (`first_wins`, `second_wins`) · 2 / 4 / 8

阻塞两方至同一前驱，交替放行。相同规范意图同键复用；同键异文冲突；异键不得生第二份。查前驱唯一性、Prepared、检查点或维护依据和 Master 回执同笔。授权撤回后按现权查原键。

### a30 · T02-18 · `renew` · P64 D40 R9,13,22

`committed` ↔ `absent`, `unresolved` · + `expired_again`, `fresh_decision` · 2 / 2 / 5

分别在提交后回执前、提交前断电。另造查证暂不可用。隔离后按原命令查，确认无提交才同键重入。重开核代次与两代期限。再次到期旧键只返回原回执，独立新决定须重查全链。

## 逐尝试、指标、单位、修订核用量

### a31 · T12-03 · `save` · P52 F18 M5

`zero` ↔ `missing`, `unsupported`, `pending` · + `positive` × variant (`input`, `output`, `cache_read`, `cache_write`, `reasoning`, `cost`) × cut (`first`, `middle`, `last`) · 3 / 54 / 90

每项分别仅在首帧、中间帧、末帧出现。已知零与未提供、未支持、待核分开。其余帧缺字段不得冲掉旧值。另逐项试正值。不从总量猜缓存拆分。

### a32 · T12-03 · `save` · P52 F18 M5

`distinct` ↔ `repeat`, `identity_unknown`, `merge_unknown`, `other_unit`, `other_attempt`, `other_metric` · + `equal_values`, `out_of_order` · 6 / 6 / 9

按声明增量重放 k1=2、k2=3，重放 k1 不增，独立帧同值仍累加。key 缺证或合并规则不明保留原帧和冲突。跨单位、尝试或指标不混加。

### a33 · T12-03 · `save` · P52 F18 M5

`newer` ↔ `older`, `duplicate`, `unknown_rule` · + `gap` · 3 / 3 / 5

累计版 1 为 8，版 2 为 11，正反到达均取 11。重放版 2 不双加。快照之间插入无该字段的帧不抹旧值。

### a34 · T12-03 · `save` · P52 F18 M5

`agree` ↔ `disagree`, `no_rule` · + `missing_zero`, `corrected_final`, `reversed_conflict` · 2 / 2 / 6

显式末帧协议下分别复放相容零、互斥 0 与 512、缺失后报 0、先报部分值后末帧纠正。已声明优先级按协议，互斥终值保冲突；反序到达不丢证。

### a35 · T12-03 · `save` · P46,52 F17–18 M5

`late_matching` ↔ `wrong_attempt`, `duplicate`, `conflicting` · + `restart` × variant (`saved`, `abandoned`) · 3 / 6 / 10

结论后到达的统计只修订证据。按授权原帧由独立读者重算并对照全部版本。重启再查，响应、处置、工具意图、接收数和调用余额不变。

## 回查共同约束

### a36 · T02-02 · `begin_send` · P21,24,42 F15–16,37

`first` ↔ `stale`, `stale_grant` · + `left_first`, `right_first`, `no_response` · 2 / 2 / 6

对同一可发槽屏障放行两个发送者，交换赢者。只见一份意图、一次扣额和至多一次出站。

### a37 · T02-02 · `save` · P43,46 F15–17,38

`same_saved` ↔ `other_attempt`, `different_success` · + `late_after_reopen` × variant (`left_first`, `right_first`) · 2 / 4 / 8

两份答复同时到达同一槽，分别先放行各方。终态只有一个成功引用。

### a38 · T02-04 · `lookup` · P21,45,48 F11,38

`supported` ↔ `absent`, `unknown` · + `transport_failure` × variant (`query`, `cancel`) · 2 / 4 / 8

查单与取消按各自声明，禁调未声明接口。只对原尝试操作。查单不可用给人工入口，取消不可用仍独立查单。

### a39 · T02-11 · `prepare` · P56,58 S33 F15

`same` ↔ `longer`, `shorter` · + `restart`, `window_change`, `parked_resume` × variant (`main`, `task`, `maintenance`) · 2 / 6 / 18

从已有一次确证未受理的合法步骤显式重拟。冻结旧上限为两次、剩一次。原设置不因重启或换窗更新。仅按已生效依据收紧，复核后继前驱和剩余次数。
