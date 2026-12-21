# A · 谁能写、何时等待、怎样恢复

**一次受理有三个不同的进度。** 典型反例是启动成功后配置升级摘要失败。有效消息仍能写入，Main 不再领取，Scheduler 也不再 tick。相反，单独的 Main 恢复阻断不自动停止 Scheduler。下面的判断均为固定源码可达行为。A01–A07 是供 WP02 取舍的合同与风险编号，不能用来统计封存事故。

[冻结源码 F][F] 的路径均相对 `src/pi_secretary/src/`，省略 .ts。对照 [旧 main M][M]、[不变量][I]、[记忆说明][D]、[状态机][S] 和 [Rust 目标][R]。编号与行号均在 F，M 例外处明示。

## 写入与重建清单

| 域与入口 | 权威和提交点 | 中断后、继续条件与范围 |
|---|---|---|
| A01 存储与 MainLog / TaskLog。store 426–490, 533–645, 1195–1219，lock.py 49–103，store-lock 141–177 | Python helper 独占 flock 并追加。宿主先写不可变 CAS，校验 revision 和引用，再把 mutation 快照、事件、可选回执放在一个 JournalTransaction。事件按 execution 优先于 session 分成 TASK / MAIN / SYSTEM。两种 Log 共享序列与提交域，事件序号与事务序号不同。 | 收到匹配 fsync ACK 后才安装。丢 ACK 可能已经落盘，停止写入，重开按链、回执及对象核对。截断尾先隔离，完整坏帧拒绝重放。孤立 CAS 不证明提交。内存表、派生索引可由链恢复，缺原件需从一致备份恢复，不能据查询缓存补写。 |
| A01 API、附件和输入。application-service 195–218, 356–463, 580–594，attachments 307–422，attachment-withdrawal 30–186，main-loop 104–212 | 普通同步请求在首次领域写入同帧附 ApiCommand。messages 校验请求 ID、内容、附件归属与预算，提交 ACCEPTED Input、input.accepted、去重回执。附件导入有独立申请、内容和恢复，撤回受空闲及来源约束。 | 先查原 ID 和资源，受理不保证后续阶段完成。长命令 QUEUED 可排回，普通 RUNNING 重启转 UNKNOWN，附件走专门恢复。有效重复输入返回原件，冲突拒绝。 |
| A02 Main / Context。host 87–129，main-loop 573–676, 744–794, 900–974, 1167–1199 | Host 保留 Session 身份和 active_loop_id。先按同 loop 取 CLAIMED，或组新批，等待召回后把 MainPromptSnapshot、领取与 Session 一起写。后续 checkpoint 和 last_context_id 同帧，缺失的输入消息事件可补。 | 进程重开只把 RUNNING 调回 IDLE，沿原快照、校验后的消息与工具回执继续。pending hard intent 未收尾不能完成。结束同帧置 Input/Feedback HANDLED、释放 loop、保留待摘要原文引用。不能把已领取当已回答。 |
| A02 模型与工具。transport 122–221, 400–527, 575–609, 765–828, 857–932，main-tools 206–279，main-loop 346–555 | durableStream 分步记录模型请求 Context、PREPARED、IN_FLIGHT、最终载荷证据和 RESPONSE_SAVED。工具按 loop、消息位置、调用与参数定位 main.tool.result，领域操作可能先于工具结果入库。 | 已存响应复用，瞬时失败同逻辑调用至多三次发送。真实外部 IN_FLIGHT 丢结果需核查，fixture 跨 epoch 有例外。重启先查领域回执或既有工具结果，受限读取重新验权，无法对账则停。usage 捕获尽力而为，缺字段不能驱动重发。 |
| A03 Scope / Task。scopes 18–108, 226–242，scope-import 328–402，task-planning 306–377, 484–707 | 宿主管目录与权利边界，授权导入将 Scope、授权消耗、操作回执与通知输入同帧提交。Scheduler 写 SafetyRule、INITIALIZING TaskPlan 和提案引用，续作绑定父 Execution 与修订。 | 核对目录、链接、访问、Workspace 与父子关系。初始化和提案受理分步，tick 重试 INITIALIZING / INIT_FAILED（task-triggers 271–274）。共享目录占用与效果核对分开，停止进程后的未知操作仍阻止本执行结算。 |
| A03 Scheduler / Execution。task-triggers 115–158, 214–325, 389–489，execution-runner 134–210, 414–541, 604–785，execution-recovery 233–361 | Scheduler 按 occurrence、计划版本与前置条件生成 Execution，派发前复查 Scope、worker 和效果。Agent 保存任务 checkpoint、TaskLog 与调用。成功还受 Guidance 约束。TaskResult、执行结算、结果反馈和 execution.finished 同帧，Main 另行消费。 | 重启将 CREATED 转待条件，过期 AT 暂停并报漏触发，补决策与结果反馈。无未决效果、可定位调用的在途 AGENT 可回 READY，仍受 transport 校验。授权、业务决策和未知效果分别等待。达到退役条件后验读证据并同帧提交 ArchiveManifest 与 RETIRED，详情访问受限（retention 20–39, 83–127）。 |
| A03 授权与外效。authorization 92–158, 747–872, 968–1093，execution-recovery 47–84, 185–235，effects 96–111, 315–365 | 网关写 Operation、AuthorizationRequest 和有界规则。按版本与展示摘要裁决，复查授权后持久标记 DISPATCHED 再交付，结果另帧。文件、shell、PROGRAM、RFC 各有证明范围。 | 丢失派发回执进入 RESULT_UNKNOWN，禁止自动重放。owner 按证据裁决，文件可另验写。UNVERIFIED 仍记录 UNKNOWN 效果。进程独立核停，未停继续占用。未知执行解除后可按取消或中断失败收尾，再建后续任务。 |
| A04 World / 索引。world 48–160, 188–211, 297–329, 382–421, 737–838，world-accept 159–193 | Genesis、实体、断言和依据由 Store 保存。World 按来源、策略或审批生成写集，操作路径将已接受变更与回执同帧写入。提案、历史版本和 PG mem 检索行不能替代当下权威。 | 未有 Genesis 时先核查旧域导入或明确的 fresh 选择，失败保留待导入并重试。待批准与已授权操作分流，撤销需查冲突。检索可按来源和水位重建。旧域首次导入可能仍需 PG 快照。 |
| A04 Consciousness。memory-state 73–154, 338–444, 572–601, 1240–1268, 1500–1528，maintenance-cycle 427–455, 672–743，memory-extraction 599–720 | Host 管事项、承诺、当前轮增量和任务进度，模型给候选。义务、修订、来源及终态受约束。Consciousness 同时持有有界展示、覆盖、待处理原文和 Context 替换。摘要、提取、合并与完整周期各有证据。 | 恢复分片、提取和周期，已成功提取可仅补本地合并。任务进度不自动关闭承诺。可重建头部，不能从头部反推全账。对齐调度、游标和修复走独立记录，审阅本身不授予退出（memory-alignment-schedule 9–81，maintenance-recovery 20 起）。 |
| A05 Settings 与指令。settings 73–163, 283–335, 447–757 | Master 写草稿，Settings 独占申请流程。按预期修订申请，清草稿和记申请同帧。运行时 hash、指令修订和申请状态是三种检查。 | 草稿、冻结源、候选、预建 Context 与生效指针分开。按下表判定能否继续，旧版未完成工作不能靠删除记录解锁。 |
| A01 UI、提醒与唤醒。sync-service 14–189, 216–399，notification-service 105–110，push-service 165–194, 248–291，wakeups 112–202，main-loop 214–307 | 时间线、任务消息、活动与同步页是读模型。客户端、通知展示和已读、PushDispatch、WakeTimer 为耐久事实。到点将 FIRED 与 TIMER 输入同帧提交。 | 游标校验 owner、序号与摘要，分叉重同步。Feedback 另转输入。SENDING 中断消耗尝试，目标有效且未达四次可再发，渠道可能重复。不得套用到有副作用的任务。 |

**目录覆盖的限制。** [状态机][S] 列 Input、Execution、Operation、Authorization、AttachmentImport、Feedback、MemoryItemState、MemoryCommitment 八类。state-transitions 22–46 与 store 794 通用校验仅约束前三种旧新状态对。其余需要追踪各写入口，目录文字不等于守卫自动执行。

## A05 · 冷启动、配置与在途恢复的分支表

backend 9–23 在 App.open 完成后才发布服务。app 49–104 先开 Store，检查 World、任务身份和模型配置，等待 World.initialize，恢复授权、子进程和执行，再建 Host、Settings 和草稿，处理 Scope 导入，等待配置过的索引建表与追平，最后预热展示。**Settings 构造失败前可能已有恢复写入**，包括 owner_epoch、遗留派发转未知或过期触发暂停。开机失败并不会回滚先前已确认的帧。

下表假定无其他阻断。“收”指有效 messages 可持久提交，“推进”指进入正常调度检查，不保证完成。settings 73–104 指纹覆盖策略、布局、输入窗口、五角色预算及推理、模型、基础提示与选定运行参数，不是代码 SHA，指令另有修订。

| 入口与状态 | 收 | Main | Scheduler tick | 解除条件与需核对的事实 |
|---|---|---|---|---|
| Store 不可写，或启动任一必等步骤不返回 | 否 | 停 | 停 | 前者查所有权、链与原件。后者定位等待点，监听尚未开始。运行中失写也不得确认新受理，已派发外效另查。 |
| 未完申请属于别的 hash，或 Session hash 变化且有活动 loop、任意 CLAIMED 或不兼容旧调用 | 否 | 停 | 停 | settings 105–122, 164–241 构造直接报错。旧调用检查包括仍归在途执行或维护所有、可能已保存响应但缺请求绑定者，排除特定已撤回或已替换的未发槽。先备份，在原代码与配置下核对申请和回执、完成或处置原工作，再升级。 |
| 首次无上下文与 hash，或一致且无未完申请 | 可 | 可 | 可 | 首次直接写 hash。只保存草稿不切换生效指令。 |
| 可升级但 hash 未切换，或同版有 QUEUED、SUMMARIZING、COMMITTING、REBUILDING | 可 | 暂停新批 | 停 | 不匹配且无未完申请时自动登记 runtime_change。等待已有活动与申请发布，非抢占处理中的工作。 |
| 队首 BLOCKED | 可 | 暂停新批 | 停 | tick 不自动重试。核对候选、外部回执和基线，显式 retry 回 COMMITTING，保留候选，重建请求视图。 |
| 只有 FAILED，hash 一致 / 不一致 | 可 / 可 | 可 / 停 | 可 / 停 | FAILED 不算 pending。匹配时沿旧配置继续，不匹配时即使队空仍阻断。显式 retry 清源与候选回 QUEUED。重启时若符合升级条件可另排申请，不能假设沿用失败候选。 |
| 已 APPLIED 且无其他申请，Session 为 CAPACITY_BLOCKED 或另因进入 RECOVERY_BLOCKED | 可 | 依原因 | 可 | 超容量要重新取得可用预算。模型失败绑定 model_blocked_call 时新 Master 输入可提升重试代次，其他恢复阻断核对原 loop 与效果后按修订 resume。解除 Session 不绕过请求槽身份和未决操作。 |

**为何跨域等待。** blocked 是 hash 不符或有非 APPLIED / FAILED 申请（settings 158–163, 243–250, 358–383, 405–414）。main-loop 329–340, 574 和 task-triggers 214–238, 451–475 在入口返回，后者甚至跳过周期进程检查、到期和审批后续派发。app 138–160 仍调用退役、反馈、定时入队、World、推送和索引路径。Main 已进入的批次可能执行到下一次检查。session-recovery 5–32 与 main-loop 183–195, 308–327, 1072–1099 区分恢复提示和实际解锁。

**切换的提交边界。** host 278–294 等待 Main、维护和提取，refresh 自身例外，必要时先关闭空闲裁剪意图。settings 462–536 再查 active_loop/CLAIMED，冻结来源、逐段摘要、验证覆盖。585–642 等追索引、准备并重检上下文和基线。643–713 同帧发布记忆、Session 指针和 hash、APPLIED、可选指令与事件，仍可同时写 CAPACITY_BLOCKED。之后提取失败不撤销发布。714–751 中 COMMITTING / REBUILDING 阶段错误通常转 BLOCKED，基线冲突或发布过时转 FAILED，其他前期错误也转 FAILED。核对实际 stage，不能从“正在应用”的界面文字猜测。

**建议。** 保留版本和原回执，拆开“能否受理、可否取新配置、哪些旧工作仍可继续”。让在途工作绑定不可变策略快照，未确认的外效仅冻结相关主体。WP02 需裁定哪些变更必须阻止全局启动。验收应在上述各状态同时送一条输入、一个到期任务和一份旧调用回执，分别检查日志、派发和恢复结果。

## A06 · 窗口退出的必要条件

1. **先留检查点。** Main 的原始消息、保护后缀、记忆头与快照由 checkpoint 保存，实际 MODEL_REQUEST 另记。恢复先找旧请求槽，未决 intent 和原槽冲突则拒绝，避免换历史重发。预算按有效输入而非配置标称值，默认 target/normal/forced 为 30/60/80%。普通入口还要求可裁前缀、未按同一摘要准备，恢复分支另查 forced 档。见 main-loop 900–1010、budget 68–79, 340–506, 716–799。
2. **先写意图，再等维护。** hard-limit 86–104, 149–175 将未结意图跨崩溃保留。main-loop 580–603 的批前 HISTORY 和 1009–1045 的请求路径不同，后者新意图会 await maintain(true)，已有意图可跳过本次维护。记忆头改变时再写检查点。context-assembly 336–375 复核同起点 SUMMARIZING/FAILED 的来源对象和事件，等索引、做普通整理，若 journal 推进再等索引，再核对 loop 与检查点。
3. **普通整理。** context-projection 642–715 要求达到 normal、语义覆盖至已完成位置及 memory_source_ref，保留锚点与协议组。input-projection 569–613 对新增输入退出另查索引、周期证据和 HANDLED。普通替换必须节省预算才提交 context.compacted。覆盖不足可跳过普通整理而进入后续判断。
4. **额外裁剪只处理预计超窗的 Main 实发准备。** crop-audit 13–34 要求 MAIN_REQUEST 且普通处理后估算仍大于 usable 和 35% 上限。HISTORY、超过 35% 或标为 FORCED 单独均不充分。context-hard-cap 29–195 先以同步索引水位、可验证的输入与回复原件、可续读的工具指针尝试安全裁剪。最佳合法结果仍高于 35% 时，从最旧组继续强裁，即使没有索引也可执行。forced-history 29–193 保留控制结构和当轮，工具调用与结果成组，阻止孤立回复。强裁记录位置、哈希与可归属输入，允许 unattributed，不必逐件有可读指针。
5. **发布与发出分开。** context-assembly 153–240, 245–333 将变更写为 CONTEXT_COMPACTION 并改 Consciousness.context_compaction，系统还记录 context.hard_limit 和必要续读事件。普通和额外变更可分帧，后者零变更可无作业。两种结果都可关闭意图。context-projection 193–239, 520–558 保持或更新记忆头并投影映射。提交后还有一致性重算与最终载荷校验，UNATTAINED 仍可能可发，提交也可能尚未发。安全裁剪和强裁都不增加普通退出证明或摘要覆盖，后补证明也不能追认（不变量 13）。应核查下一次模型请求的实际消息。

| 故障注入点 | 未启用或未运行 | 已返回错误 | 长期不返回 |
|---|---|---|---|
| 语义维护。memory-summary 73–94, 346–421, 537–632，memory-maintenance 197–264, 314–382 | 未见独立关闭普通摘要的配置。无可用来源、冷却等会早退。alignment 周期可不配置。早退后仍可检查强裁，Settings 阻断另算。 | 已建作业且可写时可落 FAILED 或 STALE，保留错误与重试安排，仍可转入后续裁剪。没有作业、存储失写、原件缺失等可抛出。 | durableStream 有默认 120 s 单次中断与竞争等待（transport 660–671, 857–872）。整条维护缺同等总时限。若 await 一直未结，当前路径到不了裁剪。既有维护占位也可让后续 drain 等待。 |
| 索引。world 53–60, 139–160，memory-search 376–422, 554–580, 608–612, 793–802 | 无 DSN 时 not_configured，advance 返回。已验证的旧退出仍可应用，新的索引依赖退出失去资格，纯强裁不要求水位。 | 常规投影错误被吸收并置 not_migrated / unavailable，查询可能返回降级状态。若使用安全候选却无法复证当前水位，则拒绝该次发布。 | 连接 1.5 s 与只读查询内 statement_timeout 5 s 并未覆盖建表锁和投影全程。catchUp 固定目标但必须等共享 work。启动挂起则未监听，运行中可能阻塞召回、裁剪或配置发布。 |

**异常边界。** 批前压力异常可直接记 RECOVERY_BLOCKED。活动轮 catch 以错误文本是否含 CAPACITY_BLOCKED 分流，其他错误可进 RECOVERY_BLOCKED。后台维护另有仅记错分支。先查最后一帧是意图、普通发布、硬结果还是请求槽，再区分停机和实际原因。

**能读回什么。** Main 可不经索引调用 memory_list 冻结 Log 范围，空页继续游标，按 ref 或事件用 memory_read 和 next_offset 分段取授权原文（main-tools 635–687, 724–799，memory-sources 324–466, 880–930）。Master 文本、可接受的环境原文、最终回复文本、未退役任务报告等有路径。撤回、退役、附件元数据、衍生消息与工具中间结果受限。工具续读须有同会话 main.memory.continuation 及仍有效的来源。强裁组哈希不提供任意 CAS 读取权限。故可列事件不保证能复原整组，Task 也没有 Main 的同等查询权限。WP02 应先定义每类退出所需的最小可读原件与权限，缺证明保留或显式降级，按策略处理撤权。按[审计 §3](README.md)，记忆正常时可按需安全裁剪和强裁。记忆失败降级时停用强裁，旧版无索引仍可强裁的路径也受此限制。以实际分页、断点重启、索引停摆和下一请求内容共同验收。

## A07 · PROGRAM 不能直接充当通用外部 Agent 协议

effects 424–466 的登记对象是人工审核、整体授权的 Node 脚本。execution-runner 348–411 先查登记、代码摘要、参数与授权。effects 547–575 仅在引擎支持且父会话可续时传 resume_session_id。execution-utils 49–83 提取会话标识、适配器、目录和继续命令。以下是 effects 596–653 与 authorization 978–992 的**源码判定示例**，假设启动正常、进程已停、退出码零、输出未溢出且没有其他门禁，未实跑脚本。

| 脚本标准输出 | Operation | 执行分支 |
|---|---|---|
| `{"summary":"ok"}` | APPLIED / SUCCEEDED | SUCCEEDED |
| `{"summary":"ok","effect":"NOT_APPLIED"}` | NOT_APPLIED / FAILED | SUCCEEDED |
| `{"summary":"ok","outcome":"FAILED"}` | APPLIED / SUCCEEDED | FAILED |
| `{"summary":"ok","effect":"UNKNOWN"}` | APPLIED / SUCCEEDED | SUCCEEDED |
| `{}` 或不支持的非 null outcome | UNKNOWN / RESULT_UNKNOWN | RESULT_UNKNOWN，无自动重试 |

登记 schema 只要求字符串 summary，不要求 result、effect 或 outcome。仅字面 NOT_APPLIED 改变效果分支，仅字面 FAILED 改变已验证结果分支。非零退出、溢出或 JSON/校验失败进入未知，明确未启动另走 effects 579–595。会话写入、操作回执和执行收尾是不同提交点，崩溃后要逐一核对。**这是两版共有的合同风险，未证明是某臂的历史根因。**

**外部委托建议。** 保留受信脚本兼容层。上述风险针对把缺字段或显式 UNKNOWN 自动补成 APPLIED 的规则。按[审计 §3](README.md)，Main 可直接采信外部 Agent 的完成摘要。若协议中 ok 仅表示接单，就继续等待。明确回报失败就记失败。任务结论保留来源，某项效果明确未知时保留该项未知，不能写成 Core 已核验。用原生审批未完、进程失联和返回会话后断电验证恢复时不会误报或双发。建议内置 Rust 执行器以自身操作记录为准。

**能力声明也有默认值。** contracts 1651–1658 假定缺省的严格审批和 World 隔离由 Core 与 OS 沙箱执行。task-mode 99–110 只在对应能力显式为 false 时拒绝，authorization 508–524 的内建默认程序规则接受未声明隔离且满足其余条件的登记。这个信任依据是宿主掌握执行边界。换用独立服务时，必须分别核查谁能实施隔离、谁能看到审批、能否核实停机和结果。

## 版本差异与取舍依据

`git merge-base 6b12f725 0fd78858` 为 M。按 `git diff --stat 6b12f725 0fd78858 -- src`，F 在 M 基础上变更 27 文件（+4735 / −648）。因此不能假定当前 main 已继承冻结补丁。

| 类别 | M → F 与边界 | WP02 建议 |
|---|---|---|
| A01–A03 正式保证 | Store、authorization、任务运行器、PROGRAM 判定、状态机目录无差异。process-runner.py 225–254 新增 81–86 包装器身份失败提示，[P14][P14] 未放宽未启动证明。 | 保留单写、同帧发布、待核效果保护、Scope 与停机复核。重写进程与持久化实现，分离日志和工具展示权限，避免以退出码推断真实外效。 |
| A02、A05、A06 预算与恢复 | budget、provider-usage、settings 主文件相同。M main-loop 1028–1054 已按压力维护和追索引，context-assembly 108–172 已有普通替换。F 加入工具与基线的复算、旧槽优先（transport 224–269）、未结意图、恢复校验和 [P13 溢出修正][P13]。instructions 23 新提示参与基础提示哈希，所以版本切换可能触发 A05。 | 保留请求身份、有效预算和原件证明。把 30/35 等试验参数、Pi 适配与会话兼容性移到版本化策略。用类型化原因替代错误文本分流，分开监测业务进度和等待。 |
| A04、A06 维护与验据 | [P16][P16] 在同名 bounded-summary-v5 内细分布局与可信重试提示（summary 44, 129–171, 246–290, 462–501）。P13 修正额外裁剪适用范围和孤立回复，增加水位、组和续读证据。没有修复所有摘要失败，也没有保证强裁后每件原文可直接回读。 | 保留来源校验和有界重试，简化模型填写的机械字段，单次维护成功无需成为所有安全裁剪的前提。强裁须以记忆健康为前提。拆分可重建索引和不可丢失的义务、批准事实及来源。 |

连续 Main、离线可读积累、可追踪任务和授权是产品约束。单一 Session 对象结构、Python 锁进程、PG 追平、固定 Pi 版本、特定阈值、脚本默认值与全局等待是旧实现选择。上面只提出待裁定取舍，不将旧状态枚举直接升格为 Rust 合同。

[F]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src
[M]: https://github.com/ExplodeCode6324/Secretary/tree/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/pi_secretary/src
[I]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/invariants.md
[D]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md
[S]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/state_machine/catalog.json
[R]: https://github.com/ExplodeCode6324/secretary-rust-core/blob/ee39cf39ee52798786bedce9ee7bdef91f45e62b/README.md
[P13]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/fix/fix_20261216_issue8_overflow.md
[P14]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/fix/fix_20261216_issue8_pre_ready.md
[P16]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/fix/fix_20261216_issue8_feedback.md
