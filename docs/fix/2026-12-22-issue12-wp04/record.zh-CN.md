# WP04 · 方案复核与实施记录

[English](record.en.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [方案](plan.zh-CN.md) · [首批用例](cases.zh-CN.md)

ExplodeCode6324/secretary-rust-core，`codex/issue12-wp04` → `main`，基线 `42c46173ceddddb5a496101472add7c4731b9b63`。

## 2026-12-23 · Master 批准实施

Master 批准了送审版 `9b09443` 的两项提案，并明确“断点验收以杀进程来验收就可以了”。方案和用例保留送审原文，本轮按下列决定执行。

- 首演通过最小进程内管理入口撤销和恢复读权。按 N1、N2 在同域 SQLite 持久化授权并随库备份，授权修订单独推进。每个副本通过生产入口建立授权。
- 中断用例由宿主在见证断点后强杀进程，冷开查原键。后续 a22 三个断点各做四种探查。此决定取代 F1、D6 和 N6 对物理断电的要求，#12 第 2 项按进程中断证据验收。实际断电未测，不据此声称断电可恢复。
- WP05 仍须等 A/B 接口、完整进程级 `reopen`、原件和分页通过后才能开工。C 须在 WP05 验收前通过。

Codex 负责调度和验收，分别派子代理准备工程、工具链与最小 CI，及实现 Rust 首演路径。Claude Code 独立编写测试。集成子代理从干净归档构建、测试并核验原始证据。D0–D5 本地验收通过，已通知 Master。

## 首演实测 · 2026-12-23

**16/16 通过，8 次强退均确认信号 9。** 提交前 3 次，提交后回执前 5 次。独立主复核结论为 `PASS_PENDING_CI`。远端 CI 待验，#12 仍在进行。

已批方案 `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` 和实测、复核提交 `c18fb935b8d3b0359f924bf5b943c0bf902e2020` 均保留在本地。发布分支 `codex/issue12-wp04-demo` 从上述 `main` 基线建立，提交 `542c5962cb0e827c855f9bcd06c183fe6e74bb7c` 与实测提交的 Git 文件树同为 `c60da7de8a2a4f0aef197de8cef1335bcd193da5`。随后的登记只更新双语记录和索引。

[生产入口](../../../src/application.rs)由 `Store::create` 建域、`Store::open` 冷开、`Store::authenticate` 绑定身份。D0 无故障对照和 D1–D3 中断组使用独立目录，分别调用 `Handle::append`、`receipt`、`recover`。D1、D4 经 `set_read` 核现权和跨重启撤权。D1、D5 经 `read` 验 UTF-8 分页，D1 另经 `attachment` 核附件。[用例](../../../src/tests.rs)通过测试构建专用的[探针](../../../src/probe.rs)同步断点，[宿主](../../../src/tests/support.rs)确认强退后才冷开。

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

## 分工与交付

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
