# 大模型测试预算

[English](record.en.md) · [工作流 PR](https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fmodel-test-budget+base%3Amain) · `ExplodeCode6324/secretary-rust-core` · `codex/model-test-budget` → `main`

## 计划与执行

Master 要求已授权测试所需的大模型调用不限预算，实际额度不足时通知。以 `main@2514818c41257ff872f3a94f1d3b49d8cd256cfc` 为基线，分两笔提交。

1. 用 GitHub API 核对 [PR #29](https://github.com/ExplodeCode6324/secretary-rust-core/pull/29) 的合并提交与 [主线 CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51485551740)。Ubuntu 和 macOS 均通过。`0a5cd541` 仅更新[索引](../README.md)中 #14 WP05 的状态。
2. 在[分层测试](../../../workflows/testing.md)集中定义预算规则。[常规开发](../../../workflows/development.md)第 5 步引用该规则，隔离 benchmark 段明确实验限制和额度不足时的处理。同步登记本记录。

## 条文核对

行号按本次变更后的中文 / 英文排列。开发流程第 23 / 58 行保留实发授权要求，以下各项与第 34 / 69 行的隔离 benchmark 要求一致。

| 场景 | 分层测试行号 | 判定及隔离 benchmark 对照 |
| --- | --- | --- |
| 已授权调试或复测 | 24 / 55 | 不设费用、次数或 token 总量预算，不逐次请示或缩减覆盖。运行前核对业务与实验限制。 |
| 供应商额度不足 | 24 / 55 | 通知 Master，分列实跑、可得用量与未测原因。 |
| 在途或已发未明 | 26 / 57 | 按请求 ID 核查原尝试，不凭预算规则重投。修复复测另开隔离运行。 |
| 未授权实发或更换模型 | 26 / 57 | 仍按已批模型矩阵和实发范围执行。默认测试和 CI 不实发。 |
| 单例限制 | 26 / 57 | 保留窗口、输出、重试上限及单发复用条件。 |

## 复核与恢复

Claude Code 触及额度，Gemini App 提供只读参考。本地 agy 先独立判断，再逐条核实参考意见。三版双语方案的 SHA-256 前缀按中文 / 英文列出。

- `57fc7d06` / `27c6eeba` · `CHANGES_REQUIRED`。补齐授权、额度通知和未明尝试的处理，拆分收尾提交，扩至五项核对。
- `59bed2ec` / `1f0319f7` · `CHANGES_REQUIRED`。将基线中 WP05 的行号更正为 43，补充相邻行回退冲突的处理。
- `104e6feb` / `dd13f6b6` · `PASS_PENDING_CI`。核对两份工作流、索引和双语方案，以上修订通过。

已核对中英文、相对链接和各笔文件范围，`git diff --check` 通过。仅改文档，不触发模型实验或数据迁移。候选 SHA、独立复核报告与本轮 CI 见工作流 PR。

获准合并后保留两笔提交，不做 squash。单独用 `git revert` 撤销第二笔可保留 WP05 状态。若单退第一笔遇相邻行冲突，只还原 WP05 原状态单元格，保留新增索引并核对两行。
