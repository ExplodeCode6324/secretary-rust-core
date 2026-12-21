# 架构决策记录

[总览](../README.md) · [English](architecture-decisions.en.md) · [审计证据](../../audit/README.md) · [实现差异](../../audit/implementation.zh-CN.md) · [性能](../../audit/performance.zh-CN.md)

本页集中记录历史原因和替代保证。D 编号对应架构选择，后附工具、规则原号和旧状态的逐项去向。新系统的运行合同以链接中的规格为准。任何改变保证的修订都须同步修改对应决定、模块和验收断言。

依据为 [旧 main][M]、[送测版][F]、[WP01 反馈](../../audit/README.md)与[封存核验](../../fix/2026-12-21-issue4-wp02/record.zh-CN.md)。A、B、P、X 编号沿用审计。故障数字限对应批次。下表代价是设计判断，性能与记忆收益待测。

## 取舍与代价

| ID · 原意和证据 | 决定及替代保证 | 承担的代价 |
|---|---|---|
| D01 · 旧 [#150][old] [#151][split] 拟以更名和迁移保留连续性。P04–05 暴露启动及写入成本 | 保留用户流程，废弃旧库更名、运行依赖及 DTO 兼容前置。采用[独立 Rust 进程](../system/dependencies.zh-CN.md) | 不自动导入原域，进程故障需要整体重启 |
| D02 · A01 的 helper 和 ACK 保护持久确认，但回复丢失仍要对账 | 重写为 [SQLite 事务与不可变 CAS](../system/persistence.zh-CN.md)，保留单写和幂等 | 跨介质需发布协议和一致快照，单写需限制长事务 |
| D03 · A02、B01–02b、B11 全会话阻断牵连无关对话，合批拒绝可能丢独立问题 | [Main](../modules/main.zh-CN.md) 独立输入分轮，停放后重验，Core 定位原件单元，未知影响继续待核 | 模型只提语义判断。范围不清可能延迟派发，保留直接裁定 |
| D04 · A01、X02 需要区分执行细节、主线和原件 | 保留逻辑分流。[Log](../modules/log.zh-CN.md) 强化跨流定位、原文分页与执行器离线读取 | 长期保留目录和引用，每页重新检查访问权 |
| D05 · A06、B04 普通退出等完整周期及索引，强裁却可缺回读依据 | 废弃周期门槛。[Context](../modules/context.zh-CN.md) 逐组证明可回读，强裁仅放宽近期保护。降级禁强裁 | 必要内容放不下时单步暂停 |
| D06 · [送测提示][hint] 仅通告可能裁剪。29 次退出中 28 次混合。X02 的 10 个退步样本答前未见读页，因果未证 | [请求](../modules/context.zh-CN.md)区分当次策略、缺页与跨轮待整理。按段摘要核销，撤回另列。启动内按检查点计数，默认 10 次提醒、20 次建议停机维护 | 保留可查冷段与实发证据。提示不能保证模型理解 |
| D07 · A04 混合义务与背景，B05a 暴露维护校验失败风险。两条承诺入口难以一致审批 | [工作记忆](../modules/consciousness.zh-CN.md) 自动维护分段。废弃单列 Ledger 和手工整表更新。首次承诺仅经 conscious_update → Work.accept，确认引用回执。履约反证另立关联核查 | 可能增加工具往返。文字仍可能漏登，保留对齐补录。各段核实修订 |
| D08 · A04、X03、X05 中历史陈述、纠正和当前事实可能分歧 | [World](../modules/world.zh-CN.md) 持久记录接受、双时点与补偿，禁止从摘要重判已接受事实 | 争议保留待定，派生内容需跟踪依赖 |
| D09 · B05、B05a、P03 记账与模型输出耦合，失败拖累多段 | [分段维护](../modules/maintenance.zh-CN.md)与[双向对齐](../modules/alignment.zh-CN.md)独立从原文发现遗漏，按需恢复旧事项。Core 分配身份。[索引](../modules/index.zh-CN.md) 独立追赶 | 请求次数可能增加，必须区分扫描、采纳、实发与真实效果 |
| D10 · A03 的多种等待和初始化分支负责防止漏派重派 | [Task](../modules/task.zh-CN.md) 拥有目标，[Scheduler](../modules/scheduler.zh-CN.md) 仅触发，统一等待原因并持久去重 | 重叠与漏触发需 Master 决定 |
| D11 · A07、B07–08 的进程退出与渠道回执证明力不同 | [Execution](../modules/execution.zh-CN.md) 按条件验收，[Executor](../modules/executor.zh-CN.md) 保留原生身份。授权内纯读逐页核权免批，事务外读取独立登记 | 需证明没有副作用。外效失联仍可能需人工核查 |
| D12 · A03、B06 重复目标、未知效果和许可互相影响。把首次编辑算成交付会锁住修订 | [Task](../modules/task.zh-CN.md) 按成果预占。仅明确可编辑时允许同一执行分步修改。[Action](../modules/action.zh-CN.md) 分开效果与进程，[Scope](../modules/scope.zh-CN.md) 管占用。停止跟进仍保留隔离 | 必须逐步核前像，不能借可编辑授权重复一次性交付 |
| D13 · B03、P01–03 帧缺字段、估算偏差与重试放大。旧版动态前缀损害复用 | [Provider](../modules/provider.zh-CN.md) 实编验证稳定历史和当前受信位置。按帧取证，预算与发送同体，响应先存。仅明确续办可替换已证过期未发调用 | 不合格协议拒发。模型理解和缓存收益待测 |
| D14 · A05 设置申请可能依赖语义重建 | [Settings](../modules/settings.zh-CN.md) 切生效版本，已发按原版，派发验现权 | 保留历史解码能力，不兼容工作单独隔离 |
| D15 · A01、B05b 展示截断导致证据不全 | [客户端](../contracts/client-api.zh-CN.md) 固定快照分页，[通知](../modules/notification.zh-CN.md) 区分发布、展示和已读，[诊断](../contracts/diagnostics.zh-CN.md) 独立 | 需支持重同步与全量取证 |
| D16 · B09–11、X01–05 的执行、评分和适配缺口不同 | [测量](../contracts/measurement.zh-CN.md)隔离。正常日志脱敏，[fixture](../contracts/fixture.zh-CN.md) 加逐条件证据和获权模型输出。两者写前分卷，保留原卷 | Master 管理容量。失写单列未知，保留分母与反例 |
| D17 · Master 补充长期窗口整理目标，A06 与 B04 提醒退出依赖风险 | 空闲时[软重置](../modules/soft-reset.zh-CN.md)，先维护与核对，保留少量接续信息。与压力裁剪及普通退出分开 | 整理额外耗费资源，证据不足只能推迟，效果待测 |
| D18 · D08 的长期事实需支撑别名、设备、代管关系与能力判断，B06 暴露外效验据风险 | [World](../modules/world.zh-CN.md) 提供实体和登记关系，[Executor](../modules/executor.zh-CN.md) 提供实时能力，授权与效果另验 | 探测需时，歧义与不可核能力可能暂停派发 |

### v7 · 旧证据与补充取舍

**D06、D13。** 旧 [Stage E][stageE] 观察到 Secretary 和 pi 缓存表现分化。旧主线和冻结版都已在当前输入前组装宿主动态内容，见 [main][prefixMain]、[冻结实现][prefixFrozen]、[来源核验][carrier]与 [#123 回归测试][prefixTest]。继承稳定布局和来源核验。旧代码内部使用 user 角色加宿主标记，这只能证明宿主能辨别来源，不能替新协议证明模型可见优先级。故删除 v6 单系统头追加动态状态的退路，按[实发序列](../contracts/measurement.zh-CN.md)验收，放弃以缓存命中推断权限正确。

**D03、D05、D09、D17。** 停放不是窗口分支。[闭合事件](../modules/context.zh-CN.md)决定组序，原始要求仍按来源与更正生效。强裁保持健康门槛，停维护如实保留待整理。未答问题能隔离才整理其余历史。增量核验复用有效证明，周期回扫继续发现旧遗漏。代价是局部容量等待和回扫开销。

**D01、D02、D04、D15、D16。** [Store](../system/persistence.zh-CN.md) 管持久格式与组合对象，冻结逻辑字节和列表版本，释放物理读事务。日志分卷另设主动低水位，保留全部原卷。代价是迁移副本空间、重同步和可能缺失的观测。无头凭据失效仅限制依赖能力，沿 [World](../modules/world.zh-CN.md) 和现权复验恢复。

[stageE]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/fix/archive/evidence/issue122-capability/stage-e.md#L208
[prefixMain]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/pi_secretary/src/main-loop.ts#L900-L904
[prefixFrozen]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/main-loop.ts#L855-L859
[carrier]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/turn-context.ts#L13-L45
[prefixTest]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/test_case/offline/issue123/request-stability.test.ts#L24-L229

## 旧 Main 工具的去向

[旧 main][mt] 与[送测版][ft] 静态定义各 16 项。下表将它们映射到 [14 项新工具](../modules/main.zh-CN.md) 和直接管理入口。名字不构成兼容承诺。

| 原入口 | 新入口和边界 |
|---|---|
| memory_state, memory_update | conscious_query, conscious_update。工作视图离线仍可用 |
| memory_candidate_resolve | 事项走 conscious_update，事实走 world_propose。须批准的决定经管理端 |
| memory_search, memory_list, memory_read | world_search 与 log_recall 分域，log_list、log_read 确保无索引直读 |
| memory_propose_change, memory_undo_change | world_propose 提案及补偿，按现权审查 |
| scope_import, scope_query | 授权管理端导入，task_query 发现许可范围 |
| task_propose, task_query, task_control | task_create, task_query, task_control。无隐式重派 |
| schedule_wakeup, cancel_wakeup | schedule_create, schedule_control，新增 schedule_query |
| MasterInteract | master_notify 只发布本地通知 |

[hint]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/instructions.ts#L23
[mt]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/pi_secretary/src/main-tools.ts
[ft]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/main-tools.ts
[old]: https://github.com/ExplodeCode6324/Secretary/issues/150
[split]: https://github.com/ExplodeCode6324/Secretary/issues/151

按旧 [main 规则][M] 和 [冻结规则][F] 的原编号裁定。两版各 26 条，第 12、13 条的范围有变化。main 要求新退出具备完整周期证明，冻结版限定为普通退出，另为超窗裁剪举证。[冻结提示与退出说明][P] 和 [诊断合同][D] 中的压力判定、移出与实际请求分别取证。下表规定 WP03 应继承的验收语义，不宣称 Rust 已通过旧测试。

**保留**指保留语义并重新实现。**重写**指调整行为或责任边界。**废弃**指取消原约束，表内仍指出需要独立保护的事实。A、B、X、P 编号指向 WP01。目标合同分别见[存储](../system/persistence.zh-CN.md)、[运行时](../modules/execution.zh-CN.md)、[记忆](../modules/context.zh-CN.md)及[验收](../contracts/invariants.zh-CN.md)。

## 逐条裁定

| 原号与主题 | 决定 · 依据 | 所有者、理由与替代验收 |
|---|---|---|
| 01 单写 | 保留 · A01 | 存储按数据域独占写入。第二进程、失权或关闭后的写入均须失败。SQLite 串行事务取代 helper。 |
| 02 持久确认 | 保留 · A01 P04 | 存储在提交后才发布状态。丢回执按原命令重查，避免二次安装。删除自制 journal 的管道 ACK。 |
| 03 不可变原件 | 保留 · A01 | CAS 先发布再引用。拒绝链接替换、截短及等长篡改，可定位受损来源。孤件不能证明领域提交。 |
| 04 成功响应 | 保留 · A02 | Call 完整保存成功响应后才按稳定身份执行工具。断电后复用已存响应，已执行工具查原回执。 |
| 05 模型重试 | 重写 · B01 B02a B02b P03 | Call 跨重启累计尝试。只有可安全重复的暂时失败才有界退避。预算让出、授权拒绝、容量不足和发送结果未知分流，废弃固定三次及全会话阻断。 |
| 06 审批 | 重写 · A03 A05 | 两种模式均按范围放行纯读。strict 对内置写入、委托、控制、通知和首次承诺逐项核展示摘要、目标与修订，禁止记住批准。失效授权不能派发。 |
| 07 未决效果 | 重写 · A03 B06 | Action 保留目标前后证据和核查入口。核实写入或未生效才能据此推进。部分生效单列，未验证裁定不证明可重试。存活未知仍隔离相关资源。允许 Master 终止跟进，保留未知，禁止据此宣告正常结算。 |
| 08 进程启动 | 重写 · A03 A07 | Action 先记尝试与可用身份，Execution 按尝试绑定后到的原生会话。无可靠未启动证明就先核查。删专用启动帧要求，退出码不能证明目标效果。 |
| 09 执行根 | 保留 · A03 | Execution 冻结 Scope 修订和根。编辑仅影响后续执行，冲突检测仍覆盖占用的旧根，禁止并发冲突写。 |
| 10 隔离 | 保留 · A03 A07 B07 | Scope 与 Executor 在两档下均须落实边界。拒绝越界、链接逃逸及访问其他工作区、Core 私有数据、凭据或受保护服务。声明不明不能当作隔离达标。 |
| 11 命令身份 | 保留 · A01 | 命令入口按主体、动作和规范载荷去重，同键异意图冲突。首次变更同事务。长操作中断查持久进度，不能以新键盲重试。 |
| 12 维护 | 重写 · A04 B05 | 维护按冻结来源保存分段及成功结果。提取失败只补缺段，待审提案不能视为接受。周期进度不再授予退出资格。 |
| 13 退出 | 重写 · A06 B04 | Context 校验来源、当前权限、实际直读与协议整组，记录唯一移出映射。取消周期及索引水位门槛。降级禁强裁，混合路径同样适用。裁剪不补记维护成功。 |
| 14 内部变更 | 重写 · A03 A04 X05 | World 区分人工与有据自动接受。Main 仅凭有效 Master 证据补偿同会话自动接受，Master 可补偿任意无冲突批次，均查版本及后继。Scope 扩权需 Master 明示。领域变更与回执原子提交，禁止外效使用本地提交捷径。 |
| 15 同步 | 保留 · A01 | Log 绑定主体、域、恢复代次与事务位置。完整交付或明确失效重读。还原分叉不能续用旧游标。 |
| 16 定时唤醒 | 保留 · A01 | Schedule 到点与 Main 唯一入队同事务。只可取消待触发项，重复 tick 不重复入队，定时来源无 Master 身份。 |
| 17 通知 | 重写 · A01 B02b | Notification 分开记录渠道接受、逐客户端展示和首次已读。外发若启用走 Action，取消固定四次重发，渠道失联不伪造已读。 |
| 18 迁移表 | 废弃 · A01 A03 | 取消运行时读取旧 JSON 状态对作为准入。各领域以类型化命令检查前态、修订和证据，拒绝非法组合，离线还原也核验关系。 |
| 19 执行指导 | 重写 · A03 A07 B08 | Execution 关联指导和受影响轮次。内置在继续前核对旧响应及新指导，外部分记可证阶段。缺确认保留未知，禁止捏造采用或统一判失败。 |
| 20 事项承诺 | 重写 · A04 B05a | conscious::work 从首次接受起独立保存来源、修订和剩余义务。稳定操作去重，任务进展不自动结清。终态重开须更新的 Master 依据。 |
| 21 有界投影 | 保留 · A04 B05b | 工作视图 可省略，conscious::work 允许按版本查全。只读不刷新活动。删除固定槽数与字节数，跨页仍须证明完整性。 |
| 22 条件 | 保留 · A03 P04 | Schedule 根据实际观察区分满足、不满足、未知，派发前复查。结果、原因、指纹与证据不变时不改修订或重复通知。 |
| 23 冻结读取 | 保留 · A04 A06 X03 | Log 与 World 固定成员范围，逐页重验权限、撤回与完整性。空页可续，历史引用、缓存和索引不能复活撤回正文。Task 不继承 Main 读权。 |
| 24 补读 | 重写 · A04 X02 | 维护区分补充阅读与必读范围。缺读须标明，发布前重核依据。读过不证明已接受事实、已处理全部来源或已经退出。 |
| 25 对齐修复 | 重写 · A04 B05 | 对齐以已核来源、前序修订及事件界限提议修复，由目标所有者拒绝过时写。删除旧日志帧顺序约束。审阅不覆盖失败记录或改变驻留。 |
| 26 RFC 研究 | 重写 · A03 B06 X04 | 废弃专用提案格式。若提供研究工具，Action 将网络尝试、命中、核验与原件绑定同一执行，跨执行借证无效。失联先核查，不能重发未知操作。 |

## 从旧状态看下一步

[main 目录][CM] 与 [冻结目录][CF] 相同，共 8 类、44 个状态、96 条迁移记录。[旧通用检查][G] 只约束 Input、Execution、Operation 的状态对，不能据此推定每条守卫均已执行。下表左列沿用旧拼写，右列给行为映射。相同等待动作合并，保留类型化原因与依赖对象。此表不提供旧数据导入协议。

| 原对象与状态 | 新归属、迁移依据与简化 |
|---|---|
| Input · ACCEPTED / CLAIMED / HANDLED / WITHDRAWN | Main 受理后可认领或撤回。绑定 Turn 后按原检查点继续，处理证据落盘才结清。已认领后撤回只限制原文并触发复核，已有外效仍须核查。 |
| Execution · CREATED / READY / DISPATCHING / RUNNING | Execution 创建即 Ready。通过复查并登记启动 Action 同笔转 Running。启动是否送达查该 Action，重启只查同次尝试。 |
| Execution · WAIT_PRECONDITION / WAIT_DECISION / WAIT_AUTH / RESULT_UNKNOWN / CANCEL_REQUESTED | Waiting 保存条件、决策、授权或待核依赖。取消是控制请求，需等确认时才进入 Waiting。分别等有效观察、用户决定、有效授权、核查或停机证据。取消与完成竞态查实际结果。 |
| Execution · SUCCEEDED / FAILED / CANCELLED / EXPIRED | Finished 保留结果及原因。另增 Discontinued 供 Master 停止跟进，保留隔离，不映射为旧成功或失败。核验交付、明确失败或取消生效。过期在派发前可按取消处置，派发后须核查取消与效果，继续工作另建关联执行。 |
| Operation · PREPARED / WAIT_AUTH / AUTHORIZED | Action 的 Planned 加审批依据。授权有效仍需派发前复查。未派发可中止并作废授权。纯本地变更可同笔结算。 |
| Operation · DISPATCHED / RESULT_UNKNOWN / SUCCEEDED / FAILED / CANCELLED | InFlight 后按证据结算或进入 Reconciling。已知结果归 Settled，派发前撤销归 Aborted。效果与进程独立取证。删除旧授权恢复及 World 重派兼容边。 |
| Authorization · PENDING / APPROVED / REJECTED / REVOKED / EXPIRED / CONSUMED | Approval 受理后凭匹配决定授予或拒绝。撤销与到期同归 Invalidated 并留原因。派发事务消费一次，失效或已消费均须重新申请。 |
| AttachmentImport · PENDING / READY / FAILED | 可选导入由 Log 来源入口管理。预留后验证 CAS 才可引用，明确失败释放预留，存疑按原 ID 对账。未启用则明确拒绝。 |
| Feedback · QUEUED / DELIVERED / HANDLED / SUPPRESSED | Main 排队后原子关联唯一输入，处理进度读该输入。无效提示记原因抑制，避免维护第二份已处理状态。 |
| MemoryItemState · OPEN / COMPLETED / CANCELLED | conscious::work 的 Open 可按证据追加进展。范围结清转 Fulfilled，有权撤销转 Cancelled。重开见第 20 条。 |
| MemoryCommitment · OPEN / COMPLETED / CANCELLED | 同由 conscious::work 按第 20 条迁移。承诺保留接受依据与履行条件，不能由工作视图或任务终态代替。 |

[图片附件][I] 若启用，继续预留容量、校验原件、保护在途输入。沿用 K=0，后续新轮只见元数据，显式复用才重新送图。撤回前核实无在途交付及冲突。诊断保留只读与稳定请求证据，废弃配置升级必等记忆重算、旧 DTO 和副本同步前置（A05）。新增的直接读回、局部恢复、真实能力及完整分页保证见[验收](../contracts/invariants.zh-CN.md)。

[M]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/invariants.md
[F]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/invariants.md
[P]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md
[D]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/diagnostics-contract.md
[CM]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/state_machine/catalog.json
[CF]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/state_machine/catalog.json
[G]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/state-transitions.ts#L22-L46
[I]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/attachments.md
