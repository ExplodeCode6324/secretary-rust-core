# Secretary 工程约定 / Engineering conventions

## 中文

开工先确认 issue 或 PR、所在仓库、分支、目标分支。

### 职责划分

agent 按职责分为调度、执行、复核。调度 agent 由 Master 指定。按[复核流程](workflows/review.md)，Claude Code 提供参考，主复核由本地 agy 负责。

| 工作内容或资源目录 | 阅读入口 | 交付点 |
| --- | --- | --- |
| 编写、精简与验收测试 | [分层测试](workflows/testing.md) | 行为、风险、证明方式与结果 |
| 从 issue 或 Master 指定要求出发的常规改动 | [常规开发](workflows/development.md) | 按计划给出产物、验证证据和候选提交 |
| 唯一持久实例的敏捷迭代 | [敏捷迭代](workflows/agile.md) | 专题编号、agile PR、同域验收及恢复运行 |
| 计划复核、候选验收或合并 | [复核与验收](workflows/review.md) | 记录审查范围、准确提交、适用 CI 和 Master 决定 |
| agent 注册表 | [选择可用 agent](workflows/agent-registry.md) | 选择可用 agent 进行调度 |
| 资源目录 | [可用资源与对应目录](workflows/resources.md) | 查找对应资源 |

每一轮在 [docs/fix](docs/fix/README.md) 留下方案、实际执行记录、验证证据与复核结论。测试范围按本轮任务选择：程序改动验证程序正确性；记忆机制改动先验相关正确性和系统路径，新 benchmark 设施验收后再按[量化条件](docs/architecture/acceptance/black-box.zh-CN.md)评估记忆效果；跨两类的改动覆盖两者。审计、设计与计划类任务按常规开发流程核对来源、版本、覆盖范围、链接和中英文对应关系，只有影响具体决策的证据缺口才安排必要的最小定向测量。具体入口与范围以当前 issue 和已批准计划为准，不因文档涉及记忆系统而自动启动模型实验。

本文件与 `workflows/` 由 Git 跟踪。所有参与 agent 均按本轮任务及目标环境从上表进入对应工作流。

### 工程边界

- 常规 PR 从最新 main 建立，已有 PR 按其原目标继续。合并、部署、跨分支同步和关闭 issue 分别按工作流及本轮授权执行。禁止直接推送 main。
- Master 已批准实施、测试或接续工作时，调度 agent 直接推进计划内所需验证，包括已批准的真实模型实验，并遵守本轮职责分工。失败时保留首错，排查、修复并按实验要求重新冻结和复测。
- Master 批准计划后，计划可控范围内的实现决策由执行者判断并记录。关键证据做完整校验。独立复核、Master 终审与合并授权按复核流程执行。
- 文档采用中英双语：设计文档分别存放在 `docs/design-cn/` 和 `docs/design-en/`；README、AGENTS 等工程入口及 `workflows/` 可在同一文件包含对应中英文；本轮计划和执行、验证、复核记录存放在 `docs/fix/`，保持中英文对应。原始日志、成绩和封存证据保留原格式、原语言及内容。

## English

Before starting, confirm the issue or PR, repository, working branch, and target branch.

### Responsibilities

Agents serve as coordinators, executors, or reviewers. Master appoints the coordinator. Under the [review process](workflows/review.md), Claude Code advises and local agy leads the review.

| Work or resource | Entry point | Deliverable |
| --- | --- | --- |
| Writing, simplifying and accepting tests | [Risk-based testing](workflows/testing.md) | Behavior, risk, evidence method and result |
| Regular changes requested by an issue or Master | [Regular development](workflows/development.md) | Planned artifacts, verification evidence, and a candidate commit |
| Agile work on the single persistent instance | [Agile iteration](workflows/agile.md) | Topic ID, agile PR, validation in the same data domain, and resumed operation |
| Plan review, candidate acceptance, or merging | [Review and acceptance](workflows/review.md) | Review scope, exact commit, applicable CI, and Master's decision |
| Agent registry | [Available agents](workflows/agent-registry.md) | Agent selection for the work |
| Resources | [Available resources and locations](workflows/resources.md) | Relevant resources |

Keep each round's plan, actual execution record, verification evidence, and review conclusions in [docs/fix](docs/fix/README.md). Select verification by task: program changes require correctness checks; memory mechanism changes require correctness and system checks first, with quantitative evaluation only after the new benchmark infrastructure passes [acceptance](docs/architecture/acceptance/black-box.en.md); changes spanning both areas cover both. Audit, design, and planning tasks follow the development workflow's source, version, coverage, link, and Chinese/English consistency checks. Add only the minimum targeted measurements needed to resolve evidence gaps that affect a concrete decision. Use the current issue and approved plan to define actual entry points and scope; discussing memory systems in documentation does not automatically trigger model experiments.

This file and `workflows/` are tracked in Git. All participating agents use the entry point appropriate to the current task and target environment.

### Engineering boundaries

- Start regular PRs from the latest main; continue existing PRs against their original target. Follow the relevant workflow and current authorization separately for merging, deployment, synchronization between branches, and issue closure. Do not push directly to main.
- Once Master has approved implementation, testing, or continuation, the coordinator proceeds with verification required by the plan, including approved real-model experiments, while respecting the assigned responsibilities. Preserve the first error on failure, investigate and fix it, then freeze and rerun as required by the experiment.
- After Master approves the plan, executors decide and record implementation details within its controlled scope. Validate critical evidence completely. Follow the review workflow for independent review, Master's final acceptance, and merge authorization.
- Use Chinese and English documentation: keep design documents in `docs/design-cn/` and `docs/design-en/`; engineering entry documents such as README and AGENTS, and files in `workflows/`, may contain corresponding Chinese and English sections in one file. Keep each round's plan and execution, verification, and review records in `docs/fix/`, with matching Chinese and English content. Preserve the original format, language, and content of raw logs, scores, and sealed evidence.
