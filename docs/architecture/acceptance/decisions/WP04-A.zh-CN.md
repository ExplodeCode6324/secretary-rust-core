# WP04-A · Store 判断与恢复

[WP04](WP04.zh-CN.md) · [English](WP04-A.en.md) · [CSV](WP04-A.csv)

**NOT_TESTED。** 共 39 / 109 / 280 组 / 计划局部条件对 / 独立运行，其中可选分块 a31–a32 占 7 / 15 对 / 次。首次演示先跑 a22 的 `after_commit_before_receipt` + `same`，再核 a20 原键、a14 权限和 B 的 b01 读回。

按 v7 `c6eac53` 原文行号查 [P 持久化](../../system/persistence.zh-CN.md)、[R 恢复](../../system/recovery.zh-CN.md)、[F 字段](../../contracts/fields-store.zh-CN.md)、[L 日志](../../modules/log.zh-CN.md)。用例初态取自该版 [T01](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/foundation.zh-CN.md) 第 13–19、22、24–25 行和 [FX-03](https://github.com/ExplodeCode6324/secretary-rust-core/blob/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture/acceptance/fixture.zh-CN.md) 第 13 行。

- 各例独立本地目录，跑真实领域决定、SQLite WAL 和 FULL 同步、CAS 与进程冷开。仅宿主准备初态和故障。域 d 的 p 可读写 s，q 无权，另有独立可读来源 u。键 c 追加 254 个 ASCII 字节、中、343 个 ASCII 字节（共 600 字节），附 1 MiB 原件。另备同文异来源、依赖来源与独立域。a21 须有当期 fixture 隔离证明及分离的投题和观察身份。
- CSV 以 row 关联，前九列小写化、连字符换下划线后用下划线连接成测试名。标题是正常调用者到达的判断位置。下行依次为对照 ↔ 每一个单独变化、+ 追加变体、条件对数 / 运行数。固定其他适用前提，每个列出的故障单独阻止所述结果或转入相反分支。析取从全无阻断起逐个开启。额外顺序、结果和边界不重复计对。
- 保留首错。对照前后及冷开的锁、指针、域三元组、有效配置、授权、修订、事务与事件上界、通知顺序、回执、对象长度、摘要和反向边。读取与拒绝不得改变业务或刷新活动。核 u 可读，全域故障核独立诊断和另一健康域。修复后实际获权操作，终态只开新合法工作。失写或未明停新派发。未明一律隔离连接、查原证据、禁止换键。仅证实未提交且无未决外效才可重入。
- P13–32 各所有者、异步结果定位和 a18 后续工作随真实接入验证。WP04 的 a20 无外效可翻转。P48–54 和 T01-09 另表覆盖，观测、fixture 证明及逐字段变异另列。WP05 加实际请求、计量、许可与两种发送历史，WP06 加 Main 认领和处置，WP07 加无服务导出与离线还原，WP15 收接管（P60–67）。P72–74 转换及激活断点等首次真实升级。未接入项不记通过。
- 数量按判断位置的计划见证计，不代表实测代码覆盖率。耦合时比较最近合法输入。截短同时改变长度和摘要，单验长度只改声明，单验摘要换等长异文。缺件、缺摘要或前置拒绝时深层判断未执行，不记假，改用下一个合法对照到达。读与备份故障仅造在隔离副本。

## 判断位置

Store 负责受理边界和持久状态，宿主组合所有者决定，Log 拥有来源状态。下表供双向核对。标题和不含选择的说明定义不增加条件。

| 语句 | 分组和判断 |
|---|---|
| P7,11–12,36–37,71,73 · R9,21–22,26,28 · F9–11,17–18 | a01–a09 开域、持锁、写前拒绝与停机。a10、a16 所有者和身份。a17–a20 串行、故障和重开 |
| P39–40,65,67 · R38–39 · F19–20,24,26 | a11–a15 认证、首次使用、重放、冲突和现权。a17–a22 竞争、未明与断点 |
| P38,40,44,46 · R11 · F21,42–45 | a23–a26 发布。a27–a32 核读、修复和闭包。a33–a34 回收 |
| P58–61 · R21,26 · F22,24 | a35–a39 一致快照、清单完整性、发布与离线限制 |

中断和竞争对照 a12、a13、a15、a18、a23、a38 对应的无中断路径。断点改变时序，被测判断只计一次。

## 开域、持锁与停机

### a01 · T01-10 · `open` · P36–37,65 R21 F17–18

`init` ↔ `known_missing_db` · + `normal_restart`, `distinct_domain` · 1 / 4

初次创建仅在新域成立。已知域缺库不得初始化，恢复已验副本并保持离线。普通重开保留域、恢复代和接管身份，另一新域的接管身份独立。核空域两个上界为 0 和重开原回执。

### a02 · T01-10 · `open` · P37 R21

`local_locked` ↔ `network_location`, `second_writer` · + `stale_pid`, `stale_lockfile` · 2 / 5

只用本地目录并实持独占锁。模拟共享位置识别失败路径，不在网络卷写入。残留 PID 或空锁文件不能证明持锁。第二进程写失败，首进程可追加。实际持锁者退出后，重新持锁才可写。

### a03 · T01-10 · `open` · P37,71,73 R21 F18

`verified_pointer` ↔ `ambiguous_pointer`, `wrong_directory`, `wrong_version`, `absent_completion`, `unknown_formats` · + `newer_inactive_timestamp` · 5 / 7

核活动指针唯一、目录和版本匹配、建域证明与格式表有效。时间更新的非活动副本仍离线。任一失败停写，不猜目录。查发布记录并按原可验证指针重开。只读检查通过前不得启动写者、定时器或派发。

### a04 · T01-10 · `open` · P37,71 R21 F17–18

`supported` ↔ `schema_unknown`, `object_unknown`, `checkpoint_unknown`, `writer_floor_unknown` · + `schema_incompatible`, `object_incompatible`, `checkpoint_incompatible`, `writer_floor_above`, `writer_floor_equal`, `writer_floor_below` · 4 / 11

固定其他能力，单换 schema、对象、检查点、最低写版本。各自必须可识别且兼容。最低版本取当前写者上下 1 与相等，其他格式兼容时仅超出者拒写。未知与不兼容不初始化、不降级、不修复。换回支持的程序验闭包后读旧回执。当前版本为 1 时，零仅测非法 Pos，合法下界待更高版本。

### a05 · T01-10 · `open` · P71 R21

`diagnostics_supported` ↔ `diagnostics_unsupported` · 1 / 2

均用不兼容标识。可安全解码时只留只读诊断，否则拒绝打开。核数据库及原件不变，再用支持版本重开。

### a06 · T01-10 · `open` · P37 R21–22 F17

`validated` ↔ `domain_mismatch`, `profile_mismatch`, `wrong_restore_epoch`, `bad_db`, `invalid_wal`, `missing_key_table` · + `stale_derived_cache` · 6 / 8

独立诊断先启动。锁、指针和格式通过后，核域、模式、恢复代、数据库、WAL 和关键表。故障只留可验证读取，不从过时缓存恢复。核启动阶段、SQLite 校验结果及数据库身份。恢复权威和撤回后重验。

### a07 · T01-10 · `open` · P37 R21

`durable` ↔ `wal_unavailable`, `foreign_keys_unavailable`, `full_sync_unavailable` · + `full_flush_supported`, `full_flush_unsupported` · 3 / 6

核实有效 WAL、外键与 FULL 同步。故意使一种设置无法生效，不能报告可持久写。恢复配置后用真实回执验证。另按平台是否支持记录全盘刷新能力，支持时核实际启用。

### a08 · T01-04 · `append` · P11–12,37 R9,28

`held` ↔ `lost_before_write`, `stopping` · + `lost_after_commit`, `closed` · 2 / 5

受理时必须实持锁、仍接单且未关闭。停机入口只关新工作，已关闭的旧句柄不可写。失锁停写并告警，若已提交则原回执保留。重新持锁按原键查证后再推进。

### a09 · T01-04 · `stop` · R9,28 P37

`drained` ↔ `pending_write` · + `deadline_before`, `deadline_equal`, `deadline_after`, `forced_exit` · 1 / 6

在最后一笔提交处阻塞写者，停机后核新受理关闭、查回执仍可用、占用直到写止。按实际停机限时前、等、后和强退出分别核位置、未决清单或缺证。超时不推定提交。冷开按原键核查。

## 受理、冲突与恢复

### a10 · T01-01 · `append` · P7,11–12,36,39 F9–11,19,42 L43

`host_decided` ↔ `untrusted_caller`, `invalid_source`, `missing_object`, `owner_reject` · + `client_connection`, `adapter_connection`, `mixed_id_type`, `forged_changeset`, `nonowner_connection` · 4 / 10

宿主组合提交、合法来源、原件就绪且所有者同意方可安装。某所有者否决时整组回滚。接口检查客户端与 Adapter 不可取得写连接或自行构造 ChangeSet。修正输入重提，查完整关联。再分别试混用 ID 类型、伪造决定、非所有者索取写连接，均须拒绝。同时核随机不透明 ID、类型隔离和跨重开唯一约束，绝不凭一次未碰撞判断随机性。

### a11 · T01-02 · `append` · P39,67 R38 F17,19,24,26

`bound` ↔ `principal_spoof`, `domain_mismatch`, `wrong_epoch`, `wrong_takeover` · + `same_number_other_principal`, `same_number_other_domain` · 4 / 7

使用已有回执，分别篡改调用者声明、域、恢复代或接管身份。拒绝且不得回显，旧域身份需重同步。另用合法且获权的不同主体或独立域及新来源复用相同命令号，查独立回执。恢复绑定后核原回执身份。合法同号另主体或另域照各自现权查询，确认回执不串域。

### a12 · T01-01 · `append` / `commit` · P39 F17,19–20,26 L35–36,43

`new_key` ↔ `matching_replay` · + `canonical_equivalent`, `newer_current_rev`, `two_events`, `current_rev_match` · 1 / 6

在 BEGIN IMMEDIATE 内先查键。新键安装，命中同意图含等价规范载荷只复用，目标现修订已推进也先查原回执。核一份回执的命令、摘要、tx_seq、结果、对象和后续引用。双事件同 tx，序号递增且末项为事件上界。重开按来源核全部字节。新键与原键组从同一已提交初态出发，仅改命令号，意图相同，身份由生产端分配，业务唯一性须允许另一笔。commit 两个变体 current_rev_match、newer_current_rev 用同一更新回执，分别在提交刚完成和后续更新后重放。已撤回的来源不能复活。若 WP04 无可再更新的对象，只验可达路径，后者留给首个连续更新的消费者。均先查原键，重放不推进任一上界。 WP04 负责记录连续更新缺口，在 #5 按 T01-01 的 WP06、WP07 接入点复查。未找到合法入口时继续挂账，不能补造对象。

### a13 · T01-02 · `commit` · P39 F19–20,26

`same_intent` ↔ `changed_route`, `changed_target`, `changed_revision`, `changed_body` · + `target_set_changed` · 4 / 6

通过宿主命令到达 Store.commit 的原键比较。same_intent 在各组复用相应的合法基线。changed_target、changed_revision 从带目标与修订的 log.withdraw 进入，目标变更须同步所有同义绑定。changed_body 与 target_set_changed 用 append，分别改正文与受影响目标集合。changed_route 用另一条合法命令。固定原主体和已提交键，逐个改动，均应 Conflict，无新业务提交，恢复原请求仍取原回执。若路由必换参数或多个差异只命中同一摘要比较，保留最近合法请求，不把四个冲突当成四个已独立翻转的源码条件。 a13.1–4 分别给两端 variant 加后缀 `_route`、`_target`、`_revision`、`_body`，另给 target_set_changed 的对照加 `_set`。保留清单模板名和具体测试名。每对使用各自的副本与键。两端固定同一获权主体，撤回需要 admin.control 和来源对象权限。跨入口对照还要核该主体可合法发起两类操作。若不能，保留缺测。

### a14 · T01-02 · `receipt` · P39 F20,24,26

`visible` ↔ `read_revoked` · + `source_withdrawn` · 1 / 3

查已提交原键。失去读权或原文已撤回均不得回显受限内容。恢复临时读权后按原身份读取，已撤回的只能查允许的状态。

### a15 · T01-04 · `commit` · P36,39 F9,19,26,43

`valid_update` ↔ `stale_rev`, `source_unavailable`, `lost_permission`, `resource_invalid`, `object_invalid`, `business_key_taken` · + `rev_first`, `rev_next`, `missing_target`, `missing_rev` · 6 / 11

新键更新用已有来源撤回，另备适用上述约束的合法 Log 变更。按各适用入口仅改修订、来源、授权、资源、对象或业务唯一性。旧修订 Conflict，其他拒绝且无部分事件。rev_first 查初始修订 1，rev_next 查首次成功撤回后修订增加。拒绝后重读，仍为 Available 才能修正请求再撤回。已撤回只查终态，不得再次合法更新。连续更新另按 a12 留缺。另试变更缺目标、缺预期修订，均拒绝。

### a16 · T01-04 · `append` · P36,39 F9,26,42 L36,43,45

`absent` ↔ `already_available` · + `already_withdrawn`, `same_bytes_new_source` · 1 / 4

同一拟分配来源身份仅允许未存在时创建。以身份分配冲突注入已存在或已撤回身份，禁止覆写或复用。换全新身份可保存相同字节，旧权限和历史保持独立。

### a17 · T01-02 · `append` / `log_withdraw` · P37,39 F19,26

`same_payload` · + `different_payload`, `distinct_keys` · 0 / 9

断点或顺序 · `left_first`, `right_first`, `same_revision`

双请求同键同文只安装一次，同键异文只允许先提交者，败方冲突。不同键争同一来源修订用撤回更新，只有一方成功。逐组先甲、先乙和同修订并发，核获胜回执与原修订。逐笔核单写队列和短读快照，不从响应到达次序推断提交先后。

### a18 · T01-04 · `commit` · P7,11–12,39 F26 L35,43

`complete` · + `rollback` · 0 / 7

断点或顺序 · `after_row`, `after_business_key`, `after_event`, `after_edge`, `after_followup`, `after_receipt_write`

在真实事务中按领域行、业务唯一键、事件、引用、后续工作、回执各写后注入失败。此前并发读只见旧状态。回滚后无可见半笔或成功通知。后续工作仅在有真实消费者时执行该断点。查原事务后同键完成。对照成功时上界与实际末事件匹配，只在 COMMIT 后确认并通知。

### a19 · T01-04 · `commit` · P11–12,37,39 R9

`writable` ↔ `db_write_failed`, `log_append_failed` · + `delayed_object_publish`, `delayed_reader` · 2 / 5

分别使权威库写入、业务 Log 追加持续失败。停受理及确认，独立告警。另延迟文件发布与消费端，记录事务边界，事务内不等待外部工作。恢复写入后复验库、原件和原键。核事务内不等待模型、文件传输或子进程，后到依赖接入时再实测延迟。

### a20 · T01-05 · `receipt` · P38–40 R9,22,39 F26

`proven_absent` ↔ `proven_committed` · + `lookup_unavailable`, `empty_queue`, `commit_visible_lookup_failed`, `rollback_lookup_failed` · 1 / 6

遮断提交返回，隔离旧连接并维持发布保护。重开后仅证实未提交且无未决外效才允许同键重入。已提交取原回执。查证失败或仅见空队列均待核，恢复可查后确定分支。后两例分别让已提交和已回滚的首次核查失败。首次不可查用数据库无法重开，另两次只遮断查询响应。

## 中断与重放

### a21 · FX-03 · `receipt` · F20,26 P39–40

`same` · + `changed` · 0 / 4

断点或顺序 · `before_commit`, `after_commit_before_receipt`

提交前断连使事务确定未提交，或提交后首次回执送达前断连。未明只查原键。确认未提交先按原键原意完成，再作同文或异文重放。确认提交则直接作对应重放。同文只复用，异文 Conflict。核受理和事件各一次。

### a22 · T01-01 · `append` · F19–20,26 P39–40 R9

`same` · + `changed`, `fresh_equivalent`, `revoked` · 0 / 12

断点或顺序 · `before_commit`, `after_commit_before_receipt`, `after_receipt`

按下表三处断电与四种探查逐一交叉，先按原键核查。检查事件、回执、来源身份与重开后实读。此处的换键仅在独立副本作新请求。

| 断点 | 冷开后 | 探查前 |
|---|---|---|
| `before_commit` | c 无回执、事件或可见来源 | 查实未提交才原键原文完成一次 |
| `after_commit_before_receipt` | 一份回执、一个事件，响应丢失 | 找回 c，不新增受理 |
| `after_receipt` | 一份回执、一个事件，响应已送达 | 对照已收回执 |

每个断点各用四份独立副本。`same` 取原回执。`changed` 只换一个正文字节，得 Conflict。`fresh_equivalent` 以独立命令号提交另一份同字节输入，新来源另得一份回执和一个事件，原命令不变。`revoked` 在重放前撤去 p 读权，不泄露受限字节。各路均由仍获权主体核原文，q 拒读。

## 发布、读取与离线回收

### a23 · T01-03 · `append` · P38,40 F21,42 L43

`published` · + `crash` · 0 / 10

断点或顺序 · `temp_mid_write`, `before_file_sync`, `after_file_sync`, `before_publish`, `after_publish`, `before_directory_sync`, `after_directory_sync`, `before_parent_sync`, `after_parent_sync`

固定大附件。分别在同盘私有临时文件写入中、文件同步前后、原子发布前后、对象目录和新建父目录各自同步前后断电，均在业务提交前。重开时无可见受理，孤件不得列为来源。确认未提交后原键重入，查唯一反向边。无中断对照按序发布且提交，按原身份读全部字节。

### a24 · T01-03 · `append` · P38 F21,42

`safe_path` ↔ `cross_device`, `public_temp`, `symlink`, `nonregular`, `outside_root` · + `linked_parent` · 5 / 7

仅同文件系统私有临时文件、非链接、普通文件、路径受限才允许按摘要发布。分别换盘、使临时对象非私有、以符号链接或目录替换、越界，另测中间目录为链接。核无越界读写和无错误引用。修复布置后重提。

### a25 · T01-03 · `append` · P38–39 F21

`synced` ↔ `file_sync_failure`, `no_replace_failure`, `directory_sync_failure`, `parent_sync_failure` · + `short_write` · 4 / 6

分别令文件同步、禁止覆盖发布、目录同步和新建父目录同步失败。另使临时文件只写部分后持续失败。核发布链与业务提交次序，任何失败不装引用。排除持久失写后按原键核查再重入。

### a26 · T01-03 · `append` · P38,46 F21

`existing_verified` ↔ `existing_bad_length`, `existing_bad_bytes` · + `missing_before_publish`, `race_existing_valid`, `race_existing_bad` · 2 / 6

目标已存在时核长度和 SHA-256，各损坏一项。也测初次发布及竞争者在检查后先发布正确或错误对象。仅允许验证通过的现有字节或新发布的合法对象。原路径已存在时不覆盖，修复同身份后复验引用。另核发布后只读，不修改已有文件。

### a27 · T01-06 · `log_read` · P38 R11 L47 F21,45

`verified` ↔ `missing`, `wrong_length`, `wrong_digest`, `symlink`, `nonregular`, `outside_root` · + `bare_digest`, `withdrawn`, `shared_unauthorized`, `truncated` · 6 / 11

按获权来源取 1 MiB 原件。缺件 MissingObject，声明长度错误、截短、等长异文或链接 CorruptObject，异常类型与路径拒绝。仅向获权者返回受限定位。裸摘要、已撤回及仅获同内容另一来源权限均不披露。保留原业务状态，核无关读取与告警，转下一行复验。

### a28 · T01-06 · `log_read` · P7,46 R11 L47 F21

`repaired` ↔ `new_identity`, `stale_grant`, `page_unreadable` · + `summary_only`, `index_copy_only`, `similar_bytes` · 3 / 7

同一身份从备份修复并通过长度和摘要检查。再验现权与实际读页。仅有衍生摘要、索引副本或近似正文均不能恢复。受损来源保持不可读，直到合法且可读的修复完成。核原 ID、页区间与摘要。

### a29 · T01-12 · `store_read` · P38,44,46 F21

`whole` ↔ `whole_reencoded` · + `changed_template`, `shared_bytes`, `backup_copy`, `cold_reopen`, `collect_shared`, `collect_unshared` · 1 / 8

固定两段字节 A、B，保存逻辑串 AB。与用当前模板重编出的不同字节比较，后者不得替代原件。只换模板、增加共享来源、读取备份与冷重开均应复原 AB。核原始 ObjectRef、角色、格式、版本、逻辑长度、摘要和每种新增唯一字节及重开耗时。离线回收分别核保留共享对象和按 a34 回收另备无引用孤件。取 A 为固定 600 字节正文，B 为固定附件。分别记正文、附件、清单与其他依赖的新增唯一字节。

### a30 · T01-13 · `store_read` · P44,46 F21–22

`whole_verified` ↔ `original_missing`, `whole_length_bad`, `whole_digest_bad` · + `missing_reverse_edge` · 3 / 5

整包读前逐一去原件、损坏逻辑长度或整串摘要。禁止返回未核字节及完整备份。另删反向边，仅查闭包不能认证，重建边后重验。修复后不重授读权。

### a31 · T01-13 · `store_read` · P44,46 F21–22

`parts_verified` ↔ `missing_manifest`, `missing_part`, `wrong_order`, `part_length_bad`, `part_digest_bad`, `whole_length_bad`, `whole_digest_bad` · + `missing_nested_part`, `last_part_bad` · 7 / 10

仅实现分块时。AB 分成不等长异文两件，依原清单核各件、次序及整串。分别使一项失败，另测间接缺件与坏尾。原件、清单及所有依赖不全前，禁止提交引用、交付前缀或认证完整备份。按反向边定位，修复后按整包复验。

### a32 · T01-12 · `store_read` · P40,44,46 F21

`same_logical_ref` · + `shared_part`, `retained_read`, `changed_template`, `cold_decode` · 0 / 5

仅实现分块时。以两份逻辑对象共享 B，删除一个引用后离线回收，另在有读保护时尝试回收。B 必须仍在。换模板和冷解码分别按既有 ObjectRef 读回，外部无需枚举部件。记录整包相同指标。

### a33 · T01-03 · `collect` · P38,40,46,58

`offline_idle` ↔ `writer_active`, `publication_active`, `backup_active`, `reader_active` · + `uncertain_commit` · 4 / 6

只试离线孤件。写者、在途发布、备份、读者各单独阻止清理，提交未明仍有发布保护。核对象未动，查证并释放每个阻断后再标记。

### a34 · T01-03 · `collect` · P40,46

`rescan_clear` ↔ `missing_reference_table`, `ambiguous_graph`, `direct_ref`, `retained_period`, `not_quarantined`, `not_rescanned`, `reference_on_rescan` · + `indirect_ref`, `shared_ref`, `retention_before`, `retention_equal`, `retention_after` · 7 / 13

合法删除仅限完整可信引用图、无引用、保留期外、隔离后复扫仍无引用。分别缺表、图存疑、保留引用、仍在保留期、缺隔离、缺复扫、复扫发现新引用。另核间接与共享引用。记录两次集合和处置，补齐缺证重扫，仅孤件可删。保留截止前一拍禁止删除，恰好截止按实现声明的有效区间核定，后一拍再按其他条件判断。不能判定时保留。

## 一致备份与离线核验

### a35 · T01-07 · `backup` · P58 F22

`online_copy` ↔ `pin_failed`, `collector_not_paused`, `copy_failed` · + `append_before`, `append_during`, `append_after` · 3 / 7

先停回收、固定对象，再用 SQLite 在线备份接口。任一步失败不发完成标记。并发追加分别落在复制前、中、后，不从活动库文件单拷。以完成副本核域、恢复代、接管身份、schema、事务和事件上界。并发笔必须完整纳入或完整排除。重新备份后核所有已提交来源。副本截点前提交必须在，截点后提交不得在。

### a36 · T01-07 · `backup` · P58–60 F22

`complete` ↔ `db_integrity_error`, `foreign_key_error`, `missing_object`, `bad_digest`, `bad_length`, `absent_reverse_edge`, `offline_sample_failed` · + `missing_history`, `missing_withdrawn_ref`, `dangling_dependency` · 7 / 11

依副本递归核现有与历史、已撤回及派生引用。数据库完整性、外键、全件、逐件摘要及长度、反向目录、离线抽读均通过才可完整。每种故障只做于副本。核缺件按摘要、来源、记录 ID 定位，保留上一完整备份，补件后全验。

### a37 · T01-07 · `backup` · P59–60 F22

`usable_manifest` ↔ `database_digest_missing`, `database_digest_wrong`, `format_missing`, `decoder_version_missing`, `settings_missing`, `missing_list_absent` · + `credentials_marker`, `decoder_missing`, `format_notes_missing` · 6 / 10

查清单与离线包。数据库摘要须存在且匹配，具备格式、解码版本、必需非秘密设置和显式缺件表。另去解码器或格式说明，均不通过交付验收。合成凭据标记不得随包，原件只供有权方。补全后离线复验。

### a38 · T01-07 · `backup` · P58–59 F22

`published` · + `crash`, `sync_failed` · 0 / 6

断点或顺序 · `before_backup_sync`, `after_backup_sync`, `before_manifest_publish`, `after_manifest_publish`, `backup_sync`

备份同步失败及各发布断点分别运行。同步未证或未完成发布不能取代旧完整副本。成功后只能看到整套完整新备份。独立重开备份目录，逐件验证可见完成标记与引用，失败重做。提交标记发布前断电只能认旧备份，完成标记已持久发布后必须认新备份。

### a39 · T01-07 · `backup` · P60–61,65,67 R21,26 F22,24

`verified_offline` ↔ `unconfirmed_withdrawals`, `lost_access` · + `explicit_gap`, `tampered_after_copy`, `attempted_write`, `attempted_timer`, `attempted_dispatch` · 2 / 8

仅查备份副本只读重开。受限导出须现权且已核较新撤回。无法排除撤回只留保管核查，失权拒读。对已核权但标缺的副本，仅独立核实部分可读。复制后篡改须复验发现。无写入或运行许可。补件复核后重读。分别核不可启动计时、派发。在空隔离目录重验数据库、外键、摘要、引用和逐件长度。无服务完整导出仍交 WP07。
