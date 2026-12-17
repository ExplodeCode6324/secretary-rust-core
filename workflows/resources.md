# 可用资源与参考材料 / Resources and references

## 中文

### 新实现

- 设计目标：[README](../README.md)。开始工作时记录实际采用的目标文档提交。
- 工作安排：[总追踪 #2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2)、[WP01 审计 #3](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3)、[WP02 架构 #4](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4)、[WP03 实施与测试 #5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5)。
- 新实现敏捷实例名称：`secretary-rust-agile`；实际检出、运行配置与数据目录由目标环境的本地配置提供。

### 旧实现与实验材料

| 资源 | 用途 |
| --- | --- |
| [旧 Secretary 仓库](https://github.com/ExplodeCode6324/Secretary) | 现状及历史研究；执行审计时记录实际采用的 main SHA。 |
| [正式基准冻结 Core：0fd78858](https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d) | 解释对应封存结果。`codex/last-pre-refactor-reference` 在 2026-12-18 核对时指向此提交；历史分析以固定 SHA 为准。 |
| [WP01 编排时 main：6b12f725](https://github.com/ExplodeCode6324/Secretary/tree/6b12f72597a1ca78cfd7f071fb059225f49cfe5e) | 与正式冻结版本比较设计、修补及剩余问题；不能用后续行为反推历史结果。 |
| [secretary-benchmark](https://github.com/ExplodeCode6324/secretary-benchmark) | 独立执行器、评分与测量工具；使用对应实验记录指定的提交、配置和入口。 |
| 本地私有归档 | 原始日志、错误记录与实验快照；具体位置使用 Master 指定的本地配置，不把私有路径或凭据写进公共仓库。 |

首次读取归档时登记快照或运行身份、Core 与 benchmark 提交、材料截止时间和缺项。缺失材料按 WP01 记录证据缺口及最小待核验项。保持正在运行的实验、旧冻结结果与新实现的数据和配置独立。

## English

### New implementation

- Design goals: [README](../README.md). Record the actual documentation commit used when starting work.
- Work plan: [tracking issue #2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2), [WP01 audit #3](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3), [WP02 architecture #4](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4), and [WP03 implementation and testing #5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5).
- New agile instance name: `secretary-rust-agile`. Its checkout, runtime configuration, and data directory are supplied by the target environment's local configuration.

### Legacy implementation and experiment materials

| Resource | Purpose |
| --- | --- |
| [Legacy Secretary repository](https://github.com/ExplodeCode6324/Secretary) | Current and historical research. Record the actual main SHA selected for the audit. |
| [Formal benchmark Core snapshot: 0fd78858](https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d) | Explain the associated archived results. `codex/last-pre-refactor-reference` pointed to this commit when checked on 2026-12-18; use the immutable SHA for historical analysis. |
| [Main when WP01 was planned: 6b12f725](https://github.com/ExplodeCode6324/Secretary/tree/6b12f72597a1ca78cfd7f071fb059225f49cfe5e) | Compare designs, patches, and remaining issues against the formal snapshot. Later behavior does not establish what happened in earlier runs. |
| [secretary-benchmark](https://github.com/ExplodeCode6324/secretary-benchmark) | Independent runners, scoring, and measurement tools. Use the commit, configuration, and entry point specified by the relevant experiment record. |
| Local private archives | Raw logs, fault records, and experiment snapshots. Resolve locations through local configuration specified by Master; keep private paths and credentials out of the public repository. |

On first access, record the snapshot or run identity, Core and benchmark commits, evidence cutoff, and missing materials. Follow WP01 when recording evidence gaps and minimal follow-up checks. Keep active experiments, archived legacy results, and the new implementation's data and configuration separate.
