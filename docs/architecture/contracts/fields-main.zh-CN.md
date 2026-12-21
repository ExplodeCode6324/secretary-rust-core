# WP06–WP07 · 主会话、窗口与工作

[类型与事务约定](fields-store.zh-CN.md) · [English](fields-main.en.md) · [模型与工具](fields-runtime.zh-CN.md) · [验收](../acceptance/index.zh-CN.md)

首试使用真实的受理、模型、工具、原文直读、Work 和本地通知路径。下文提及的外部执行、调度和语义记忆接口在对应模块接入时启用。未启用时不得伪造数据或展示可用工具。

## [Main](../modules/main.zh-CN.md) · 输入与接续

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Session | session_id ID, activity_generation N, last_foreground Utc? | 每域唯一。前台时间未发生时为空。普通进度不刷新。活动槽由 Turn 唯一约束推导 |
| Input | input_id ID, session_id ID, source_id ID, origin Enum, accepted_at Utc, state Enum, turn_id ID?, disposition Ref?, withdrawal Ref? | 受理与原件、来源和回执同笔。Claimed 必有唯一所属轮，Handled 保留所属轮并给出处置。Withdrawn 仅用于认领前撤回，有撤回依据。认领后限制读取但保留原轮责任 |
| Pending review | input_seq Seq, input_id ID, potential_scope Ref, assessments [Ref] | 可能改变要求的受理输入同笔建立。按域内输入顺序唯一，保守范围不为空。每项判断绑定范围、审阅版本、依据和 Unrelated、Applied 或 NeedsDecision。空列表表示尚未核查 |
| Coverage | scope Ref, verified_through Seq, pending_ranges [Range], evidence [Ref] | 按相交范围核连续上界，Range 表示尚未核结的输入序号区间。无判断和待裁决都阻断。Applied 与失效旧要求同笔。放行前在事务内核到最新有关受理，见[派发](../modules/action.zh-CN.md) |
| Turn | turn_id ID, session_id ID, claims [ID], state Enum, step Ref?, grant_id ID, plan Ref, wait [Dependency], observed [Ref], disposition Ref? | 认领列表非空，与 Input 同一关系。每会话至多一个 Active。非终态有步骤。仅 Parked 有非空依赖集，按类型、对象和观察修订逐项解除。Closed 有处置，禁止重开 |
| Step | owner ID, ordinal N, generation N, binding Ref, predecessor Ref?, checkpoint Ref?, group Ref?, intent ObjectRef | 所有者、步骤号和步骤代次唯一。重拟递增代次，首步无前驱。检查点、未闭合工具组和剩余意图绑定原身份。分步续办不得重置额度或换轮重领 |
| Feedback | execution_id ID, kind Enum, subject_id ID, revision Pos, payload Ref, state Enum, input_id ID?, reason Ref? | 执行接入后，前四项唯一。Question、Partial、Final 分别绑定问题、分项和最终结果。Queued 与执行观察同笔。Linked 唯一关联非 Master 输入，应主动展示时同笔发布。Suppressed 需依据 |

## [Settings](../modules/settings.zh-CN.md) 与 [Context](../modules/context.zh-CN.md)

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Application | application_id ID, base_rev Pos?, candidate ObjectRef, state Enum, decision Ref?, activated_rev Pos? | 初始化后必须核对原生效版本。验证前不生效。仅 Activated 产生新生效修订，和指针交换、事件同笔。拒绝保留原因 |
| Binding | settings Pos, instructions Pos, schema Digest, model Ref, policy Ref, tool_set ObjectRef | 新轮固定配置、指令、工具和模型。政策含许可模式、窗口与独立上限、预留、发送及重试限额。默认 default。auto_renew 缺省关闭。凭据仅用受限引用 |
| Policy | mode Enum, config_window Pos?, input_cap Pos?, output_reserve Pos, reasoning_reserve N, tool_growth N, safety_margin N, send_allowance Pos, auto_renew Renewal?, retry_limit N, deadline Utc | 缺省独立上限不解除原生限制。推理仅在独立约束时另扣。续额同时要求正增量、正批数上限及总期限 |
| Gate | grant_rev Pos, scope_rev Pos, visibility ID, evidence [Ref] | 批准和实际使用时均核对当前权限。内置只读同样遵守 strict。范围标识可来自会话读权，无需先实现外部工作目录 |
| Residency | session_id ID, revision Pos, context_generation N, retained [ID], exits [Ref], reset_reason Enum? | 保存组序和退出版本。重启保持窗口代次。普通重拟只改变步骤代次。空闲重置接入后才可登记重置原因 |
| Checkpoint | slot CallSlot, base_rev Pos, revision Pos, inputs [ID], groups [ID], exits [Ref], status ContextStatus, manifest Ref?, mapping [WireSpan], policy Ref, health Ref, budget Ref, wire ObjectRef | 可发送时与 Prepared 同笔。WireSpan 绑定来源、原文区间、转换版本及消息位置。仅可逆的实发原文抵扣缺口。容量不足单存等待依据与已验证退出，无许可 |
| ContextStatus | schema_version Pos, revision Pos, context_generation N, reset_reason Enum?, crop_strategy Enum, safe_evicted_groups N, forced_evicted_groups N, has_unrestored_forced_history Bool, history_manifest ID?, available_recovery_tools [Text] | 受信区块随实际载荷计量。计数对应本次整组退出。none 也可带历史强裁缺口。清单与检查点同一引用。工具按本次实际可用或可申请批准的集合列出 |
| Manifest | manifest_id ID, owner ID, revision Pos, visibility ID, members [Entry] | 有缺口时固定清单。Entry 包含序号、组、来源区间和退出原因，既往强裁原因不能降级。无权成员按可披露范围屏蔽。分页不授权 |

## [Work](../modules/conscious-work.zh-CN.md) 与[本地通知](../modules/notification.zh-CN.md)

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Work | item_id ID, kind Enum, protection Enum, accepted_at Seq, basis [SourceSpan], scope ObjectRef, criteria [Criterion], due_at Utc?, next_attention_at Utc?, state Enum, proof [Ref], release Ref? | 登记与承诺分开。按原接受依据与分项去重。首次承诺必须给非空条件并在发布前或同笔登记。被驳回的草稿不能创建义务。未到期或无期限均不能免除责任 |
| Criterion | criterion_id ID, required ObjectRef, evidence [Ref], outstanding [Ref] | 关联条件和未决影响，按当前有效证据推导剩余条件。Protected 开放事项不能因省略或失去原文自动结清。Fulfilled 要求全部证据，Cancelled 需 Master 解除依据 |
| Notice | notice_id ID, origin Ref, purpose Ref, occurrence Ref, body ObjectRef, related [Ref], receipts [Ref] | 来源、约定目的、授权次数唯一，反馈通知使用原 Feedback 键，不能因新调用重复发布。区分本地发布、按客户端展示、按 Master 已读。重试返回原时间 |

## 公开命令与恢复路径

所有写入使用[命令外壳](fields-store.zh-CN.md)，表中省略已绑定的共同参数。未确认提交先查回执。

| 入口 | 参数 → 结果 | 拒绝或恢复 |
|---|---|---|
| main.accept | text / authorized source → input_id, tx_seq | 同键重放不重建输入，异载荷冲突。缺原件不能返回 Accepted |
| settings.stage / activate | candidate / application_id, expected_rev → application, active_rev? | 非法候选保留当前配置。切换不自动激活旧轮 |
| turn.resume | turn_id, expected_rev, grant_id?, increment? → dependencies, grant | 续额需同时指定前驱和正增量且有权，重复命令不能再增额。仍需逐项清理等待 |
| input.review | input_seq, scope, expected_rev, basis, decision → assessment, coverage | 仅 Master。Main 核对权限、未决区间与当前依据。同笔写裁定与业务影响。过时重读，未生效不前移核对位置 |
| turn.replan | command_id, turn_id, expected_rev, settings_rev → step, dependencies | Master 指定当前有效且兼容的配置。核查未明尝试，已存响应复用，试装失败保持停放。成功同笔关闭失效未发槽、绑定后继及原认领 |
| turn.end | command_id, turn_id, expected_rev, reason → disposition, residuals | 仅限授权处置受阻原轮。未决缺核查归属或隔离则拒绝。关闭同笔处置输入，不销账、不派发 |
| conscious_query / conscious_update | filters, cursor? / op, target?, expected_rev?, basis, delta → page / item_id, rev, state | 非创建必有目标修订。依据缺失、无权或冲突时补证或重读。审批拒绝不发布承诺 |
| master_notify | message, basis → notice_id | 重启按原授权身份查证，不按文案猜测重复。异载荷冲突 |
| task.control · reply | execution_id, question_id, revision, answer → control_id, stage | 待执行器接入。重复答复查旧回执，过期拒绝，未知交付只查原控制 |

**首试断点。** 在 A 轮保存响应并完成第一项工具后因容量不足停放并重启。B 轮独立结束，再为 A 轮换窗。对照 turn_id、步骤代次、原响应、已消费批准、剩余额度与实发组顺序，确认没有新认领或重做。另在本地通知提交后丢回执，按原授权与原命令两条路径各查到同一条通知。
