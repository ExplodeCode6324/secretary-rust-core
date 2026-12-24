# WP06 · 执行与复核记录

[English](record.en.md) · [#16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) · [方案](plan.zh-CN.md) · [测试预期](cases.zh-CN.md) · [复核流程](../../../workflows/review.md)

**2026-12-24 · Master 已批准按 `b9b061b` 实施及开展计划内 OpenCode `deepseek-v4.1-flash` 实试。** 本地 agy 的 `PASS_PENDING_CI` 仅覆盖方案与测试规格。a51 在 `d61d638` 首演通过。S2 两种配置在 `2721765` 实试通过。S3 在 `f41bf44` 通过调度和隔离验收，答复质量有缺口。S4 集成中。尚无产品候选复核、PR 或远端 CI 结论。

## 送审与核对

- `ExplodeCode6324/secretary-rust-core`，`codex/issue16-wp06-runtime` → `main@b4ec206f29b5773365b5688a9eb8340e932fa40e`。调度只分派与验收，Codex 子代理拟定功能方案，Claude Code 2.1.336 独立编写和修订用例。每轮另开只读 Claude Code 参考会话，向本地 agy 1.6.3 披露测试作者身份。agy 先独立封存初判，再按同一提交核实参考意见。原始报告私存。
- 对照 #16 正文、[字段决定](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532)与[首消费要求](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7989594603)，核查 [WP06 清单](../../architecture/acceptance/decisions/WP06.zh-CN.md)、WP04/05 接续、调用、存储与备份源码以及 CI 分组。首交 a51 的单工具受控回放及自主实试，随后依次交 d01、d02、d03。16 个实试模板中 a51 及 d01 两种配置已通过阶段实试。
- `git diff --numstat cb6b88d b4ec206` 核实首轮参考第 7 条的勘误。WP06 总表双语各增删 3 行，A–D、fields 与配套 CSV 未变。[字段合同](../../architecture/contracts/fields-store.zh-CN.md#host-field-assignment)双语各新增 12 行，第二版已纳入。双语用例各 28 个标题、77 个表格编号，顺序一致。链接、锚点和 `git diff --check` 通过。

## 两轮结论

1. **第一版** `9757e17c043ce7bb89c7d580f99f9960f45878b3`，双语方案、用例及索引。初判和综合均为 `CHANGES_REQUIRED`。核实[实际路径](../../../.github/workflows/rust.yml)后撤回初判的 CI 断链意见。参考 1、2、4 并入 MB1，3 升为 MB3，MB2 来自独立初判。采纳 5、6、8，补 S7 过滤冲突、d01 单次保护登记及两处英译。部分采纳 7，基线更正见上。
2. **第二版** `b9b061b8c00c543c89509209b1fc37869c2024fe`，仅双语方案和用例（+153/−55）。初判和综合均为 `PASS_PENDING_CI`。agy 对照四份增量与受影响合同，确认下表三项阻塞均解除。参考 1–9、11–15 采纳，10 部分采纳。工具组和 Context 改变检查点内容，升级有据，实施时须说明格式依据。

| 阻塞 | 第二版修订与验收条件 |
|---|---|
| MB1 · 首验权限与恢复 | S0 → S1 前置 H1–H6、L4e，`log_read` 只认宿主签发且现权有效的引用。首个写持久后续或异步回执的命令实试前先过 F3/F4，覆盖 `after_followup` 回滚和唯一定位，共用一个 Receipt。S2 补齐 c01/07/11/17/24。 |
| MB2 · 新请求防截断 | ST1–ST5 固定 `adapter_rev=2`、禁思考、输出 2048、单槽一次且不重试。用独立模板校验 `E=max(B,T+K)`，核实受信位置与单请求防截断，保留旧接口限制。 |
| MB3 · 存储兼容性 | S1 的 V1 验旧 v2 域及备份拒绝且零改动。V2 验新 v3 域含非零 ordinal 的备份只读校验往返。整域还原归 #17。 |

## S0 与 S1 执行

Codex 子代理分别接入 Runtime、调用适配与集成。[S1 测试](../../../tests/unit/tests_wp06.rs)由独立测试方编写。Claude Code 2.1.336（`claude-opus-5-5`）交付旧测试适配、V1、L1–5、ST、L7 和部分 L6 初稿。五小时额度耗尽后，按 Master 指定顺序用 gemini-app-cli 和桌面操作接续，由 Gemini App 完成 H1–6、F3/F4、V2、L6、旧断言和控制、准入、实试入口修订。首包只开放 `log_read`。

- [受理和认领](../../../src/main_turn.rs)由 `Queue::main_accept`、`Queue::main_claim` 执行。首个异步受理把输入和首个轮修订同笔持久化，后续定位沿用 `Receipt.followups`。[Runtime::advance](../../../src/runtime.rs) 按角色端口取当前步骤，调用前登记读尝试，结算后才配对并推进。重开时先查原键。
- [存储](../../../src/sqlite/turn.rs)用新域 v3。工具组和 `StepContext` 改变请求检查点，故标记升级至 `3/1/3/3`，调用索引按步骤区分。同步更新 [whole-v3 备份](../../../src/backup.rs)及解码器，保留非零步骤引用。旧域由 `Store::inspect` 识别为不可写，`Store::open` 和 `Backup::open` 返回 `Error::Domain`。
- [适配器](../../../src/call/provider/step.rs)按新修订核能力、工具组和字节上界。独立 P1 预检一次认证 `GET /inference/v1/models` 返回 HTTP 200，目录原件 SHA-256 前缀 `c1e0cee18987`。唯一目标项为 DeepSeek V4.1 Flash 1214，窗口 1,000,000，输出上限 384,000，支持工具、系统更新与关闭推理。获取模板原文首遇 TLS 错误，改核[发布版本](https://huggingface.co/deepseek-ai/DeepSeek-V4.1-Flash-1214/commit/8108c1f477ea07125394e8be834696f6f9b13cfe)。预检生成请求数为零。正式运行须经生产接口重新取证。
- [CI](../../../.github/workflows/rust.yml) 与[测试入口](../../../tests/README.md)在首演版同步检查 WP06 子模块、两套回环预演及四个手动入口。用 WP04 模块和名称前缀限定重开组，避免后续工作包沿用相同编号时误分组。
- 运行环境为 macOS arm64、Rust 与 Cargo 1.97.1。开发中并行写入时首个构建见尚未闭合的模块，完成接线后 `cargo build --locked` 通过。独立构建保留在 `prebuild/build.log`。当前最小角色只处理已指定授权来源的读取请求，缺有效配对读页时返回 `Wait("MissingRead")`。语义采用另核。

### 首轮本地证据

`b9b061b` 只作起点。开发中快照的结果均须在冻结候选复验。

| 入口 | 结果及边界 |
|---|---|
| S0 · [第一组](../../../tests/README.md)及 `cargo test --locked --lib -- tests_pages:: _a13_recover_ _a12_commit_ uncertain_c3`、`cargo test --locked --test pagination` | 基线与早期新版分别 36 + 231 + 1 项通过，零忽略。私证 `s0.log`、`s0-early1.log`。 |
| V1 · [旧版输入](../../../tests/unit/wp06/make_v2.rs)及[拒绝检查](../../../tests/unit/wp06/versions.rs) | 独立基线生成 29 项清单，含两个已提交 WAL 帧，清单 SHA-256 前缀 `49463a5bf79b`。早期默认标签对照、单独指定真实 v2 样本的手动离线检查各通过 1 项。 |
| L4 · [重开](../../../tests/unit/wp06/recovery.rs) | 首轮 16 项均在 `main_claim` 遇 `Denied`，未命中中断点。认领写入从 System 改回 Main，保留原权限。复验 16/16 通过，含两档模式、四个进程中断点、撤权与耗尽。私证 `early-recovery1.log`、`early-recovery2.log`。物理断电 `NOT_TESTED`。 |
| a51 回环预演 | 早期 `tests_wp06::live::` 三项通过，含 SSE 解析、完整回环与实发开关拒绝。真实实试入口忽略 1 项，私证 `early-live1.log`。 |
| 受控与准入 | 首轮 18 项通过、21 项失败，私证 `early-ctrl-st1.log`。辅助脚本直接给答案，未读页就要求输出，21 项均命中 `MissingRead`。修正脚本后，`early-ctrl2.log` 29/29，`early-st-live2.log` 准入 10/10 和离线预演 3/3。 |
| H1–6 · 字段和来源 | `fields1.log` 9/9。将 Model 与 Tool 分别改为默认作者时，正常对照通过，两个副本各在对应归属断言失败。私证 `mut1-h2-model.log`、`mut1-h2-tool.log`。 |
| 既有测试适配 | `early-legacy1.log` 记录通过 304 项、失败 3 项、忽略 1 项。失败涉及 `UnitOfWork` 源码格式匹配和两个 15 表断言，v3 增加 `turn_events` 后共有 16 表。新增截止时序后 L4 共 19 项通过。 |
| ST2、ST4 检错 | 各自正常对照通过。独立副本中估算减一触发 1599 ≠ 1600，硬编码不截断时未拒绝不受控形状，均由预期断言检出。私证 `mut2-st2.log`、`mut2-st4.log`。 |
| F3、F4、V2 | 首编 `E0505` 后释放 Runtime 借用。首轮 1/4 通过，macOS 符号链接路径触发 SQLite 禁跟随，另有无权主体实际返回 `Denied` 而脚本预期 `Conflict`。临时目录改用规范路径后 3/4 通过，修正无权断言后 4/4 通过。私证 `full1.log`、`storage1.log`、`storage2.log`、`storage3.log`。 |

### 首次集成检查

- `roster1` 的 `src`、`tests` 和 CI 文件清单前后 SHA-256 前缀均为 `8c53350178ac`。本机执行 CI 登记步骤和四阶段 `--list`。库内 36、1,712、157、6 项拼接排序后与 1,911 项全量登记相同。另三个集成目标共 8 项。保留基线全部 1,834 个库内名称和 8 个集成名称。WP06 七个模块共 77 项，仅入第二组。全库精确忽略 4 项。以上为名册检查。
- 精确运行 `tests_wp06::live` 的三个离线入口，3/3 通过。回环预演 `wp06-a51-l7-v1` 的 `lane=c` 记录 24 个检查通过、8 项备注，核对实际读页、下一请求带入、闭组和冷开。私证 `summary.json` SHA-256 前缀 `de6ce249a7b5`。该快照模型自主实试为 `NOT_TESTED`。

### 首演冻结前复验

- 登记 `roster2` 加入 `tests_static` 中独立的 L6 依赖检查并核对其全名。七个 WP06 模块 77 项加 L6 共 78 项，均在第二组。四组为 36、1,713、157、6，合计 1,912 项，无重漏。集成目标另计 8 项。库内忽略仍为 4 项。清单 SHA-256 前缀 `2a7f26689f95`，回环三项复验通过，摘要前缀 `a02d5a5320e3`。
- `legacy3.log` 定向复验 18/18，含修订后的端口与两项表清单断言。测试侧在独立副本执行 `cargo test --locked --lib -- tests_wp06:: tests_static::`，通过 83 项（75 + 8），手动忽略 2 项。单独运行 V1，通过 1 项。新生成的 v2 输入清单 SHA-256 前缀 `de95ffb22315`，含 29 项和两个已提交 WAL 帧。私证 `final-s1.log`、`generate2.log`、`final-v1-v2.log`。

### S1 首演 · d61d638

首演冻结提交 `d61d6386a8c96c0b2aa9c429acc5f896c9e9ef05`。该结果只覆盖本次最小交付，最终候选另验。

- **实发前。** 本机重跑上述 S0 三组，268/268。S1 与架构 83 项通过，忽略的 V1 独立指定真实 v2 输入后通过，L7 留给实试。既有表数断言 2/2，回环 3/3，回环证据 24 项通过、8 项备注。私证 `d61d638-01/commands.log` 记录完整命令，`evidence.sha256`（前缀 `2ae3440efe6b`）77/77 核验通过。测试副本的 86 个源码、测试与构建文件与冻结版一致。L4 共 19 项通过，23 次子进程退出为 SIGKILL。4 个隔离变异均触发预期断言，涵盖 H2 两种错署名、ST2 低估和 ST4 截断误放行。
- **自主试用。** 按[手动入口](../../../tests/README.md)仅选 [a51 L7](../../../tests/unit/wp06/live.rs)，运行 `cargo test --locked --offline --lib -- --exact tests_wp06::live::t02_05_tool_group_order_a51_advance_live_read_none_l_normal_wp06 --ignored --test-threads=1`，1/1。Cargo 的离线参数仅限制依赖获取。独立新域 `run01`、`lane=l`、normal、`wp06-a51-l7-v1`，重新取得 OpenCode 目录及版本 1214，返回 `deepseek-v4.1-flash`。首发无随机答案，模型自主调用一次 `log_read`，参数跨两帧。获权原文 91 字节，只配对一次，下一实发体包含该页。两步流式草稿 0、200 字节，正式答复含随机码，Tool、Model 作者分开，冷开一致。
- **计量与边界。** 两个槽各一次尝试，均 Saved，无重试。实发体 1,506 和 1,867 字节，估算 2,261 和 2,558，均在 30,208 内。原生输入 1,143、输出 131，共 1,274 token。两步各 3,279、1,681 ms，总历时 6,502 ms。返回 cost 合计 0.00020004，网关实际接收次数和结算均为 `UNKNOWN`。私证 `run01/live/evidence/summary.json` 前缀 `1b31f048af0a`，25 项通过、9 项备注、1 项非阻塞未知。原请求标识见同目录 `snapshots.json`。只读核 SQLite 和 16 个 CAS 摘要，`run01/SHA256SUMS`（前缀 `883bc78f1f32`）43/43 通过。裁剪重读由 L4e 受控检查证明，未在本次实发触发。

## S2 · 五工具文本入口

从首演提交接续。Codex 子代理负责 M、R 和集成，四个独立 agy 执行会话分别负责 S、W、N、O。Claude Code 额度耗尽后，独立测试方由 Gemini App 分会话编写与修订。

- [M](../../../src/session.rs) 通过原单写者、Log 与调用回执受理、认领和重拟。保留单工具角色。[S](../../../src/context.rs) 在正式准备时保存退出范围，最终按实际编码量守卫。[R](../../../src/action.rs) 按现权及当轮引用绑定 `log_list`、`log_read`、`conscious_query`、`conscious_update`、`master_notify`。
- [W](../../../src/work.rs) 处理保护登记和承诺。整件裁定依赖明确的 Master 输入，首承诺需精确原文或 strict 具体批准。尚无通用自由文本语义分项验收。[N](../../../src/notification.rs) 区分本地发布、各客户端呈现和已读。[O](../../../src/observation.rs) 分开投题、观察与输出权。初次集成见模块未齐及模块名错误，接线后库构建和 `cargo clippy --offline --locked --lib -- -D warnings` 通过。
- 受控首错包含空 Work 视图、Queue 工作线程实际读计数和失权投影。私证 `bind-first.log`、`ap1.log`、`fault1.log`、`bcp3.log`。早期 `trial2.log` 的 d01 与准入组通过 11 项，2 个实试入口忽略。该开发快照早于后续接线变更。其后在同一冻结版核对 c01/07/11/17/24、H1–6、ST1–5、d04 和两种配置回环。该早期快照的 d01 真实试用为 `NOT_TESTED`。
- **d01 远端历史。** [DeepSeek 多轮协议](https://api-docs.deepseek.com/guides/multi_round_chat/)要求 Chat Completions 调用方提供历史。[OpenCode 路由](https://opencode.ai/docs/console/harnesses)会为非原生协议做转换，也识别会话头。每次核生产目录为原生 Chat Completions，[传输](../../../src/call/transport.rs)每许可新建客户端、无 Cookie 或会话头，[实发体检查](../../../tests/unit/wp06/text_fixture.rs)排除远端会话、续接及保存字段。此依据只覆盖当前协议和请求。历史来源不明或任一处泄题时不判通过。另核正式答复引用、采纳、禁令与未决事项，保留首次机器判定。

### S2 集成前核查

- 独立开发副本 `mirror01` 将 M 等六包的早期实现与首演测试合并，按[测试指南](../../../tests/README.md)四组顺序运行。库内各组通过 36、1,708、157、6 项，另 4 项手动忽略、1 项失败。第二组因失败中止后补跑集成目标 8/8，文档测试 0 项。唯一失败 `tests_static::t01_04_tx_cut_d04_build_ports_none_c_normal_wp04` 在非 UTF-8 边界切片，见 `step-5.log` 和 `static-failure.log`。Gemini App 修订扫描器并加入多字节正反例，静态组复验 8/8。最终候选需另跑全套。
- d01 独立回环 `warm` 通过 2/2，normal 和 fixture 的证据分别有 28 和 32 个检查通过，各 15 项备注，均为受控路径。H6 旧引用失权时的投影和 c24 竞争轮拒绝首次承诺后的回执断言，分别留有 `bs7.log` 和 `pp10.log`，后续定向复验见 `pp8.log`、`pp12.log`。`roster01` 四组 36、1,784、157、6 共 1,983 项，保留首演全部登记。[CI](../../../.github/workflows/rust.yml)核对第二组新增的 71 项和全库 6 个手动入口。
- d04 复权后直接认领新请求首遇 `Busy`（`pp11.log`）。按[失权处置](../../architecture/acceptance/decisions/WP06-C.zh-CN.md)和[公平顺序](../../architecture/system/dependencies.zh-CN.md)，复权后先核旧轮 `AccessInterrupted` 已就绪、未自动激活、无输出。显式 `turn_end` 后核 `Cancelled`、零新增调用和无输出，再以新请求恢复。保留公平限制、原键与原登记。单例复验 `pp13.log` 通过 1/1。

### d01 · 首错与复测

按[单项命令](../../../tests/README.md)逐次选取 [d01](../../../tests/unit/wp06/text_trial.rs) 的 normal、fixture。每次重新核 OpenCode 目录、1214 身份及无状态请求，使用新域和独立许可。两版均只核协议及实际载荷。服务内部留存、独立网关接收次数和结算为 `UNKNOWN`。

| 提交与提示 | normal | fixture |
|---|---|---|
| `ebb14d8e56e28ae45fae1c7889c404bbec06d0a3` · `wp06-d01-m1-01-v3` | **FAIL**。T1 把背景错写成两次进展。T3 两次引用旧依据，先遇 `PendingReview` 再按 `NoProgress` 让槽，未进入追问。11 个 Saved，输入 19,734，输出 1,269。 | **UNKNOWN**。两组原文已退出，但无关回答复述新代号，追问首个请求已泄题。最终回答还混淆零项验收条件与未结事项。20 个 Saved，输入 37,939，输出 2,351。 |
| `27217654e0088248dc597c3f700e5317e4f2afec` · `wp06-d01-m1-01-v4` | **PASS**。15 个 Saved，输入 30,216，输出 1,305，51,345 ms。 | **PASS**。15 个 Saved，输入 29,715，输出 1,406，59,528 ms。投题者与观察者独立，缩写引用逐一对应原件。 |

- **修订。** [Work](../../../src/work.rs) 跨来源进展须核原文所指的唯一事项、当时修订与变更内容。依据不明则要求澄清。保留同参无进展守卫。Gemini App 原测试作者补授权正反例和泄题判别，将无关材料、两个间隔问题及其后两次驱逐问答分开，采用同形随机值，不提示读页，不删除保护项。
- **离线。** 两版按 `cargo test --locked --offline --lib -- tests_wp06::text_ tests_static::` 分别通过 77、80 项，各忽略 2 个手动入口。受影响 S1 各过 26 项、忽略 1 项。初版私证 `ebb14d8-01` 956/956。新版 12 组回环中 3 个正例通过，7 个错误与 2 个不可判反例均被辨出。`2721765-01` 1,224/1,224。
- **新域实试。** `wp06-d01-qset-v4` 定义摘要前缀 `9123f7ea807a`。两次冷开均保留一份保护登记和禁令，旧值、新值原文均退出。追问前两份请求均无代号。模型先列举，再自主读回 92、71 字节的两页，下一实发体逐字带入且配对正确。另核正式答复均引用两份原文、采用更正、保留未经确认不得迁移及周五复议未结。原件与语义核验和机器判定一致。
- **私证。** 首轮共 61,293 token，复测共 62,642 token。全部本地尝试已保存，无重投。首轮和复测的 `SHA256SUMS` 前缀依次为 `c742c067fbc9`（284/284）、`a9c27a892130`（292/292）。保留首轮审计脚本将脱敏摘要误当原文的首错，改核授权映射后只确认材料完整性。

## S3 · 超窗让槽与同轮重拟

从 `2721765` 集成 [Main](../../../src/session.rs) 与 [Call](../../../src/sqlite/call.rs) 的同笔交接。显式 `turn_replan_at` 绑定生效修订。提交时复验原槽、来源、额度和设置。没有旧槽时推进轮次修订；失效但未过期、尚未发送的 Prepared 换代时保留原截止与余额。明确结束须有原因，未明尝试阻断结束。恢复过期未发的调度权后仍须显式续办。

Claude Code 额度耗尽期间，Gemini App 独立编写 [d02 与 d05](../../../tests/unit/wp06/text_d02.rs)。隔离副本 `d02-07.log` 记录 12 项通过、2 项手动忽略，覆盖仍超窗、撤权、设置竞争、换代、显式结束、重拟提交前及提交后回执前 SIGKILL 后原键复核。保留首次编译错误、回执作用域和线程时钟修订。后续按[入口](../../../tests/README.md)在准确提交复验。

### d02 · 调度、隔离与答复质量

两版均以 `wp06-d02-m1-02-v1` 分别运行 normal、fixture，题目摘要前缀 `4116ceb9dfd4`，同配置的 A、B 原文逐字节一致。每次使用新域、新许可。全部客户端尝试均有 Saved，无重投。网关独立接收数和结算为 `UNKNOWN`。

| 提交与范围 | normal | fixture |
|---|---|---|
| `5eb6791ed2203e1f6bb533ac0116db4cc4dfe7ef` · 调度 **PASS**，跨轮隔离 **FAIL** | 6 个 Saved，输入 18,898，输出 1,470，38,649 ms | 4 个 Saved，输入 13,003，输出 1,585，35,220 ms |
| `f41bf448e149f32a1734e39e5f5811e247e9c207` · 调度和本题隔离 **PASS**，A 答复指令 **FAIL** | 3 个 Saved，输入 7,183，输出 647，19,545 ms | 3 个 Saved，输入 7,174，输出 300，14,528 ms |

- 首轮两种配置均在 A 停放期间把 A 的一次性答复限制误记为长期保护。B 的动态受信消息各带入该限制三次，A 终结冷开后仍在。修订 [Work](../../../src/work.rs) 按当前答复语境和限制动作区分内容、排版与长期或业务禁令。原作者增加中英文正反例。相同 18 项在首版失败 7 项，初修仍错判英文复数排版，最终 18/18 通过。复测两份 B 请求均无九个 A 专属标记，两轮均未登记该限制，冷开无误保护。
- 复测的两域均在事务 5 保留 A 的认领与容量原因，零 A 尝试。B 在 11 独立正确回答。13 激活大窗未自动恢复，14 显式同轮重拟，原来源与累计额度保留，24 唯一发布 A。A 的两次请求均带完整 5,725 字节原文，后一次还带回实际读取的 B。原生流正常结束，发布与原流一致。normal 覆盖四维，但把推荐和三条依据置前，未按要求以三句和两条依据收尾。fixture 给出四句和三条依据，并遗漏冷启与备份校验这一维。保留两次回答，不重新抽样。
- 离线 `f41bf44-01` 在同版通过 S3 18、S2 80、S1 26 项，分别忽略 2、2、1 个手动入口。首轮、复测共计 34,956、15,304 token。私证 `SHA256SUMS` 前缀 `5f73023571ac`（141/141）和 `147765859be0`（122/122）。复测附加审计初版误用跨候选引用比较，保留首错，在各自域重建引用后核验通过。

## S4 · 本地唯一提醒

- 从 `f41bf44` 接入 [审批撤销与重验](../../../src/session.rs)和[角色等待](../../../src/runtime.rs)。过期普通写曾错误报告 `ReadLimit`。现保留待核绑定并返回 `ApprovalExpired`，不能直接恢复。按原绑定重验只结清相应依赖，纯读耗尽仍为 `ReadLimit`。旧版在新断言精确失败。隔离修订版写保护 9/9、提醒 7/7、两组纯读 12/12。
- d29 原键在撤回通知来源权限后仍能读到原回执。修订[通知](../../../src/notification.rs)与[持久依赖](../../../src/sqlite/turn.rs)，将呈现、已读绑定到授权输入和发布原件，按现权重核。新通知引用绑定首次受理的随机来源，保留业务去重。旧引用不迁移，两旧域同三元组仍可能同名。混合版本恢复为 `NOT_TESTED`。
- Claude Code 额度耗尽期间，独立 Gemini App 会话编写[提醒与重启](../../../tests/unit/wp06/text_d03.rs)及[写保护](../../../tests/unit/wp06/text_write.rs)。保留早期过时修订、借用期、来源授权和受限视图首错。按[测试指南](../../../tests/README.md)核五工具、回滚、原键、两档审批、拒绝、失写和两种配置的强退恢复。手动实试单独登记，进程强退不证明物理断电。此处尚无 S4 实发结论。
- `ee9ebe52adf2fe94078d2edf90ea80e18910e6a0` 离线通过 S4 16、S3 18、S2 80、S1 26 项，分别忽略 2、2、2、1 个手动入口。库名册四组 36、1,825、157、6 项，合计 2,024 项，手动入口共 10 个。相同生产源的隔离副本另过 d29 撤权、复用和跨域检查 5/5，后续测试组尚未并入。两种配置均见本地提交后强退、原键冷开、一次消费及恢复后正式答复。私证 `SHA256SUMS` 前缀 `94b3697b07a3`（1,506/1,506）。
- 实发前复查发现原驱动只凭待批绑定就能批准，未先核实实际写入意图。未用该版实发。原测试作者将核验提前到任何批准操作前，依据已保存的原生流、唯一 `master_notify` 调用、命令与参数、受理原文、来源、权限版本与批准绑定判定，冷开后再对照原提醒。新增真实待批 `conscious_update`、混合工具和证据变更反例。消息关键词仅作初筛，实发语义另核。
