# Secretary 工程约定

开工先确认 issue 或 PR、所在仓库、分支、目标分支。

## 职责划分
agent 按职责分为：调度、执行、复核。调度 agent 由 Master 指定。

| 工作内容或资源目录 | 阅读入口 | 交付点 |
| --- | --- | --- |
| 从issue或master指定要求出发的常规改动 | [常规开发](workflows/development.md) | 按计划给出实现、测试和候选提交 |
| 唯一持久实例的敏捷迭代 | [敏捷迭代](workflows/agile.md) | 专题编号、agile PR、同域验收及恢复运行 |
| 计划复核、候选验收或合并 | [复核与验收](workflows/review.md) | 记录审查范围、准确提交、CI 和 Master 决定 |
| agent 注册表 | [选择可用agent](workflows/agent-registry.md) | 选择可用agent进行调度 |
| 资源目录 | [可用资源与对应目录](workflows/resource.md) | 查找对应资源 |


每一轮在 [docs/fix](docs/fix/README.md) 留下方案、构建记录、测试证据与复核结论。
测试范围按 程序正确性 和 记忆体系性能 选择，跨两类的变更两者都测。

本文件与 `workflows/` 由 Git 跟踪。所有参与 agent 均按本轮任务及目标环境从上表进入对应工作流。

## 工程边界

- 常规 PR 从最新 main 建立，合并、部署、跨分支同步和关闭 issue 分别按工作流登记的流程执行。禁止直接推送 main。
- Master 已批准实施、测试或接续工作时，调度 agent 直接执行计划内所需测试，包括已批准的真实模型实验。失败时保留首错，排查、修复并按实验要求重新冻结和复测。
- Master 批准计划后，计划可控范围内的实现决策由执行者判断并记录。关键证据做完整校验。
- 文档语言与归档边界：项目文档统一为中英双语，分别包含在docs/design-cn和docs/design-en目录下。每次工作计划放在docs/fix。
