# WP04-B · Log、同步、存储诊断

[WP04](WP04.zh-CN.md) · [English](WP04-B.en.md) · [CSV](WP04-B.csv)

**NOT_TESTED** · 39 / 253 / 427 组 / 计划局部条件对 / 独立运行。先跑 b01、b07、b17 同键丢回执和 b22 的 21 项，再补齐全表。

v7 `c6eac53` 行号 · [L log](../../modules/log.zh-CN.md) · [F fields-store](../../contracts/fields-store.zh-CN.md) · [P persistence](../../system/persistence.zh-CN.md) · [D diagnostics](../../contracts/diagnostics.zh-CN.md) · [R recovery](../../system/recovery.zh-CN.md) · [C client-api](../../contracts/client-api.zh-CN.md) · [M measurement](../../contracts/measurement.zh-CN.md)。原族见 [T01、T06](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/foundation.zh-CN.md) 21、94–98 行和 [T12、T13](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/memory.zh-CN.md) 47–48、51、61 行。

- 每例使用隔离目录、真实 Rust 本地入口、SQLite WAL、CAS 和冷启动。域 d 内 p 可读写 s，q 无权，u 独立可读。以键 c 写 254 个 ASCII 字节、三字节“中”、343 个 ASCII 字节共 600 字节，附 1 MiB 原件。另备异域、同文异来源及两级派生件。冻结事务、事件、清单、修订、字节及摘要。破坏仅在隔离副本进行。
- CSV 按 row 关联。前九列小写化、连字符转下划线，再以下划线连接成测试名。每组列出对照 ↔ 每个独立变化、+ 其他边界或顺序、条件对数 / 运行数。对同一判断只变一项可达前提，核该分支是否进入或拒绝。合取从全真、阻断析取从全假开始。标识为组号和对照、变化两端，同对跨中断点只计一次。短路后未到达为未测。最终代码条件、不可达证据和缺测待映射实际函数。不同入口的同类检查若落同一判断，合并计数。
- 每次记录首错、权限与来源链、调用结果、事件及事务上界、回执、前后修订及重开状态。拒绝不改变业务，读取与诊断不触发维护或刷新活动。核 u 继续读取。全域故障核独立诊断及另一健康域。修复后以真实操作验证，永久终态仅试新合法工作。未明只查原键。append 的中断矩阵见 [A](WP04-A.zh-CN.md) a22。
- 游标比较均保持有权，仅换一个有效绑定，范围、过期、分叉或防篡改失败为 ResyncRequired。实际失权另验 Denied。不可变来源不能原位改版本，签名字段也不能合法裸改。在正式校验入口比较独立构造的合法视图与失配条件，端到端另验整体令牌拒绝。长度变化牵动摘要，单验长度只改声明，单验摘要用等长异文。不可达组合不得计为已独立翻转。
- b20–b23 按固定修订的获权成员稳定排序，独立按版本化规范编码逐项加长度前缀，核范围并集、顺序、总数、页摘要、全集摘要及结束标志。log.list 的摘要由测试侧重算，evidence.list 还比对返回值。原件故障只阻断依赖，失写则停受理与新派发。Supervisor 信号不改业务结论。
- 本期只测生产存储侧。清单与任务流用合法绑定输入，缓存、导出、帧和慢读只验本地投影及交付边界。L57 搜索、L67 实际请求断点、D19–22 非存储字段和 D26 多组件联验随所属模块接入。WP06 再验审批与裁剪，WP07 验客户端，WP08–09 验目录联查与卸载，后续再验索引及真实升级。b31 停用只适用可选组件，b34 双挂只在语义依赖接入后取证。未接入仍为 NOT_TESTED。

### b01 · T06-01 · `log_read` · L51,56,65 F34,45

`min_3` ↔ `short_2`, `eof_600`, `mid_255` · `eof_600` ↔ `past_601` · `ascii_599` ↔ `zero_limit` · + `head_256`, `over_4`, `mid_256`, `binary_fragment` · 5 / 11

开头取 256 只返回 [0,254)。从 254 给 3、2、4 个字节，依次返回 [254,257)、Capacity(3)、[254,258)。eof、past、mid 对照也给 3。偏移 599 取 1，600 为空终页，601 或字符内部 255/256 拒绝。0 上限拒绝。另验获权二进制分片。按实际末位续读，核拼接字节、格式、总长和摘要。

### b02 · T06-01 · `append` · L36,43 F33–34,42

`span_valid` ↔ `span_reversed`, `span_past_end`, `span_empty`, `source_missing`, `rev_wrong`, `source_cross_domain` · + `span_full` · 6 / 8

给派生件附 s 的 [254,257)。反向、末尾 601、无源、错内容修订或跨域均不建立引用。空区间 [254,254) 可表达却不证明读过。全体 [0,600) 合法。合法范围重交，核来源边与可证明覆盖。

### b03 · T06-02 · `log_list` · L61,65 F36

`empty_next` ↔ `empty_stuck`, `empty_no_next` · `empty_done` ↔ `done_with_next` · `empty_stuck` ↔ `explicit_reread` · + `backwards`, `repeat_nonempty` · 4 / 8

取空页时只随前进的 next 继续，原位且无新增范围返回 NoProgress。done 真且无 next 才结束。未结束无 next、结束带 next、倒退或重页均不能计入完整链。在相同位置显式重读另验权，只计一次并集。修复后从有效位置读到结束。

### b04 · T06-03 · `log_list` · L55,59,61,63 F24,35,44

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `role`, `grant_rev`, `visibility_epoch`, `filter`, `upper`, `last_key`, `snapshot`, `expired`, `fork`, `tamper` · 14 / 15

在固定版本清单上续页。对每个绑定只改变一个匹配条件，另试过期、分叉及裸令牌篡改。绑定要求见文首游标对照。失效时不得继续。改用当前主体重建快照并从头对序号、权限和总数。

### b05 · T06-03 · `log_read` · L56,61,63 F24,35,45

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `role`, `grant_rev`, `visibility_epoch`, `filter`, `upper`, `last_key`, `source_id`, `content_rev`, `offset`, `expired`, `fork`, `tamper`, `body_snapshot` · 17 / 18

在 254 续读，沿用基本绑定，另换来源、修订或下一字节。相同字节不同 source_id 也拒绝。重验权后凭新查询取合法区间，再与原件核对。以清单绑定正文时再单换快照引用。

### b06 · T06-03 · `log_read` · L36,51,63 F21,33,45

`authorized` ↔ `own_path`, `digest_only`, `claimed_identity`, `wrong_role` · `separate_task_right` ↔ `borrowed_main_ref` · + `system_without_grant` · 5 / 8

经宿主以来源读。路径、裸摘要、自选主体及无权角色不返回原件。Task 范围读取显式获权材料，对照仅有 Main 引用。系统流另撤单独授权。以合法身份和获权来源取回，旧拒绝不泄露定位符。

### b07 · T06-04 · `log_list` · L55,59,61,71 F35–36 P50,52

`after_20` ↔ `manifest_missing`, `version_lost`, `ordinal_as_offset` · `reopen_bound` ↔ `reopen_lost` · `pin_exact` ↔ `pin_capacity` · `pin_in_time` ↔ `pin_timeout` · + `append_22`, `rotate_trace`, `manifest_advanced` · 6 / 13

固定 21 项，上界内取 20 后追加第 22 项，或切运行日志卷，或换新清单。旧页仍只得原第 21 项，新快照才见第 22 项。按清单序而非字节。重启只续可证明的原版，丢清单或成员版本须重同步。首次冻结超时或容量不足也须 ResyncRequired，缩小范围重取。冻结容量恰好、期限内最后一刻作为通过对照。

### b08 · T06-04 · `log_read` · L56,59,61,72 F35,45 P52

`page_boundary` ↔ `source_replaced`, `hidden_source` · + `before_page`, `after_page`, `old_manifest_fresh_grant`, `after_append` · 2 / 7

在 254 分页处分别在取下一页前和返回后断电。核已交付区间并集，禁止跳字节。换源或失权时旧游标不能续读。获权且旧清单有效时仍可按原修订续读。无效则重取当前快照。两页间另追加事件，原字节上界不变。

### b09 · T06-05 · `log_list` · L55,59,61,63 F35–36,44

`authorized` ↔ `lost_grant`, `withdrawn`, `unknown_dependency` · `allowed_gap` ↔ `hidden_gap` · + `hidden_member` · 4 / 7

页间失权、撤回或依赖未知不得泄露原文、身份、摘要与受限计数。缺口仅在获准时显示。加一个不可见成员不得改变获权总数。合法清单重取，核已授权全体、关联和允许显示的缺口。

### b10 · T06-05 · `log_read` · L47,59,63,65,72 F45 P52

`first` ↔ `first_denied` · `continuation` ↔ `continuation_denied`, `withdrawn`, `dependency_denied`, `dependency_unknown`, `transitive_withdrawn` · `reread` ↔ `reread_denied` · `continuation` ↔ `direct_race`, `upstream_race` · `cached_page_ok` ↔ `cached_page` · `cached_grant_ok` ↔ `cached_grant` · `historical_export_ok` ↔ `historical_export` · `derived_copy_ok` ↔ `derived_copy` · `stored_result_ok` ↔ `stored_result` · + `read_before_withdraw`, `withdraw_before_release` · 14 / 24

首读、续页、显式重读各单撤权。续页再单改撤回或上游链，含两跳撤回和依赖未知。在读取 CAS 后交付前撤回，分别复用缓存页、授权缓存、导出、派生副本。失权 Denied，未知隐藏。先交付再撤回不能追回已交付内容，后续均受限。恢复现权或以新来源重查。直接和传递依赖各测该交付窗口，另复用已存工具结果载荷。各 ok 使用同一载荷且授权有效。

### b11 · T12-05 · `append` · L9,12–26,35–36,43 F26,32–33,42 P7,11–12

`commit` ↔ `no_host`, `no_publish`, `invalid_identity`, `invalid_reference`, `owner_refusal`, `rewrite`, `source_reuse`, `event_reuse` · + `orphan_before_commit`, `lost_ack`, `two_events` · 8 / 12

宿主组合写入授权来源、变更、事件、引用、回执，按同一事务从不存在到 Available。逐缺宿主、发布、身份、引用、所有者同意，或原位改事件、复用来源或事件号，整组拒绝。发布后提交前崩溃不得列出孤件，丢确认查原键。单笔两事件同 tx_seq，域内 event_seq 严格递增。

### b12 · T12-05 · `append` · L5,31–37 F32–34

`earlier` ↔ `absent`, `self`, `future`, `foreign`, `multi_stream` · `model` ↔ `quote_as_master` · + `master`, `timer`, `environment`, `tool`, `executor`, `shared_bytes` · 6 / 14

给单流事件关联同域较早原因。无此原因、自指、未来、异域或双流不得写。相同正文分别记录 Master、计时器、环境、模型、工具、执行器，核首次事件、作者、角色、摘要、格式、长度和依赖。模型转述不得冒充 Master。共享字节后单撤一源验证分权。执行报告只证明陈述。

### b13 · T06-05 · `log_read` · L47,72 F45 R11

`intact` ↔ `missing`, `link`, `short`, `long`, `bad_digest`, `same_bytes_other_source` · `missing` ↔ `missing_denied` · `bad_digest` ↔ `corrupt_denied` · 8 / 9

删件报 MissingObject，换链接、短长一字节或等长改字节报 CorruptObject，只有获权时给受限定位符，失权 Denied。同字节的另一来源不能代替。观察 Supervisor 对应故障，冻结依赖读取与判定，来源状态不变。按下一行修复。

### b14 · T06-05 · `repair_read` · L47,72 R11 D8

`backup` ↔ `wrong_id`, `wrong_length`, `wrong_digest`, `no_access`, `no_actual_page`, `summary`, `index_copy`, `similar` · 8 / 9

以受损来源为前态，从一致备份恢复同 ID、长度、摘要，再验权并实读，才清对应故障。逐毁一项或仅有摘要、索引或近似件均不能消除。恢复后重读 600 字节逐页对比。

### b15 · T06-05 · `append` · L44–45,63 F26,33,43

`correction` ↔ `old_event_missing`, `new_source_missing`, `inplace` · + `correction_first`, `withdraw_first`, `concurrent_correction_wins`, `concurrent_withdraw_wins` · 3 / 8

更正须追加引用旧事件和新来源的事件，拒绝缺任一引用或覆写。分别先更正、先撤回、同修订并发让双方各先提交一次。后者重验实际修订、依赖和权限，过期 Conflict。两操作未必改同一修订，独立更正可追加，撤回不逆转。保留受限历史，无旧工具重跑。

### b16 · T06-05 · `log_withdraw` / `append` · L9,43,45,63 F26,33,42–43 C17

`available` ↔ `no_admin`, `no_object_right`, `stale`, `absent`, `withdrawn`, `no_reason` · `fresh_supply` ↔ `fresh_without_grant`, `resurrect` · + `spoof_tool` · 8 / 11

仅在具备 admin.control 与对象权限、已给理由、修订匹配且来源为 Available 时，新命令才可同笔写依据、来源状态及修订、失效事件、可见性代次和回执。过期 Conflict。来源身份不存在、终态或工具冒用均不得写。旧身份不可恢复，重新提供需新授权和新来源，历史受限。撤回后另走宿主 append，fresh_supply 用合法新授权和新身份，fresh_without_grant 仅去授权，resurrect 仅改成重用旧身份。三例均核旧来源仍撤回。

### b17 · T06-05 · `log_withdraw` · L45 F19–20,24,26,43 R22

`same` ↔ `changed`, `fresh_equivalent`, `revoked` · 3 / 12

对提交前、提交后未收回执、收回执后三处各重启。先按原键查。提交前确证未提交且无外效才用原键完成一次，另两处应已有唯一回执。再分别原意取原回执、改理由同键 Conflict、换键同义作为隔离新命令遇终态拒绝、失权重放不得取得受限正文。各核只撤一次。

### b18 · T12-01 · `log_list` · L31–37,55,59,61 F32,44

`main` ↔ `session_miss` · `task` ↔ `task_miss` · `task_exec` ↔ `execution_miss` · `system` ↔ `system_denied` · `utc_lower` ↔ `utc_before` · `utc_last` ↔ `utc_upper` · `after_equal` ↔ `after_above` · `group` ↔ `unrelated` · `manifest` ↔ `mixed`, `wrong_manifest_role`, `wrong_session`, `wrong_residency` · `defaults` ↔ `zero_limit` · `manifest` ↔ `wrong_manifest_domain`, `wrong_execution` · + `native_clock` · 15 / 26

默认获权流，按 Main 会话、Task（可无执行）、Task 加执行、另授权 System 过滤。错 ID 排除。对 [a,b) 取 a−1、a、b−1、b 个时钟刻度，只含中二者。扰动原生时钟不影响。序号须大于 after_seq。按关联分组而不混入异组。清单禁混筛选，初建时角色、会话或驻留修订不合拒绝，页长 0 拒绝。清单域、执行绑定也各试一处失配。

### b19 · T12-01 · `log_list` · L55,59,67 F36,44

`ordinary` ↔ `manifest` · `gap` ↔ `reread_hidden` · + `pending`, `forced`, `unavailable`, `projection_missing` · 2 / 8

普通结果核事件和来源 ID、角色、关联、长度、可读范围、获权总数。清单另核冻结的组、待整理、既往强裁原因、允许展示的缺页、不可用标志。隐藏缺口不可反推身份。投影缺省单列。重读不能清待整理。

### b20 · T12-01 · `log_list` · L55,61,71 F35–36 C12,15 P50,52 M23

`n20` ↔ `n21` · `n41` ↔ `revoke`, `snapshot_lost` · + `n0`, `n1`, `n19`, `add`, `remove`, `display_cap` · 3 / 11

每页 20 项，逐验总数为 0、1、19、20、21、41。20 终页，21 留 1，41 留 21。固定 41 项后追加、从新视图移除一项、撤权或丢快照。原版可验且仍获权才按原集续取。失权拒绝，失版重同步。展示上限设 1 也核全量。

### b21 · T12-02 · `log_list` · L61,63 F35–36 C12 M23

`complete` ↔ `missing`, `repeat`, `reordered`, `empty`, `page_digest`, `set_digest`, `wrong_total`, `wrong_range`, `wrong_version`, `no_done`, `withdrawn`, `unknown` · 12 / 13

以 41 项完整三页为对照，对第二页逐项删、重、与末页互换、清空成员但保留原范围、改单页或全集摘要、总数、范围、版本。另去末页 done、撤回来源或令必要字段未知。均不认证且业务结果不变。补同版或全量重取并核水位。

### b22 · T12-01 · `evidence_list` · L55,61,71 F35–36 C12,15 P50,52 M23

`n20` ↔ `n21` · `n41` ↔ `revoke`, `snapshot_lost` · + `n0`, `n1`, `n19`, `add`, `remove`, `display_cap` · 3 / 11

每页 20 项，逐验总数为 0、1、19、20、21、41。20 终页，21 留 1，41 留 21。固定 41 项后追加、从新视图移除一项、撤权或丢快照。原版可验且仍获权才按原集续取。失权拒绝，失版重同步。展示上限设 1 也核全量。

### b23 · T12-02 · `evidence_list` · L61,63 F35–36 C12 M23

`complete` ↔ `missing`, `repeat`, `reordered`, `empty`, `page_digest`, `set_digest`, `wrong_total`, `wrong_range`, `wrong_version`, `no_done`, `withdrawn`, `unknown` · 12 / 13

以 41 项完整三页为对照，对第二页逐项删、重、与末页互换、清空成员但保留原范围、改单页或全集摘要、总数、范围、版本。另去末页 done、撤回来源或令必要字段未知。均不认证且业务结果不变。补同版或全量重取并核水位。

### b24 · T12-05 · `log_list` · L35,61,71 F35 P50,52

`pin` ↔ `uncommitted`, `pin_lost` · + `append`, `event_not_ordinal`, `split_tx`, `restart` · 2 / 7

页长 20，首次固定已提交 21 项。未提交末项则仅 20。页间追加不突破上界，非连续序号按 event_seq 前进。允许同笔多事件跨历史页。重开可证继续，不可证时 ResyncRequired。

### b25 · T12-05 · `log_read` · L56,63 F45 P52

`immutable` ↔ `reclaimable` · `reclaimable` ↔ `protection_lost` · `delayed_consumer` ↔ `revocation_in_wait` · + `slow_cas` · 3 / 6

取页前后记录语句结束和事务释放，放慢 CAS 或取页消费者，另笔写必须能提交。可回收件先持有有界保护，保护失败不能交付未核字节。等待间撤权须在交付前新短读拒绝，核恢复读取及保护回收。

### b26 · T01-09 · `snapshot` · C9–11,15 F24,46 P7,50

`before_commit` ↔ `after_commit` · `full` ↔ `restricted`, `wrong_domain`, `no_grant` · + `during_two_events` · 4 / 7

受理时断线重连。跨两事件的同一事务冻结一致投影与水位，仅含整笔或整笔未见。全权核原始键，受限水位、事件、序号和引用用不透明标记。异域或无权不返回。重连以现权核原回执。

### b27 · T01-09 · `sync` · L35 C10–11,15 F24,46

`valid` ↔ `domain`, `restore_epoch`, `takeover_id`, `principal`, `filter`, `grant`, `watermark`, `gap`, `fork`, `duplicate`, `partial` · `frame_exact` ↔ `oversized` · + `frame_minus`, `restricted` · 12 / 16

用上一行水位续传。域、恢复代、接管、主体、筛选、授权、水位失配，缺口、分叉或残帧均禁拼接，清受影响缓存重取。重复不重复应用。完整编码量比帧限少 1、相等可交，超 1 发失效标志后重取。受限投影保持不透明。按原回执核续传顺序。

### b28 · T13-05 · `checkpoint` · D24 P52,54

`writes_stalled` ↔ `reads_only`, `advancing` · `busy_advancing` ↔ `busy_stalled` · + `single_short`, `overlap_short`, `long_consumer`, `size_only`, `success_only`, `generation_change`, `truncate` · 3 / 12

持续写且同代停滞才触发停滞限读。对照只有读的负载、实际推进、busy 且推进或停滞。单个短读与重叠短读下比最老读者年龄、积压页、实际推进量、busy 原因及逐笔写回执，慢消费者不持事务。仅文件缩小或调用成功不能证推进。换代或截断重采基线。

### b29 · T13-05 · `checkpoint` · D9,24 P54 R9

`deadline_still` ↔ `within_window`, `deadline_progress`, `write_failure` · + `late_progress`, `observer`, `list` · 3 / 7

从已限读前态分别申请新观察、列表读，核受限且旧短读可结束。仅一次有界窗口，期内仍停滞不提前判耗尽。届满有实进展恢复额度，仍停滞独立告警再退避，晚恢复须再证推进。写失败走停写与查回执。

### b30 · T13-05 · `status` · R9,21–22,25–28 C9 F48 D5,9

`reopen` ↔ `lock`, `pointer`, `format`, `wal`, `tables`, `known_missing`, `withdrawal_unloaded` · `stop_clean` ↔ `stop_timeout` · + `new_domain`, `upgrade`, `offline_restore`, `tail_missing` · 8 / 14

进程诊断先起，分别识别新建、重启、升级、离线恢复。逐坏锁、指针、格式、WAL、关键表，已知域缺库禁重建，仅开放可证只读。撤回未载入不得放行相关能力。缺运行卷仅限观测。核状态版本、域、恢复代、就绪、故障。停机先停受理，留核查，待写停后放锁，超时重开查未决。

### b31 · T13-05 · `supervisor` · D5,7–8

`disabled` ↔ `enabled` · `fresh` ↔ `expired` · `probe_ok` ↔ `probe_pending`, `prior_fault` · + `startup`, `restart` · 4 / 9

仅可选组件显式停用为 Disabled。启用、启动、到期后 Unknown，重启换进程代。取到期前一刻与过期后一刻，核记录时限。无遗留故障首次探测通过才 Healthy。探测未完保持 Unknown，遗留或重启未证解除走故障复验。

### b32 · T13-05 · `supervisor` · D5,7–9

`normal` ↔ `hard` · `retry_left` ↔ `retry_exhausted` · `deadline` ↔ `over_deadline` · `over_deadline` ↔ `progressing_lag` · `persisted` ↔ `volatile` · + `just_before`, `transient` · 5 / 11

固定其他触发均假。硬错、有限重试从剩 1 到耗尽、无推进超期限任一转 Degraded。期限前一刻、恰达期限未超过。滞后仍推进与一次可纠错单列。可写同存标记与原因，否则明确仅进程可见。

### b33 · T13-05 · `supervisor` · D5,8–9 L47

`probe_pass` ↔ `probe_fail` · `backlog_one_advanced` ↔ `actual_failed`, `backlog_one_stalled` · `backlog_one_stalled` ↔ `backlog_zero` · `backlog_one_advanced` ↔ `relapse` · 5 / 7

从 Degraded 修复，探测通过才 Recovering。实读成功 ∧（无积压 ∨ 至少推进一批）才 Healthy。失败实读不能恢复，复发回 Degraded。观测状态、代次、恢复事件及实际受损页，禁止凭探测解除。

### b34 · T13-05 · `diagnose` · C18 F48 D5,9–10,14,18,23–24 R9–10

`authorized` ↔ `denied`, `missing_field` · `duplicate` ↔ `component`, `object`, `category`, `epoch` · `authorized` ↔ `observation_failed`, `authority_failed`, `database_hung` · + `next_page`, `sample_lost`, `gap_unknown`, `both_hung` · 9 / 15

按关联和对象验权分页，核状态、组件、代次、观测与失效时间、首错、影响、原因、替代路径、下次探测及恢复入口。缺字段给原因与负责入口，空间采样或缺口不可证保留未知。仅同组件、对象、类别、代次合并，核首次、最近、次数及因果。观测失写仍能业务写，权威失写停写。库挂起及并挂语义依赖时 stderr 与独立状态均限时脱敏。

### b35 · T06-05 · `log_list` · L55,59,61,63 F44

`first` ↔ `first_denied`, `listed_withdrawal`, `hidden_unknown` · `reread` ↔ `reread_denied` · 4 / 6

首次和显式重列分别撤权。首次另置来源撤回或依赖未知。失权拒绝，受限来源仅显示获准范围，隐藏成员不计数。以仍可见成员和空投影各核总数。

### b36 · T06-01 · `log_read` · L56,65 F45

`cap_exact` ↔ `cap_plus` · `format_allowed` ↔ `format_denied` · + `cap_minus` · 2 / 5

使用足够长的获权 ASCII 原件，在确定的页限减一、等值、加一请求。前两页按量返回，后者限量或拒绝，记录约定。获权二进制格式可取片，格式不允许则无片。

### b37 · T12-05 · `evidence_list` · L61 C12 P50,52

`frozen` ↔ `version_unavailable`, `time_exceeded` · `pin_exact` ↔ `pin_excess` · + `latest_changed`, `order_changed`, `latest_deleted` · 3 / 8

固定对象修订与有序证据后，另版改值、重排或删除成员均不得把最新行拼入原页。旧版不可读、首次冻结超时或超过容量返回 ResyncRequired。等于容量且满足时限可取，缩范围重取验证。

### b38 · T13-05 · `diagnose` · D9,14,23–24 C18 F48

`complete` ↔ `no_free`, `no_low`, `no_high`, `no_batch`, `no_gap`, `no_reader_age`, `no_wal_pages`, `no_checkpointed`, `no_busy` · + `redaction` · 9 / 11

逐缺 free_bytes、low、high、batch_bytes、observation_gap、reader_age、wal_pages、checkpointed_pages、busy，分别保留原因、负责入口和其他可证字段。用合成密钥标记核结果、stderr 和进程状态无泄露。

### b39 · T13-05 · `diagnose` · D5,9,14,18 C18 F48

`complete` ↔ `no_component`, `no_epoch`, `no_reason`, `no_first`, `no_affected`, `no_probe`, `no_observed`, `no_expiry`, `stale_cursor` · 9 / 10

分别让组件、代次、原因、首错、影响、下次探测、观测时间、失效时间不可证。保留其余项，不合成健康或全局成功。过期游标不可拼，当前视图重查。
