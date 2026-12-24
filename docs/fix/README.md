# 工作记录索引 / Work records

## 中文

每轮工作在 `docs/fix/YYYY-MM-DD-issueN-topic/` 或 `docs/fix/YYYY-MM-DD-prN-topic/` 中保存记录；日期采用 Master 所在时区。专题工作可以使用 `YYYY-MM-DD-topic/`。目录中的中英文记录应对应同一范围、状态和结论。

小型任务可使用 `record.zh-CN.md` 与 `record.en.md` 两份文档，合并记录计划、实施、验证和复核。复杂任务按实际需要拆分文件。记录至少包含：

- Issue/PR、仓库、工作分支、目标分支、来源版本及 Master 已确认的范围。
- 计划、关键取舍、实际修改、验证入口与结果、证据和覆盖范围。
- 独立复核结论、尚未完成的复核或验证、最终提交或可定位提交的 PR 链接。

审计、设计和计划类任务记录来源、版本、覆盖、证据关联、链接和双语核对结果；程序测试与真实模型测量按当前 Issue 的实际范围执行。原始日志、原始成绩和证据保留其原文，不为双语展示改写事实。

本索引只汇总状态和入口，详细需求以对应 Issue 或正式设计文档为准。每轮交付同步更新状态，明确文档完成、待复核、待合并等不同进度。

### 归档

成组工作结束且引用可以安全更新时，将原目录移入 `docs/fix/archive/`，保留目录、文件名、原语言和证据正文；同步索引和所有受影响链接。外部引用暂时无法安全迁移时保留原路径，待具备条件再归档。私有原始材料保存在经确认的私有归档位置，公共记录只保留可公开的身份和证据说明。

## English

Store each round under `docs/fix/YYYY-MM-DD-issueN-topic/` or `docs/fix/YYYY-MM-DD-prN-topic/`, using Master's timezone for the date. Topic-based work may use `YYYY-MM-DD-topic/`. Chinese and English records must describe the same scope, status, and conclusions.

Small tasks may use `record.zh-CN.md` and `record.en.md` to combine the plan, implementation, validation, and review. Split files only when useful. Each record includes:

- Issue/PR, repository, working and target branches, source versions, and the scope already confirmed by Master.
- Plan, key decisions, actual changes, validation entry points and results, evidence, and coverage.
- Independent review conclusions, pending review or validation, and the final commit or a PR link identifying it.

Audit, design, and planning tasks record checks of sources, versions, coverage, evidence links, document links, and bilingual consistency. Run program tests and live model measurements according to the current issue's actual scope. Preserve raw logs, scores, and evidence in their original language without rewriting facts for bilingual presentation.

This index summarizes status and entry points. Detailed requirements remain in the relevant issue or formal design document. Update the status at each delivery, distinguishing completed documentation, pending review, and pending merge.

### Archiving

Once a group of work is complete and references can be updated safely, move its original directory into `docs/fix/archive/`. Preserve directory and file names, original languages, and evidence contents, and update the index and all affected links. Keep the original path while external references cannot be migrated safely. Store private source material in the verified private archive; public records retain only publishable identities and evidence descriptions.

## 当前记录 / Current records

| 日期 / Date | 工作 / Work | 中文 / Chinese | English | 状态 / Status |
| --- | --- | --- | --- | --- |
| 2026-12-24 | [#16 WP06](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) | [方案](2026-12-24-issue16-wp06/plan.zh-CN.md) · [测试预期](2026-12-24-issue16-wp06/cases.zh-CN.md) · [执行与复核](2026-12-24-issue16-wp06/record.zh-CN.md) · [检查范围](2026-12-24-issue16-wp06/coverage.zh-CN.md) | [Plan](2026-12-24-issue16-wp06/plan.en.md) · [Test expectations](2026-12-24-issue16-wp06/cases.en.md) · [Execution and review](2026-12-24-issue16-wp06/record.en.md) · [Coverage](2026-12-24-issue16-wp06/coverage.en.md) | [PR #31](https://github.com/ExplodeCode6324/secretary-rust-core/pull/31) · `ef44ed4` 首轮要求修改，Ubuntu CI 失败。D1–D5 整改与复验见记录和 PR。实发保留 a13 末对失败与答复缺口。 / First review requested changes at `ef44ed4`. Ubuntu CI failed. See record and PR for D1–D5 fixes and checks. Last a13 gate failure and answer gaps retained. |
| 2026-12-24 | 大模型测试预算 / Model testing budget | [记录](2026-12-24-model-test-budget/record.zh-CN.md) | [Record](2026-12-24-model-test-budget/record.en.md) | [工作流 PR / Workflow PR](https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fmodel-test-budget+base%3Amain) |
| 2026-12-23 | [#14 WP05](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) | [方案](2026-12-23-issue14-wp05/plan.zh-CN.md) · [测试预期](2026-12-23-issue14-wp05/cases.zh-CN.md) · [路由](2026-12-23-issue14-wp05/route.zh-CN.md) · [接口](2026-12-23-issue14-wp05/interfaces.zh-CN.md) · [覆盖与交接](2026-12-23-issue14-wp05/coverage.zh-CN.md) · [记录](2026-12-23-issue14-wp05/record.zh-CN.md) | [Plan](2026-12-23-issue14-wp05/plan.en.md) · [Test expectations](2026-12-23-issue14-wp05/cases.en.md) · [Route](2026-12-23-issue14-wp05/route.en.md) · [Interfaces](2026-12-23-issue14-wp05/interfaces.en.md) · [Coverage and handoff](2026-12-23-issue14-wp05/coverage.en.md) · [Record](2026-12-23-issue14-wp05/record.en.md) | [PR #29](https://github.com/ExplodeCode6324/secretary-rust-core/pull/29) 已合入 [`2514818c`](https://github.com/ExplodeCode6324/secretary-rust-core/commit/2514818c41257ff872f3a94f1d3b49d8cd256cfc)，[主线 CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51485551740) 双平台通过 / Merged. Main CI passed on Ubuntu and macOS. |
| 2026-12-22 | [#12 WP04](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) | [方案](2026-12-22-issue12-wp04/plan.zh-CN.md) · [首批用例](2026-12-22-issue12-wp04/cases.zh-CN.md) · [分层计划](2026-12-22-issue12-wp04/plan-testing.zh-CN.md) · [断言对照](2026-12-22-issue12-wp04/testing-map.md) · [记录](2026-12-22-issue12-wp04/record.zh-CN.md) | [Plan](2026-12-22-issue12-wp04/plan.en.md) · [First cases](2026-12-22-issue12-wp04/cases.en.md) · [Testing plan](2026-12-22-issue12-wp04/plan-testing.en.md) · [Assertion map](2026-12-22-issue12-wp04/testing-map.md) · [Record](2026-12-22-issue12-wp04/record.en.md) | [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) · [首轮退修，整改版复测、复核及终审见 PR](2026-12-22-issue12-wp04/record.zh-CN.md#tier-10) / [Changes requested. See PR for retesting and reviews](2026-12-22-issue12-wp04/record.en.md#tier-10) |
| 2026-12-18 | [PR #6：目标与工作流修订 / Goals and workflow corrections](https://github.com/ExplodeCode6324/secretary-rust-core/pull/6) | [记录](2026-12-18-pr6-goals-workflows/record.zh-CN.md) | [Record](2026-12-18-pr6-goals-workflows/record.en.md) | 文档完成，草稿待正式独立复核 / Documentation complete; draft awaiting formal independent review |
| 2026-12-20 | [#3 WP01](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3) · [审计](../audit/README.md) / [Audit](../audit/README.en.md) | [记录](2026-12-20-issue3-wp01/record.zh-CN.md) | [Record](2026-12-20-issue3-wp01/record.en.md) | 已收到反馈 / Feedback received |
| 2026-12-21 | [MITNC 与复核流程 / MITNC and review](https://github.com/ExplodeCode6324/secretary-rust-core/pull/9) | [记录](2026-12-21-mitnc-review/record.zh-CN.md) | [Record](2026-12-21-mitnc-review/record.en.md) | 已合并 8addee0 / Merged in 8addee0 |
| 2026-12-21 | [#3 WP01](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3) · [PR #7](https://github.com/ExplodeCode6324/secretary-rust-core/pull/7) | [补充记录](2026-12-21-issue3-guidance/record.zh-CN.md) | [Addendum](2026-12-21-issue3-guidance/record.en.md) | 已修订建议，待 Master 终审 / Revised recommendations awaiting Master’s final review |
| 2026-12-21 | [#4 WP02](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-wp02/record.zh-CN.md) | [Record](2026-12-21-issue4-wp02/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · 初稿已由 v2 接续 / Initial draft superseded by v2 |
| 2026-12-21 | [#4 WP02 v2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-detail/record.zh-CN.md) | [Record](2026-12-21-issue4-detail/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · 已由 v3 接续 / Superseded by v3 |
| 2026-12-21 | [#4 WP02 v3](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-memory/record.zh-CN.md) | [Record](2026-12-21-issue4-memory/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · 已由 v4 接续 / Superseded by v4 |
| 2026-12-21 | [#4 WP02 v4](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-v4/record.zh-CN.md) | [Record](2026-12-21-issue4-v4/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · Master 已确认设计，由 v5 补充 / Design confirmed by Master, extended in v5 |
| 2026-12-21 | [#4 WP02 v5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-fixture/record.zh-CN.md) | [Record](2026-12-21-issue4-fixture/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · v6 接续主复核修订 / Primary review revisions continue in v6 |
| 2026-12-21 | [#4 WP02 v6](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-v6/record.zh-CN.md) | [Record](2026-12-21-issue4-v6/record.en.md) | [PR #8](https://github.com/ExplodeCode6324/secretary-rust-core/pull/8) · 最终提交与独立复核见 PR / See PR for exact revision and independent review |
| 2026-12-21 | [#4 WP02 v7](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [架构](../architecture/README.md) / [Architecture](../architecture/README.en.md) | [记录](2026-12-21-issue4-supplement/record.zh-CN.md) | [Record](2026-12-21-issue4-supplement/record.en.md) | [WP03 前补充](2026-12-21-issue4-supplement/plan.zh-CN.md) / [Pre-WP03 supplement](2026-12-21-issue4-supplement/plan.en.md) · 已合并 c6eac53 / Merged in c6eac53 |
| 2026-12-22 | [#5 WP06–15 全队列 / Full schedule](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15) | [记录](2026-12-22-issue5-queue/record.zh-CN.md) · [发布稿](2026-12-22-issue5-queue/publication.zh-CN.md) | [Record](2026-12-22-issue5-queue/record.en.md) · [Publication](2026-12-22-issue5-queue/publication.en.md) | [复核 / Review](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15#issuecomment-7956423222) · 已合入 cb6b88d，11 张实施单已发布，产品未测 / Merged in cb6b88d, 11 implementation issues published, product untested · [#2 清单 / Issue list](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) |
| 2026-12-22 | [#5 WP06 排期](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15) | [记录](2026-12-22-issue5-wp06/record.zh-CN.md) | [Record](2026-12-22-issue5-wp06/record.en.md) | 8b9eac2 复核后修订，随全队列合入 / Revised after review of 8b9eac2 and merged with the full schedule · [WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) |
| 2026-12-22 | [#5 WP05 排期](https://github.com/ExplodeCode6324/secretary-rust-core/pull/13) | [记录](2026-12-22-issue5-wp05/record.zh-CN.md) | [Record](2026-12-22-issue5-wp05/record.en.md) | 已合并，WP05 #14 已发布，产品未测 / Merged, WP05 #14 published, product untested |
| 2026-12-22 | [#5 WP04 批次](https://github.com/ExplodeCode6324/secretary-rust-core/pull/11) | [记录](2026-12-22-issue5-wp04/record.zh-CN.md) | [Record](2026-12-22-issue5-wp04/record.en.md) | 已合并，WP04 #12、B01 和 B02 已发布，产品未测 / Merged, WP04 #12, B01 and B02 published, product untested |
| 2026-12-21 | [#5 WP03](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) | [方案](2026-12-21-issue5-wp03/plan.zh-CN.md) | [Plan](2026-12-21-issue5-wp03/plan.en.md) | 方案 80682c4 已获 Master 确认，排期验收与建单完成 / Master approved plan 80682c4. Schedule accepted and issues published · [#5 验收证据 / Acceptance evidence](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [记录](2026-12-21-issue5-wp03/record.zh-CN.md) · [Record](2026-12-21-issue5-wp03/record.en.md) |
