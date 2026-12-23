# WP04 · 方案复核与实施记录

[English](record.en.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [方案](plan.zh-CN.md) · [首批用例](cases.zh-CN.md)

ExplodeCode6324/secretary-rust-core，[PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28)，`codex/issue12-wp04-demo` → `main`，基线 `42c46173ceddddb5a496101472add7c4731b9b63`。

<a name="layout-09"></a>

## 2026-12-23 · 集中管理 Rust 测试

**上轮结论。** `cand08`（`0db60396d5186ac5e630389ebb9367b64003bede`）由本地 agy 独立留判后核实 Claude Code 的 10 项参考意见，结论 `PASS_PENDING_CI`。[双平台 CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51253691718) 与本机各通过 1,701/1,701。审阅范围、逐项处置和局限见 [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) 的该提交报告。第 2、7 项建议把满载淘汰和更多空白关联纳入登记集，本轮一并处理。此前 8 项公开接口补测单独计数。

**[Master 的两项决定](#decisions-07)。** 字段归属由可信程序决定，尽量减少模型填写的字段名。风险分层只在 #12 试行。`cand08` 将 1,116 处列为关键路径相关，按合法对照、失败与非法输入核实际结果、禁止效果、无关进展和适用恢复。非关键遥测 11 处均见真、假，涉及诊断归并与显示 7 处、WAL 读者计时 3 处和提醒间隔 1 处。46/46 指 43 个位置上指定的 44 个关键方向与 2 个 WAL 遥测方向。全部关键位置的双值数为 806/1,116。

**三处未实测条件仍属 #12 的 [WP04-C](../../architecture/acceptance/decisions/WP04-C.zh-CN.md)。** 按上轮复核第 3 项保留 `UNKNOWN`。以下是源码判断，影响观测证据的取得与连续性，不参与业务提交或授权。主复核据此接受残余风险。核对时 [#17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17) 和 [#24](https://github.com/ExplodeCode6324/secretary-rust-core/issues/24) 虽有相关联验，均无这三项的接手记录。

- [6741、6742](../../../src/trace/volume.rs#L398) 同在列目录后、打开前恰好封卷改名的窗口。仅当打开报 `NotFound` 且原名以 `.open.trace` 结尾，才重试同启动、同序号的封卷文件，仍需核对链与前缀。取证失败时初读清空结果并标不连续，续读要求重新同步。
- [7720](../../../src/trace.rs#L838) 对应待记丢帧、写者尚未受损且下一项恰为停机或轮换。补记成功才确认，失败则弃卷、记录缺失、标损，跳过正常封卷。此时序的两种结果均未直接触达。

**增量计划与实施。** Master 要求仓库集中存放测试。执行代理把 19 个库内测试模块和 2 个辅助文件移至 `tests/unit/`，在 `src/lib.rs` 保留 `cfg(test)` 和模块全名。另将 Claude Code 编写的三份公开接口测试放入 [tests](../../../tests/README.md) 顶层，由 Cargo 独立发现。Claude Code 负责用例内路径与检查修订。登记与分组见 [CI](../../../.github/workflows/rust.yml)。保留历史记录中的原路径，按当时提交查阅。

**预验收。** `pre01` 的三份集成文件需格式化，严格 Clippy 报分页测试常量断言。格式化后将 `usize::BITS >= 64` 移入编译期检查。私有运行器 `python3 -B "$R/layout09/run.py" pre02` 的格式、编译、全目标严格 Clippy、CI 登记脚本及文档测试均通过。库内 1,701 个全名及分组（36/1,503/157/5）不变，另登记 8 项集成测试（关联 1、分页 1、读取健康 6），共 1,709 项。定向通过 52/52，含重开 36、架构静态检查 7、字段源码自检 1、集成 8，0 忽略。下一步按测试入口在隔离域全跑，分别核对两个平台。新候选准确提交、全量验证与增量复核结论留在 PR #28。以上条件统计仅对应 `cand08`。

<a name="marker-08"></a>

## 2026-12-23 · 第七个候选在调度验收时发现对象故障漏报

**调度拦截，未获独立复核通过。** `cand07`（`cc4876c748e028f8fc0200b7b5723a714e5e6a75` → `main`）的登记测试全部通过。按[本单试行方案](#decisions-07)继续检查未触达的失败路径，发现一条真实损坏记录经局部改写后，管理员可能查不到该对象的故障。

### 实跑与覆盖边界

- 本机干净构建和 [Ubuntu](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51248912856/job/158303205572) / [macOS](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51248912856/job/158303205145) 各通过 1,693/1,693（重开 36、常规 1,495、同盘 157、失锁 5）。保留 1,672 项，新增 21 项。格式与全目标严格 Clippy 在本机通过。86 个不同 PID 收到 SIGKILL，未测物理断电。五条首用预期均实跑，修订清单内未见产品差异。仍有 276 项约束声明、39 项不可用声明，b16.1 隔离实验仍为 UNKNOWN。
- LLVM 与语法探针分别通过 1,693/1,693。生产行 7,836/8,074，语法子集语句入口 3,185/3,313，分支边 2,917/3,992。按同一位置对比，真值方向增 41 至 1,933/2,258，无旧值丢失。双值位置增 34 至 809/1,129。非关键遥测 11/11 两值均见。可能影响提交、授权、读取、恢复或证据可信性的 1,118 处中，798 双值、77 仅真、238 仅假、5 均未见。位置数不能代表失败场景数。1,605 个探针用例缺逐例索引。
- **两次对账首错。** b13.7 与 b13.8 的短名在两个模块重复。按全名保留 `tests_log` 为原合同，`tests_damage` 另计上游损坏时隐藏依赖和关联、修复后复读。未重跑或重复计分。两端实跑的配对从 555 校正为 557/567，目标从 470 校正为 472/482。CI 名单摘要不一致另因 a07 完整刷盘支持随平台变化。两端共有 1,692 项，新增项一致。

### 从缺证到复现

优先核查的 46 个条件方向中，探针观察到 36 个。剩余 10 个涉及分页 6 个、健康标记 4 个。Claude Code 编写外部用例，执行代理在隔离域调用该候选未插桩的生产库。以下补测单列，不回填探针、CI 或登记数。

1. **分页。** 仅重算摘要仍可能先被范围不符挡住。连同覆盖区间、缺口一起重建后，5 个新域各测 20 个非法变体，均返回 `ResyncRequired`，合法对照和重新取页通过。覆盖长度、跨度、投影、重复来源及存储签发的身份格式。
2. **f054 夹具。** 另验 8 种空白关联的单条、混批和重试，均拒绝且无新回执，状态和页面不变。两版业务断言各 5/5 通过。先删除临时目录时 5 次均报告观测降级，仅调整析构顺序让 Store 先关闭后 5 次均正常关闭。未定位具体系统调用。
3. **健康记录，生产缺陷。** `health07-try1` 首轮 5/6，退出 101。`marker_uppercase_same_key_must_not_conceal` 先用真实缺件读取生成 `reader.health`，只把一条未决键改成大写。冷开后 Store 与 Queue 的 `object_health` 均返回 `Ok(None)`，全局仍报 `damaged_objects=1`、`damage_gap=false`。5 次整组和 3 次单测均复现。仅证对象级漏报。未见正常写入器自行生成大写键，也未证业务丢失、越权或显式报告健康。另验 256 项边界、257 项超限、短键、非十六进制及满载后修复再用。

### 修复与回归

执行代理在 `src/diagnostics.rs` 的 `Faults::read` 复用 `src/types.rs` 的 `valid_digest`。旧读取器接受大写，查找时却精确匹配小写键。现在要求内部摘要恰为 64 个小写十六进制字符，避免折叠大小写合并冲突项。宿主标签规则不变。任一坏键使整个标记不可信，保留原件，未追踪对象返回 `Err(Unknown)`，队列标记缺口并隐藏计数。同一文件中其他历史详情也暂不可用，格式校验无法发现换成另一合法摘要的情况。

Claude Code 将回归加入 `tests_diag.rs`，并加强 `tests_pages.rs` 的范围重建与 `tests_field_b.rs` 的空白关联、整批拒绝及真实页检查。`cand08red01` 在父提交 396 份文件中只替换 `src/tests_diag.rs`。精确运行 `t13_05_wal_progress_b34_diagnose_gap_unknown_marker_key_canonical_sub02_wp04`，旧实现于 `upper` 的直查返回 `got.err() = None`，期望 `Some(Unknown)`，退出 101。

**修复后定向验证。** `cand08pre01` 重开 36/36、诊断、字段 B 和分页三模块常规 310/310，整轮因 Clippy 的 `type_complexity` 和 `cloned_ref_to_slice_refs` 退出 101。Claude Code 修正测试后，`cand08red02` 在旧实现仍复现，`cand08pre02` 在新实现重开 36/36、常规 310/310，编译、登记、格式、全目标严格 Clippy 均通过。两次使用相同诊断测试文件（SHA-256 `e7befa3f9cc87e13b99342edb804df3dd7b429da5a8e81c4187a3116e8c9c571`）。新增 1 项健康记录和 7 项分页测试，共登记 1,701 项（36、1,503、157、5）。全量重跑、CI 与独立复核按新提交在 [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) 分列。

私存运行目录依次执行 `python3 -B cand08pre.py cand08red02 --old`、`python3 -B cand08pre.py cand08pre02` 和 `python3 -B cand08pre-verify.py 02`。修复后 346/346 通过，0 忽略，含全部 8 个新增用例和 f054 循环。旧、新快照各核 396 份源码和 3 份脚本，另核新快照的 215 份证据。

<a name="decisions-07"></a>

## 2026-12-23 · Master 的两项决定与本轮验收补充

[#12 决定原文](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12#issuecomment-7979429935)适用于下文第六个候选退修后的工作。保留此前方案、实测和失败结论。**字段归属随架构延续，测试方案只在 #12 试行。**

### A · 程序负责字段归属

按[宿主分配规则](../../architecture/contracts/fields-store.zh-CN.md#host-field-assignment)，程序从已认证连接、持久状态和调用位置确定作者、路由、身份、权限和可推导的值。尽量少让模型输出字段名，只索取必要内容、语义判断或获权选择，由程序核验和填入。例如 `Entry::main` 默认作者为 Master，宿主接收模型正文时必须正确设置作者。正文中伪造的同名字段不能改写归属。

[字段清单](../../architecture/acceptance/decisions/WP04-fields.zh-CN.md)保留 1,228 个变体与原测试名，仅改五条首用预期。合法的宿主文本即使与来源标识同字节，也可作新命令键 f019、关联标识 f054 或授权会话 f090（`valid`）。错主体 f088 和错范围 f092 可签发但不能提升权限（`no_elevation`）。相同文本不建立引用或权限。另验已绑定值被改写、同键异意图、错域、篡改、撤权与授权使用，原拒绝规则继续有效。WP04 没有模型入口，实际请求、工具参数映射与客户端解码分别由 WP05、WP06、WP07 核验。

已向以下 12 单分别登记 A 并逐条读回。各单标题、正文、状态和测试要求均保留。

[WP05 #14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14#issuecomment-7979433521) · [WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532) · [WP07 #17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17#issuecomment-7979435497) · [WP08 #18](https://github.com/ExplodeCode6324/secretary-rust-core/issues/18#issuecomment-7979436517) · [WP09 #19](https://github.com/ExplodeCode6324/secretary-rust-core/issues/19#issuecomment-7979437546) · [WP10 #20](https://github.com/ExplodeCode6324/secretary-rust-core/issues/20#issuecomment-7979438707) · [WP11 #21](https://github.com/ExplodeCode6324/secretary-rust-core/issues/21#issuecomment-7979439737) · [WP12a #22](https://github.com/ExplodeCode6324/secretary-rust-core/issues/22#issuecomment-7979440593) · [WP12b #23](https://github.com/ExplodeCode6324/secretary-rust-core/issues/23#issuecomment-7979441536) · [WP13 #24](https://github.com/ExplodeCode6324/secretary-rust-core/issues/24#issuecomment-7979442748) · [WP14 #25](https://github.com/ExplodeCode6324/secretary-rust-core/issues/25#issuecomment-7979443867) · [WP15 #26](https://github.com/ExplodeCode6324/secretary-rust-core/issues/26#issuecomment-7979444845)。

### 仅 #12 · 按风险核验正确性

- 关键路径按故障后果选择对照。提交与重开核原件、回执、原键重入及禁止重复提交。权限、引用、分页与观测核失败和非法输入的拒绝、不得越权或泄露、业务状态是否按约变化。队列、失锁、同盘故障及诊断核首错、停写、无关进展和恢复。用合法对照确认失败确实由目标条件触发，核适用的后续操作。保留九条系统路径，进程中断用 SIGKILL，物理断电未测。
- 非关键路径可按条件真、假覆盖。语句覆盖率和全部原子的独立翻转不设为放行门槛。分列真、假、短路、未知和已有独立影响证据。未命中项说明约束依据、最近合法对照或缺测原因。关键风险缺证时保留未决并补测，不能凭总体覆盖率或 CI 成功抵扣。
- Master 查看本单实现和证据后另定是否推广。后续单沿用各自原验收条件。

### 第六个候选的主复核与处置

`cand06`（`27341cf2f5df88a0e71e11af823c9c2fa725467b` → `main`）本机和 [Ubuntu](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51207285442/job/158164858820) / [macOS](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51207285442/job/158164858317) 各通过 1,672/1,672，重开 36、常规 1,475、同盘 156、失锁 5。本机 SIGKILL 涉及 86 个不同 PID。两项旧字段合同失败和第 6–7 项验收范围未决，主复核判 **CHANGES_REQUIRED**。上列决定回应两项阻断，新候选须重新验证和复核。

Claude Code 先在只读会话给参考。本地 agy 先独立留判，再逐条核对。两方使用同一份 496 件材料。agy 查增量全文、首演后差异统计、合同、CI 两端、317 条待审字段及条件、状态和系统证据，定向核读授权、存储、队列、恢复与测试。未逐行重审全部历史差异、重跑测试、复算清单或查看包外原始事件和静态检查输出。

1. **标识，部分采纳。** f019、f054 当时的断言验证了程序接受，按旧合同仍判失败。另查 f088、f090、f092 首签和使用。两类类型变体共 172 项，直接执行 37、循环报告 73，余 62 已含 55 项约束声明、5 项不可用和 2 项失败。表示类型与标签归属分开。
2. **读写重叠，部分采纳。** 九例均为先到读在两写已受理、尚未提交时读回 64 字节。FIFO 下后到读不能越过在先写，同域独占锁也排除另开直读。慢写仍可阻塞后到读。
3. **静态检查，采纳。** CI 核构建、登记及四组测试。调度另核本机 `cargo fmt --all -- --check` 与 `cargo clippy --locked --offline --all-targets -- -D warnings`，均退出 0。PR 附脱敏后的完整 Clippy 标准错误输出。
4. **等价性，采纳。** Git 核实相对 `cand05` 改九份测试及两份双语记录。用例名和分组保留，未改生产代码。
5. **条件数，采纳。** 1,129 个原子中 775 个两值均见。局部影响、约束有据、独立影响缺证分别为 43、2、1,084。上轮为 31、1、1,097。1,584 个探针用例缺逐例索引。
6. **索引，采纳。** 四个 `sys_pages_` 用例经手工核对后独立自动重建，关联 542 → 546。未改变实跑数和判定。
7. **独立性，采纳。** 重叠读与静态检查修订也出自 Claude Code，参考会话无放行权。独立主复核由本地 agy 负责。

**补充纠正。** 配对表缺 10 行（a31.1–7、b05.8/.10、b11.8）。A–D 另有 10 行未直接登记（A 7、B 3），15 行可选分块未启用。字段另有 276 项约束和 39 项不可用声明。b16.1 隔离结果仍为 UNKNOWN，a06 存量库原地修复、跨进程继承锁及解锁失败未证，全产品合法迁移总数未知。重启后遇未知命令仍须由宿主按原身份、意图和键查证，读错或拒绝不能作为未提交依据。

### 本轮执行

调度负责分派和验收。子代理分别核对宿主调用与风险、修订双语合同及清单、登记交接、执行集成验证和整理证据。Claude Code 单独编写测试。定向静态核对 20 份生产 Rust 文件及 `schema.sql`，本轮字段裁定无需改变现有存储实现。

**定向预验收。** 两次均在隔离快照上用 `cargo test --locked` 按登记名分组核验，保留首错。

- `cand07pre01`（`9ba9562874aa`）重开 36/36、常规 812/812。八个受影响模块的 813 项均在其中，含新增 20 项。全目标 Clippy 退出 101，首报 `tests_diag.rs:3513` 的 `type_complexity`，另有 `tests_log.rs:4409` 的 `needless_borrows_for_generic_args`。
- Claude Code 修正两项并追加 WAL 读者登记的域隔离对照。`cand07pre02`（`4f9f09082e04`）保留原 1,672 项，新增 21 项。共登记 1,693 项（36、1,495、157、5）。编译、登记、格式及全目标严格 Clippy 通过。定向实跑重开 36、常规 812、单线程精确选择 `tests_pressure::wal_reader_age_domain_isolation_wp04` 一项，合计 849/849，含全部新增项。

私存运行目录内执行 `python3 -B cand07prewal.py cand07pre02 --timeout 1200`，以 `python3 -B cand07pre-verify.py cand07pre02` 复核。0 失败、0 忽略。逐件复验 396 份源码、3 份运行脚本和 381 份证据的哈希。f019、f054 的同字节变体进入 `executed`，f088、f090、f092 对应测试各运行一次。

**试行效果。** 新增的 12 项分页反例重算页与集合摘要后仍被拒绝，冷开可重新取页。3 项损坏与引用检查覆盖上游原件缺失或损坏时的关联隐藏、修复后复取及零号引用不提交。4 项诊断检查覆盖越界、跨启动游标、时钟倒退和坏健康记录。1 项任务列表检查在撤销执行授权后跳过 130 条不可见记录，只返回另两条获权记录。1 项 WAL 检查只验证域间读者登记隔离。既有用例还补验五项首用合同及输入回执三处整数越界，未另算新增用例。

上述结果限于定向运行。全量、同盘及失锁串行验证、条件与系统路径对账、CI 和独立复核按新提交另记于 [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28)。

## 2026-12-23 · 第五个候选的独立复核与整改

`cand05` (`8243e6e1ffe7a7448a66f2a6a6f4fa8597ea482f` → `main`) 本机、[Ubuntu 与 macOS CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51199842840) 各通过 1,672/1,672，重开 36、常规 1,475、同盘 156、失锁 5。CI 核构建、登记与四组测试。本机另核 86 个不同 PID 的信号 9。七个局部状态投影的 39 条合法边中，33 条有同轨迹前后见证，6 条另依赖确定初态或代码约束，全产品分母未知。

Claude Code 先作只读参考。本地 agy 独立保存初判后逐项复查，综合结论 **`CHANGES_REQUIRED`**。范围包括首演后 49 文件变更统计、20 个生产 Rust 文件、表结构、探针、10 个测试文件关键段、合同、执行和 CI 证据。未重跑，未穷查全部差异、测试、覆盖工具主体和原子记录。以下按参考意见原编号记处置及后续整改。

1. **字段，采纳。** A–D 直接匹配 1,210/1,235。字段 1,228 项中直接 302、循环报告执行 609、约束声明 276。原 41 项不可用拆为 39 项不可用声明和 2 项 `PRODUCT_DIFF`，后两项按[冻结合同](../../architecture/acceptance/decisions/WP04-fields.zh-CN.md)均为 `FAIL`。f019 首次写入接受来源或域标识作命令键。f054 以来源标识作关联，追加和改页校验均接受。宿主去掉类型后，内部强类型不能拦截同字节文本。合同未改。由 Master 裁定采用不透明宿主标签，或保留拒绝要求并改公开入参。
2. **本机检查，部分采纳。** 增加 CI 门禁经复核降为可选。`lint05` 格式与库检查通过，全目标严格检查退出 101，测试中有 36 条诊断（编译器 2、Clippy 34）。Claude Code 清理后专项首轮还剩 1 条 `filter_next`，`clean06r` 改用 `rfind` 后，格式检查通过，全目标 Clippy 零警告。
3. **另作登记提交，不采纳。** 按[复核流程](../../../workflows/review.md)，随整改归档本轮。下一候选 `cand06` 的准确提交、全量结果和复核留在 PR。
4. **九条系统路径，部分采纳。** 多例拼合与单轨迹分列。回滚暂停期独占锁阻止开域，已核快照、独立域写读和冷开后读取。分页、压力、重开均有实际记录。原 `race` 只证冷开后读 `u`，竞争期进展记 `UNKNOWN`。Claude Code 补测的 `race06a-pre` 专项重开 31/31、常规 57/57。三种载荷或键组合各测左先、右先和同时竞争三种受理方式，9/9 均先让无关读入队并停在派发前，待两个写请求均受理后放行读，实读 64 字节与 `u` 一致，此时两写仍排队、提交边界为零。未测后到读超越写请求。
5. **锁，部分采纳。** 新守卫 4 个条件各只见一种结果。跨进程继承、PID 不符及解锁失败仍缺实证，历史 `Busy` 竞争者未定位。保留风险，不要求在多线程测试中直接 `fork`。

**未明结果与宿主责任。** agy 将多事件命令跨重启阻断从初判缺陷降为可选加固。`Unknown` 使原连接停写，经队列还会进入失败态。`Queue::drop` 不等待写线程，宿主同进程重开前应显式调用 `queue.stop(timeout)` 并核对返回结果。冷开成功或 `Ready` 不能确定原交易。同域冷开后先以原主体、原键、原意图查对应回执，撤回用 `withdraw_receipt`。拒绝、已撤回或查询失败均不能当作缺失。仅在证缺且无待定外部效果后同键重入。`Handle::recover` 仅支持普通追加，单添通用阻断可能使其他命令无法恢复。10 秒观测屏障对超时和写受损均返回失败。其他风险或改进项包括诊断采用默认限额、备份锁可复用守卫、断点注入仅限测试构建及覆盖脚本未接 CI。

**#12 第 6 项待审。** 557/567 对照行两端运行成功，覆盖 472/482 个目标，尚未证明合同配对独立翻转。b16.1 原始 `b16_1_isolated` 保留 `UNKNOWN`。因 `src/log_sql.rs:486` 在写对象授权前先检查撤回能力，单独翻转另记结构约束。初次条件核验 1,129 个原子中证实局部独立影响 31 个、约束 1 个、缺证 1,097 个。1,584 个探针用例缺独立索引。增量按进程归属、冷开身份与缺表、原键与撤权、停写与失锁、观测预检和诊断逐项核对独立效果或约束。字段另列 317 项待审，含 2 项产品差异，不以邻近合法对照替代独立变体验证。重分类与专项均须重新绑定下一候选，剩余缺口的放行范围待 Master 裁定。

## 2026-12-23 · 第四个候选与补测

`cand04` (`2f46c8c08174146bed92e40f0d4e784ef6aab412`) 在本机 macOS 和 [Ubuntu、macOS CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51191478200) 各通过 1,581/1,581，四组依次为 34、1,386、156、5。本机按用例和进程去重得 86 次 `SIGKILL`，未验物理断电。a06 只缺 `stream_grants`，冷开与覆盖创建均被拒，原地修复未证。b27 断帧后同轨迹可见重同步前的无关读取、恢复后的双事件顺序及新键写读。同盘按 fixture、normal 排列，业务先行的连续 `detail_seq` 为 6–29、6–10，日志先行为 1–77、1–21。各区间只取新启动的已封卷，含 e5，不跨缺口或未确认尾部。失锁见证 5/5。对照两端均执行成功 557/567，`b16_1_isolated` 仍为 `UNKNOWN`，f019、f054 保留 `PRODUCT_DIFF`。

`cand03` 的全依赖 LLVM 插桩即使启用优化级别 2，原 16 项仍报 `flush during fill`，同参数语法探针通过 16/16。`cand04` 用 `--crate-opt2` 保留调试断言、溢出检查和原时限，仅对工作区 crate 的库测试启用 LLVM 插桩。原例定向 16/16，另起全量 `candidate-2f46c8c-01`，LLVM 与语法探针各通过 1,581/1,581。已核 204 份输入及 LLVM 导出的全部 20 个生产文件。LLVM 函数 734/757、行 7,718/8,058、区域 12,609/13,926。强杀子进程可能漏刷，诊断未确定唯一原因。

语法子集命中语句入口 3,104/3,307、分支边 2,774/3,984、原子真值 1,684/2,250，短路和未知不补算为假。1,125 个原子中 577 个两值均见，局部独立影响证实 16 个，约束有据 1 个，1,108 个缺证。1,493 个探针用例缺独立索引。七个局部状态投影共 39 条合法边，17 条有同轨迹前后见证，13 条另依赖前置条件或代码约束，9 条待证。全产品迁移分母未知。

Gemini 随后独立补写分支对照与状态迁移用例。专项 `edgeProof04` 的诊断、日志与队列模块通过 319/319。`edgeProof04b-pre1` 通过 30/30、271/272，新例 `trace_06` 误注入 `Append`，未触及探测。Gemini 改用 `Open` 并校验首探递增与退避期计数不变。`edgeProof04b-pre2` 通过 34/34、275/276，旧 A19 在 `src/tests_store.rs:192` 一次报 `cold open: Busy`。同一二进制在三个新域单线程定向复跑 3/3，原因和修复均未证。

六模块专项 `edgeProof04b` 重开 34/34、常规 794/797。修订后的 `trace_06`、A19 与 4 个诊断状态用例通过。失败均为轮换新例。首条 `fx_26` 报 `base copy mismatch`，另两条 `fx_30` 涉及目录对照和空封卷缺口。前两例跨停机前后比较副本，第三例只复制第 2 卷，缺少前卷。Gemini 已修订这三例。另用 `edgeProof04b` 原二进制按默认并发复跑 `tests_store` 三轮，各 87/87，未再见 A19 首错。

日志与队列专项 `edgeProof04c` 重开 30/31，常规 206 项未跑。旧 A22 的 `fresh_equivalent_after_receipt` 在 `src/tests/support.rs:422` 报 `cut_hit: child exited before cut-hit`。`child-2.stderr` 显示 `src/tests.rs:170:39` 的 `Store::open` 返回 `Busy`，子进程以 101 退出，未到达断点。原二进制另在新域单跑常规组 206/206（日志 164、队列 42），未重跑该轮 A22。轮换修订另在 `edgeProof04d` 定向通过 7/7，有运行日志，独立证据清单为空。

Claude Code 恢复可用后独立在 `src/tests_store.rs` 增补描述符别名回归。负控 `aliasBefore04` 仅给旧实现增加测试入口，用 `try_clone` 保留副本。持有者析构后目录仍锁定，首错阻止了后续 `writer.lock` 断言。本次产品修订仅改 `src/files.rs`，保留非阻塞取锁。Trace 线程退出并回收、SQLite 关闭后，仅由取锁进程依次显式释放 `writer.lock` 与目录锁，文件关闭兜底，`require_owned` 增查进程归属。`aliasAfter04` 定向 1/1，持锁时互斥，析构后副本仍在时两把锁均可重取，冷开、新写读回和两笔回执均核对。随后按原并发三轮各通过重开 34/34、常规 84/84。逐轮核验 A22 收到回执后强杀子进程、冷开回执一致、重放无增且新键推进，A19 日志追加失败后回滚、查缺及重入。另单线程失锁 5/5，均停写，原键四次重入、一次复用。两次历史 `Busy` 的具体竞争者和锁均未定位。未直接验证 `fork`、PID 不符或解锁调用失败。专项不并入候选计数，`cand05` 的实际结果与独立复核留在 PR。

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

[生产入口](../../../src/lib.rs)由 `Store::create` 建域、`Store::open` 冷开，[应用层](../../../src/application.rs)由 `Store::authenticate` 绑定身份。D0 无故障对照和 D1–D3 中断组使用独立目录，分别调用 `Handle::append`、`receipt`、`recover`。D1、D4 经 `set_read` 核现权和跨重启撤权。D1、D5 经 `read` 验 UTF-8 分页，D1 另经 `attachment` 核附件。[用例](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/tests.rs)通过测试构建专用的[探针](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/probe.rs)同步断点，[宿主](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/tests/support.rs)确认强退后才冷开。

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
