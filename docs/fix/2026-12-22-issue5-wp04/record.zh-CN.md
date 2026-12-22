# WP03 · WP04 批次记录

[English](record.en.md) · [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [草稿 PR #11][pr] · [获批计划](../2026-12-21-issue5-wp03/plan.zh-CN.md) · [验收](../../architecture/acceptance/decisions/WP04.zh-CN.md) · [发布稿](publication.zh-CN.md)

香港时间 2026-12-22。ExplodeCode6324/secretary-rust-core，codex/issue5-wp04-acceptance → main。Master 确认 80682c4 方案并要求已定设计优先独立分派测试编写。按批先做 04，后续 WP 仍为候选。以 c6eac53f4cb907c0a6ec4181c0322274a1a25fae 为基线。01e511c167e9cc6b0fd42e9e4cee335bb5416566 保留含计划复核记录的 03f5f03 文件树 6c07fa6，发布提交用隐私邮箱。原计划内本地提交号保留作为历史标识。

## 执行与验证

- 调度者核 main 和 #5、整合排期和追溯、清点字段、补应用和队列、对照 #2 起草发布稿。三个独立测试执行者并行设计 A 存储、B 原件与诊断、C 运行观测。复核另行委派。只改架构验收文档、导航与本轮记录，未改工作流、代码或数据。
- 本地 Python 逐行比对 git show 的 v7 双语原文、已审排期与当前套表。131 T、115 A、34 FX、4 XG 共 284 族，568 处原行与当前 ID 对应，阶段递进。人工核前置与并行交付，表中依赖均指向已提供能力。核 26 条旧规则、D01–18、N01–24、WP01 证据编号、相对链接、双语表行及编号。首轮校核时发布稿指向尚未写入的本记录，中文首演简写 T01-05。补记录和完整编号后重查。
- 以 row 联接双语判断与 CSV，核 46 族、九列测试名、状态与词根。119 组共 1,235 行，另核 124 个记录字段与 20 个输入位置共 1,228 行，2,463 个名称无重复。a22 与 b17 各 3 × 4，c05 有 50 行。核 git diff --check 及变更清单。尚无 Rust 工程或本轮必需 CI。未执行产品、模型或断电试验。全部 NOT_TESTED，条件可达性与实现分母须由编码单核实。
- 首轮候选 `42a02ee3882825d27aa9eedd65328120d1061754`。Claude Code 先提供五项参考，本地 agy 独立审查合同、导航、排期、双语清单和发布稿，抽查大表，留存独立判断再汇总为 CHANGES_REQUIRED。按两项阻断改正 f063–064 撤回入口，去掉 B 的历史样例反链并修正 b04。补旧规则 06 W。采纳 v7 定位、首演编号和进程内连接范围。分工意见部分采纳，字段和 D 初稿由调度者编制，随后分别由存储、Log 测试执行者独立推导并补齐 16 个入口修正、互斥条件与两个修订对照。独立分派规则用于后续实施单，跨专题工作流调整留待另议。重查命名、入口、v7 引用和数量。
- 复核范围为本批候选及相对已审计划的变化。按[流程](../../../workflows/review.md)同版先 Claude Code 参考，再由独立本地 agy 留存判断并逐条综合。送审时待结论，最后准确 SHA、审阅范围、处置和 CI 以 [PR #11][pr] 报告为准。Master 终审、合并和发布待定。未建子单，未迁移 #2、#5 或 benchmark，保留 #5 开放。恢复按发布稿回读和保留并发变更。

[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/11

## Master 复阅后的调整

前次 [agy 报告](https://github.com/ExplodeCode6324/secretary-rust-core/pull/11#issuecomment-7924713406)仅适用于 c36ffd336d9ae7bca8fd12f613077eecf9733157。Master 要求微观覆盖条件、宏观验证系统，新设施完成前不做记忆量化，benchmark 用独立新仓、独立单与黑盒执行器。按这次决定修订计划中的跨仓和量化步骤，不执行历史计划中的旧仓修订。其余 WP04 分批交付边界不变。以下为新候选的增量范围。

- 两名测试执行者分别设计[条件对](../../architecture/acceptance/decisions/WP04-conditions.zh-CN.md)和[系统路径](../../architecture/acceptance/system-tests.zh-CN.md)。条件组改正 a12、a13、b16 合计 11 个测试名的入口，修订和重放核 commit，重新提供来源走 append。复用 2,463 条输入模板。482 个局部目标按模式、断点等展开 567 条配对关系，不能换算成源码条件覆盖率。系统共 21 条路径，WP04 先验 reopen，再验八组组合，余下 12 条按阶段补齐。
- 独立私有仓库 secretary-rust-benchmark 初始草稿分支 codex/black-box-plan，提交 e739d0f6b615691a8cdab37fa6bbcc1b504ab59f，含项目说明和 B01、B02 双语草案，未建正式单、未实现设施。旧仓和旧单未改。Core 更新 AGENTS、常规开发、[黑盒联验](../../architecture/acceptance/black-box.zh-CN.md)、fixture、测量、排期和发布稿。此前字段页的链接、f064 生成边界和 f108–109 英文定位一并补齐。
- git fetch origin main 和 GitHub 回读核实 v7 及 #2、#5 正文未变。用 Python 重查两端名称、配对去重与归属、系统路径和 50 个关联族、双语表与链接。初查时英文条件页尚在生成，完成后复验。核 git diff --check、新仓 git ls-remote 及提交。未运行 Rust、黑盒、模型或量化试验。未改变业务数据。两仓草稿可分别修订。增量按同一材料先 Claude Code 参考，再由 agy 独立留档和逐条综合，准确版本与结论见 [PR #11][pr]。终审、合并和正式建单尚待授权。

### 验收对照的澄清

上轮 9ec92ed08b8f4e5ec41156c510f1fa0f24daa293 经 Claude Code 参考和 agy 独立综合通过。按非阻断意见，a15 和字段示例明确仅在来源仍可用时完成第一次撤回，a12 标明后验，a13 固定各对后缀和相应权限，避免早拒遮蔽意图比较。父单 WP12 对照追加量化前置。资源表有独立的本地修改，保留原状。现行入口以常规开发和黑盒联验为准。Git 推送一度停滞，终止本次卡住的传输后重试，遇超时和 TLS 错误。用 GitHub API 核验文件树与提交完全相同后快进本 PR 分支，回读确认。后续增量另审，最终结论见 [PR #11][pr]。
