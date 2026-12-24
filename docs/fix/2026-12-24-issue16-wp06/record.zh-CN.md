# WP06 · 执行与复核记录

[English](record.en.md) · [#16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) · [方案](plan.zh-CN.md) · [测试预期](cases.zh-CN.md) · [复核流程](../../../workflows/review.md)

**2026-12-24 · Master 已批准按 `b9b061b` 实施及开展计划内 OpenCode `deepseek-v4.1-flash` 实试。** 本地 agy 的 `PASS_PENDING_CI` 仅覆盖方案与测试规格。S1 正在做受控验证。尚无产品候选复核、PR 或远端 CI 结论。

## 送审与核对

- `ExplodeCode6324/secretary-rust-core`，`codex/issue16-wp06-runtime` → `main@b4ec206f29b5773365b5688a9eb8340e932fa40e`。调度只分派与验收，Codex 子代理拟定功能方案，Claude Code 2.1.336 独立编写和修订用例。每轮另开只读 Claude Code 参考会话，向本地 agy 1.6.3 披露测试作者身份。agy 先独立封存初判，再按同一提交核实参考意见。原始报告私存。
- 对照 #16 正文、[字段决定](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532)与[首消费要求](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7989594603)，核查 [WP06 清单](../../architecture/acceptance/decisions/WP06.zh-CN.md)、WP04/05 接续、调用、存储与备份源码以及 CI 分组。首交 a51 的单工具受控回放及自主实试，随后依次交 d01、d02、d03。16 个实试模板均待执行。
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
- [CI](../../../.github/workflows/rust.yml) 与[测试入口](../../../tests/README.md)同步检查 WP06 子模块、两套回环预演及四个手动入口。用 WP04 模块和名称前缀限定重开组，避免后续工作包沿用相同编号时误分组。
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
- 精确运行 `tests_wp06::live` 的三个离线入口，3/3 通过。回环预演 `wp06-a51-l7-v1` 的 `lane=c` 记录 24 个检查通过、8 项备注，核对实际读页、下一请求带入、闭组和冷开。私证 `summary.json` SHA-256 前缀 `de6ce249a7b5`。模型自主实试仍为 `NOT_TESTED`。

### 首演冻结前复验

- 登记 `roster2` 加入 `tests_static` 中独立的 L6 依赖检查并核对其全名。七个 WP06 模块 77 项加 L6 共 78 项，均在第二组。四组为 36、1,713、157、6，合计 1,912 项，无重漏。集成目标另计 8 项。库内忽略仍为 4 项。清单 SHA-256 前缀 `2a7f26689f95`，回环三项复验通过，摘要前缀 `a02d5a5320e3`。
- `legacy3.log` 定向复验 18/18，含修订后的端口与两项表清单断言。测试侧在独立副本执行 `cargo test --locked --lib -- tests_wp06:: tests_static::`，通过 83 项（75 + 8），手动忽略 2 项。单独运行 V1，通过 1 项。新生成的 v2 输入清单 SHA-256 前缀 `de95ffb22315`，含 29 项和两个已提交 WAL 帧。私证 `final-s1.log`、`generate2.log`、`final-v1-v2.log`。
