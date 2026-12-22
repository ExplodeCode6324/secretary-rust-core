# WP05-B · 能力、预算与实际可见输入

[WP05](WP05.zh-CN.md) · [English](WP05-B.en.md) · [运行模板](WP05-B.csv) · [条件对](WP05-B-pairs.csv) · [路由](../routes.md)

**全部 NOT_TESTED。** [首批场景](../foundation.zh-CN.md)、[续接](../continuation.zh-CN.md)与[跨阶段](../index.zh-CN.md)共 11 个编号。36 组、315 个模板、185 个局部对照目标。按 WP03 合并版 `45470b6` 行号核对 v7 合同。每组标题列出原文行号。

| 来源 | 落点 |
|---|---|
| [P Provider](../../modules/provider.zh-CN.md) 21–24、28–34、40 | b01–06 限制，b18–19、b22 计量和绑定，b23–30 编码与反解，b31–33 发前复核和许可，b34–36 取证 |
| [C Context](../../modules/context.zh-CN.md) 23–33、62–79、83–96 | b02–04、b07–22 算式和请求增量，b23–31、b34–35 可见性、分区和失效 |
| [F 运行字段](../../contracts/fields-runtime.zh-CN.md) 7、11–15、36–37 | b01–22 限制、时效和预算，b23–36 请求、检查、绑定和披露 |
| [M 测量](../../contracts/measurement.zh-CN.md) 19、23、37–38 | b23、b25–26、b34–36 位置、来源和对照证据 |

## 测试作者先做什么

1. 先走 b07 等值、超限与缩小恢复，串 b26、b31、b34。独立目录内按正常命令建立有权来源和有效槽，使用首个支持配置、生产编码器、真实存储和受控协议接收端。依次取 limits → encode → inspect → prepare → begin_send → send。对实编码反解并按预期重建可见区，禁止先用计划填反解结果。合法对照在其他条件满足时恰有一次完整到达。拒绝例只检查已达阶段，未获许可的体零到达。核原输入、原件及保护项不丢，其他合法工作可继续。
2. 冻结模型和版本、适配器、单位、授权、请求、时钟、安排顺序及存储前态。只由测试宿主提供合法初态、时间、协议样本和断点。负例中改变实编码仅用于受控反解或验据检查，不伪造业务表，不发送无效体。逐项留首错、旧新检查点、事务与回执、限制和计量依据、实发体及检查的有权引用、接收端次数和阶段。每项恢复原条件或建立合格新计划，重验全链。提交未明先查回执，已发未明查原尝试，仅确证未提交且无未决外效才可重入。
3. 两表按[条件对规则](WP04-conditions.zh-CN.md)联查。运行表前九列转小写，连字符换下划线，再用下划线连接为测试名。各组依次列对照 ↔ 每次独立改变一项，+ 追加边界，括号内为条件对数 / 模板数。`@` 指 cut，b31–33 沿用各组对照切点。变体的不同合法前态另加固定子编号。测试 agent 按[FX](../fixture.zh-CN.md)在候选提交补源码位置、实际求值序、两端局部结果和缺测，禁止重复执行判断取证。126 个 target、18 个 isolate、4 个 state、37 个 evidence 分列。每对只取两端所指的局部效果。联动的局部条件先隔离。状态迁移、验据比较与类型约束不自动计入产品条件覆盖。
4. 保持其他前提为真，合取逐项置假，析取从全假逐项置真。以 `current = expiry_known && now < valid_until` 为例，记录 11、10、0–，横线表示未求值。准入 `U > 0 && E <= U` 在 E=1 且 U=1 时为 11，在 E=2 且 U=1 时为 10，在 U≤0 时为 0–。按实际源码方向和执行顺序核对。短路、未知、错误、证据缺失和未适用分列。输入先被拒时，后层保持缺测，改用可达前态补对。
5. 未注明时 W=16384，I=14000，O=2048，R=0，G=S=512，其他输出上限留足。配置与原生取适用项最小值。`U=min(I,W−O−R)−G−S`，省略不适用项。E 为同单位最终估算，长度另以字节计。调整合法可选内容或限制到 U−1、U、U+1。不可整除时用真实最近可达两侧，另测局部精确边界并留未覆盖差值。不可用伪造估算放行。每次都复核完整指令、视图、附件及工具往返，记录实际 usage 或未知。
6. 普通日志只留脱敏状态和计量。fixture 只按隔离与授权投影。外部黑盒执行器只投题，从授权日志取系统状态与已发布输出。WP06 对照两份实发体，再复验同轮动态变化与连续工具组，结构成立后才分冷暖、缓存域、预热次数、实服模型、原生缓存读写与含缓存总输入、单调首字节、首个可见输出、完成和尾延迟、重试与有效样本。只对匹配非零分母算占比。未知不补零，禁止推定命中或倍率。从首试另列容量拒绝及 WAL/CAS 增量。WP07 复验装配和退出，WP14 单改历史、页量、维护输入。未接入保持未测，[新设施](../black-box.zh-CN.md)完整验收前不做记忆体系量化评估。

## 怎样把条件对落到判断

以下是测试预言，名称指条件表里的事实。单一事实直测两端。对同一局部结果的必要条件，依表序逐个翻转。存在不同局部结果时分开取证。例如 b27 对照为 10 项全真，撤去唯一块时首项为假，余项未求值。保留两份块时首项真、次项假，其后未求值。只有到达最终项的对照与变体才能验证最终项。

| 组 | 局部预期与例子 |
|---|---|
| b01–04 | 每项能力分别算 `usable = declared_supported && evidence_bound && restrictions_met`。必需且不可用才因这项拒绝。每项限制先分无约束、已知正值、未知。未知关键量只走 `verified && current && scope && unit && in_range`，缺证明即停，不读其时效 |
| b05–06 | 先使装配通过再只让提交意图过期。刷新后分别验证 `layout_ok && fits && body_matches`。新授权不清除旧尝试的不确定性 |
| b07–22 | 分开验证选择较小者、可表示性、独立输出与推理合规、正余量及大小。仅当 `enabled && separate && shares_window && hard_cap` 成立时单扣 R。若仅缺必要硬限则拒绝，不能按 R=0 放行。b22 逐项核等于独立复算值 |
| b23–30 | 先核协议能力，再核反解一致。b24、b27、b29 的“恰一次”用 0、1、2 度量。对每个来源分别核 b25 的身份、修订、区间、转换、位置与可逆性。任一项不符即不能把它认作原文 |
| b31–33 | 实际意图前复验本批绑定项，另与调用侧的期限及次数等判断相接。全部适用项通过也只准使用原许可一次。已提交后核消费与接收，不重做提交。受控端用零次或一次实际到达区分发前拒绝和已到达后断流 |
| b34–36 | `comparable && visible && mapped && L >= B` 才能证明固定区相同。先证两体获权可核。换模型只能另列，未证实发不能推断已送达。证据失效不改变业务历史 |

### b01 · T05-02 · limits · P21,28 F11,36

`declared ↔ system_missing / tools_missing / truncate_unknown / lookup_unknown / cancel_unknown / no_basis / outside_scope + system_unknown / tools_unknown / truncate_missing / lookup_missing / cancel_missing` (7 / 13)

按单项声明调用。缺失或未知均禁用该项，另逐项互换二者。必需角色、工具或截断行为无法保证则 Unsupported。可选查单、取消不可用不得假查、假撤或重发，仍验独立合法发送。恢复一项只启用该项。

### b02 · T05-02 · limits · P21 F11 C83,92

`both ↔ independent_only / shared_only / no_output_cap + config_window_only` (3 / 5)

I=14000、W=16384。依次去掉共享、独立输入、独立输出约束（配置及原生均明确无）。前两者 U=12976、13312，第三种仍从共享窗扣 O。原生无共享窗而配置 W=15000 时 U=11928。恢复后重算，不改原输入。

### b03 · T05-02 · limits · P21 F11–12 C83,92–94

`positive ↔ input_unknown / window_unknown / output_unknown / incompatible_unit / zero_known + verified_floor_equal / verified_floor_above` (5 / 8)

逐项令其成为关键限制，未知无保守界时暂停，非正数非 Known(Pos)。再给同单位、同配置的已验下界 I=14000，估算 12976 可行、12977 不可。恢复权威证据后重算。

### b04 · T05-02 · limits · P21 F11 C94

`current_floor ↔ unverified / stale / wrong_model / wrong_unit / outside_proof + absent_bound / no_observed_version` (5 / 8)

关键原生输入未知。只在证据有效范围内按保守值试装，移除证明也停。换有效范围后重新检查布局、预算、载荷。observed_version 缺省不得伪造已知实服版本。

### b05 · T05-02 · limits · P21 F11,36–37

`last_tick@assembly ↔ absent@assembly / equal@assembly + late@assembly / refresh_layout / refresh_smaller / refresh_body / refresh_uncertain` (2 / 8)

令 valid_until=t。此点时钟取 t−1、t、t+1（最小刻度），另一检查点按合法先后固定在有效区。过期或未知不得继续。刷新时另改布局、缩窗或换请求，分别重验，旧截止与次数不重置，未知尝试不重发。

### b06 · T02-15 · begin_send · P21 F11,36–37

`last_tick@before_intent ↔ absent@before_intent / equal@before_intent + late@before_intent / refresh_layout / refresh_smaller / refresh_body / refresh_uncertain` (2 / 8)

令 valid_until=t。此点时钟取 t−1、t、t+1（最小刻度），另一检查点按合法先后固定在有效区。过期或未知不得继续。刷新时另改布局、缩窗或换请求，分别重验，旧截止与次数不重置，未知尝试不重发。

### b07 · T05-01 · encode · C83–96 F11–12,36 P23

`config_input_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

配置输入设 14000、native_input=18000，W=16384。U=12976，估算 12975/12976/12977。前两者可，末者拒。只调大较松项无效，收缩可选输入再验。reverse 只将对端调至 13999，原等值转超限。双方相等仍只扣一次。

### b08 · T05-01 · encode · C83–96 F11–12,36 P23

`native_input_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

原生输入设 14000、config_input=18000，W=16384。U=12976，估算 12975/12976/12977。前两者可，末者拒。只调大较松项无效，收缩可选输入再验。reverse 只将对端调至 13999，原等值转超限。双方相等仍只扣一次。

### b09 · T05-01 · encode · C83–96 F11–12,36 P23

`config_window_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

配置共享窗设 16384、native_window=20000，I=18000。U=13312，估算 13311/13312/13313。前两者可，末者拒。只调大较松项无效，收缩可选输入再验。reverse 只将对端调至 16383，原等值转超限。双方相等仍只扣一次。

### b10 · T05-01 · encode · C83–96 F11–12,36 P23

`native_window_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

原生共享窗设 16384、config_window=20000，I=18000。U=13312，估算 13311/13312/13313。前两者可，末者拒。只调大较松项无效，收缩可选输入再验。reverse 只将对端调至 16383，原等值转超限。双方相等仍只扣一次。

### b11 · A3-16 · encode · C83–96 F12

`independent_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=I−G−S=12976。固定形状，以 12975/12976/12977 分别验证可、可、拒，最后仅增真瓶颈 1 重试组装可。单加 O=1 时独立输入不变，共享项余量减 1，重新取最小值。

### b12 · A3-16 · encode · C83–96 F12

`shared_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=W−O−R−G−S=13312。固定形状，以 13311/13312/13313 分别验证可、可、拒，最后仅增真瓶颈 1 重试组装可。单加 O=1 时独立输入不变，共享项余量减 1，重新取最小值。

### b13 · A3-16 · encode · C83–96 F12

`both_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=min(I,W−O−R)−G−S=12976。固定形状，以 12975/12976/12977 分别验证可、可、拒，最后仅增真瓶颈 1 重试组装可。单加 O=1 时独立输入不变，共享项余量减 1，重新取最小值。

### b14 · A3-16 · encode · C83–94 F12

`input_lower ↔ window_lower + tie / no_growth / no_margin / growth_now_encoded` (1 / 6)

令 I=14335/14336/14337，窗口余量 14336，U 分别为 13311/13312/13312。另令 G 或 S 单独从 512 变 0，U 仅增 512。已编码的工具字节不再计入 G。

### b15 · A3-17 · encode · C89–94 F11–12,36

`output_equal ↔ zero / unknown / native_plus_one / config_plus_one + native_below / config_below / lower_output` (4 / 8)

只设 I=14000，O=2048。plus_one 表示 O 超出限额 1。逐项将单独输出限额设 2049/2048/2047，另一项足够，最后拒且降低 O 到 2047 可恢复。I=1024 得 U=0。关键量未知无证明暂停。推理重复计入由下一组对照。

### b16 · T05-03 · encode · C92–94 F11–12

`separate_hard ↔ off / included / no_shared / intensity_only + below / equal / above` (4 / 8)

只共享时 O=2048。关闭或已含时 R=0，估算 13312 可，误再扣 512 会错拒。另占且硬限 512 时 U=12800，12799/12800 可、12801 拒。无共享窗时仍单验独立推理限制。仅强度不能折算硬限。

### b17 · T05-03 · encode · C92–94 F11–12

`hard_equal ↔ hard_excess / required_missing / critical_unknown + hard_below / lower_reasoning / usage_unknown / usage_differs` (3 / 8)

请求独立推理 512，对 513/512/511。缺必需硬控拒绝，未知无界暂停。改回可兑现的 511 后全量重算。回执 usage 缺失或与预留不同都不倒改准入。

### b18 · T05-04 · encode · C72–75,94–96 P22–23 F12

`final_equal ↔ status_larger / definition_larger / attachment_larger / wrapper_larger / page_larger / instructions_larger / view_larger / input_larger / exchange_larger` (9 / 10)

最终体恰为 12976，逐次只增加所列部分，使旧估算仍可、新体达 12977。包装用合法转义。每次还原一项再送，逐字核原必保输入、指令、操作身份、活动组与证据。

### b19 · T05-04 · encode · C94–96 P22–23 F12,14

`regenerated ↔ stale_status / stale_manifest / old_estimate / old_mapping + add_history / remove_history / add_tool / remove_tool` (4 / 9)

分别增删历史和工具，令清单、状态与新体可区分。完整重编后逐项用旧引用作反例，不靠摘要变化猜更新。状态语义由 WP06 真实接入复验。

### b20 · T05-07 · prepare · C83–96 F12,36

`positive_fit ↔ zero / positive_excess + negative / negative_excess / zero_excess / wire_at_one / reduce_growth / reduce_margin` (2 / 9)

独立 I=1025，G=512，S=514/513/512，U=−1/0/1。局部估算 1 仅末项可，估算 2 三项均拒。先核 Signed 原值，非正时后件短路。若协议最小合法请求超过 1，真实体在 U=1 仍拒。逐减 G 或 S 直到真实请求恰可。

### b21 · T05-07 · prepare · C83–94 F12

`representable ↔ max_plus_one / min_minus_one / unit_overflow / reserve_overflow + exact_max / exact_min` (4 / 7)

按实现 Signed 宽度造最大、最小及越界 1 的数学结果，另令单位换算或预留运算超出表示域。用独立大整数对照，禁止饱和、回绕或截零。可表示负值仍拒准入。前置类型已挡住的值在解码处核拒绝。

### b22 · T05-04 · encode · C83–96 F11–14 P23

`bound ↔ other_limits / other_policy / other_method / other_revision / unit_mismatch / estimate_off / o_off / r_off / g_off / s_off / u_off / same_length_swap / character_count` (13 / 14)

对含“中”的体逐项替换证明字段，数值偏一，另换等长内容。用原请求和同版方法独立复算并逐字节核长度、摘要。本组先验取证器，变异只判验据无效，不能推断产品执行了该判断。

### b23 · T02-13 · inspect · P22,28,30,32 C72–79 M37

`stable ↔ clock_in_rules / unsorted_tools / unstable_schema / swapped_closures / normalized_before_compare + permuted_tools / revision_only / clock_only / crop_notice_only / working_view_only` (5 / 11)

固定两组以上长历史，含多字节文本、工具组与同文异源。乱序输入同一工具集仍须产出同序同 schema。每次仅改变动态区内一个值，检查直到末组结尾共同字节不缩短。反例在协议样本逐项制造，不得重排修复。

### b24 · T02-13 · inspect · P22,30 C72–77

`ordered ↔ missing_input / duplicate_input / input_before_view / group_missing / also_in_history / group_first / steps_reversed / closed_inactive + inactive_evicted` (8 / 10)

编码当前输入和两个连续步骤。组已闭合仍需时仅在活动区，脱离且仍驻留时下轮按闭合序移入历史，已退出则不加回。编码样本只核排列。WP06 用真实同轮修订与闭合复验。

### b25 · T02-13 · inspect · P22,30 C23–33,73 F14 M19

`mapped ↔ other_source / stale_revision / start_shift / end_shift / wrong_transform / wrong_position / summary / id_only + search_snippet / paraphrase / legal_summary` (8 / 12)

原件 A中B 取 [1,4)，验还原为“中”。起点移至 0 或终点移至 5，保留字符边界。逐项改映射，另以引用、搜索片段、模型复述替换。不可逆的材料不得算原文或填缺口。声明为原文而不符时停发，合法概括仍是数据。

### b26 · T02-14 · inspect · P21–22,28 C66,73–75 F11,36 M37

`trusted_after_history ↔ head_only / metadata_only / user_text / weak_priority / fake_result / undeclared / endpoint_truncates` (7 / 8)

逐一限制协议能力。只剩系统头、隐藏字段、用户文字或伪结果均不可降格。记录缺失能力。换合格布局，重验真实角色、优先级、受信范围与截断控制。

### b27 · T02-14 · inspect · P22,28,30 C62–66,72–75 F14

`one_current ↔ no_block / two_blocks / inside_history / after_input / role_changed / priority_changed / previous_revision / wrong_scope / history_promoted / quote_promoted` (10 / 11)

在历史和本次引用各置同名伪块。只承认本次合法位置的一份受信视图。逐项改实编码，恢复后核时钟、修订、裁剪、更正、工作记忆修订均来自当前计划，历史与引用无指令权。

### b28 · T02-14 · inspect · P22,30 C65,72–75 F14

`inspected ↔ changed_rule / wrong_tool / wrong_schema / wrong_history_role / restricted_history / scope_expanded / old_clock / old_crop / stale_correction / old_working_rev + restricted_count / hidden_range` (10 / 13)

从实发体反解，不从计划复制。只换一个字段或历史来源。授权外的 ID、数量、隐蔽范围均不得泄露。合法工具列表只含现可用定义。修复后新检查点与体一致。

### b29 · T02-14 · inspect · P22,30 C75,77

`paired ↔ orphan_result / missing_result / other_call / insert_block / result_first / duplicate_result` (6 / 7)

用两次同名不同 ID 的调用及各自结果。逐次孤立、错配、拆分、倒序或重复。恢复后按协议原序核调用和全部结果，确认动态块未插入组中。

### b30 · T02-14 · inspect · P22,40 F14

`main_context ↔ maintenance + wrong_checkpoint / inherited_tools / inherited_window` (1 / 5)

分别走交互与维护计划。维护输入只取独立冻结段及覆盖声明，核自己的窗口和工具，不继承 Main。错绑检查点、借用工具或窗口均阻断。真实维护链待其所有者接入。

### b31 · T02-15 · begin_send · P21,23–24,30 C79 F11–14,37

`unchanged@before_intent ↔ grant_revoked / source_withdrawn / history_evicted / tool_added / tool_removed / tool_disabled / schema_changed / rules_changed / revision_changed / budget_reduced` (10 / 11)

在试装后、提交意图前单改一项。核变更原因及实际失效区，不为前缀保留旧授权。失效体零许可、零到达，旧请求只可按现权核查。确定未发后按槽规则重拟，合法新体仅一次到达。

### b32 · T02-15 · begin_send · P23–24 F12–15,36–37

`exact@before_intent ↔ other_endpoint / other_settings / model_swapped / adapter_changed / layout_changed / missing_piece / equal_length_swap / other_inspection / slot_conflict` (9 / 10)

用不同引用、缺件或等长异文破坏绑定。比对冻结逻辑体与检查记录，原槽异载荷冲突，原检查点及预算不可被覆盖。按原引用完整恢复后按现权重验。

### b33 · T02-15 · begin_send · P23–24 F14,37

`bound_once@after_intent ↔ reuse / wrong_attempt / redirect / body_swapped / rewrapped / late_tool / hidden_retry / restart` (8 / 9)

在受控接收端核尝试、目标、长度、摘要和原字节。拒重定向到未绑定端、重复发送和临时改体。已到达后断流不得再到达。重开不再造许可。编译期已禁的复用留编译拒证据。沿发送状态机查原尝试。

### b34 · XG-03 · inspect · P30,32 C72–79 F14 M19,23,37

`at_boundary ↔ position_unknown / no_span / one_byte_early / normalized / sorted_copy + one_byte_later / identical / shorter_end / invisible_only` (5 / 10)

以 WireSpan 定位两体稳定历史末端 B（字节开区间上界），按原可见序列求最长共同起始字节 L。固定前提下 L=B、B+1 均可，B−1 失败。记录首差字段、位置、原因与单位。全同记无差异，短体耗尽记边界。不可见封装或传输头另报，摘要不同不直接判失败。

### b35 · XG-03 · inspect · P21,32 C79 M37–38

`matched ↔ protocol / encoder / model / model_version / instructions / role / tools / order / grants / window / history / content + no_comparator` (12 / 14)

每次仅更改一项冻结条件。禁止混作同一对照。合法变化单列原因与首差，现权不允许则停读。工具入参换序本应规范到同一实发顺序（b23），这里的 order 只改实际顺序。没有可比布局仍单验当前布局，注明缺对照。

### b36 · XG-03 · inspect · P23,32,34 F7,14 M19,23,37

`authorized ↔ revoked_ref / out_of_scope / isolation_lost / wrong_attempt / other_span / intent_only / dynamic_auth_in_evidence + secret_marker / raw_frame_marker / hidden_marker / intent_not_published` (7 / 12)

另跑获权隔离 fixture。摘要链从请求、来源区间到有证阶段，意图不证实已收。调用前后均核观察权。用合成标记核动态认证头、密钥、原始帧及隐藏推理不外显，区分工具意图与发布答复。取证失败只撤对应结论。
