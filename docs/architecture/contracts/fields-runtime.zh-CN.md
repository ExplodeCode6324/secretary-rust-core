# WP05–WP06 · 模型请求、额度与工具

[类型与事务约定](fields-store.zh-CN.md) · [English](fields-runtime.en.md) · [主会话](fields-main.zh-CN.md) · [验收](../acceptance/index.zh-CN.md)

## WP05 · 从模型能力到实际请求

[Provider](../modules/provider.zh-CN.md) 负责解释模型协议。Call 保存冻结请求、每次尝试、完整响应及原始帧证据。请求体、工具定义和检查点中的内容引用遵守 [Log](../modules/log.zh-CN.md) 撤回规则。密钥和动态认证头不进入这些字段。

| 对象 | 逻辑字段 | 写入约束 |
|---|---|---|
| ModelLimits | provider ID, model Text, observed_version Text?, adapter_rev Pos, unit Enum, shared_window Limit, input_cap Limit, output_cap Limit, reasoning Enum, capabilities [Capability], valid_until Utc, layout Ref | Limit 区分 Known(Pos)、无此独立约束、未知。Capability 逐项列支持、缺失或未知及依据和限制，含系统角色、工具、截断、查单和取消。layout 固定协议、受信位置、角色优先级与工具编码。未知不当无限或支持 |
| BudgetEvidence | limits Ref, policy Ref, method Text, method_rev Pos, estimate N, reserves (O,R,G,S) N, usable Signed, body_digest Digest, length N | 各项同单位，length 为字节。独立输入限额和共享余量按[预算公式](../modules/context.zh-CN.md)逐项核对。有符号余量为负时记缺口并拒绝，禁止回绕。未知关键量无验证过的保守界时不创建发送许可 |
| CallSlot | role Enum, owner ID, ordinal N, generation N | 四项唯一，标识所有者的一个步骤版本。重组有新代，旧代可核查。相同槽只接受原载荷与绑定 |
| Request | request_id ID, slot CallSlot, endpoint Ref, settings Ref, instructions Ref, tools ObjectRef, context Ref, budget Ref, wire ObjectRef, inspection ObjectRef | context 绑定交互检查点或独立维护段。wire 是逐字节可还原的冻结逻辑请求体，预算、长度、摘要和发送许可均绑定它。整包或分块由 [Store](../system/persistence.zh-CN.md) 决定，缺件拒发。inspection 保留可见分区边界、来源映射、工具配对及前缀对照依据 |
| Call | slot CallSlot, request Ref, predecessor CallSlot?, renewal_receipt Ref?, state Enum, attempt_count N, max_attempts Pos, prepared_at Utc, deadline Utc, current_attempt ID?, response ID?, disposition Ref? | 首槽无前驱，尝试从 0 开始，最多首发加 retry_limit。后继逐代引用前驱，继承次数和期限上界。仅 call.renew 后继必带授权回执并重算期限。首次及该续办的截止按 prepared_at 加 call_timeout_ms。Sending 和 Uncertain 必有当前尝试，Saved 独有成功引用，Closed 独有处置依据 |
| Attempt | attempt_id ID, slot CallSlot, number Pos, target Ref, digest Digest, committed_at Utc, grant Ref, remote_id Text?, evidence [Ref] | 槽内序号唯一。可晚取远端身份，缺失不能推定未受理。提交后许可只在进程内移动一次，不能从记录再造 |
| Response | response_id ID, attempt_id ID, original ObjectRef, stop Enum, native_stop Text?, output ObjectRef, validation Enum | 每个成功槽至多一份。original 为受限帧，output 为按协议剥离隐藏推理的输出。先保存完整成功证据再解释输出，截断或工具协议错误不得驱动残缺调用。迟到冲突保留为证据 |
| Usage | attempt_id ID, metric Enum, unit Enum, merge Enum, frames [Ref], value N?, status Enum | 按尝试、指标、单位和修订查。仅 Known 有数值，0 有效。Unknown、Conflict 保留依据。增量按原帧键去重，累计取更新快照，终值按协议核对 |

## WP06 · 可恢复的原生循环

| 对象 | 逻辑字段 | 写入约束 |
|---|---|---|
| Allowance | grant_id ID, owner ID, predecessor ID?, policy_rev Pos, limit Pos, used N, progress_at_grant Ref, issued_at Utc, expires_at Utc? | 首份无前驱，自动续办启用时 expires_at 为首次 issued_at 加 auto_renew.renewal_window_ms。自动后继沿用该绝对上界。后继与前驱同一所有者，每个前驱至多一个后继。used 从 0 增至上限。每次发送按 grant_id 和 attempt_id 唯一扣减，尝试不得换额度再扣 |
| ToolGroup | group_id ID, owner ID, slot CallSlot, response_id ID, ordered_calls [ToolKey], results [Ref] | 按 [ClosedGroup](fields-main.zh-CN.md) 记录闭合。原响应定序。已确认结果可复用，缺项不可跳过。全组闭合才允许携带结果进入下一请求。不得跨所有者拼接 |
| ToolKey | response_id ID, ordinal N, tool_call_id Text | ordinal 是响应内调用位置，与步骤序号分开。协议身份不明时整组拒绝。命令键稳定绑定该三元组 |
| ToolResult | key ToolKey, action_id ID, outcome Enum, receipt Ref, payload ObjectRef, next Cursor?, unread [SourceSpan] | 每个键至多一个最终配对结果。拒绝也要有原因。未决外效保留等待，不能伪造可重试失败。续页另有新调用键 |
| LocalAction | action_id ID, key ToolKey, actor Ref, args_digest Digest, basis [SourceSpan], notice_selector Ref?, target Ref, gate Ref, approval Ref?, state Enum, evidence [Ref] | 仅本地命令和纯读。提醒按 [NoticeBasis](fields-main.zh-CN.md) 把来源和选择引用分别绑定到 basis 与 notice_selector，两者都计入参数摘要。其他操作不得带此引用。按键唯一。纯读无批准，逐页保存核权及结果证据。写入同笔消费所需批准并记录领域回执。外部效果不得走本地提交 |
| ReadAttempt | action_id ID, number Pos, page Ref, target Ref, gate Ref, deadline Utc, max_attempts Pos, state Enum, evidence [Ref] | 事务外纯读按操作和序号唯一。page 固定筛选及区间或游标，target 含资源版本或设备会话代次。首次冻结期限和上限。同一操作至多一个当前尝试，记录当前、无结果、已结算或取消及依据 |
| Approval | approval_id ID, subject Ref, display_digest Digest, gate Ref, expires_at Utc, state Enum, decision Ref?, consumed_by ID? | 精确绑定操作或新增承诺申请。Pending 无决定，Granted 或 Denied 须有 Master 决定。Consumed 必有唯一尝试和原决定。失效须留原因 |

## 入口与故障实验

| 调用 | 成功返回及原子边界 | 失败后的第一步 |
|---|---|---|
| limits(model), encode(plan), inspect(wire) | 完整能力、冻结字节和可见输入对应。prepare(slot, request) 同笔保存检查点、预算与 Prepared | 能力不足报 Unsupported，超限报 Capacity，反解不符停止 |
| begin_send(slot, expected_rev) → send(permit, wire) | 再验权、预算、期限和余次，扣额与 Sending 同笔，随后发出。仅预览已核权的可见输出 | 额度耗尽保留未发请求。断流核查原尝试，禁止 SDK 自行重试 |
| save(attempt, response), lookup(attempt) | 完整响应与 Saved 同笔。查单返回原始证明、明确未受理或未知 | 无证据保留 Uncertain。已存响应重开复用。仅有未受理证明也须满足重试限制 |
| call.renew(command_id, predecessor CallSlot, expected_rev, basis) → slot, deadline | Master 明示。按[未发过期合同](../modules/provider.zh-CN.md)同笔核全链、保存新逻辑调用与唯一授权回执 | 未证零发送拒绝。冲突重读，提交不明查原键，不隐式增加额度 |
| advance(step, role), commit_local(action, command) | 返回下一步、等待、结果或终止依据。按[运行时](../modules/agent-runtime.zh-CN.md)和[操作](../modules/action.zh-CN.md)校验工具，提交结果与进度 | 已有业务回执而缺协议结果时由原回执补齐，禁止重新执行 |
| begin_read(action, page), finish_read(action, number, observation) | 登记 ReadAttempt 后限时读取，按当前序号及有效权限结算，配对 ToolResult | 先查已存回执，仅无结果且仍合格的纯读可有限重试。过时回包不能替换原结果 |

T02、T05、T06、T12 应分别核对实发摘要、按次扣额、响应先存、工具顺序与数值缺失。测试必须区分计划、发送意图和实际传输。
