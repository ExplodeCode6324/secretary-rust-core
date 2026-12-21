# WP04-C · 运行日志与受限观测

[WP04](WP04.zh-CN.md) · [CSV](WP04-C.csv) · [FX](../fixture.zh-CN.md) · [F](../../contracts/fixture.zh-CN.md) · [S](../../contracts/fields-store.zh-CN.md) · [P](../../system/persistence.zh-CN.md) · [English](WP04-C.en.md)

F、S、P 数字指 v7 `c6eac53` 对应语言的合同、字段、持久化原文行。C 负责下列 25 族的存储侧判断。按 row 关联，按 entry × variant × cut × profile 取笛卡尔积，每个 CSV 行一个测试，前九列小写、连字符转下划线再用下划线拼测试名。cut 也可为观察点。

**每个变体都要做。** 测试执行 agent 先独立冻结预期。宿主在空隔离副本固定构建、配置、排程、输入与截止，区分受控和真实依赖。默认存储可写、队列有余、证据齐备、双主体分连接。以 A 的最小合法命令和真实 SQLite WAL、CAS 建立写读基线，再查 B 的获权分页与范围，首次启动、空集及损坏例在独立副本重造指定前态。按行只变指定输入。宿主控制切断并留存私有前后像和求值轨迹，执行器只走已有获权接口。断线与截止只停观察，迟到另记。

**共同判据。** 拒绝不改业务、不扩权。逐例核无关主体可继续合法读写。若权威失写，核停写禁派发及独立诊断仍可查。解除故障后实际提交另一合法请求并重开查原件、回执、事务顺序和披露范围。只核原键解决未知，绝不从日志重建授权、审批、记忆、业务或送达。核每个既存卷的长度、摘要、可信尾、缺口，当前卷只允许预期追加。原始证据和首错私存 `<candidate>/<run>/<test_name>/<attempt>/`。对每个断言分别记支持、反证或 UNKNOWN，分列未完成、缺证和失败。

**计划条件 102 = 102 对 + 0 有据不可独立 + 0 设计缺口。** 每个配对词以本行首变体为对照，箭头另指明两端，@ 限定检查点。c10 两端取 cut，c02 同步切换 profile，其他对固定剩余轴。相同逻辑在多模式、多写点各验证，条件只计一次。破折号为状态边、枚举或同判断复验，不增条件。实测 0 对，缺测 102。36 行共 499 变体，全部 NOT_TESTED。只计本表合同判据，Rust 语句和分支分母待实现，新增判断另列。

## 启用和权限

| 行 · 族 · 原文 | 数量 · entry · profile · cut | variant | 条件数 · 翻转对 | 动作、判定与复验 |
|---|---|---|---|---|
| c01 · FX-01 · F9–10,14 · S17 | 8 · `open` · `fixture` · `none` | `on` `no_storage` `no_credentials` `no_session` `no_target` `stale` `revoked` `restart_changed` | 5 · `no_storage` `no_credentials` `no_session` `no_target` `stale` | 显式开启且存储、凭据、会话、目的地的隔离证明均有效才给详细观测。逐项去证明和让整份证明过期，启动拒开。运行中撤销即禁用测试入口。换配置重开另记试验。重验合法空域，对照就绪清单的模块、构建、配置、事件版、记录范围、输出开关、卷与队列限制。 |
| c02 · FX-01 · F9–10,14 · S17 | 2 · `open` · `normal` · `none` | `implicit` `off` | 1 · `c01.on→off` | 保持 c01 on 的隔离条件，省略开关或显式关闭。均只留脱敏基础帧。用 c01 on 对照，唯一改变开关，才有逐条件投影。 |
| c03 · FX-02 · F5,15–16 · S54 | 8 · `grant` · `fixture` · `none` | `own_receipt` `other_principal` `other_domain` `other_session` `other_connection` `other_scope` `old_revision` `role_in_payload` | 6 · `other_principal` `other_domain` `other_session` `other_connection` `other_scope` `old_revision` | 投题连接查本人回执须主体、域、会话、连接、范围、授权修订均相符。逐项不符拒绝且无敏感回显。无权者载荷自称管理员也拒。原合法连接重查同一回执，核无新增业务事件。 |
| c04 · FX-19 · F14–16 · S54 | 20 · `grant` · `fixture` · `check_speak` `check_observe` `check_output` `check_admin` | `speak` `observe` `output` `admin` `no_grant` | 4 · `no_grant→speak@check_speak` `no_grant→observe@check_observe` `no_grant→output@check_output` `no_grant→admin@check_admin` | 分别只授投题、观察、额外输出读取、管理之一或不授，再对四种资格检查。只有对应资格命中。输出资格自身不授观察，未接输出路径不可取正文。重新独立授权后只开放许可范围，变更具名能力不得隐含代批。 |
| c07 · FX-02 · F15–16 · S54 | 12 · `grant` · `fixture` · `none` | `submit_as_observer` `observe_as_submitter` `approve` `change_clock` `force_maintenance` `inject_result` `read_db` `read_cas` `read_memory` `read_private` `fixture_helper` `inject_fault` | — | 观察连接投题、投题连接观察，另让观察者尝试代批、改时、强制维护、回填、直读内部资源、调用夹具或注入。检查授权表和实际可达面，分别拒绝或根本无入口。不得为试验添加这些能力。随后照常读取获权投影。 |
| c08 · FX-16 · F9–10,16,64,103 · P78 | 32 · `redact` · `normal` `fixture` · `none` | `safe_metadata` `unsafe_metadata` `exception` `path` `request` `source` `prompt` `output` `tool_arg` `tool_result` `credential` `verification` `hidden` `raw_frame` `answer_key` `rubric` | 1 · `unsafe_metadata` | 按白名单仅放行安全元数据，随后将其安全性置为未知。余例每次在对应槽位放唯一合成标记。未接模块用日志编码边界的负样本，答案与评分留宿主并查全路径无注入。核普通帧、详细投影、错误、状态、归档导出和 stderr 均无受限值。安全性不明抑制整项。合法元数据仍按获权引用可查。 |

## 从判断到证据

| 行 · 族 · 原文 | 数量 · entry · profile · cut | variant | 条件数 · 翻转对 | 动作、判定与复验 |
|---|---|---|---|---|
| c09 · FX-07 · F50,56,68–75,81 | 6 · `decide` · `fixture` · `none` | `true` `false` `unknown` `short_circuit` `not_applicable` `multiple_failures` | 1 · `false` | 对一次可用读取逐项改变授权、可核性及前置。短路用首项失败，非适用用无续页的首次读，多错用失权且过期。核规则版本、对象、前态、期望与实际修订、原求值次数及各分支、依据、后态或无变化、首个失败、未执行项、阻断和下一入口。不得为日志补算。修复首错后核下一判断，再全修复读到来源。 |
| c10 · FX-08 · F46,50,54–55,74 · S55 | 5 · `append` · `fixture` · `preflight` `precommit` `before_receipt` `after_receipt` `rollback` | `original_key` | 1 · `precommit→before_receipt` | 中断预检、提交前、提交后回执前、回执后和回滚。仅成功提交可发布完整事务，核域、代、接管、事务和事件序、关联、因果、主体和来源修订。决策或回滚详情不得制造成功。重开按原键查，已提交只复用，已证未提交才按现权重入。更改墙钟顺序仍按因果核对。 |
| c11 · FX-09 · F44,54,57,74–75,81 | 5 · `receipt` · `fixture` · `none` | `first_error` `retry` `reuse` `commit_unknown` `recovered` | 2 · `commit_unknown→retry` `commit_unknown→reuse` | 按接入阶段对照入队、开始、校验、结算、恢复的耗用和独立证明。记录首次写错、已证未提交后重试、已提交后复用、提交不明、恢复后新尝试。核原键、代次、尝试号、阶段、耗时、计数、原因码、首错及重试或复用前驱。未知时不重发。连接恢复后按原身份核实唯一业务结果。未发生阶段不填零。 |
| c12 · FX-21 · F55,103 · S55 | 16 · `detail` · `fixture` · `trial` `rollback` | `direct` `indirect` `independent` `missing_proof` `stale_revision` `revoked` `withdrawn` `indirect_withdrawn` | 4 · `stale_revision` `revoked` `withdrawn` `indirect→indirect_withdrawn` | 试算和回滚各核一次。可见要求权限与版本有效，且依赖闭包完整可读或有无依赖证明。直连、间接、经证独立可见。删证明、错版、撤权、直接或上游撤回时隐藏并标安全缺证。查启动序、单调耗时、父引用与提交可选性。依赖修复后仅重取仍有效投影，撤回需新依据。 |
| c13 · FX-11 · F58,101,113 · S56–57 | 10 · `evidence_list` · `fixture` · `none` | `ordered` `reordered` `empty` `duplicate` `missing` `corrupt` `wrong_filter` `stalled` `bad_set` `premature_end` | 8 · `reordered` `duplicate` `missing` `corrupt` `wrong_filter` `stalled` `bad_set` `premature_end` | 固定两页以上可见成员，核顺序、推进、唯一成员、连续覆盖、摘要及过滤条件。中间空页不能据此判完，游标不进、全集摘要错或提前结束均不认证。重放去重，不接受缺失、乱序未复原、损坏或混筛选的集合。补齐同版或整视图重取，核末页与集合摘要。 |
| c14 · FX-12 · F44,101,108 · S56–57 | 14 · `reconnect` · `fixture` · `none` | `valid` `domain` `restore` `takeover` `principal` `grant` `visibility` `filter` `boot_tail` `position` `view_lost` `mapping_lost` `unsealed` `continuity_unknown` | 13 · `domain` `restore` `takeover` `principal` `grant` `visibility` `filter` `boot_tail` `position` `view_lost` `mapping_lost` `unsealed` `continuity_unknown` | 断线后逐项改变绑定。仅原视图、映射、连续性与全部令牌绑定仍可验证时续页，复用同视图 detail_id。失效先停旧流，不跨代重投。重取获权快照，声明不可补范围，不跨视图相加。代次测试只换隔离输入身份，真实接管留后。 |
| c15 · FX-15 · F55,58,101,103 · S54–57 | 20 · `project` · `fixture` · `page` `reconnect` `export` `cache` | `allowed` `revoked` `withdrawn` `indirect_withdrawn` `stale_token` | 4 · `revoked` `withdrawn` `indirect_withdrawn` `stale_token` | 分页、重连、导出、缓存复用分别插入失权、撤回、上游撤回或旧令牌。每次重验权限、依赖和令牌。失效不再披露，不给受限成员分配 ID，作废缓存与证明。查父引用、回执和水位不透明，跳号、数量、序号、卷和偏移不泄露。已送副本交宿主隔离。新视图核无关获权行。 |
| c16 · FX-14 · F46,58,104,108,113 · S56 | 12 · `coverage` · `fixture` · `none` | `zero` `disabled` `missing_stage` `permission_gap` `cutoff_unknown` `tail_unconfirmed` `interval_gap` `unknown_version` `one` `pending_write` `cutoff_race` `process_lost` | 8 · `disabled` `missing_stage` `permission_gap` `cutoff_unknown` `tail_unconfirmed` `interval_gap` `unknown_version` `one` | 先固定无目标事件的获权区间。仅已启用、阶段齐、权限足、截止明确、尾部确认、区间连续且版本已知可证零。分别撤一项。另提交一个目标事件，应计一。截止先钉事务水位再钉各启动上界，仅观察侧等待。未写完、跨界不可排序或进程丢失时受影响断言 UNKNOWN，保留其余有据判定。新连续区间再证零和一。 |
| c17 · FX-14 · F58,68,101 · S56 | 8 · `coverage` · `fixture` · `none` | `enabled` `unsupported` `delayed` `filtered` `confidential_filter` `lost` `complete` `undeclared` | 2 · `filtered→confidential_filter` `complete→undeclared` | 逐模块、类型、版本及获权范围查覆盖声明，受限事实不可披露时同类视图一致受限。混入不可见行后先过滤再组页。缺声明不得认证。对照可披露全集的边界、摘要和结束标志，下一完整区间按实恢复。 |
| c18 · FX-17 · F5,9–10,16,50,68,102,104 · P78 | 3 · `diagnose` · `fixture` · `none` | `no_reader` `slow_reader` `polling` | — | 同版、同输入、同调度，比较 c19 与本行三组。慢读暂停消费，轮询连续读。剔除时钟及随机 ID 差异后业务顺序、回执和后续进展相同。观察不写业务、不持锁、不延长快照、不递归产生日志。查询结束后核实际写入。分报等待、积压、落盘量、资源与缺失。 |
| c19 · FX-17 · F9–10,50,104 | 1 · `diagnose` · `normal` · `none` | `detail_off` | — | 关闭详细观测，保留普通日志，运行 c18 的对照负载与同一恢复动作，核相同业务结果。 |

## 分卷、封尾与重开

| 行 · 族 · 原文 | 数量 · entry · profile · cut | variant | 条件数 · 翻转对 | 动作、判定与复验 |
|---|---|---|---|---|
| c20 · FX-23 · F9–10,50,74–75,81 · P78 | 4 · `lifecycle` · `normal` `fixture` · `none` | `no_reader` `stderr_failure` | — | 无读者跑启动、阶段变化、降级、重试、恢复、退出，再让 stderr 失败。解码真实帧，核版本、耗时、计数、首末错误、关联、健康代、探针期限、进展和只读证据。终端只有脱敏状态，协议无杂文。普通无正文，fixture 加逐项求值。终端失败后原帧仍可查。 |
| c21 · FX-24 · P83–86,95–96 | 12 · `append` · `normal` `fixture` · `none` | `equal` `one_below` `one_above` `compressible` `escaped` `page_cross` | 1 · `one_above` | 以卷头在内的已写量加完整帧和定长尾为准。总量等于 16 MiB、少 1 B 或物理跨页而合限均同卷写。多 1 B、压缩前多 1 B、转义校验后多 1 B 均先封再开。一个帧只进一个卷。按关联键跨卷读回每帧一次，核卷长。 |
| c22 · FX-25 · P82–87,95–96 | 16 · `rotate` · `normal` `fixture` · `none` | `same_date` `midnight` `rollback` `oversize` `midnight_oversize` `same_day_boot` `shutdown` `idle` | 3 · `midnight` `oversize` `shutdown` | 可追加且未超限时保持当前卷。UTC 换日含日期回拨、超限、退出均封卷。换日和超限同到仅轮转一次。退出不再开。重启即使同日也换 boot_id。空闲无帧无边界时不建卷。新记录恢复后核唯一卷号、日期、前卷可信引用。 |
| c23 · FX-25 · P78,82–83,88,95 | 16 · `open` · `normal` `fixture` · `none` | `fresh` `collision` `link` `escape` `open_failure` `header_failure` `boundary_only` `empty` | 7 · `link` `escape` `open_failure` `header_failure` `empty` `empty→boundary_only` `fresh→collision` | 普通首帧或仅有边界才需开卷，无待写则不建。目录限域，独占新建成功且卷头持久才可追加。重名换身份，拒绝链接与越界，不触碰外部。建卷或持久化失败转 Impaired，按 c06 恢复。逐卷对照格式、域、恢复代、接管、启动、卷号、UTC 日期与可证前尾。 |
| c24 · FX-26 · P84,96 | 10 · `encode` · `normal` `fixture` · `none` | `equal` `one_below` `one_above` `huge` `no_min_frame` | 1 · `one_above` | 最终编码帧取 65536 B、少 1 B、多 1 B，另流式生成 1 GiB+1 B 逻辑项。前两例可单帧，后两例预先切分，查无整项临时文件，按帧解码后用更小页重组。构造最小帧也不合限的编码边界，须报缺口、不空转。恢复合法帧后查推进。 |
| c25 · FX-26 · P96–97 | 20 · `decode` · `normal` `fixture` · `none` | `whole` `missing_piece` `wrong_item` `wrong_order` `bad_length` `bad_digest` `missing_end` `replay` `shuffled` `bad_footer` | 6 · `missing_piece` `wrong_item` `wrong_order` `bad_length` `bad_digest` `missing_end` | 多片逻辑项要求片全、身份与序位正确、总长及整项摘要匹配且有结束记录。逐项破坏。错序元数据不可认证。传输乱序与重放按原序去重后可核真实全集。另坏卷尾时保留可信前缀并标缺。补同版片段或取新连续段，不能重做业务。 |
| c26 · FX-27 · P82–92,95,97 | 12 · `reopen` · `normal` `fixture` · `create` `half_frame` `write_footer` `sync_footer` `sync_dir` `catalog` | `power_loss` | — | 在独占创建、半帧、尾写、尾同步、目录同步、更新内存清单各步切断。先只读核至末个可信完整帧，逐卷查缺口。不足以证明的尾部列 UNKNOWN。两次同步完成才可发布封卷。旧卷不改不续，不复用序号。清空内存清单后从卷头尾分页重建，核无独立持久清单日志和新卷推进。 |
| c27 · FX-27 · P85–92,95–99 | 12 · `writer` · `normal` `fixture` · `none` | `success` `append_error` `seal_error` `footer_sync_error` `dir_sync_error` `shutdown_impaired` | 4 · `append_error` `seal_error` `footer_sync_error` `dir_sync_error` | 正常封卷检查两次同步。逐处写错应从原状态进入 Impaired，失败封尾不宣告完成。受损态退出保持未证尾部，不再补封。后续启动另开，接 c06。核所有旧卷摘要和失写范围。 |
| c28 · FX-28 · F10,103 · P78,97–98 | 18 · `retain` · `normal` `fixture` · `none` | `utc_days` `accumulated_size` `no_reader` `boot` `config_change` `withdrawal` `cas_collection` `restore_copy` `compression` | — | 多次跨日、超累积量、无读者、重启、换配置、撤回、CAS 回收、还原副本、压缩替换压力分别验证。不得淘汰、改写、覆盖、压缩替换或启动清扫。用已有记录检查业务路径与日志目录隔离，恢复不依赖旧观测。撤回后旧正文不可再披露。重开逐件核字节及无关获权读取。 |
| c29 · FX-29 · F102–104 · P88–92,99 | 14 · `writer` · `normal` `fixture` · `none` | `queue_full` `readonly` `disk_full` `business_lost` `stderr_lost` `status_lost` `post_check_race` | 1 · `readonly→business_lost` | 队满丢新观察，余例分别造成只读、满盘、只读故障加业务同时失写、stderr 或状态出口也失败、检查后其他写者抢占。核内存有界、可用出口告警、缺口合并、旧卷保留。业务失写才按权威故障停写并禁新派发，不能因日志恢复解禁。独立修复和复验业务，再核新卷。 |
| c30 · FX-30 · F101,104 · P95,97 | 10 · `catalog` · `normal` `fixture` · `none` | `manual_verified` `unexplained_missing` `damaged_digest` `damaged_catalog` `stale_cursor` | 1 · `manual_verified→unexplained_missing` | 手动移走中卷有证时记管理性移出，无证保留原因未知。坏摘要标缺，坏内存清单重建，旧游标失效重取视图。不能判零或撤销业务。恢复原卷后重查授权、连续性及截止。原缺证记录保留。 |
| c31 · FX-31 · P95–99 | 10 · `footer` · `normal` `fixture` · `none` | `fits` `next_segment` `overflow` `detail_lost` `repeated_loss` | 2 · `overflow` `detail_lost` | 刚好用满一卷再连续失写。下一可写卷分别让明细装下、跨卷、计数溢出、明细再丢或连续失写。核尾部序号范围、帧数、缺口计数与摘要、完整性及卷摘要定宽。明细按普通帧跨卷，溢出或缺明细不能认证。恢复重读核 16 MiB 限额，不补造。 |

## 同盘失写与恢复

| 行 · 族 · 原文 | 数量 · entry · profile · cut | variant | 条件数 · 翻转对 | 动作、判定与复验 |
|---|---|---|---|---|
| c05 · FX-32 · P88–91,98–99 | 50 · `open` `append` `gap` `seal` `dir_sync` · `normal` `fixture` · `preflight` | `above_l` `equal_l` `below_l` `budget_short` `sample_failed` | 3 · `equal_l` `budget_short` `sample_failed` | 五个写点各保持介质可写、队列可用、预算恰足。F−W 取 L+1、L、L−1，再在 L+1 单独让预算差 1 或采样失败。仅可核算、预算足且 F−W>L 才写。失败即停该卷含尾部。逐例重开查最小输入和唯一回执，核无旧卷改动及缺口提示，按 c06 恢复。 |
| c06 · FX-33 · P91–92,98–99 | 16 · `probe` · `normal` `fixture` · `none` | `at_h` `below_h` `above_h` `failed_guard_at_h` `failed_guard_below_h` `failed_guard_above_h` `probe_error_at_h` `probe_error_above_h` | 3 · `below_h` `failed_guard_at_h` `probe_error_at_h` | 从 Impaired 以 H、H−1、H+1 起步，分别给下一批合格或失败的写前检查。仅 F≥H 且预检允许才探测。符合时各试成功或失败。探测失败退避，成功另开新卷只记可证缺口。核实际探测次数、旧卷未补写、业务独立复验。 |
| c32 · FX-13 · F102–104 · P99 | 10 · `enqueue` · `normal` `fixture` · `none` | `available` `queue_full` `slow_reader` `unwritable` `gap_report_failed` | 3 · `queue_full` `unwritable` `unwritable→gap_report_failed` | 保持业务写可用，分别压满队列、暂停读者、拒绝媒体写、再令失写明细也丢失。核独立有界队列、不持业务锁、限频告警及不递归写盘。核积压、丢失、可证尾部。已分配后失写记缺，不能证明则 UNKNOWN，业务回执仍推进。恢复后仅新连续范围可认证。 |
| c33 · FX-33 · P98–99 | 70 · `preflight` · `normal` `fixture` · `open` `append` `gap` `seal` `dir_sync` | `budget_plus_one` `budget_exact` `budget_short_equal_l` `budget_short_below_l` `rounding` `sample_unavailable` `race_after_check` | — | 五点补测预算多 1、恰足、差 1 且 F−W 为 L 或 L−1、按分配粒度上取整后恰到 L、无法取样、检查后抢占。余量默认 L+1。前两项准写，之后四项停观测，抢占强制写失败后按实际受损范围告警。释放后按 c06 复验。 |

## 依赖证明、身份映射及告警

| 行 · 族 · 原文 | 数量 · entry · profile · cut | variant | 条件数 · 翻转对 | 动作、判定与复验 |
|---|---|---|---|---|
| c34 · FX-21 · F55,103 · S55 | 6 · `detail` · `fixture` · `trial` `rollback` | `unproven` `closure` `proven_independent` | 2 · `closure` `proven_independent` | 固定现权，准备同版本的两条记录，一条有来源一条确无来源。两条均在场，先同时抽去证明，再只补一条。来源闭包未核且无独立性证明时仅安全缺证。分别仅提供完整获权闭包或有效无依赖证明才放行。只在确无来源时可签后者。对照 scope、schema_version、模块、种类、阶段、观测时间、关联、来源和传递版本、provenance、可选输出及提交引用。恢复后按同一获权主体重读。 |
| c35 · FX-12 · F55,101 · S56–57 | 5 · `map` · `fixture` · `none` | `repeat` `new_boot` `new_sequence` `new_view` `restricted` | 4 · `new_boot` `new_sequence` `new_view` `restricted` | 固定视图、启动、序号和获权成员，重放两次映射须相同。依次只换启动、序号、视图，原映射均不复用，跨视图禁止相加。受限成员无映射。重开后核映射分页有界且只经获权视图披露随机身份。 |
| c36 · FX-29 · P99 · S48 | 6 · `alert` · `normal` `fixture` · `none` | `first` `repeated` `after_interval` | 1 · `repeated` | 先让观测失写。独立状态始终可查，首个 stderr 告警发出，同因同限频窗内的重复告警受抑，窗口后再报。按冻结配置计数，禁止递归写盘。修复后重验写入及状态回转。 |

## 执行细节与接续

- P82–92 写入器按原图另计 11 条边，计划全列，实测 0。逐行对应 c23、c23、c21、c22、c22、c22、c23、c27、c27、c06、c27。正常轨迹按独占建卷、卷头落盘、追加、封尾、同步、公布、另开或退出顺序逐事件比对。各写点的拒写另接 c05。
- c05 对应首批 C5。仅用隔离小卷，日志与 SQLite、WAL、CAS 同盘。L 覆盖最小输入数据库、WAL、CAS 发布、目录元数据、必要回执及裕量。实测本文件系统 F 和含分配粒度的单批占用 W。按字节校准 L 以构成精确边界并记录各值，预算只限在途。五写点各取 111 对 110、101、0––，另补 L−1，五例乘五点乘两模式共 50。顺序为可核算、预算足、余量足。短路只记实际求值，采样失败无法核余量，禁止补 011。每例无竞争时均验证最小输入 CAS 发布、提交和重开回执。
- c06 固定 H>L+W+1，以预算不足单独否决预检。H 以下和预检失败时不得探测，不能强行注入探测结果。仅 H 与 H+1 且预检合格可改变探测结果。c33 按 open、append、gap、seal、dir_sync 分别切在建卷、普通追加、缺口帧、卷尾、目录同步前。检查后抢占另记实际失写。
- c09 以授权可验证且有效为真，撤权为假，授权依据不可核为未知。c11 分别只补未提交或已提交证据来核重试和复用。c13 先核未修复页序列，重复页不能算新成员。c14 按 F101 顺序逐一更改令牌绑定，事务与详情位置分别核。boot_tail 篡改单个绑定，unsealed 为重启未封尾，continuity_unknown 单独撤掉跨卷连续证明。c17 仅改变过滤事实是否允许披露。c23 重名只翻转选名。c32 保持失写只改缺口证明可用性。
- F18–46、112、115 的真实投题、回答和因果链留 WP06–07，FX-03 的原键回执归 A。F60–64 实返和 FX-16、19、20 后续权限随 WP05–07 补。F68–97 每接模块重做 FX-07–09，未接声明不支持。WP04 仅验 Store、Grant、存储投影及实际接入的诊断。WP07 补协议、重连、离线还原与 FX-34，WP13 补持续资源，WP15 补真实接管。已列后继行为全未测。
