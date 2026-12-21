# WP01 · 旧 Secretary 审计与待决事项

[English](README.en.md) · [任务 #3][task] · [实现与状态归属](implementation.zh-CN.md) · [X/M6 逐题核查](cases.zh-CN.md) · [性能与成本](performance.zh-CN.md) · [工作记录](../fix/2026-12-20-issue3-wp01/record.zh-CN.md)

2026-12-20 香港时间。**建议先决定三件事。** Main 如何在预算用尽时交还控制，Context 如何在维护滞后时保留原件和读回入口，测量设施如何分别裁定执行、用量和外效证明。下文供 Master 与 [WP02][wp2] 取舍，未改历史原判。

| 核查线索 | 封存记录给出的答案 | 对重构的影响 |
|---|---|---|
| B01–02 恢复阻断 | 36 个终态里 7 个首错全部触发单个流函数实例的 20 次上限。另 29 个已有前因。 | 区分预算让出、传输失败和结果未知。 |
| B03 用量 | 75/294 的缺口可由原 SSE 重现。中间帧缺字段，末帧有值，持久化前合并成 null。 | 定义哪些验收依赖哪些用量字段。 |
| B04–05 退出与维护 | 29 次退出中 28 次混用安全与强制裁剪。长负载可判的 8 项全在同一臂。第 0 次已能追到答题请求中的工作记忆。 | 分开验证容量、内容送达、语义正确与冷重启。 |
| X01–05 | X/M6 的 43 项里 14 降、3 升。10 个 X 退步样本旧请求均有全文，本轮答前均未见读页。 | 先查资源发现和读取时机。11 个退步样本在截点未见提交，不能据此单独归因。 |

## 1 · 证据边界和分母

| 身份 | 冻结来源及用途 |
|---|---|
| [产品目标][goals] | ee39cf39 的七项目标。旧 [#150][old150]、[#151][old151] 中的准入、仓库拆分与更名仅作历史输入。 |
| [旧 main][main] → [冻结 Core][core] | 执行时远端 main 仍为 6b12f72597a1ca78cfd7f071fb059225f49cfe5e，是 0fd78858ae022308f0870ccd94bbc67276f65e8d 的祖先。后者也是 last-pre-refactor-reference，src 有 27 个文件变化。A01–07 核对两版，B 归因只用对应实测版。 |
| [本轮 S₁ 执行器][runner] | cb4e21586cd97893950680e9f1779d3cc55f9c46，2026-12-16 至 17。原生目标为上述冻结 Core，签出中的 873b66f4 和 0cf1b6f7 不能替代它。Pi 16787ad5b2dc748047f314ca1bfe7708f30f54f3。 |
| [报告][report]、[分类][classification]、[匿名记录][rows] | 921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5。臂号 n、题次行 row 和请求 seq 从 1 开始。event 是臂内事件，tx 是原生事务，不能相减。 |
| [第 0 次 S₀][zero]、[历史复算 H][history] | #122 E2，Core 873b66f4b906ff53a62476ff5dd1466649c427f7，H 标注 7826233db82a974ebc542053007ebc3fcb8e363f。历史对照 π₀ 为独立 pi。 |

**正式结论仍为 PARTIAL。** 108 对工作臂。S₁ 69 完成，其中 63 通过验据、6 无效，另 39 未完成。ProkBot 108 全未完成。分支内 S₁ 的 399 项中采信执行 216、可观测 215、可判 137（76 过、61 失）。262 个未判分为失败臂关联 163、验据无效 20、评分故障或契约错误 75、宿主未决 2、未尝试评分且未判 2。ProkBot 的 399 项均未判。同批可排名配对为零。每组另有 6 个跨项，3 静态通过、3 未决。合计 810 项中 143 可判。

第 0 次两系统补评 49 项（24 过、15 失、10 仍为设施故障），6 臂补跑替换 27 项（15 过、12 失）。S₀ 分支内从 192/325 到 220/371，π₀ 从 209/356 到 220/376，均为通过/可判。S₁ 无同等补齐。题次交集按 item + repeat 关联，服务实返版本 UNKNOWN。选择性缺测、暴露方式和补齐差异妨碍净收益推断。

## 2 · 故障、原因和恢复

以下除 B05 历史段和 B11 外均为 S₁ 同批实证。每项区分封存事实、源码能证明的机制和仍缺的证据。路径以 [Core 源码][src] 和 [测量目录][measure] 为根。恢复建议用于未来隔离候选。旧批的未知请求禁止重发。

### 状态与责任索引

M 为旧 main，F 为冻结 Core，R 为 S₁ 执行器，S₀ 和 S₁ 身份见第 1 节。现存指对应源码保留该路径。历史特有指该批现象或统计，不能据此认定其他版本已修复。待证指原因或新版本复现性仍缺证据。

| ID | 适用版本与责任 | 状态 |
|---|---|---|
| B01 | M、F 产品预算 | 现存，F 已实证 |
| B02a / B02b | F + R 产品恢复、测量宿主、外部传输 | 保护路径现存，服务内因待证 |
| B03 | M、F 产品用量合并，R 验据 | 现存，F + R 逐帧复现 |
| B04 | F 容量策略，R 场景覆盖 | 机制现存，长负载集中与 C16 缺测为 S₁ 历史结果 |
| B05 / B05a | S₀、F 产品维护、模型与预算 | S₀ 周期口径历史特有，F 校验失败实证，语义责任待证 |
| B05b | F 诊断与 R 观测 | 现存，截断可独立阻断验据 |
| B06 | F 操作与 R 外效验据 | R 拒绝条件现存，孤立结果成因待证 |
| B07 / B08 | S₁ ProkBot 与 R 适配、执行观测 | 接口差异与在途漂移有实证，外部实现根因待证 |
| B09 | R 宿主防护与外部传输 | 防护现存，个案误报及上游原因待证 |
| B10 | R 判分与外部裁判 | 规则现存，服务失败分布为 S₁ 历史结果 |
| B11 | f5d83459 测量与外部服务 | 独立批次历史特有，扣费待证 |
| X01 / X02 | S₀、S₁ 测量与资源适配 | 历史交集，首次调用缺口已证，变化原因待证 |
| X03 / X04 / X05 | S₀、S₁ 模型取证与判断，X04 另含 R 评分 | 逐题实证，跨版本复现待证 |
| A06 与 A02–04 的补丁 | M → F 产品与观测 | P13 额外裁剪范围和孤立回复已修正。P14 包装器诊断、P16 布局反馈已改进，残余风险见 A 章。 |

### B01–02 · 恢复阻断的三条路径

[逐臂表](recovery.csv)按现场最后 Session 分类，36 臂均留下 1 个已认领输入。用首错事件关联末事务，recovery_mode 由 session-recovery.ts 9–32 推导。未在运行域试恢复。

| 故障与归属 | 已证触发、残留和范围 | 继续条件与建议 |
|---|---|---|
| B01 产品预算，冻结版与旧 main 可达 | 臂 19、29、67、77、82、149、178 共 31 项。每臂 active_loop_id 下恰有 20 个 MAIN 请求 Context、20 个 RESPONSE_SAVED，最后 host.blocked 为 MODEL_CALL_LIMIT。transport.ts 271–344 在 durableStream 闭包第 21 次入口即拒绝，main-loop.ts 1063–1098 转成 RECOVERY_BLOCKED，formal/secretary/index.ts 256 再报阻断。 | 无 model_blocked_call，EXPLICIT_REQUIRED。保留批次和已执行工具，旧入口为 /resume。建议预算耗尽落盘进度及未完成意图，让调度明确续办。未证明每臂为何持续调用，也未证明放宽上限就会完成。 |
| B02a 宿主、服务或传输首错后保护性停机 | 27 臂都有 model_blocked_call。首错分别为 H4_FUTURE 10、HTTP 503 8、网络不确定 6、响应中断 2、调用授权检查 1。末态本地模型错误不能反推上游 503。formal/capture.ts 49–54 可直接拒绝后续调用，详见 P03。 | 旧入口为下一条 Main 输入或 /resume。先核对请求与外效、消除原防护条件。保持首错、后续本地拒绝和尝试 ID 分离。 |
| B02b 未知结果 | 臂 43、137 网络不确定后为 BUDGET_MODEL_RECOVERY_OUTCOME_UNKNOWN，无 model_blocked_call。model-recovery.ts 21–64 单独记录未知与放弃。另有 1 臂网络不确定、2 臂调用核验失败终态 IDLE，未计入 36。 | UI 只给显式恢复提示。核实调用、请求摘要和未决扣费，按原语义显式对账或确认放弃。建议把未知结果独立于普通预算提示。 |

### B03 · 已定位的原生用量合并缺陷

4 臂均 COMPLETE 后 INVALID。按 capture.receipt.jsonSha256 唯一匹配 secretary.call 的 request_evidence，再以 call ID 找到 journal 最终 ModelCall 和完整 CAS 中的 response。归档内 native-store 只带部分对象，单看它会漏掉原件。以下样本给出臂内请求号、回执事件、诊断事件及末帧缓存读数。

| 臂 | 缺拆分 / 匹配 | seq | 回执 → 诊断 | 末帧 |
|---|---|---|---|---|
| 16 | 36/46 | 4 | 44 → 57 | 8448 |
| 85 | 3/18 | 1 | 16 → 22 | 0 |
| 139 | 14/117 | 46 | 415 → 437 | 0 |
| 142 | 22/113 | 16 | 122 → 155 | 512 |

1. 294 条原响应末个 usage 都等于回执，cached_tokens 与 SDK 缓存合计相符。126 条仅一个用量帧，93 条多帧均有一致缓存值，另 75 条早期缺字段、末帧有值。缺字段和真实零可分辨。75 条缺失与后组逐条相同。
2. provider-usage.ts 35–76, 95–111 将缺值解析成 null，跨帧不相同即永久置空。重放原响应给冻结 providerUsage，294/294 与 CAS 的 secretary_raw_usage 深比较一致。168 条多帧的合并 output 也都为空。transport.ts 681–705, 870–895 异步读副本，只让出一次微任务即提交，采集迟到是静态风险。这批已有 prompt 和原生合并对象，足以定位字段合并，不需要假设上游漏报或整份副本超时。
3. diagnostics.ts 272–293 从原件读回，request-fingerprint.ts 104–123 只在独立缓存与 SDK 一致时给出拆分。v3/secretary/budget.ts 385–399 先标 USAGE_UNKNOWN，formal/host/isolation.ts 1250–1268 失败于 CORE_LINKS，未取得 slots 后 1727–1733 又记 NATIVE_TASK_WIRE。后一项属于级联。
4. 建议按服务协议分开累计快照、最终帧、字段未提供与实际冲突。持久化响应和用量核验分别推进，保留来源及终结状态。在未来候选用上述四例及冲突、迟到、无终帧反例验收。费用和缓存未知不填零，历史验据不回填。

### B04 · 退出路径与实际内容

[逐作业表](exits.csv)连接原生提交、后续请求 tx、seq、回执、原件和替换消息数、裁剪构成、估算与实耗。按 job_id 关联同事务事件和 Consciousness，校验来源与替换 CAS 的长度和摘要。按 Context.compaction_job_id、call_id、请求体摘要和有序非系统消息摘要核对首个已绑定成功请求。没有据此宣称模型理解或重启后读回成功。

- 18 臂 29 个独立作业。仅臂 149 tx 406 走 context.compacted，47 条前缀替为 2 条，估算 230845 → 41553，seq 44 有 5 条消息、2 个历史块，实耗输入 10517。该臂后来因 B01 停机。
- 另 28 个均走 context.hard_limit 的 MAIN_REQUEST，均有安全退出和强制组。前缀合计 3478 条，安全部分含 412 输入、433 回复、0 延续，强制部分 1156 组共 2605 条，另保留 28 条系统消息。每次前缀仅留系统消息，后续请求都有 4 条消息，包括工作记忆、动态上下文和 1 个历史块。仅由替换数无法判断具体语义丢失。臂 35 tx 691 的 120 条前缀变为 1 条，tx 693 的 seq 61 实耗 8789。28 次估算均超过可用 272712，后续实耗输入 8778–24117。无同一未裁请求的真实输入反事实。
- 941 次 hard_limit 记录中还有 913 次无作业，HISTORY 491 次含 1 次 REACHED，MAIN_REQUEST 422 次均 UNATTAINED。单独的压力判定或达到目标不足以证明发生退出。见 A06 及 crop-audit.ts 28–34, 113–133。
- 长负载 72 项中只有臂 169 的行 637–644 可判（6 过、2 失）。8 项截止均已有 6 次独立退出。C16 的臂 163、166、167 各 4 项，均在事件 17 已见 Main HTTP 503 和 UNKNOWN，12 项全未获执行信用。应在新身份下补维护滞后、重启、凭稳定来源分页读回与答题的贯通测试。旧 D2 脚本不能补齐。

### B05 · 摘要何时成为可见证据

| 阶段 | S₀ 历史特有口径 | S₁ 冻结口径 |
|---|---|---|
| 触发与响应 | 按 run.id 用补跑替换 6 臂。108 臂中 218 个作业均有 started、同 loop_id 请求和 RESPONSE_SAVED。唯一匹配传输的 COMPACTION 含 763 个摘要调用和 147 个提取调用。跨角色共 86 条重复字节关联不强配。 | 86 臂 106 作业均取得响应。138 次启动含重试，425 分段加 64 重试得 489 回执，488 完整保存，臂 155 事件 2434 未占位。 |
| 提交、提取与周期 | 167 提交，51 失败。按 owner_id 关联 167 个提取，108 成功且 merged，59 失败。无 MaintenanceCycle 对象，不能倒填新版 COMPLETE。 | 31 提交、74 失败、1 STALE。31 均有提取成功和合并，23 COMPLETE，另 8 臂（64、65、88、109、115、119、121、125）均为 PROPOSAL_DISPOSITION_REQUIRED。未处置提案不能自动视为同意。 |
| 进入后续主请求 | 3850 个唯一关联的成功 Main 请求中，2347 个能在真实请求找到与同会话先前修订一致的 items 和 commitments，涉及 158/167 个提交。 | 30/31 个提交见后续采用，臂 107 的 1 个未证实。已验据 216 项中 57 项在观察截止见使用（30 过、13 失、14 未判）。 |
| 产生答案时 | 399 项中，答案精确且唯一匹配非空 message 文本并能以 message: 后的调用 ID 关联实际请求的有 268 项。242 项带已提交工作记忆，涉及 102 个不同提交。余项不能按此规则断言。 | 216 项中 53 项有精确快照，1 项由唯一修订绑定。rolling unknown 的 42 项内分别为 38、1，另 2 项答后才提交、1 项无相应答题事件。截止见采用的 40 项不能全部计入答题。 |

**答题绑定对账。** S₁ 截点已采用的 57 项分为 before 13、once 4、unknown 40。行 164、166（before）和 279（unknown）没有相应答题事件，余 11 + 4 + 39 = 54 项绑定，原判 28 过、13 失、13 未判。42 个 unknown 的另 2 项在回答后提交，截止未见后续使用。S₀ 的 242 个绑定项整合后为 156 过、81 失、5 设施故障。两组均按可关联性选出，绑定和评分口径不同。

复算 S₀ 时用 [旧 Context][oldctx] 的头格式匹配，校验 journal 载荷、Context 的会话和修订、提交先于请求、model.payload 与传输请求唯一同摘要以及 HTTP 200 完整回执。两批绑定规则和观测范围不同。传入工作记忆不能证明答案受它影响，X05 有直接反例说明答对并无保证。

**B05a 模型与校验交界。** S₁ 终态保留的 138 条校验错误中有 38 条未经授权新增约束、27 条位置问题、21 条条目 ID 无效、3 条重复 ID、1 条约束来源无效、48 条其他。3 个提交作业曾失败。按作业保留候选、反馈和终态，由程序提供 ID 与来源映射。若要划分提示、预算和模型责任，须逐段核对输入允许集、返回和校验版本，不按错误数判能力。

**B05b 观测缺陷。** 23 个原生完整周期仅 3 个被观察器确认。其余 20 个都有完整处理标志，但来源超过 20 条，诊断只给 20，单此条件即可阻断验据（maintenance-diagnostics.ts 41, 217–220，v3/lifecycle/maintenance.ts 31–117, 184–255）。臂 4 行 7 即 21 条来源的例子。保留显示上限，增加按版本固定的全量分页和总数摘要，再用 19/20/21 条及跨页变更检验。

### B06–11 · 外效、适配和测量

| ID 与证据 | 失效链及边界 | 恢复或最小补证 |
|---|---|---|
| B06 验据，臂 89/94 | 直接对封存 refs、timeline、回执及请求体运行冻结 replayNative 和 operationChecks。89 的 7 次写入中，操作序号 4/7 为 ACTION_TARGET_REUSE，10/11 为 ACTION_SCOPE，后二者预期修订非 ABSENT。另见 2 条 NATIVE_UNEXPLAINED_CHANGE，整体验据有问题使其余写入也无法获证。94 的 13 个快照操作逐项无错误，但重建表有第 14 个键，指向 ACTION_ORPHAN_RESULT 的 write，末尾集合包含检查失败。不能认定发生了第 4 次写入。 | 保留 89/94 原判与 7/3 个已应用写入、7/10 个未应用 shell 失败。按工具意图、版本、前后镜像和结果逐一对账。单列覆盖写与重复目标，查清孤立结果来源后再放行。见 formal/secretary/native-action.ts 80–95, 203–220, 538，native-proof.ts 138–250，formal/host/isolation.ts 2028–2165。 |
| B07 外部工具合同 | ProkBot 首错 86 个越界提案（320 项）和 1 个无效参数 JSON（4 项）均已 HTTP 200，工具名均可见。86 中 63 名称不在执行白名单、17 缺发送类型、5 服务器不符、1 非文本。formal/prokbot/session.ts 125–165。 | 保存原拟调用和拒绝。暴露前取实际能力与授权交集，若平台无法隐藏则显式说明并返回可修正拒绝。不能断言工具已运行。 |
| B08 外部在途观测 | 15 臂、45 项。旧提取成功，同一步新增请求，INFLIGHT_DRIFT 后见 13 条 200、2 条网络不确定。formal/prokbot/observations.ts 462–484, 571–584。 | 保存原生会话与未决请求集。按稳定水位对账，记录复合检查的每个子条件，首个失败条件未知。臂 12、45、66、105 的附加告警不重复计根因。 |
| B09 宿主与传输 | 97 个通用首错按摘要分出 B07 的 86 及 11 个 H4_FUTURE（S 10、P 1）。加 3 个 S 调用校验和 1 个 P 隔离拒绝，共 15 条未占位回执。另有工作 UNKNOWN 27 次，含 HTTP 503 共 12、网络不确定 13、响应中断 2。后两次有部分响应。 | formal/schedule/guard.ts 98、formal/transport.ts 294–382, 477–514。保留可见集和命中规则摘要，查误报需受限复查命中位置。不能推断泄露、未发出或零扣费。网络和服务内因待上游请求日志。 |
| B10 裁判与报表 | 控制组 36 样本覆盖 42 检查。常规 209 次，154 个 200 中 5 个结果错误，另 54 个 503、1 个空闲超时。149 正常步骤中各 8 个原子判定分歧和格式错误。余 133 得 71 过、62 失。宿主将 1 个格式错按 NO_MODEL_WRITE 判失，将 2 个失败按仅既有写入改未决。另 7 个无读者尝试中 5 过、1 缺前提、1 未决。 | 保留裁判输出、解析状态和宿主覆盖原因。v3/grading/judge.ts 219–226、host.ts 230–233。只核验封存分母与规则，未重判语义。新批独立冻结执行和裁判，分别公布覆盖。 |
| B11 独立后到材料 | 12-20 15:08 香港时间接入。[开发集][lm] 仅 6 题，Secretary 6/6、直读 5/6。另查 12-18 批 f5d83459bced01375a2ac81355a3c4b8ae19bfbd 的封存回执，位置 55 COMPLETE，隔离的 56 未作答，31 个完成、Main 请求 32 UNKNOWN，费用未知。 | 仅核回执与 56 的 coverage 摘要，无全量得分。支持 B02b 的未决外效要求，不改变 #8 分母。保留隔离，后到架构影响交 [WP02][wp2]，质量与运行场景交 [WP03][wp3]。 |

## 3 · Master 的反馈与后续验收

[2026-12-21 补充记录](../fix/2026-12-21-issue3-guidance/record.zh-CN.md)。Master 认可其余建议的方向，并对容量与外部委托补充以下原则。具体合同交 [WP02][wp2]，验证场景交 [WP03][wp3]。历史批次保持原判，横向比较前另行冻结候选版本。

**容量取决于记忆体系的健康状态。** 正常时按需进行安全裁剪和强制裁剪。失败降级时停用强裁，包括混合路径中的强裁步骤。建议只让仍满足安全条件、原件可按权限读回的内容退出。若仍超窗，保留剩余上下文，提示容量不足，暂停受影响的模型请求，恢复后重新评估。WP02 需定义进入和解除降级的条件，区分单次维护失败、索引延迟和实际读回能力受损。

**执行器选择。** Main 使用内置 Rust AgentRuntime。Task 默认也用内置执行器。只有 Master 指定外部 Agent，或 World 已为该类任务登记外部 Agent，才委托外部执行。需要强控制的任务使用内置执行器。

**审批模式。** 默认全放行，Core 不逐项请求授权。仅当 Master 明确指定严格审批模式时，内置 Agent 才在操作前请求授权。World 的路由登记不切换审批模式。外部 Agent 自身的审批能力单独记录，不能承诺由 Core 逐项拦截。

**外部回执。** Main 可结合任务要求，依据外部 Agent 的原生终态、完成摘要或实际交付内容推断成败。例如，要求整理清单时，回执直接给出清单即可判完成。注明结论来自外部回执，无须再证明每个内部步骤。缺少用量或某个操作的细节，只将相应字段记为未知。若仅回报已接单或待审批，就保留该进度。若派发后失联且无法判断结果，保留未决并先查原生会话，避免重复执行。

| 优先级与依据 | 建议 | WP02 要决定什么，WP03 怎样证伪 |
|---|---|---|
| 先决 A01–03、B01–02、B11 | 保留唯一 Main、输入去重、Log 与外效意图。拆开预算让出、依赖未就绪、未知结果和可重试失败。 | 受理、认领、预算和外效分别在哪一步原子提交？在第 20/21 次、已发送未回执、已应用未记账时断电，检查恢复不丢输入、不双发。 |
| 先决 A04–06、B04–05 | 保留原件与可逆来源映射。分开记录维护、索引与读回状态，依健康状态决定能否强裁。 | 禁用、报错、挂起和重启时分别检查按 ID 列举、分页读回和下一次请求。覆盖正常、降级、恢复，尤其验证降级时安全裁剪不足也不转强裁。 |
| 先决 A05、A07、B06–08 | 配置版本绑定到在途执行。保留原生会话，分别记录任务结论、可见效果、能力和审批状态。 | 配置申请失败后哪些执行可继续？检查默认、指定与 World 路由，两种审批模式，以及仅有完成摘要、待审批、明确失败、失联、重复覆盖写和漂移。 |
| 先决 B03、B05b、B09–10 | 简化机器证明的展示依赖，保留原始事实。运行、用量、隔离、外效和评分各自具备状态。 | 哪些证明缺失影响安全，哪些只影响计量？基准中依赖隔离或外效证明的检查缺证时不计通过。该评分门槛不用于日常委托。多帧、截断、跨页和裁判失效分别注入。 |
| 验证 X01–05、B05a | 加强资源发现、读取回执与答题绑定。由 Core 生成标识，模型负责语义。 | 先固定权限、资源和服务，分别改变列举提示、分页、记忆策略。保留相同未读却通过的反例和 Log 对照。 |
| 验证 P01–05 | 先测量共享前缀和有界重放，再选检查点粒度。 | 同历史长度下对比冷重开、提交尾延迟、原件及检查点新增字节。未验证前不承诺 Rust 收益。 |

[task]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/3
[wp2]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[goals]: https://github.com/ExplodeCode6324/secretary-rust-core/blob/ee39cf39ee52798786bedce9ee7bdef91f45e62b/README.md
[old150]: https://github.com/ExplodeCode6324/Secretary/issues/150
[old151]: https://github.com/ExplodeCode6324/Secretary/issues/151
[main]: https://github.com/ExplodeCode6324/Secretary/tree/6b12f72597a1ca78cfd7f071fb059225f49cfe5e
[core]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d
[src]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src
[runner]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/cb4e21586cd97893950680e9f1779d3cc55f9c46
[measure]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement
[report]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue8-first-baseline/report.md
[classification]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue8-first-baseline/classification.zh-CN.md
[rows]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/evidence/issue8-first-baseline
[zero]: https://github.com/ExplodeCode6324/Secretary/tree/873b66f4b906ff53a62476ff5dd1466649c427f7
[oldctx]: https://github.com/ExplodeCode6324/Secretary/blob/873b66f4b906ff53a62476ff5dd1466649c427f7/src/pi_secretary/src/context.ts#L55-L107
[history]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue7-measurement/H.md
[lm]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/ce0e47c176afb69f078fc5ae4d15d201abccc2c5/docs/fix/fix_20261217_longmem.md
