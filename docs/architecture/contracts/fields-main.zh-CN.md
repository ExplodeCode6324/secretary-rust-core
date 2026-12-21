# WP06–WP07 · 主会话、窗口与工作

[类型与事务约定](fields-store.zh-CN.md) · [English](fields-main.en.md) · [模型与工具](fields-runtime.zh-CN.md) · [验收](../acceptance/index.zh-CN.md)

首试使用真实的受理、模型、工具、原文直读、Work 和本地通知路径。下文提及的外部执行、调度和语义记忆接口在对应模块接入时启用。未启用时不得伪造数据或展示可用工具。

## [Main](../modules/main.zh-CN.md) · 输入与接续

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Session | session_id ID, activity_generation N, last_foreground Utc?, last_class Enum?, consecutive N, foreground_batches N, ready_heads [Ref] | 每域唯一。前台活动前时间为空。普通进度不刷新。活动槽由 Turn 约束，认领同笔保存上次类别、连续批次、前台批次与就绪队首，按[公平规则](../system/dependencies.zh-CN.md)恢复 |
| Input | input_id ID, session_id ID, source_id ID, source_manifest Ref, origin Enum, accepted_at Utc, state Enum, turn_id ID?, disposition Ref?, withdrawal Ref? | Main 受理时同笔固定完整有序来源与内容版本，以便重启核覆盖。Claimed 有唯一轮，Handled 保留轮与处置。Withdrawn 仅限认领前。认领后撤回限制读取，保留原责任 |
| LocatorUnit | unit_id ID, input_id ID, span SourceSpan, segmentation_rev Pos | Main 唯一定义单元，Context 只引用。按原件身份、内容修订、分段规则和位置稳定定位。随检查点保留实际使用的映射。模型只选 ID，不填偏移与修订 |
| Pending review | input_seq Seq, input_id ID, potential_scope Ref, assessments [Ref] | 可能改变要求的受理输入同笔建立。按域内输入顺序唯一，保守范围不为空。每项判断绑定范围、审阅版本、依据和 Unrelated、Applied 或 NeedsDecision。空列表表示尚未核查 |
| Coverage | scope Ref, verified_through Seq, pending_ranges [Range], evidence [Ref] | 按相交范围核到最新受理。Range 为未结输入区间。无判断或待裁决阻断。Applied 与创建并绑定新对象或冻结被更正的旧要求同笔。[派发](../modules/action.zh-CN.md)前事务内重验 |
| Assessment | input_seq Seq, scope Ref, revision Pos, rule Ref, basis [SourceSpan], proposal Ref?, decision Enum, affected [Ref] | [Main](../modules/main.zh-CN.md) 核定。结构规则、Saved 提案或人工裁定可追溯。新对象的结论不能清除其他范围 |
| AuthorizationManifest | authorization_id ID, origin Ref, revision Pos, basis [SourceSpan], entries [Entry] | 以域和原始授权链唯一定位，保留修订。按权威要求解析，不按模型键或文案猜测 |
| AuthorizationManifest.Entry | delivery_id ID, kind Enum, target Ref, requirement_rev Pos, occurrence_id ID, predecessor Ref? | 依据明确条件、规范目标与授权次序固定分项和机会。改绑保留身份，追加须核前驱。与 [Task](../modules/task.zh-CN.md) 跨任务去重共用 |
| Turn | turn_id ID, session_id ID, claims [ID], state Enum, step Ref?, grant_id ID, plan Ref, wait [Dependency], observed [Ref], disposition Ref? | claims 首项为唯一独立请求，其余仅限该轮明确关联答复。最多一个 Active。非终态有步骤，仅 Parked 有非空依赖集，逐项按对象与修订解除。Closed 保留处置，禁止重开 |
| Step | owner ID, ordinal N, generation N, binding Ref, predecessor Ref?, checkpoint Ref?, group Ref?, intent ObjectRef | 所有者、步骤号和步骤代次唯一。重拟递增代次，首步无前驱。检查点、未闭合工具组和剩余意图绑定原身份。分步续办不得重置额度或换轮重领 |
| Feedback | execution_id ID, kind Enum, subject_id ID, revision Pos, payload Ref, state Enum, input_id ID?, reason Ref? | 执行接入后，前四项唯一。Question、Partial、Final 分别绑定问题、分项和最终结果。Queued 与执行观察同笔。Linked 唯一关联非 Master 输入，应主动展示时同笔发布。Suppressed 需依据 |

## [Settings](../modules/settings.zh-CN.md) 与 [Context](../modules/context.zh-CN.md)

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Application | application_id ID, base_rev Pos?, candidate ObjectRef, state Enum, decision Ref?, activated_rev Pos? | 初始化后必须核对原生效版本。验证前不生效。仅 Activated 产生新生效修订，和指针交换、事件同笔。拒绝保留原因 |
| Binding | settings Pos, instructions Pos, schema Digest, model Ref, policy Ref, tool_set ObjectRef | 新轮固定配置、指令、工具和模型。政策含许可模式、窗口与独立上限、预留、发送及重试限额。默认 default。auto_renew 缺省关闭。凭据仅用受限引用 |
| Policy | mode Enum, config_window Pos?, input_cap Pos?, output_reserve Pos, reasoning_reserve N, tool_growth N, safety_margin N, send_allowance Pos, auto_renew Renewal?, retry_limit N, call_timeout_ms Pos | 缺省独立上限不解除原生限制。独立推理才另扣。按首次 Prepared 计算每次逻辑调用的绝对期限，重试与重拟不延长 |
| Renewal | increment Pos, max_batches Pos, renewal_window_ms Pos | 缺省不续办。首份额度签发时固定自动续办绝对上界，后继不滚动 |
| Gate | grant_rev Pos, scope_rev Pos, visibility ID, evidence [Ref] | 所有模式逐页重验授权、来源和范围。纯读含事务外查询免逐次批准。混合或效果未知不得按纯读处理 |
| Residency | owner Ref, revision Pos, context_generation N, retained [ID], exits [Ref], reset_reason Enum? | Main 会话或原生 Execution 各一个当前版本。Context 同笔验证 expected_rev、退出与闭合组增量。retained 按 GroupId 唯一。重启保留代次，普通重拟不换代 |
| ClosedGroup | owner Ref, group_id ID, closed_at_seq Seq, ordinal N, sources [Ref] | Context 随闭合事件固定原始顺序。按所有者与 GroupId 唯一，按 closed_at_seq、ordinal 排序。来源保留原 input_seq、事件与发生时间。旧检查点无覆盖权 |
| Checkpoint | slot CallSlot, base_rev Pos, revision Pos, inputs [ID], groups [ID], exits [Ref], status ContextStatus, manifest Ref?, mapping [WireSpan], unit_maps [Ref], policy Ref, health Ref, budget Ref, wire ObjectRef | 可发送时与 Prepared 同笔。WireSpan 绑定原件、区间、转换和实发位置，只有可逆原文抵扣缺页。unit_maps 引用核查单元映射，完整性按受理清单判定。容量不足单存等待和已验证退出，无许可 |
| ContextStatus | schema_version Pos, revision Pos, context_generation N, reset_reason Enum?, crop_strategy Enum, safe_evicted_groups N, forced_evicted_groups N, has_unrestored_forced_history Bool, history_manifest ID?, available_recovery_tools [Text] | 随实发计量。本次组数与单次启动计数分离。即使 none 且暂时读全，仍按可见待整理区间置位。仅列实际可用工具 |
| Manifest | manifest_id ID, owner ID, revision Pos, visibility ID, root Ref, pending_rev Pos, assembly_delta Ref | 缺页、待整理和可披露不可用项均空才省略。分段共享根按序定位组、来源、区间、退出原因和历史检查点。冷段按需分页 |
| ForcedExit | checkpoint_id ID, owner ID, boot_id ID, ranges [Ref], pending [Ref], settlements [Ref] | 新强裁提交一次，含 Capacity 无 Call 的退出。只核销已冻结并成功处理的交集。永久撤回单列不可用，暂失权限不核销 |
| ForcedBoot | boot_id ID, count N, thresholds Ref, level Enum | 启动冻结 0 < 提醒 < 建议停机，初设 10 与 20。按新强裁检查点同笔累计。仅重启重置计数，不清待整理 |

## [Work](../modules/conscious-work.zh-CN.md) 与[本地通知](../modules/notification.zh-CN.md)

| 对象 | 逻辑字段 | 守卫与原子性 |
|---|---|---|
| Work | item_id ID, kind Enum, protection Enum, registered_at Seq, acceptance_receipt Ref?, review_of Ref?, basis [SourceSpan], scope ObjectRef, criteria [Criterion], due_at Utc?, next_attention_at Utc?, state Enum, proof [Ref], release Ref? | 记录实际登记时点。承诺须有唯一工具接受回执且条件非空，其他类型不得带接受回执，发布答复不能登记。争议核查的 review_of 必指原终态修订及条件，不改写旧履约 |
| Criterion | criterion_id ID, required ObjectRef, evidence [Ref], outstanding [Ref] | 关联条件和未决影响，按当前有效证据推导剩余条件。Protected 开放事项不能因省略或失去原文自动结清。Fulfilled 要求全部证据，Cancelled 需 Master 解除依据 |
| NoticeBasis | sources [SourceSpan], selector Ref? | 原件非空。selector 仅引用已登记的 Work 条件或 AuthorizationManifest.Entry 及修订。同源多项必须指定。逐项核实原文、权限、目的和机会。不得由模型分配身份 |
| Notice | notice_id ID, origin Ref, purpose Ref, occurrence Ref, body ObjectRef, related [Ref], receipts [Ref] | 提醒的 origin、purpose、occurrence 依次引用 authorization_id、delivery_id、occurrence_id，三者组合唯一。反馈通知沿用 Feedback 键。区分本地发布、客户端展示与 Master 已读，重试返回原时间 |

## 公开命令与恢复路径

所有写入使用[命令外壳](fields-store.zh-CN.md)，表中省略已绑定的共同参数。未确认提交先查回执。

| 入口 | 参数 → 结果 | 拒绝或恢复 |
|---|---|---|
| main.accept | text / authorized source → input_id, tx_seq | 同键重放不重建输入，异载荷冲突。缺原件不能返回 Accepted |
| settings.stage / activate | candidate / application_id, expected_rev → application, active_rev? | 非法候选保留当前配置。切换不自动激活旧轮 |
| turn.resume | turn_id, expected_rev, grant_id?, increment? → dependencies, grant | 续额需同时指定前驱和正增量且有权，重复命令不能再增额。仍需逐项清理等待 |
| call.renew | command_id, predecessor CallSlot, expected_rev, basis → slot, deadline | 仅 Master。已证过期未发，现权、额度、装配均有效才同笔建立唯一后继和 Prepared。保留原步骤与累计耗用。重放查回执 |
| input.review | input_seq, scope, expected_rev, basis, decision → assessment, coverage | 仅 Master。Main 核对权限、未决区间与当前依据。同笔写裁定与业务影响。过时重读，未生效不前移核对位置 |
| Main.assess | input_seq, scope, expected_rev, basis, decision → assessment, coverage | 仅宿主内部，无模型工具或客户端写权限。按原范围重验，保留未决部分 |
| turn.replan | command_id, turn_id, expected_rev, settings_rev → step, dependencies | Master 指定当前有效且兼容的配置。核查未明尝试，已存响应复用，试装失败保持停放。成功同笔关闭失效未发槽、绑定后继及原认领 |
| turn.end | command_id, turn_id, expected_rev, reason → disposition, residuals | 仅限授权处置受阻原轮。未决缺核查归属或隔离则拒绝。关闭同笔处置输入，不销账、不派发 |
| conscious_query / conscious_update | filters, cursor? / op, kind?, target?, expected_rev?, basis, delta → page / item_id, rev, state, receipt | 创建必有类型，非创建必有目标修订。无权拒绝，缺证或冲突重读。首次承诺使用 create 与 commitment，批准未决不得确认 |
| master_notify | message Text, basis NoticeBasis → notice_id | Core 从 basis 唯一映射授权、分项、机会。歧义待裁，同身份异载荷冲突，丢回执按原键查 |
| task.control · reply | execution_id, question_id, revision, answer → control_id, stage | 待执行器接入。重复答复查旧回执，过期拒绝，未知交付只查原控制 |

**首试断点。** 在 A 轮保存响应并完成第一项工具后因容量不足停放并重启。B 轮独立结束，再为 A 轮换窗。对照 turn_id、步骤代次、原响应、已消费批准、剩余额度与实发组顺序，确认没有新认领或重做。另在本地通知提交后丢回执，按原授权与原命令两条路径各查到同一条通知。
