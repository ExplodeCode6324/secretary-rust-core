# WP05 · 判断、证据与交接

[English](coverage.en.md) · [#14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) · [方案](plan.zh-CN.md) · [用例](cases.zh-CN.md) · [路由增量](route.zh-CN.md) · [执行记录](record.zh-CN.md)

## 版本和结论边界

- `main@be9e327` 是 WP04 基线。[归属](../../architecture/acceptance/routes.md)与 [WP05](../../architecture/acceptance/decisions/WP05.zh-CN.md) 确定首验 T02-01–05、11、13–18，T05-01–04、06–07，T12-03–04，A3-16–17，FX-20、XG-03。接续 T01-12/13、FX-19，复验 FX-07/08/09/16/21。[分层测试](../../../workflows/testing.md)按风险取证。2,288 个模板和 853 行配对用于定位反例。
- `codex/issue14-wp05-provider@8a358cc9508dbc77d9ecad59756a5a6929ca70b7` 首演快照。隔离归档 K0 的 `frozen-8a358cc.ZfnisiDP/validation.txt` 记录 361 通过、0 失败、1 真实用例忽略，含 76 个离线 Call 测试。受控 K1 排演通过 30 项检查。下表只将此版实际结果标为 K0。
- **C1 · a01 / c01、c10、c12、c21、c22。** `K1-8a358cc9/receipt.json` 记录 P1 首错 `Transport`，意图、生成、扣次均为零，到达数和原因 UNKNOWN。Master 随后授权按需调试、复测，不限调试预算，OpenCode 额度不足时通知。原协议和模型不变。独立新域 `K1-8a358cc9-run02/live/evidence/summary.json` 记录同版 `deepseek-v4.1-flash` 步 1–8 PASS。一次生成、一次扣次，Saved 后强退并冷开两次，原槽复用，零新增。网关接收次数与结算 UNKNOWN。
- **K1 步 9–13 / f111 PASS**。开发树 `70c35646` 的 `steps_9_to_13_offline_k1_copy` 在 run02 原槽的两个独立禁网副本运行。无实发凭据，意图前拒发。默认关闭，双授权后按复用阶段读取 5 页，核整集、来源与游标。分别撤销观察、输出和来源读权后拒绝，恢复后重取新视图。另一副本验证不可逆撤回。Call 三表、事件和 9 个 CAS 对象不变，意图、尝试、扣次、出站零新增。外扫无泄露。`gemoffline6` 私证清单摘要 `a903877601ccfe56`，129/129。真实未存片段 NOT_TESTED。
- 传输、计量、布局、持久链和开库校验已改。包 5 依[接口](interfaces.zh-CN.md)在冻结提交重验 K0 后，另用新域和新槽实发，不重投。首演不抵扣候选复验。准确提交、最终结果及 CI 见[本分支 PR](https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fissue14-wp05-provider+base%3Amain)。

## 生产判断与可观察反例

[调用 A](../../architecture/acceptance/decisions/WP05-A.zh-CN.md) · [预算 B](../../architecture/acceptance/decisions/WP05-B.zh-CN.md) · [系统 C](../../architecture/acceptance/decisions/WP05-C.zh-CN.md) · [历史反例 D](../../architecture/acceptance/decisions/WP05-D.csv) · [测试入口](../../../tests/unit)

下表用测试名片段定位，离线复验按[记录命令](record.zh-CN.md)筛选[恢复组](../../../tests/unit/call_controlled/recovery.rs)和[系统组](../../../tests/unit/call_controlled/system.rs)等模块，不开实服。

| 行为与风险 | 入口和判断 | 对照、禁止效果、恢复及证据 |
|---|---|---|
| a02–05, a09–11, a39 · b01–22 · R0/R1 | [宿主](../../../src/call/host.rs) `assemble`、[协议](../../../src/call/provider.rs) `admit`、`usable_with_reasoning`、`fits`、[恢复](../../../src/sqlite/call/recovery.rs) `ready` | K0 `tests_call_catalog`、b07 核来源、有效期、未知上限与溢出。U=12976，反序得 12975。固定 E=530，U=531/530/529 时允、允、拒。拒绝零到达，缩小后一次。仅证明相对边界。`tests_call_budget` 核下界范围、装配与提交时效、推理预留、负 U 和估算证据错配。 |
| b23–28, b30–36 · d07 · R0/R1 | `encode` → `inspect` → `verify_mapping` → `begin_send_tx` → [传输](../../../src/call/transport.rs)消费原字节 | K0 b26 七种能力反例，b31 一对照与十四种变化。旧绑定拒发，重验现权。b34 两份受控实收体的稳定末端 B=5110 字节、公共前缀 5207 字节，首差在当前输入。边界变异只改副本。`d07_inspect` 用页量 2、100 分别重建历史，核来源、两份实收体与前缀，另验失权与恢复。 |
| a12–13 · C2 · c19, c21, c23 · R0 | [存储](../../../src/sqlite/call.rs)准备、意图、保存各同笔写事件、引用、回执，`reconcile_call` 查原键 | K0 `a12_commit` 三笔各验提交前后、结果明确或未明。未明停域写。`a13_recover` 在意图前、意图后发送前、收到后保存前、保存后回执前 SIGKILL。到达 0/0/1/1，扣次 0/1/1/1。重开依次重过守卫、两种未明核原尝试、复用成功。物理断电 NOT_TESTED。 |
| a14–19, a38 · d02–03, d05 · C3 · c09, c12, c22–23 · R0/R1 | `check_attempt`、`verify_reply`、`review`、`resolve` | `rejection_classification_matrix` 分开 401、413、429 和 503。503 未明，确证瞬时未受理才重验退避和余额。`uncertain_c3` 断连后同域 U 成功，明示放弃后晚证只追加。`check_attempt_matrix` 验查单与取消，未知或未声明不调用，取消失败仍可查单。正例仅受控。`d02_d03` 验 5/76/155 冷开无自动派发。43 断连、137 缺终帧、位置 56 文本中断且取消未明后过期，三组 U 均成功，冷开只查原尝试，137 保存迟到回复，均不重发。 |
| d05 · R0 | 隔离、宿主、上游、流分别观察 | `fx_01_profile_isolation_c01` 隔离证明缺项拒启，补齐后获权可读，业务不变。`parked_blocks_send` 停放时零到达，K1 步 9 缺凭据在意图前拒绝。上游 503 和断流见 C3。各验相应入口，未串成同一外部事故复演。 |
| a21, a25–30, a36–37 · d01 · C6 · c20–22 · R0 | `renew_call`、`advance_call`、`Preparation::replaces` 核前驱、修订、现权、绝对截止及扣次 | `deadline_valid_until` 核截止前一刻、相等和之后。`renew_call_c6` 验零意图续办。`d01_renew` 在提交前、提交后回执前、回执后查原键、异文冲突、换键无第二后继、失权不见回执。413 后重拟保留祖先扣次，过期拒续。另删 Begin 回执保留事件，Store、Queue 均拒开。`a37_finish_call` 双方进入适配器后交替放行，同文、错尝试、异答、重开迟到共 8 组，仅一个成功引用。 |
| a22–24 · b29 · R1 | `Stream` 与[工具协议](../../../src/call/provider/tools.rs) | K0 `tests_call_stream` 核缺终帧、原生停止和推理隔离。`a22_a23_b29`、`a24_b29` 核已存原件、重复 ID、参数、配对次序和错属。截断和不闭合不得驱动工具。 |
| a31–35 · d04 · c01 · R0/R1 | `merge_report`、`record_usage`、[计量](../../../src/call/recovery.rs) `Meter::resolve` | 网关终值等值合并，异值冲突。其他计量模式仅受控。`metering_a31_a35` 核错尝试、迟到、重复与冷开。`d04_save_b03` 四臂缺中帧后冷开仍得缓存读取 8448/0/0/512。静态分层 d04 不证明用量。 |
| a20 · C4 · c03–19, c28–29 · f111 · R0/R1 | [视图](../../../src/trace/view.rs)与[输出](../../../src/trace/output.rs)分验 Observe 和 Output，逐页复核来源 | `tests_call_output` 核默认关闭、同主体同连接双权、跨帧脱敏、间接来源或任一授权撤销停披露。U 可读，重授后取新视图，旧证明失效，零新增发送。`c10_c11` 篡改引用和页序。`c29_stage_evidence` 要求文本、采纳和 Main 提交三者齐备，仅合成。 |
| C5 · c18–19, c24–27 · R0/R1/R2 | [队列](../../../src/queue.rs)、[日志](../../../src/trace.rs)区分观测与业务失写 | `wp05_path5`、`c5_lock_loss` 核日志丢失时业务推进、权威失写或失锁停发、恢复日志不解锁、修复后先查回执再验新工作。normal 白名单，缺证未知。 |
| a06–08 · b25 · R0 | `verify_calls`、`verify_edges`、[备份](../../../src/backup.rs)、`repair_call` | K0 验单一可写 2/2/1/2/2 和无 Call 回归。`tests_call_backup` 核 whole-v2 引用闭包、共享对象去重、受限帧隔离和回收保留。缺失或等长损坏拒发，修复核权限、身份、现快照及重开。分块格式不支持。 |

## 类型依据、待验和移交

[字段](../../architecture/acceptance/decisions/WP05-fields.zh-CN.md)按可达入口核对。f001–012 目录与时效，f013–024 预算与实编错配，f025–038 槽与冻结体，f039–050 首次、重拟和续办链，f051–059 意图与许可，f060–073 响应与逐指标计量，f074–085 装配至查单，f086–089 续办键、前驱、修订和依据。对照 [A](../../architecture/acceptance/decisions/WP05-A-pairs.csv)、[B](../../architecture/acceptance/decisions/WP05-B-pairs.csv)、[C](../../architecture/acceptance/decisions/WP05-C-pairs.csv) 配对时，先核前置拒绝，再恢复前置条件验证下一守卫。未求值不折算失败；没有逐模板执行或逐字段全覆盖结论。

[Call 类型](../../../src/call.rs)中 `Metric` 只有 Known 带数值。宿主在意图确认后签发私有字段的 `SendPermit`，无克隆、序列化或公开构造，`send(self)` 消费一次，Loopback 仅测试构建。类型只约束安全 Rust 内部表示。新增解码、可选值、开放构造或旁路即重审。持久化错配、业务越界、错误授权、重放及实际到达须实测。

- **包 4 复验**。各次快照单计，首错见[记录](record.zh-CN.md)。`verify4/gemc5.txt` 528/529，系统 14/14。启动排空后阻塞半帧，核满队丢失与恢复。`gemrace2` 20/21。d01 三切点均通过，失权恢复后原键复用，换键旧授权拒绝、新授权冲突。a37 漏算初次断连证据，修正后 `gemhard5` 恢复 21/21。静态规则补入私有 `Transmission.facts` 及公开反例后 7/7。
- **W2 / c13**。受控 `w2_c13_transport` 覆盖跨片工具参数、推理、嵌套错误、转义值、键名和伪 SSE 500。清空原帧，拒绝采集，终态未明，无 Saved。停机副本明文扫描通过。未逐例冷开，未穷举出口与标记组合。
- **首轮补强**。`gemhard5` 共 51/55，四项复现。H1–4 两线程时钟不一致，未到达，异引用断言未执行。长历史首差早于边界。429 缺未受理证明，未进入重试。投影先遇授权修订失效，未隔离缺步骤。四项交回修订。
- **`gemhard6` 27/28**。预算 11/12。`r0_h1_to_h4` 核 H1、H3–4 输入与回复中的伪造元数据只作正文，归属不变，一次到达、一次扣次。同文异原件另槽零尝试，不能读取旧 Saved。H2 另核 `tool_def_alpha`、`tool_def_beta` 未声明宿主身份字段，仅限受控定义。长历史 `same_size` 误将请求缩短 5 字节。
- **`gemhard7` 预算 12/12**。`plan_adapter2_long_history` 复验证实容量拒绝后重拟未缩小时冲突，缩小后保存。长度断言为 ≥ 原长，未单独证明等长分支。四次回环的实收前缀、耗时和 WAL/CAS 增量见[实测表](record.zh-CN.md)，私证 `gemhard7-measured.json`。
- **输出 16/16**。`r0_call_transfer_facts` 验 429 明确未受理与后续成功的出站、首字节、首帧、首可见、终止标志及首错和重试前驱。`r0_trace_paired` 实测尾部缺失时隐藏不完整尝试，标明缺口，完整尝试的用量与无关 U 仍可读。
- **证明范围**。`call_finish` 仅在 fixture 段附传输观察，`call_history` 关联前次尝试和首错。c25–28 用修订、回执、尝试和输出页错接作代表性对照，未逐行验全。首字节、首可见和精确末帧时点 UNKNOWN，发送后处理耗时不能代替尾延迟。`c02_counts` 分母 7/6/5/4/3/2/1 和明确失败 1，`d06_evidence` 题 81 的先答后读、缺标记、评分结构错、裁判离线均限合成。
- **[WP04-A a18](../../architecture/acceptance/decisions/WP04-A.zh-CN.md) → [WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16)**。本轮队列返回命令回执，传输一次交接，`finish_call_tx` 保存本次结果。尚无持久后续作业写入及成功通知的真实消费者。首个消费者接入时验 `after_followup` 写后故障回滚、并发只见旧态、无半笔、提前发送或成功通知，恢复先查原键。此项 NOT_TESTED，WP05-A a18 查原尝试单验。#16 另接真实 Main 轮、角色额度、设置、工具、采纳与发布。[WP07 #17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17) 接客户端和整域恢复。真实 f111 留 #14。未迁移、部署或量化记忆。
