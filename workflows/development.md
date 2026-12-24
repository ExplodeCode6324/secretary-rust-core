# 常规开发 / Regular development

## 中文

1. 从 issue 的验收条件或 Master 指定的范围出发，检查已有实现、相关计划、调用方和测试。区分要交付的产物、明确排除的范围与仍需 Master 决定的事项。复用已有实现和可核实的历史证据，写明其版本和覆盖缺口。
2. 核对远端 main、当前工作树和未保存修改。从最新 main 建立本轮 `codex/` 分支，PR 指向 main。已有 PR 按其原目标继续。黑盒 benchmark 的设施、Issue 和结果由独立仓库 secretary-rust-benchmark 管理。Core 保留接口、系统验收与可披露的结果引用。旧仓仅作历史参考。
3. 按 [docs/fix 命名约定](../docs/fix/README.md) 写中英文计划，列出正常入口、受影响合同、验证范围和适用的数据恢复方式。将工作拆成可分别验收的工作包，为每包写明交付物和验收条件。标出哪些包可并行、哪些包互斥并说明原因；有前置依赖的包写明执行顺序。按[复核流程](review.md)取得计划结论。Master 要求只交方案时在此交付。
4. 按批准范围实施，记录关键取舍、涉及文件、实际命令和偏差。影响可控的细节由执行者判断，简记理由。超出已有授权的新范围、数据迁移或不可逆处置交 Master 决定。

   Master 在任务开始前明确指定采用“调度 agent + 执行 agent”时，按以下分工执行。调度 agent 由 Master 指定，执行 agent 按 [agent 注册表](agent-registry.md) 选择和调用。

   - 调度 agent 按计划分派工作包，可并行的包同时开展，互斥的包错开执行，有依赖的包在前置交付就绪后开始。
   - 执行 agent 在一个独立 session 中完成一个工作包，负责数据整理、出题、标准答案、代码实现和实际测试等具体工作，向调度 agent 交付产物和证据。下一个工作包使用新 session。
   - 工作包派出后、执行 agent 回复前，调度 agent 等待结果。仅保留必要的等待或状态查询；不自行补做该包、不另开调查或测试、不提前改题改代码、不新增约束。Master 新指示或执行 agent 明确请求协助时再处理。
   - benchmark 调度 agent 负责能力考察范围、工作包依赖、收集结果和覆盖验收；题目细节、标准答案和实现细节由执行 agent 处理。验收发现问题时说明缺口并交回执行 agent 修订，不接管其具体工作。
   - 阶段交付须对照完整目标列出已覆盖和未完成的能力。工具流程跑通或样例满分，只证明该阶段验收，不得替代完整 benchmark 的能力覆盖。
   - 调度 agent 在所有工作包完成后按计划做整体验收，核对交付物、覆盖范围和测试证据；具体集成运行由执行 agent 完成并交付证据。

设计已定的实施单按[分工](../docs/architecture/acceptance/index.zh-CN.md)优先由独立于功能开发的执行 agent 写测试。测试作者先读[分层测试](testing.md)，冻结预期，分别交付风险证据和系统路径结果。按 Master 的指派及备用顺序分工，在本轮记录写明实际作者和切换原因。

5. 使用当前 issue 或已批准计划列明的实际入口验证，记录命令、环境、版本、结果与覆盖范围。

   - 程序改动从正常入口验证受影响的正确性；记忆机制改动先做相关正确性回归和系统路径验证。新设施完整验收前不做记忆体系量化评估。按[黑盒联验](../docs/architecture/acceptance/black-box.zh-CN.md)核验设施、范围、候选与授权后再执行计划要求的测量。跨两类的改动覆盖两者，真实模型实验依本轮授权执行。测试预算见[分层测试](testing.md)。
   - 审计、设计和计划类任务核对来源可访问性、准确版本、需求与责任域覆盖、证据与结论对应、文档链接和中英文一致性。区分已核实结论、推测与证据缺口。只为影响具体决策的关键缺口安排必要的最小定向测量，不自动触发完整模型 benchmark。
   - 验证命令使用目标仓库及版本实际提供的入口。尚未建立 Rust 工程或测试入口时，文档任务按上述文档标准验收，不为满足模板增加编译或模型测试前置。

6. 每个 issue 收尾须同步更新 `docs/fix/README.md` 中本轮状态，避免遗留过时“当前入口”或“待实施”。已结束且无外部断链风险的成组记录定期迁入 `docs/fix/archive/`，保留原文件名、原语言、原始成绩与证据正文；在归档索引记录原路径和新路径，更新受影响引用，并同步已有的迁移映射。
7. 本轮全部工作包完成并通过整体验证后，将本地产物、准确候选提交和 PR 交独立 reviewer 复核。通过后交 Master 终审，并按[复核与验收](review.md)确认合并授权、办理合并。确认合并结果后，只清理本轮已合并且确认无其他用途的工作分支。

### 隔离 benchmark

Core 的分层和系统正确性验证可独立开展。需要运行独立 benchmark 实验时，使用 secretary-rust-benchmark 中当前计划指定且实际存在的 runner 与命令，从非部署检出运行，并使用独立数据、缓存和证据目录。运行中的实验、部署实例及其配置保持独立。复现旧实现时记录旧仓库、确切 SHA 和该版本实际使用的入口与依赖。

运行前核对数据归属、Core 与 runner 的冻结版本、实际 provider/model ID、上下文窗口与业务、实验本身的限制、思考配置、请求及重试边界、运行与评分身份，分别配置工作负载和独立评分器。模型矩阵和对照条件以本轮批准的计划为准；真实派发按当轮授权执行。程序 fixture、端点探针和真实模型测量分别报告。供应商实际额度不足时，登记实际运行、用量和未测原因，并通知 Master（见[分层测试](testing.md)）。保存请求 ID、日期及可获得的公布／返回服务身份，不同版本分列。连接故障先做有界端点检查，记录错误类别，保持全局路由与敏捷配置稳定。

测试凭据保存在非部署开发检出的私有、Git 忽略目录 `.local/test-credentials/`，目录权限 0700、文件权限 0600。存在需要归档的实验产物时，核对本轮设施的归属和停止状态，保留仍在使用的设施、归属未知或混合的数据，凭据单独管理。归档使用 Master 指定且已验证挂载的私有 NAS 目录，机器上的实际路径由本地归档配置提供。本地打包为 tar.gz 后复制到该备份位置，保存清单、回执及恢复方法；归档包不包含凭据。文档任务不因该归档流程增加实验设施或 NAS 挂载前置。

## English

1. Start from the issue's acceptance criteria or Master's requested scope. Inspect existing implementation, related plans, callers, and tests. Distinguish deliverables, explicit exclusions, and decisions still requiring Master. Reuse existing implementation and verifiable historical evidence, recording versions and coverage gaps.
2. Check remote main, the working tree, and unsaved changes. Start the round's `codex/` branch from the latest main and target the PR at main. Continue existing PRs against their original target. The independent secretary-rust-benchmark repository owns black-box infrastructure, issues and results. Keep interfaces, system acceptance and cleared references in Core. Retain the previous repository for historical reference.
3. Write corresponding Chinese and English plans using the [docs/fix naming convention](../docs/fix/README.md). List normal entry points, affected contracts, verification scope, and applicable data-recovery procedures. Split the work into separately verifiable packages with deliverables and acceptance criteria. Identify packages that can run concurrently or must be mutually exclusive, with reasons, and order packages with prerequisites. Obtain a plan conclusion through the [review workflow](review.md). If Master requests only a proposal, deliver at this stage.
4. Implement within the approved scope, recording material decisions, affected files, actual commands, and deviations. Executors decide bounded implementation details and briefly record the reasons. Refer new scope, data migration, or irreversible actions beyond existing authorization to Master.

   When Master explicitly selects a “coordinator + executor” arrangement before the task starts, use the following responsibilities. Master appoints the coordinator; select and invoke executors through the [agent registry](agent-registry.md).

   - The coordinator assigns work packages according to the plan: run independent packages concurrently, separate mutually exclusive work, and start dependent packages when prerequisites are delivered.
   - Each executor completes one package in an independent session, handling concrete work such as data preparation, test questions, reference answers, implementation, and actual testing. It returns artifacts and evidence to the coordinator. Use a new session for the next package.
   - After dispatching a package and before the executor replies, the coordinator waits, retaining only necessary waiting or status queries. It does not independently redo the package, open another investigation or test, change questions or code in advance, or add constraints. Act on new instructions from Master or an explicit request for assistance from the executor.
   - The benchmark coordinator defines capability coverage and package dependencies, collects results, and checks coverage. Executors handle question details, reference answers, and implementation details. When acceptance reveals a gap, describe it and return it to the executor for revision rather than taking over that work.
   - Stage deliveries state covered and unfinished capabilities against the complete objective. A working tool flow or perfect sample score proves only that stage's acceptance; it does not replace complete benchmark capability coverage.
   - After all packages finish, the coordinator performs overall acceptance against the plan, checking artifacts, coverage, and test evidence. Executors perform actual integration runs and provide the evidence.

For settled implementations follow the [assignment guidance](../docs/architecture/acceptance/index.en.md) and prefer a separate test executor. Test authors first read [Risk-based testing](testing.md), freeze expectations and report risk evidence and system paths separately. Follow Master's role assignments and fallback order. Record actual authors and reasons for any switch in the round record.

5. Verify through actual entry points stated in the current issue or approved plan. Record commands, environment, versions, results, and coverage.

   - For program changes, verify affected correctness through normal entry points. For memory mechanism changes, run relevant correctness regressions and system paths first. No quantitative memory evaluation before full acceptance of the new infrastructure. Check [black-box integration](../docs/architecture/acceptance/black-box.en.md), scope, candidate and authorization before planned measurements. Cover both areas when both are affected; run real-model experiments under the current authorization. See [Risk-based testing](testing.md) for the testing budget.
   - For audit, design, and planning tasks, check source accessibility, exact versions, requirement and responsibility coverage, correspondence between evidence and conclusions, document links, and Chinese/English consistency. Distinguish verified conclusions, hypotheses, and evidence gaps. Add only necessary minimum targeted measurements for critical gaps affecting a concrete decision; do not automatically launch a full model benchmark.
   - Use verification commands actually provided by the target repository and version. Before the Rust project or test entry points exist, accept documentation tasks against the documentation criteria above; do not add compilation or model testing as a prerequisite merely to satisfy a template.

6. At issue completion, update the round's status in `docs/fix/README.md` so that obsolete “current entry” or “pending implementation” labels do not remain. Periodically move completed groups of records to `docs/fix/archive/` when external references can remain valid. Preserve original filenames, languages, scores, and evidence text. Record old and new paths in the archive index, update affected references, and synchronize any existing migration map.
7. Once all packages are complete and overall verification passes, submit local artifacts, the exact candidate commit, and the PR to an independent reviewer. After review passes, obtain Master's final acceptance and follow [review and acceptance](review.md) to confirm merge authorization and merge. After verifying the merge result, clean up only work branches from this round that have been merged and are confirmed to have no other use.

### Isolated benchmarks

Risk-based and system correctness tests for Core can proceed independently. For a separate benchmark experiment, use the runner and commands that actually exist in secretary-rust-benchmark and are specified by the current plan. Run from a checkout that is not deployed, with independent data, cache, and evidence directories. Keep ongoing experiments, deployed instances, and their configurations isolated. For reproduction of an old implementation, record its repository, exact SHA, and the entry points and dependencies actually used by that version.

Before running, check data ownership, frozen Core and runner versions, actual provider/model IDs, context window and limits imposed by the business rules and experiment, reasoning configuration, request and retry boundaries, and execution and scoring identities. Configure the workload and independent evaluator separately. Use the model matrix and comparison conditions approved for this round; dispatch real work under the current authorization. Report program fixtures, endpoint probes, and real-model measurements separately. If the provider's actual quota is insufficient, record actual runs, usage and reasons for missing coverage, and notify Master (see [Risk-based testing](testing.md)). Preserve request IDs, dates, and available advertised/returned service identities, with separate records for different versions. For connection failures, first perform bounded endpoint checks, classify the errors, and keep global routing and agile-instance configuration stable.

Keep test credentials in the private, Git-ignored `.local/test-credentials/` directory of the non-deployed development checkout, with directory permissions 0700 and file permissions 0600. When experiment artifacts require archiving, check ownership and shutdown status of this round's facilities. Preserve facilities still in use and data with unknown or mixed ownership; manage credentials separately. Use Master's designated private NAS directory after verifying that it is mounted; obtain the machine-specific path from local archive configuration. Package artifacts locally as tar.gz, copy them to that backup location, and retain the manifest, receipt, and restoration procedure. Exclude credentials from archive packages. This archive procedure does not make experiment facilities or a NAS mount prerequisites for documentation tasks.
