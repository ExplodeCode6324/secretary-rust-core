# WP04 · 方案复核与实施记录

[English](record.en.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [方案](plan.zh-CN.md) · [首批用例](cases.zh-CN.md)

ExplodeCode6324/secretary-rust-core，[PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28)，`codex/issue12-wp04-demo` → `main`，基线 `42c46173ceddddb5a496101472add7c4731b9b63`。

## 2026-12-23 · 第三个候选的 macOS CI 首错

`cand03` (`9172ce9bca433d2775a7a77db1dad575419c092d`) 在本机 macOS 与 [Ubuntu CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51186368519) 各通过 1,581/1,581。macOS CI 重开 34/34，常规 1,385/1,386，未跑压力与失锁。a06 的 `read_strict_tables` 只读打开 SQLite 失败，尚未核对缺表差集。`macA03` 用同一候选二进制访问相同 inode 的临时目录。经系统别名前缀打开时复现首错，改用物理路径后 1/1 通过。测试修订仅解析已核实的工作目录前缀，复核设备和 inode，继续拒绝域目录与数据库文件的符号链接，保留只读和 `SQLITE_OPEN_NOFOLLOW` 限制。

系统核证另有两处缺口。b27 断帧例补验拒装后、重同步前实读无关来源，恢复后另键写读。同盘四种组合补验各自恢复后新日志的连续范围，保留历史缺口。以上修订待换候选复验。

**独立插桩记录。** 同一提交的 `candidate-9172ce9-01` 采集在 LLVM 和逐例探针下各通过重开 34/34。未优化 LLVM 常规组 1,368 通过、16 失败，另两项 c24 大帧用例在香港时间 06:49 截止时中止。首个报错为 `fx_24_segment_edges_c21_append_compressible_none_c_fixture_wp04`。含该例共 16 份首错记录均为 `flush during fill`（c21 10 例、c22 4 例、c31 2 例）。原因未定。该批次未重试，后续各组和覆盖审计未执行。插桩结果与普通构建分列，后续结果和最终复核将登记在 PR。

## 2026-12-23 · 第二个候选本地通过，CI 压力测试失败

`cand02` (`a4b8e141b3adc3afe120e837a00739da1eb45ded`) 本地通过 1,577/1,577，核验 881 份证据和 86 个独立进程的信号 9 记录。[Ubuntu CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51181153978) 重开 34/34、常规 1,382/1,382、压力 155/156，未运行失锁。macOS 任务已取消。

上一版失败的 fixture 用例通过。此次 normal 模式的 `business_first_below_h` 沿用较早采样设定的恢复高水位。复探时可用空间已高出该水位 151,552 字节，`F < H` 前提失效，探测获准。测试修订将按同一帧的实际采样设定水位并核验判定，修订版待复验。

## 2026-12-23 · 首个候选的压力测试失败

`cand01` (`15e953bd99d35d99e043de11138333e3cc3a3a69`) 本地重开 34/34、常规 1,382/1,382、同盘压力 155/156，失败后未跑失锁。业务先恢复的 fixture 用例 `evidence_business_first_c_fixture_wp04` 在获权读取追加记录时触发 `filtered rows` 断言。[同一提交的 CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51179344971) 在 Ubuntu 复现，矩阵取消了 macOS 任务。

低水位预检拒绝写入后留下未封尾的历史卷。旧逻辑在核对后继卷之前就拒绝该卷，导致后续有效记录也不可见。此次仅修订[分卷读取](../../../src/trace/volume.rs)。中间未封卷须逐帧核验至文件末尾，并核对后继卷序号与前卷摘要。f117 仍只允许在已验证的最终固定前缀之后忽略未写完的帧。历史缺口保留。修订后须重验原失败、半帧及封尾损坏对照，最终候选结论将登记在 PR。

## 2026-12-23 · 首次全量实跑与定向复验

**`full01` 失败，1,550/1,551。修订后失锁专项 5/5 通过。** 两批为不同开发快照。下文以运行编号和私存 `source.sha256` 摘要前缀定位，原始日志、路径和身份留在私有证据中。正式候选的准确 SHA、覆盖对账、独立复核和双平台 CI 结果在 [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) 登记。

### 首错与恢复证据

- `full01` (`3c0960ec5cd1`) 在 macOS arm64、Rust 1.97.1 上从干净构建目录按下文四组顺序执行。重开 34/34，常规 1,357/1,357，同盘压力 156/156，失锁 3/4。核对 396 份源文件、869 份证据和全部实跑名，无漏项、重复或忽略。按用例和进程去重，77 份解析结果加两份单独核实的队列见证，共 79 次信号 9。只有四个系统用例实际采样同盘空间，覆盖 normal 与 fixture 各两种恢复顺序。六次边界记录均满足 `F − W = L`，未耗尽磁盘。
- d03 在事务安装后、提交前失锁。所有权复查返回 `Stopped`，旧断言只接受 `Domain` 或 `Unknown`，退出码 101，未执行该例冷开后验。`lockfix01` (`ecea7e91d9bd`) 独占执行 `cargo test --locked --lib -- tests_lockloss:: --test-threads=1 --show-output`。五份见证分别核对失锁和重开。新增安装前失锁，保留安装后提交前回滚。两者均停写，查明原键缺失后重入。提交后回执前失锁返回 `Unknown`，重开复用原回执。
- 该次全量清单中 1,191 行映射到成功运行，1 行失败，43 行未列名或受范围限制。567 行条件配对有 538 行两端测试通过，482 个目标中有 454 个全部端点通过。b16.1 仍为 `UNKNOWN`。端点结果不足以证明独立翻转、合法状态边覆盖或九条系统路径全部通过。

### 后续分包证据与字段差异

- **观测。** `gemC106` (`8e6524277a4c`) 观测组 194/194，另保存七次强杀见证。c12 核验过期依赖拒绝，内容版本固定为 1，未发生历史版本切换。c14 核验域三元组和单视图身份映射丢失。f117 在 `gemF14` 首次失败，同版复跑通过，当时未捕获半帧。后续另在真实追加半帧时暂停写者，证实已冻结前缀仍可续读，后续内容仅进新视图，封尾损坏仍拒绝。
- **存储和日志。** `remA101` (`8b19b649de71`) 108/108，标准错误管道写满且读端保持打开时仍能封卷、冷开和停止队列。a06 已定位缺关键表时的拒绝点，该批表数为常量，未证明精确差集或原域恢复。`remB2301` (`fd37f2589656`) 347/347，补验列表、正文、同步游标的主体和代次绑定。内部校验端口的单字段对照不代表真实还原、接管或内容版本切换。b05 的筛选和末键、b11 的事件号复用未分别计为通过。
- **字段。** `gemF16`、`gemF17`、`gemF18` 和沿用的 `gemF07` 只作跨批分派对账。1,228 个唯一变体中，911 个有实跑匹配，276 个列为约束，41 个缺口含 39 个未证项及两项 `PRODUCT_DIFF`。其中 f105 已核有键和无键帧的异类标识拒绝。
- **待复核的兼容性。** 宿主仍可传入字符串。[内部端口](../../../src/application.rs)使用不同的 [`CommandId`、`CorrelationId` 与 `SourceId`](../../../src/types.rs) 区分命令键、关联和来源。若宿主剥离原类型标签，把同一串字节重新声明为新命令键或关联，入口不会根据其旧类别动态拒绝。数据库与宿主格式保持不变。按 UUID 外形拒绝会误伤合法值，查询对象是否存在可能泄露隐藏状态。f019 和 f054 的 `wrong_id_type` 要求拒绝，两项仍保留 `PRODUCT_DIFF` 待审。既有回执或调用的绑定校验不能抵扣首次输入差异。`idscope-compile01` 仅编译并列举测试。

## 2026-12-23 · 剩余工作包集成

**Master 已通过 D0–D5，批准继续 #12。** 首演发布提交为 `23a2a33a14795d38a3c304de6971fc7afd258de4`。本节记录此后分包排障，整单仍待同一候选的完整验证、独立复核和双平台 CI。下文各轮结论只覆盖各自版本。

Codex 调度并验收，不编写用例。Claude Code 独立编写首批测试。其额度用尽后，Master 指定 Gemini 接手修订和补测。通过 `gemini-app-cli` 分派到隔离副本，命令行无法确认目录选择时先检查会话，再通过应用界面分派。集成子代理按文件核对摘要，原样接回测试，分包编译并实跑。首错交回对应作者，产品问题由实现子代理修复。测试分派变化不改变[独立复核顺序](../../../workflows/review.md)。

### 首错、修订与实测边界

以下编号定位私存的独立开发快照。括号内为各批 `source.sha256` 的 SHA-256 前缀。分包会重复运行首演，表内只列指定范围。不得合计不同快照的通过数。

| 证据编号 | 实测与处理 |
|---|---|
| `gemB23run01` → `gemABrun01` (`2c4f073117f0`) | b08 命中断点后退出码为 86。父进程等待时提前关闭标准输入，与强杀竞争。同版复跑虽通过，仍保留首错。修订后日志与分页都持有管道直至回收。首演、存储、撤回、日志和分页合跑 466/466，b08 实证信号 9。a17 要求两票在首次提交前均已受理，按提交见证判胜。 |
| `regAB01` (`f63eb0e33539`) | 首演、存储、分页 261/261。补录存储 8 次、分页 5 次断点见证，核对 13 个不同子进程、信号 9 和回收。含首演 16 次，按用例与 PID 去重共 29 次。 |
| `gemA205` (`49c84017092e`) | 备份 62/62、损坏 7/7。核对发布前切断、并发追加的完整性、冷开原键与幂等重放。此前用例把直接读取缺件后告警丢失当成了预期。修复后 `Handle` 与 `Queue` 共享按来源和角色记录的告警，双向重开均可查。未清故障重开保留原因，状态为 `Unknown`。合规修复转 `Recovering`，获权实读同一对象的非空页后才清警。 |
| `gemA206` (`e14ffb82eb4c`) | 前一批 CAS 55/60。a25 在首次回调就注入，误伤正文。修订后五处均证实正文已发布且附件命中第二次调用。CAS 60/60，a23 九次强杀均核对冷开。a24 跨设备故障仍为 `NOT_TESTED`，a25 短写只注入中断，未取得内核短写返回。 |
| `gemD07` (`f7ba126e5a65`) | 队列 32/32、诊断 77/77。失锁四例只编译。另批 d04 将离线副本重置游标密钥误判为活动库写入，须核对读写连接、目标路径和用途。 |
| `gemC101` (`657931b9bf2c`) · `gemC201` (`d5cd3c2da646`) | 观测 181/187、分卷 136/154。退回核对未明提交的首拒、片段摘要、同值填充帧和失写后查询。测试构建新增 `evidence_cutoff` 和 `witness_preflight`，用于验证上界固定至刷新之间的交错、同一批实际可用空间和写入量。 |

终端管道写满可能阻塞关停。观测、WAL 和连接退役改走有界的 `diagnostics::alert`，只尝试提交脱敏消息。终端消息可能丢失，不能证明提交或恢复。`stderr01` (`a7c260251487`) 的重开组通过 32/32，常规组通过 519/525，失败集中在 c09、c11、c18、c19。该快照未验管道满且读端未关闭时的进展。

### 覆盖核对与复跑

`gemABrun01` 的 466 个测试入口映射到 460 条清单，567 行配对中有 240 行两端用例通过。b16.1 的独立翻转仍为 `UNKNOWN`。378 对前后快照只能说明观测区间。合法状态边、独立影响以及九条系统路径的业务结果、禁止效果、无关进展与恢复须分别核实。字段按实际变体编号回查。`gemF08` 的 8 个测试均过，426 条字段记录分为实跑 367、约束 51、缺测 8。其它组在构造超范围数值时提前失败的用例未到达生产入口。

[覆盖工具](../../../tools/wp04_coverage.py)改用精确源码路径。旧演练按 `src/lib.rs` 后缀误计依赖，剔除多计的 3,305 行后，两份导出一致。LLVM 无分支记录时标为不可用。只归并提交、源码和用例全集一致的实跑、LLVM 与逐例探针证据。

[根模块](../../../src/lib.rs)已注册原组及新增 18 组。以下为完整候选的复跑方法。使用全新干净检出，父目录为可写的隔离开发目录，确保没有其他故障实验并跑。沿用 [CI](../../../.github/workflows/rust.yml) 分组，另用 `--show-output` 保留成功用例的逐行证据。每组须有实跑，按清单逐名核对四组并集、交集与忽略数。运行目录与日志仅私存。失败时保留原批次，修复后另起批次。

```sh
set -eu
umask 077
export WP04_CANDIDATE="$(git rev-parse HEAD)"
export WP04_RUN="wp04-$(date -u +%Y%m%dT%H%M%SZ)-$$"
work="$(mktemp -d "$PWD/../$WP04_RUN.XXXXXXXX")"
export TMPDIR="$work/tmp" WP04_TEST_ROOT="$work/domains"
export WP04_EVIDENCE_DIR="$work/evidence" CARGO_TARGET_DIR="$work/target"
mkdir "$TMPDIR" "$WP04_TEST_ROOT" "$WP04_EVIDENCE_DIR"
cargo build --locked
cargo test --locked --no-run --message-format=short
cargo test --locked --lib -- --list > "$work/list"
test -s src/tests_pressure.rs
test -s src/tests_lockloss.rs
for file in src/tests.rs src/tests_*.rs; do
  grep -q "^$(basename "$file" .rs)::.*: test$" "$work/list"
done
cargo test --locked -- tests:: _a22_ _a20_ _a14_ _b01_ \
  --skip tests_pressure:: --skip tests_lockloss:: --show-output > "$work/reopen.log" 2>&1
cargo test --locked -- --skip tests:: --skip _a22_ --skip _a20_ --skip _a14_ --skip _b01_ \
  --skip tests_pressure:: --skip tests_lockloss:: --show-output > "$work/other.log" 2>&1
cargo test --locked -- tests_pressure:: --skip tests_lockloss:: \
  --show-output --test-threads=1 > "$work/pressure.log" 2>&1
cargo test --locked -- tests_lockloss:: \
  --show-output --test-threads=1 > "$work/lockloss.log" 2>&1
```

## 2026-12-23 · 初次集成快照

以下是独立测试作者交接前的记录。首错保留，后续实测见上文。

### 生产路径与修订

- **A · 存储和恢复。** [文件层](../../../src/files.rs)采用 `File::try_lock`，启动时核对[活动指针](../../../src/marker.rs)、WAL 和域身份。先在安装事务外发布并核验整件 CAS，再在事务内复查原键、权限和引用。未明提示只用于阻止误写，重开后仍需查原键。[备份](../../../src/backup.rs)按完整快照离线核验，不将副本直接启用为写域。
- **B · 日志和字段。** [日志](../../../src/log.rs)分别授权 Main、Task 和 System，按同域较早事件关联。首轮暴露上游原件缺失仍可读衍生内容、失权检查不足和重算摘要后残缺分页仍可通过的问题。修订后核实依赖原件、现权和页成员结构。[输入和调用](../../../src/log/original.rs)用不同类型绑定已提交来源，保留原件，安装和冷开核对会话、事件与关联。实际发送与核查归 WP05。
- **C · 观测。** [观测入口](../../../src/trace.rs)区分 normal 与隔离 fixture，分别检查记录权限和观察权限。最初把活动卷未封尾当作丢失，压力组 156 例均止于初始对照。修订后区分可核实的活动前缀与失去见证的尾部，无法证实的范围保留 `UNKNOWN`。封卷会改名，旧路径消失仍须按卷身份核实内容。
- **D · 队列和诊断。** 更正与撤回共用[单写队列](../../../src/queue.rs)。[诊断](../../../src/diagnostics.rs)按来源和对象角色跟踪损坏，修复后须获权读到同一对象的非空页才清警。原有串行用例无法证明两笔操作重叠，也未覆盖清警过程。

### 隔离复测与未决项

首轮在 macOS arm64、Rust 1.97.1 上使用不同的开发快照，临时注册测试模块。首个构建错误为 `E0583`，注册 `queue` 时文件尚未落地。后续字段接入期间的 `E0046`、`E0061` 已随接口接齐消除。下表以各份源文件清单的 SHA-256 前缀定位私存记录。分母取各组最外层测试进程报告的实跑例数，各组有重叠，不相加。

| 运行与清单摘要 | 通过 / 实跑 | 证据范围和首错处理 |
|---|---:|---|
| A-return-02 · `5e8c2d33461e` | 30/30 | 已注册组 198 份证据、569 条断言。16 次强杀分别为提交前 6、提交后回执前 6、收到回执后 4。扩展组另有函数被同名变量遮蔽（`E0618`）和误将离线库复制回活动域（`Domain`）的问题。 |
| B-return-01 · `97196d61dc25` | 307/314 | 撤回 38/38，日志 130/133，分页 139/143。a17 因跨线程共享 Store 编译失败（`E0277`），9 例未计入。撤回终态、跨流引用和分页等七项失败交回核对。 |
| C-02 · `49f50e8e45b4` | 384/489 | 授权 180/187，分卷 77/146，压力 127/156。最初分卷测试在调试构建上运行至 150 秒超时，优化构建复跑。卷名冲突、帧长度和恢复顺序等仍需排查，四条证据系统路径均失败。 |
| D-return-01 · `38e900dfddb2` | 160/163 | 仅重跑已注册组和日志组，重现 B 的三条日志失败。新增队列路径尚待独立用例。 |

A、B 使用 `cargo test --locked --lib -- --test-threads=1`，D 加 `--offline`。C 使用 `cargo test --locked --release --lib <filter> -- --test-threads=1 --nocapture`，过滤器依次为 `tests_trace::`、`tests_rotation::`、`tests_pressure::`。D 的 `cargo build --offline --locked --lib --release` 和 `cargo clippy --offline --locked --lib -- -D warnings` 通过。

初次对账发现 1,235 条清单中有 332 条未匹配完整测试名，另有 1,228 条字段变体待核。已匹配项中也发现预期值取自实际结果、fixture 未启用隔离授权等问题。逐项核查须区分实测、静态约束、未启用分块和缺测，另证条件独立翻转及[九组系统路径](../../architecture/acceptance/system-tests.zh-CN.md)。

[CI](../../../.github/workflows/rust.yml)改为先验重开，再跑其余常规项，同盘低水位和失锁最后分别单线程执行。首次 YAML 解析失败后将含冒号的命令改为块标量。隔离演练的注册检查按预期拦下缺失的失锁模块，分开运行时重开 30/30、常规组 0 例。完整候选仍须核对四组无遗漏、无重复、无忽略，并取得同一提交的双平台结果。

## 2026-12-23 · Master 批准实施

Master 批准了送审版 `9b09443` 的两项提案，并明确“断点验收以杀进程来验收就可以了”。方案和用例保留送审原文，本轮按下列决定执行。

- 首演通过最小进程内管理入口撤销和恢复读权。按 N1、N2 在同域 SQLite 持久化授权并随库备份，授权修订单独推进。每个副本通过生产入口建立授权。
- 中断用例由宿主在见证断点后强杀进程，冷开查原键。后续 a22 三个断点各做四种探查。此决定取代 F1、D6 和 N6 对物理断电的要求，#12 第 2 项按进程中断证据验收。实际断电未测，不据此声称断电可恢复。
- WP05 仍须等 A/B 接口、完整进程级 `reopen`、原件和分页通过后才能开工。C 须在 WP05 验收前通过。

Codex 负责调度和验收，分别派子代理准备工程、工具链与最小 CI，及实现 Rust 首演路径。Claude Code 独立编写测试。集成子代理从干净归档构建、测试并核验原始证据。D0–D5 本地验收通过，已通知 Master。

## 首演实测 · 2026-12-23

**16/16 通过，8 次强退均确认信号 9。** 提交前 3 次，提交后回执前 5 次。独立主复核结论为 `PASS_PENDING_CI`。首演送审时远端 CI 待验，#12 仍在进行。

已批方案 `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` 和实测、复核提交 `c18fb935b8d3b0359f924bf5b943c0bf902e2020` 均保留在本地。发布分支 `codex/issue12-wp04-demo` 从上述 `main` 基线建立，提交 `542c5962cb0e827c855f9bcd06c183fe6e74bb7c` 与实测提交的 Git 文件树同为 `c60da7de8a2a4f0aef197de8cef1335bcd193da5`。随后的登记只更新双语记录和索引。

[生产入口](../../../src/lib.rs)由 `Store::create` 建域、`Store::open` 冷开，[应用层](../../../src/application.rs)由 `Store::authenticate` 绑定身份。D0 无故障对照和 D1–D3 中断组使用独立目录，分别调用 `Handle::append`、`receipt`、`recover`。D1、D4 经 `set_read` 核现权和跨重启撤权。D1、D5 经 `read` 验 UTF-8 分页，D1 另经 `attachment` 核附件。[用例](../../../src/tests.rs)通过测试构建专用的[探针](../../../src/probe.rs)同步断点，[宿主](../../../src/tests/support.rs)确认强退后才冷开。

### D1 · 同一域九步，44 项断言通过

| 步骤 | 实测结果 | 事务 / 事件上界 | 回执 / 来源 / 引用 | 授权修订 |
|---|---|---:|---:|---:|
| 1 | 空域写入前基线。以键 `c` 追加，在 `after_commit_before_receipt` 强杀 | 0 / 0 | 0 / 0 / 0 | 1 |
| 2 | 冷开重获单写锁，域三元组不变，WAL、FULL 和外键生效 | 1 / 1 | 1 / 1 / 2 | 1 |
| 3–4 | 重新鉴权，原键查询与同文重放的回执逐字段相同 | 1 / 1 | 1 / 1 / 2 | 1 |
| 5 | 偏移 254 给 3 字节读到“中”，给 2 得 `Capacity(3)`。三页 254 + 256 + 90 字节还原正文，1 MiB 附件逐字节相等 | 1 / 1 | 1 / 1 / 2 | 1 |
| 6–7 | 拒绝 q。撤销 p 读权后，新旧句柄均取不到正文、附件或回执 | 1 / 1 | 1 / 1 / 2 | 2 |
| 8 | 复权后两个句柄均读回原件和原回执 | 1 / 1 | 1 / 1 / 2 | 3 |
| 9 | 新键 `c_u` 追加独立来源，读回全部 64 字节，原回执不变 | 2 / 2 | 2 / 2 / 3 | 3 |

### 证据与复现

本机 macOS arm64、Rust 1.97.1。在实测提交的 `git archive` 干净目录执行前四条命令，均通过。最后一条供单独复现 D1，运行时分配新身份。

```sh
cargo build --locked
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --lib tests::t01_01_replay_a22_append_same_after_commit_before_receipt_c_normal_wp04 -- --exact
```

私有证据索引为实测提交下 `clean01/<test_name>/001/`。按 `evidence.sha256` 核对 104/104 份文件，复查 213 条断言及 12 份回执记录，重算规范意图和样本摘要。正文与附件的 SHA-256 前缀分别为 `4425d41fceb3` 和 `172c15dc2e12`。D2 试同键异文、失权重放与提交前强退。D3 试已提交和已回滚两路，首次查证响应丢失均保持未知，未发生自动补发。D4 撤权跨冷开生效。D5 覆盖 600 处空终页和 601 越界。

保留首错和修后复跑记录。模块落盘前遇 `E0583`，模块就绪后遇 `E0277`，启用 rusqlite 的 `fallible_uint` 后构建通过。首测 `integration01` 为 15/16，D2 的 `fx_revoked` 混入撤权前的合法查证。Claude Code 分窗断言，撤权后仍禁 `visible`，同时修正四条 Clippy 报错。复跑 `integration02` 和干净归档 `clean01` 均通过。原始日志私存，以下为首错摘录。

```text
error[E0583]: file not found for module `files`
error[E0277]: the trait bound `u64: ToSql` is not satisfied
fx_revoked: ["visible", "committed", "replay", "reused", "denied", "denied", "denied", "denied"]: missing [], forbidden ["visible"]
error: this `if` statement can be collapsed
```

### 首演独立复核 · PASS_PENDING_CI

独立只读 Claude Code 会话先提交参考意见。本地 agy 在查阅工程与锁文件、CI、全部 Rust 和 SQL、方案、用例、记录、复核流程、v7 合同与 WP04-A/B 后先保存独立判断，再逐条核实参考意见。结论仅覆盖实测提交的 D0–D5。领域决定经 `UnitOfWork` 安装，句柄不暴露写连接。SQLite 持锁提交，CAS 禁覆盖，交付前复验权限。未发现阻塞首演的产品缺陷。

| 项 | 处置与后续验收 |
|---|---|
| R1 部分采纳 | 在此补齐实跑与复核记录，保留方案、用例的原始冻结状态。 |
| R2 采纳 | 当前探针只报阶段。单键子进程由令牌、测试名、断点和进程号绑定，键由测试提供。A/D 补传实键并保留 `after_receipt` 实收回执。 |
| R3 采纳 | D3 在应用层遮断查询响应。a20 的 `lookup_unavailable` 仍需验真实存储故障。 |
| R4 采纳 | 域级 `pending` 也阻断管理员改权。A/D 评估未明态下如何保留紧急撤权能力。 |
| R5 采纳 | 后续可评估以 `File::try_lock` 取代 `fs2`，复验互斥。 |
| R6 采纳 | 建域提交后、写 `active` 前中断可能留下无法重开的目录。A 的 a01/a03 验临时文件同步、原子发布与缺失诊断。 |

agy 独立发现另有三项。A/D 检查安装时重复查键带来的提交前 `visible` 观测，并主动尝试未明时新写和换键以核拒绝。B 扩展按来源单授权的 `read_grants`，区分临时失权和撤回后的状态披露。

仅 `a14.1`、`a20.1`、`b01.1`、`b01.2`、`b01.4` 跑到两端模板。源码条件独立翻转待核。完整进程级 `reopen`、其余八组系统路径及 A/B/C/D 余项待验。本轮未编译或运行 Linux 专属路径。[CI](../../../.github/workflows/rust.yml) 配置两平台构建与测试，格式和 Clippy 只在本机执行。

## 方案阶段的分工与交付

Codex 领取 #12，负责调度和验收。临时交接已读并按要求清理。方案子代理补齐中断见证和现权检查。Claude Code 独立编写用例，按验收意见将进程演示提前，分列实际断电、三个时点的见证、权限断言及 WP05 前置。首演先交同一副本上从强退到下一笔读回的证据。

## 送审前核验

- 用 `git rev-parse HEAD main origin/main 45470b6 c6eac53 cb6b88d` 核对基线、[清单](../../architecture/acceptance/decisions/WP04.zh-CN.md)、v7 和排期。执行 `git diff --name-only 45470b6 HEAD -- 'docs/architecture/acceptance/decisions/WP04*'` 无差异。用 `git diff 45470b6 HEAD -U0 -- docs/architecture/acceptance/system-tests.*` 确认两种语言仅第 5 行后续阶段说明有变。
- 用 `python3` 读取六张 CSV。A–D 共 119 组、1,235 行，字段 144 处、1,228 行。前九列生成 2,463 个不同名称。482 个配对目标展开 567 行，两端均可定位。双语用例第 6 节分组范围完整，明列的 16 个测试名均匹配。a22 三处各有四项探查。
- 对照 #12 正文和[系统路径](../../architecture/acceptance/system-tests.zh-CN.md)核七项要求、测试交接、reopen 与其余八组。核对双语分工、断点、权限与交付门槛。用 `python3` 检查本轮本地链接、标题层级和代码标识，用 `git diff --cached --check` 检查暂存文档，均通过。

方案送审时未运行 Rust、CI、故障试验或模型。断电设备当时尚未核实。尚无 PR 或合并授权。

## 计划初审 · CHANGES_REQUIRED

本地 agy 复核 `97d6a893704cdfbb9eeb4ec89021140075d38956` 的双语方案、用例、记录和索引，核对 #12、架构合同、清单及 CSV 样本。Git 版本和全表去重沿用送审前核验。首次非交互调用因命令权限不足未出报告，已保留首错。另起独立只读会话重试，先保存初判，再逐项核实此前隔离保存的 Claude Code 参考意见。

agy 初判和综合结论均要求修订。首演止于 D0–D5，FX-07–09 先用开发观测取证，正式日志归 C。完整进程级 `reopen` 另验，来源撤回依赖 B。首演实现原键优先，修订次序留到带修订的撤回操作实证。`before_commit` 须在事务写完、发出 `COMMIT` 前命中，避免漏测回滚。

| 参考意见 | agy 处置与已派修订 |
|---|---|
| F1 部分采纳 | [中文](../../architecture/acceptance/decisions/WP04-A.zh-CN.md)和[英文](../../architecture/acceptance/decisions/WP04-A.en.md)第 172 行分别写“三处断电”和“three crash points”。保留 3 × 4 断电用例，先验提交后回执前。缺设备时拟单列断电未测，A/B 接口、进程级重开补齐、原件和分页通过即可启动 WP05，待 Master 确认。 |
| F2 采纳 | [字段合同](../../architecture/contracts/fields-store.zh-CN.md)第 42–46 行未列改权入口，第 54 行给出 Grant 字段。首演拟用独立授权源的最小进程内管理入口，限获权主体撤权与复权，只推进授权修订，不动业务上界。新旧句柄逐次复验，冷开重新鉴权。待 Master 确认。 |
| F3 采纳 | 初审版用例第 59–61 行的 Σ 比较易混入改权影响。D1 第 7 步以撤权后查询前为准，第 9 步以第 8 步复权后为准。 |
| F4 部分采纳 | 保留产品回执要求，方案第 5 行明确为实测命令回执与证据。 |
| F5 采纳 | 测试作者和只读参考会话同用 Claude Code，分会话隔离。参考意见无放行或否决权，独立主复核仅由本地 agy 负责。 |

## 计划增量复核 · PASS_PENDING_CI

本地 agy 复核 `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` 相对初审的六份双语文档增量及受影响结论，对照索引、复核流程、WP04 清单和合同。Claude Code 先在单独只读会话给出参考。agy 独立留判后再逐项核实，确认前轮阻塞项及 F1–F5 均已解决，不适用项与延后承接方已分列。送审核验覆盖 90 处引用、16 个明列测试名、567 行配对、9 组系统路径、双语对应和空白。英文方案开头的 “command receipts” 省略了中文“实测”的限定，不影响验收。

| 参考意见 | agy 处置与实施边界 |
|---|---|
| N1 采纳 | 与独立初判一致。提案一的授权表按 `domain_id` 隔离，存入同域 SQLite 并纳入在线备份，不进观测日志目录，不改业务上界。普通冷开保留撤权、恢复代与接管身份，`Grant.revision` 不回退。还原副本确认接管前隔离旧实例并核对快照后权限，接管时保留域、递增 `restore_epoch`、分配新 `takeover_id`，废止旧游标和运行许可。 |
| N2 部分采纳 | D0 不覆盖独立副本。D1、D2、D4、b10 各副本的 p 和 g 初始授权均经生产开域或授权入口建立并留证。缺入口即阻塞，禁止 Helper 改表。 |
| N3 部分采纳 | D1 第 5 步已到终页，第 8 步从偏移 0 无游标重读 s。授权修订与游标失配留 b08–b10。 |
| N4 不采纳 | 续页和交付前均需现权。保留新旧句柄每次调用复验，避免沿用缓存授权。 |
| N5 不采纳 | L57、L67、D19–22、D26 随所属模块接入，符合 WP04-B 的分工。 |
| N6 采纳 | D0–D5 交付时单列断电缺口。D6 实际断电证据齐备前，#12 第 2 项保持未勾。 |

复核通过后已通知 Master 审阅。送审时无 PR 或 CI 运行，产品 **NOT_TESTED**。后续决定见本文开头。
