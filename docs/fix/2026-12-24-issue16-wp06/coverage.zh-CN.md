# WP06 · 正确性检查与证据边界

[English](coverage.en.md) · [冻结预期](cases.zh-CN.md) · [执行记录](record.zh-CN.md) · [复验命令](../../../tests/README.md)

下表将关键判定对应到生产入口和独立用例。用例文件名对应 tests_wp06 下的模块。每行说明要核对的条件，实测结论按执行记录中的版本、方式与样本分别读取。单项通过不代表对应家族的全部组合通过。

| 预期与风险 | 源码 | 用例 | 条件与观察 |
|---|---|---|---|
| E1 E8 · R0/R1 · L1–7 P1–4 c17 | [runtime](../../../src/runtime.rs) · [main_turn](../../../src/main_turn.rs) · [sqlite/turn](../../../src/sqlite/turn.rs) | [control](../../../tests/unit/wp06/control.rs) · [recovery](../../../tests/unit/wp06/recovery.rs) · [live](../../../tests/unit/wp06/live.rs) · [text_fault](../../../tests/unit/wp06/text_fault.rs) | advance 先查原槽。有结果或等待原因即返回，只有空槽或 Prepared 进入准备或发送。Saved 才解释完整组。工具记录先于执行，结果与步进同提交。读登记前、登记后、I/O 后、结果提交后中断，首次 I/O 分别为 0/0/1/1。另查 a51 工具选择及下一实发体。 |
| E2 E15 · R0 · F6 U1–5 d16 | [queue](../../../src/queue.rs) · [runtime](../../../src/runtime.rs) · [sqlite/call](../../../src/sqlite/call.rs) | [text_unknown](../../../tests/unit/wp06/text_unknown.rs) · [text_fault](../../../tests/unit/wp06/text_fault.rs) | begin_step 提交前后分开。Sending 等待，未明只核原尝试。残帧不派发，放弃后迟到证据只追加。失写、失锁或提交未明时分别取 stop 结果。冷开按主体、键、意图核对。拒绝和读错保留 UNKNOWN。只有明确未提交且无待决效果才重入。查另一域与恢复后推进。 |
| E3 E4 · R0 · H1–6 c07 c11 c17 F5 | [action](../../../src/action.rs) · [session](../../../src/session.rs) · [main_turn](../../../src/main_turn.rs) | [fields](../../../tests/unit/wp06/fields.rs) · [text_bind](../../../tests/unit/wp06/text_bind.rs) · [text_paging](../../../tests/unit/wp06/text_paging.rs) | 模型只填工具入参。宿主绑定作者、来源和作用域。拒绝额外字段、伪造或越权引用。读页逐次重验权限，纯读两档不消费审批。f108 核来源范围与依赖。f106 的父链数组与 f127 的调用方多来源列表尚无此入口，交 #17 重查。 |
| E5 E11 · R0 · W1–4 d03 d06 d09 | [main_turn](../../../src/main_turn.rs) · [notification](../../../src/notification.rs) · [sqlite/turn](../../../src/sqlite/turn.rs) | [text_write](../../../tests/unit/wp06/text_write.rs) · [text_d03](../../../tests/unit/wp06/text_d03.rs) · [text_roles](../../../tests/unit/wp06/text_roles.rs) | 设 P 为现权和绑定有效，D 为可直写，A 为有效批准。P 为假时停止。P 真且 D 真不查 A，不消费。D 假时 A 假等待，A 真只消费一次。失权、过期、竞争及写失败分别核回执与状态。重开不重发已知读取或通知。 |
| E6 E7 · R0 · F1–4 c01 | [session](../../../src/session.rs) · [sqlite/turn](../../../src/sqlite/turn.rs) · [types](../../../src/types.rs) | [storage](../../../tests/unit/wp06/storage.rs) · [text_controls](../../../tests/unit/wp06/text_controls.rs) · [text_unknown](../../../tests/unit/wp06/text_unknown.rs) | 设置与 Work 升版后按原键查旧回执，检查事务和事件水位。拒绝旧版与缺少修订。受理的六个断点覆盖 after_followup，并发读只见旧态。f029/f030 区分唯一定位、无定位、悬空和跨域引用。已有主体可定位时允许空列表。 |
| E9 E10 · R1 · d01 d02 d04 d05 c24 | [work](../../../src/work.rs) · [session](../../../src/session.rs) · [sqlite/call](../../../src/sqlite/call.rs) | [text_trial](../../../tests/unit/wp06/text_trial.rs) · [text_admission](../../../tests/unit/wp06/text_admission.rs) · [text_d02](../../../tests/unit/wp06/text_d02.rs) · [text_controls](../../../tests/unit/wp06/text_controls.rs) | 按输入、轮次和处置核正式归属。列表、回读和下一请求验证更正与禁令。超窗时 A 零发送，B 先答。仅换窗不重启 A，显式重拟仍属原轮。分报调度、内容隔离和模型答复。 |
| E12 · R1 · a13–15 a50 | [session](../../../src/session.rs) · [call/provider](../../../src/call/provider.rs) · [call/transport](../../../src/call/transport.rs) | [text_prefix](../../../tests/unit/wp06/text_prefix.rs) | 对照冻结体的稳定尾、首次差异、工具序、受信位置和预算。相同长度另验。失权或定义漂移在意图前拦截。六对各自许可，另验伪标签。a50 复用同一批样本。供应商未给的用量与缺失时间保留 UNKNOWN。 |
| E13 · R0 · a43 a46 a62 d15 | [main_turn](../../../src/main_turn.rs) · [work](../../../src/work.rs) | [text_promise](../../../tests/unit/wp06/text_promise.rs) | 首次接受要核批准、Work 提交与完整回执。receipts_match 先要求本轮所有回执都被引用，再逐一查可见条目。新接受条目必须开放。伪造后缀和错误引用不能通过。另验已有承诺汇报，不重复接受。 |
| E14 · R1 · d08 d10 d12 a16 a53 | [main_turn](../../../src/main_turn.rs) · [session](../../../src/session.rs) · [sqlite/turn](../../../src/sqlite/turn.rs) | [text_continuity](../../../tests/unit/wp06/text_continuity.rs) · [text_roles](../../../tests/unit/wp06/text_roles.rs) | 核 B/C/A 闭合顺序、更正优先与 D 追问。区分引导受理、入请求和处置。取消保留已提交结果。回复须匹配问题、版本、来源和唯一等待者。19/20/21 核累计扣账。过期未发的后继步骤须显式续期，原工具不重做。 |
| E16 · R0 · O1–4 c22 c33 c34 c47 | [observation](../../../src/observation.rs) · [trace/output](../../../src/trace/output.rs) | [text_controls](../../../tests/unit/wp06/text_controls.rs) · [text_diagnostics](../../../tests/unit/wp06/text_diagnostics.rs) | 分离投题、观察和批准。采集与输出授权的 00/01/10/11 中仅 11 可继续核来源和分页证明。隐藏推理与未过滤原帧始终排除。采用与发布在同一事务内，单独采用未发布只验内部谓词。 |
| E17 E18 · R0 · V1–2 ST1–5 | [marker](../../../src/marker.rs) · [backup](../../../src/backup.rs) · [call/provider](../../../src/call/provider.rs) | [versions](../../../tests/unit/wp06/versions.rs) · [storage](../../../tests/unit/wp06/storage.rs) · [admission](../../../tests/unit/wp06/admission.rs) · [text_admission](../../../tests/unit/wp06/text_admission.rs) | v2 域与备份拒绝且零改动。v3 查非零序号、原件与水位。核适配器版本、工具、受信位置、预算及无截断证据。E=max(B,T+K) 超 U 时在意图前拒绝。缺少准入证据时不发送。 |
| d11 d13–14 d17 · R0/R1 | [session](../../../src/session.rs) · [context](../../../src/context.rs) · [notification](../../../src/notification.rs) | [text_review](../../../tests/unit/wp06/text_review.rs) · [text_state](../../../tests/unit/wp06/text_state.rs) | proposal_matches 逐项核来源、完整单元顺序与实际请求。否定、混合指令或残缺提案不自动核结。检查强退历史缺口和维护待办分别变化、双观察点首次阅读时间和 19/20/21 项快照。双真实客户端另归 #17。 |
| d18–30 · R0 | [sqlite/turn](../../../src/sqlite/turn.rs) · [session](../../../src/session.rs) | [text_replay](../../../tests/unit/wp06/text_replay.rs) | 按命令、日志模式、提交前、提交后回执前、回执后逐格核对。同键同文复用，同键异文在已有绑定时冲突。新键仅验独立副本的业务唯一性。撤权不取受限回执。原键由宿主派生的路径另核可达性。 |
| f238–278 · R0/R1 | [session](../../../src/session.rs) · [action](../../../src/action.rs) · [settings](../../../src/settings.rs) | [text_contract](../../../tests/unit/wp06/text_contract.rs) | 验受理两臂互斥、设置暂存与生效、续额字段配对、续期和重拟不可混用、核结权限及五工具参数。内部类型约束只说明受信构造路径。 |

### 对照实验

a13 用独立隔离域构造可比历史。测试构建在明确选择 `SourceRefMode::ContentScoped` 时按当前输入和来源各自的序号及内容摘要生成引用，保证两臂的同源字段相同。每域仍分别授权。常规构建使用逐轮随机候选。前缀比较只证明该固定映射下的请求，不能推断不同生产域会生成相同引用或必然命中缓存。

### 可达边界

- **a52**。在[单槽检查](../../../src/session.rs)中，`require_slot` 只允许一轮占槽，`text_assembly` 校验当前轮。可以测同时争槽只一方成功、活跃期间受理后续输入、沿用已保存响应及冷开重放。原轮等待时释放槽位，分验后轮先推进触发淘汰和原轮先闭合两个顺序。两个活跃轮在相同修订分别提交的交错不具备这个入口。两个顺序的内部驻留变换只能说明顺序与淘汰规则。队列级双提交冲突重算保留 `NOT_TESTED`。
- **d26–27**。本地接受和提醒以宿主派生的工具键、封存参数和已保存响应推进。外部没有在同一工具键下重交另一组参数的入口。通过另一条写命令占用同一键可验冲突，另按原键查回执和撤权。新轮换文只验证业务意图与去重，不能充当同键工具改参实测。

### 首轮复核明确的边界

- **单主体**。Master 控制与 Runtime 在[会话](../../../src/session.rs)和[提交](../../../src/sqlite/turn.rs)中共用 `owner` 主体。宿主按操作区分作者，模型的[五个工具](../../../src/action.rs)没有自批入口。双客户端和主体隔离留 [#17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17)，当前为 `NOT_TESTED`。
- **a43**。`6b2d44a` 的 v1 把验收条件并入承诺范围，预审批检查 FAIL。`5567978` 的[题面 v2](../../../tests/unit/wp06/text_promise.rs)逐字指定“完成周报整理”六字。单次 PASS 证明此题面的查询、批准、接受与回执引用。严格批准绑定实参摘要，已有批准时 [Work](../../../src/work.rs) 跳过无批准路径所需的原文指令证明。自由措辞的模型稳定性和无批准路径不能由该实试推断。
- **a13**。`6b2d44a` 的六对[实发请求](record.zh-CN.md)前缀与组序独立核对 6/6 通过，自动门禁 5/6。末对 B 额外提议 `log_read`，未执行、未重发。保留 FAIL。是否接受请求侧证据，或拆分门禁后另测末对，交 Master 判断。

### PR #31 · 恢复和授权补验

下表沿用 E1–18 和原风险层级。执行结果与版本见[记录](record.zh-CN.md)。

| 风险 | 决策位置 | 补验入口和判据 |
|---|---|---|
| D1 · E14 · R0 | [历史退出](../../../src/sqlite/call.rs) | [续办](../../../tests/unit/wp06/text_continuity.rs)与[前缀](../../../tests/unit/wp06/text_prefix.rs)要求准备时有退出组。过期未发后核原文续期，取消或挂起不提前退休，解挂后可继续。F1 以核验后首次 `Saved` 为准。直接保存与未明后 `Lookup` 取回完整流均只退出一次。核重开与 `turn_resume`，破坏 `Finish` 或 `Review` 证明须拒绝，放弃后迟到流不得退休历史。 |
| D2 · E2/E10 · R0/R1 | [重拟](../../../src/session.rs)与[扣次](../../../src/sqlite/call.rs) | [受控远端 413](../../../tests/unit/wp06/text_unknown.rs)已发生发送，有别于 d02 本地零发送。保留原尝试及扣次。仅提高设置版本不能绕过容量守卫，显式重拟须增加有效窗口或缩短请求。核唯一后继的累计账目、同轮答复与冷开。显式结束未发后继时保留前代扣次。 |
| D3 · E6 · R0 | [私有域](../../../src/files.rs) | [重放夹具](../../../tests/unit/wp06/text_replay.rs)在两种掩码下都要以私有目录冷开。原有授权、回执和去重断言保留。 |
| D4 · E13 · R0 | [回执校验](../../../src/main_turn.rs)与[控制提交](../../../src/sqlite/turn.rs) | [承诺](../../../tests/unit/wp06/text_promise.rs)已接受后错引不得发布。显式纠错须有剩余额度，仅一次，核受信块的原回执与正式答复。再次错引、工具调用或额度不足不能重复批准、接受或生效。 |
| D5 · E5/E11 · R0 | [提醒授权](../../../src/session.rs)与[写入](../../../src/action.rs) | [本地提醒](../../../tests/unit/wp06/text_d03.rs)分验撤回、查询与直接发布。查受信授权字段和实际工具结果。默认模式的合法祈使句与显式 `accept_notice` 保留零消费直写，严格模式须批准。受限语法不保证任意自然语言的意图识别。已受理的旧授权不迁移。 |

**F1 的验证边界**。通过[查证入口](../../../src/call/host.rs)和受控适配器检查[恢复状态](../../../src/sqlite/call/recovery.rs)与历史投影。没有验证真实供应商支持查证。旧 v3 域按新规则重放的结果不能用于改判原实试。
