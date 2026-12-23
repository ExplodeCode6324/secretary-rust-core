# WP04 方案 · 提交后进程退出，如何找回原件和回执

[English](plan.en.md) · [#12][issue] · [首批用例](cases.zh-CN.md) · [实施清单][list] · [系统路径][paths] · [本轮决定与验收补充](record.zh-CN.md#decisions-07)

**请 Master 审阅首演、分工和下列两项提案。** [首批用例](cases.zh-CN.md) D0–D5 跑完立即交付，按准确 SHA、实测命令回执与证据单独复核。当前只交方案，产品全部 **NOT_TESTED**。

## 最早可验收的结果

1. 从空隔离开发目录打开真实文件域。取得单写锁，核 SQLite WAL、外键和 FULL 同步，接通 CAS。获权主体 p 通过进程内生产句柄以键 c 调用 `append`，写一个带来源 s 的事件、600 字节正文和 1 MiB 附件。测试方先独立保存字节、摘要、规范意图及域三元组。
2. **a22 → a20 → a14 → b01**。无故障对照后，在独立副本提交成功、回执送达前强退。冷开重获锁，核域三元组不变，弃旧句柄、重新鉴权。查 c、同文重放，核同一回执及唯一事务、事件和引用。异文冲突另测。
3. `log.read` 从 254 起给 3 字节得“中”，给 2 得 `Capacity(3)` 且位置不动。每页上限 256，首页止于 254。按返回位置拼回全文，核长度、摘要、事件和附件。无权 q 及临时失权的 p 查回执均不得取得受限内容，读 s 返回 `Denied`。复权后 p 实读原件和旧回执。另键写入独立来源 u 并实读，再查 c 无重复。

**提案一 · 授权入口。** [字段合同][fields]第 54 行有 Grant 字段，入口表未列改权。拟复用该形状增加最小进程内生产管理入口，不公开 API。域所有者授权的独立管理主体撤销、恢复 p 对 s 的读权，保持原文可用。独立授权源递增 Grant 修订，观测日志无授权效力，Store 的 `tx_head`、`event_head` 不变。同一进程内原有和新开句柄每次调用均向授权源复验现行修订。Σ 以撤权后查询前为基线核业务不变，以复权后为基线核 u 仅增一笔事务和一个事件。

**断点与见证。** 测试构建在事务内写完、真实 `COMMIT` 发出前（`before_commit`），或提交成功返回、交付前暂停。第三处由调用方实收回执后暂停。每次仅启用一处，经测试专用通道向独立宿主报告键、尝试号和阶段，末处附实收回执。留证后才切断，确认退出再冷开。超时不推定到达，提交看冷开原键。未明隔离连接，证实未提交且无未决效果才同键继续。发布构建无断点。

**首演证据。** a20、a14、b01 的 FX-07–09 由开发与测试侧见证原求值、提交和恢复。脱敏仅核已有错误与 stderr。normal 和 fixture 分卷日志留 C 验收，首演记 NOT_TESTED。

**提案二 · 断电与 WP05 开工。** [WP04-A 中文](../../architecture/acceptance/decisions/WP04-A.zh-CN.md)第 172 行写“三处断电”，[英文](../../architecture/acceptance/decisions/WP04-A.en.md)写“three crash points”。D6 单独保留 3×4 实际断电，先证 `after_commit_before_receipt`，再补余项。限指定可丢弃设备，留刷新能力、设备外见证和冷启证据。禁止共享主机断电。无设备时断电留 NOT_TESTED，拟在 A/B 接口、进程级 [reopen][paths] 补齐、原件与分页通过后允许 WP05 开工。须 Master 确认，不自动变更合同或豁免断电验收。

## 实施包与依赖

[排期与分工][roles]由 Codex 调度、验收并核对冻结预期。实现负责人为 Codex 实现子代理，每包独立会话，交真实入口和最少断点。Claude Code 单独负责测试，按同版合同先冻结预期、反例和恢复判据，接口就绪后写可运行用例、实跑并按源码补缺。首批预期随本方案送审。后续各包也先冻结再与实现并行。若有分工缺口在 #12 登记。共享 Helper 仅备合法记录、命令、时钟、断点和受控协议帧，禁止直改业务表、代做迁移或另造执行器。

| 包 | 前置与交付 | 验收 |
|---|---|---|
| 首演 D0–D5 | Master 确认后，新建 Cargo 工程、`Cargo.lock`、`rust-toolchain.toml`、最小 CI，接通 a01、a10 所需部分、Grant 撤销与恢复及上述最短路径 | 从干净检出按固定工具链执行 `cargo build --locked` 和 `cargo test --locked`，CI 同验。先交进程结果，无需等撤回、C 或 D6 |
| 进程级 reopen 补齐 | 首演后与 A/D、B 汇合。a22 三断点各验同文、异文、换键等价、失权，共 12 行。换键仅限隔离新请求 | 补齐 a20、a14、b01，a14 的 `source_withdrawn` 依赖 B 的 `log.withdraw`。Store 首演即先查原键再核新请求修订，追加无法证明修订顺序。由 A/D 与 B 用撤回验 a12 `current_rev_match`、b17 及 d03 可达路径。连续更新 `newer_current_rev` 无合法入口则按 T01-01 后验 |
| [A][a] 与 [D][list] | 在首演基础上补齐开域、格式与指针、命令恢复、对象与引用、离线回收、一致备份、单写队列、控制与停机 | `rollback`、`backup`、`stop` 核提交失败、上份完整备份及交锁前停写。队列保留前台和未决回执位置，满时 Busy 且不迟交。d04 单列依赖、可见性和调用负例的静态证据 |
| [B][b] | 首演读写接口稳定后与 A/D 并行。按 MainLog、TaskLog、System 分流并关联，无搜索索引按 ID、序号、时间、来源直读。交 `log.list`、`log.read`、`log.withdraw`、快照、同步及[只读诊断][diag] | 与 A/D 汇合验 `race`、`pages`、`damage`、`pressure`。核撤回竞争、固定上界及版本、失版重同步、完整事务水位、缺页与损坏错误、慢读下 WAL 实际进展。独立控制口有界返回健康、首错、关联与恢复，查询不改业务、不刷新活动 |
| [C][c] | 观测接口确定即在独立域并行。接通 A 的命令与 B 的获权分页后联验 [normal 与隔离 fixture][fx] | 分验投题、管理、观察和输出读取授权、脱敏、分卷、失写、缺口及恢复。观测失写独立告警，保留旧卷，业务可继续。日志不得重建业务状态或授权 |
| 最后联验 | 串行做同盘低水位 `evidence` 和实际失锁，避免资源与所有权故障互相污染。共享端口修改由提供方先落定，依赖包同版复验 | 在 F−W=L 拦观测写，叠加权威失写，两种恢复顺序分跑。达到恢复水位且预检通过才探测新卷。权威失写或失锁立即停写停派发，重获独占、核原键与未决后才继续 |

**[写入边界][ports]。** 只实现[首批字段][fields]需要的类型和合法引用，稳定绑定输入、会话、调用、Task、Execution、来源、事件和关联身份。应用层组合领域决定，领域仅依赖共享类型和只读快照，私有变更由 UnitOfWork 安装。进程入口注入基础设施。按[持久化合同][store]先用整包 CAS 保留调用原件与关联，a31–32 分块项标明适用性。事务外准备、验摘要、同步并禁止覆盖发布。持保护至结论明确。在短 `BEGIN IMMEDIATE` 内复验权属与主体，查原键，新请求再核版本、权限、引用及唯一性。事件、引用边、变更和回执同笔提交。短读释放后读 CAS，交付前复验现权与来源。

## 每包如何验收

- **逐条件。** [清单][list]的 119 组共 1,235 行，另有 [1,228 条字段变体][mut]。[482 个局部配对目标][pairs]复用输入。配对表 567 行按模式与断点等展开，逐行核两端。追加和撤回分别验三断点、四探查，清单要求断电的各项均单独取证。按前九列生成测试名，a13 保留模板、子编号和实际名。候选冻结后从每条语句、分支、状态边、原子条件位置到参数和测试双向对账。各报分母，N 个条件报 2N 个真值目标、两侧均见数及独立翻转、约束有据、缺测三类。逐项接 FX-07–09，只记原求值、短路、未知、首拒与多错，区分试算、回滚、提交、复用及恢复链。不可达附代码、类型或状态依据和最近合法对。未接入写明责任单与补测入口。
- **系统路径。** 先验 reopen，其余八组按上表汇合。每变体重建合法前态，固定配置、权限、时钟、限额与观察截止，用真实提交或送达见证定序。分报整体结果、禁止效果、无关进展和恢复，业务与观测分别记 PASS、FAIL、UNKNOWN、NOT_TESTED。缺必要证据不能通过，两层不能互抵。局部损坏保留隔离副本、停受损写者，验 u 可读。域级故障验独立健康域真实写读。按原身份从一致备份修复、冷开核原键与原件，再在受测域写读新命令。备份只做离线核验，不启用副本。
- **交付。** 记录准确候选、构建与配置、实跑命令（含故障和重开）、CI、尝试号、首错及脱敏证据索引。原件、私有题库及前后像按原文私存，证据按 `<candidate>/<run>/<test_name>/<attempt>/` 定位。冲突回查合同，语义变化交 Master。修复换候选，保留首错并重测受影响路径。按[复核流程][review]，计划、首演、候选和增量均先由另起只读 Claude Code 会话提供参考，本地 agy 独立留判后逐项汇总。调度、实现与测试不兼独立复核。交 Master 终审，合并另核授权。

**[后验][routes]。** A/B 接口、重开、原件、分页通过后 WP05 可接入真实调用与核查，C 须在 WP05 验收前通过。T01-01 连续更新若未接入由 WP06、WP07 复查，再交首个实际消费者。完整客户端与还原归 WP07，T01-11 归首次真实升级。本单不碰旧域或生产实例，不引入模型、客户端、任务调度、benchmark 或记忆量化。

**来源。** ExplodeCode6324/secretary-rust-core · `codex/issue12-wp04` → `main`，基线 `42c46173ceddddb5a496101472add7c4731b9b63`。父单 [#2][parent]，前置 [#5][prior] 已关闭，#12 已领取。按 v7 `c6eac53`、清单 `45470b6` 与排期 `cb6b88d` 定位。基线 WP04 清单与指定版一致，无现成 Rust 工程和 CI。计划阶段核来源、覆盖、链接及双语对应，表中命令待工程建立后执行。

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/12
[parent]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2
[prior]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[list]: ../../architecture/acceptance/decisions/WP04.zh-CN.md
[paths]: ../../architecture/acceptance/system-tests.zh-CN.md
[roles]: ../../architecture/acceptance/index.zh-CN.md
[a]: ../../architecture/acceptance/decisions/WP04-A.zh-CN.md
[b]: ../../architecture/acceptance/decisions/WP04-B.zh-CN.md
[c]: ../../architecture/acceptance/decisions/WP04-C.zh-CN.md
[diag]: ../../architecture/contracts/diagnostics.zh-CN.md
[fx]: ../../architecture/contracts/fixture.zh-CN.md
[ports]: ../../architecture/system/dependencies.zh-CN.md
[fields]: ../../architecture/contracts/fields-store.zh-CN.md
[store]: ../../architecture/system/persistence.zh-CN.md
[mut]: ../../architecture/acceptance/decisions/WP04-fields.zh-CN.md
[pairs]: ../../architecture/acceptance/decisions/WP04-conditions.zh-CN.md
[review]: ../../../workflows/review.md
[routes]: ../../architecture/acceptance/routes.md
