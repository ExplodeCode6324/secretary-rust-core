# 复核与验收 / Review and acceptance

## 中文

| 阶段 | 送审材料 | 通过后 |
| --- | --- | --- |
| 计划 | 本轮工作目录、涉及文件、对应中英文计划（含完整英文稿）、验收条件、验证范围 | 记录执行条件、修改意见及双方处置，按本轮授权推进 |
| 实施 | 本地产物、准确候选提交、相对上轮的差异和验证证据 | 独立 reviewer 复核该提交，通过后交 Master 终审 |
| 合并 | 目标分支、当前 PR 与 SHA、独立复核结论、Master 决定和实际要求的 CI | 按下文核查当前 issue 的阻塞项与授权，向 Master 报告结果 |

**独立 reviewer。** 由未参与本轮调度或编码的 reviewer 复核计划和本地产物。采用调度模式时，调度 agent 的工作包验收和整体验证作为送审证据。独立 reviewer 出具复核结论，Master 负责终审确认。复核 agent 的可用列表和调用方式见 [agent 注册表](agent-registry.md)。

### 主复核顺序

计划、候选及每次增量复核均按以下顺序执行，直至 Master 修改流程。调度者与实施者不能担任本轮独立复核者。参考与主复核使用同一份版本化材料。

1. 先请 Claude Code 另开只读会话提供参考。若它参与编写测试，向 agy 披露作者身份，参考意见无独立复核或放行权。只将其意见作为参考，暂存在本轮独立审阅材料之外。若调用失败、拒答或未完成，记录首错和缺失范围，能恢复时重试。仍不可用时如实交给 agy，缺失意见不算通过或阻断。
2. 本地 agy 在独立会话核对要求、实际差异、调用方、验证证据及缺口。先保存自己的发现、证据和初步结论，再读取本轮 Claude 意见。不要提前把参考意见放进送审提交、记录或 PR 正文。复核须说明变更解决的具体问题，检查能否删减或复用，以及是否增加耦合、破坏唯一权威或妨碍恢复。
3. agy 逐条核实参考意见，说明采纳、部分采纳或不采纳的证据与理由。拒答、警告或推测本身不能证明产品缺陷。仅 agy 的综合结论决定复核是否通过。若主复核不可用，保留进度并报 Master，不能用 Claude 结论替代。

**完整报告。** 写明审阅者、材料和范围、计划版本或候选 SHA 与目标、独立判断、参考意见逐项处置、问题位置和触发后果、验证证据、未测范围、剩余风险及结论。结论为 CHANGES_REQUIRED 或 PASS_PENDING_CI。增量可聚焦差异及受影响的既有结论。docs/fix 记录过程与可定位的 PR 引用。最后一轮的完整报告和准确 SHA 留在 PR，避免为登记本身产生新的候选提交。

**处理意见。** 按轮记录独立 reviewer 实际查阅的材料、准确版本、发现、采纳或异议及依据。CHANGES_REQUIRED 需解决后回审，PASS_PENDING_CI 需补齐该候选实际要求的 CI；实施后追加提交需将对应变化重新送审。候选提交、目标分支或工作范围变化时，重新核对受影响的复核结论、验收条件和授权范围。

**验证范围。** 按[分层测试](testing.md)核风险分级、类型依据的适用边界、关键失败及禁止效果、合并后的检错证据和实试缺口。使用当前 issue 和已批准计划规定的实际验证入口。审计、设计和计划类任务核对来源、准确版本、需求与责任域覆盖、证据与结论对应、文档链接和中英文一致性；必要测量按[常规开发](development.md)执行。没有现成文档检查命令时，记录实际完成的文档校核及结果，不为审计或文档任务增加编译、文档工具建设或模型实验前置。CI 以目标分支和本轮任务实际要求为准。

**交付。** 在 [docs/fix](../docs/fix/README.md) 的本轮中英文记录中留下准确版本或可定位提交的 PR 链接、覆盖范围、验证证据、遗留风险与结论，核对受影响的现行中英文文档已同步，以及 `docs/fix/README.md` 状态无过时活动条目。设计文档位于 `docs/design-cn/` 与 `docs/design-en/`，工程入口与工作流可在同一文件包含对应中英文，具体规则见 [AGENTS.md](../AGENTS.md)。交 Master 的报告列出 PR、当前 SHA、实际改动、主要修订、验证结果及待决定项。

**合并前核查。** 重读当前 issue 的验收条件和最新决定，核实候选 SHA、目标分支、独立复核结论、适用 CI、双语文档同步和 `docs/fix/README.md` 状态，并核对 Master 的终审决定与合并授权。计划、实施或测试授权不自动包含合并授权。

- **无阻塞且已有有效授权：** Master 对同一提交、同一目标分支和同一工作范围的终审及合并授权仍有效时，报告核查结果，由独立 reviewer 办理合并，无需重复确认。
- **尚缺授权或授权对象有变化：** 先完成当前候选所需的复核与验证，说明候选、目标或范围的变化及影响；既有授权未覆盖时，将具体候选和目标提交 Master 终审并取得合并授权。
- **仍有阻塞项：** 暂停合并，报告未满足的条件、现有证据和缺口；在本轮已有授权范围内继续处理，超出授权范围的事项交 Master 决定。

确认合并结果后，只清理本轮已合并且确认无其他用途的工作分支，并汇报结果。

## English

| Stage | Review inputs | After passing |
| --- | --- | --- |
| Plan | Working directory, affected files, corresponding Chinese and English plans including the complete English text, acceptance criteria, and verification scope | Record execution conditions, requested changes, and how both sides addressed them; proceed under the current authorization |
| Implementation | Local artifacts, exact candidate commit, changes since the previous round, and verification evidence | An independent reviewer reviews that commit; submit it to Master for final acceptance after review passes |
| Merge | Target branch, current PR and SHA, independent review conclusion, Master's decisions, and actually required CI | Check the issue's blockers and authorization as described below, then report the result to Master |

**Independent reviewer.** A reviewer who did not coordinate or implement this round reviews the plan and local artifacts. In coordinator mode, package acceptance and overall verification by the coordinator form part of the review evidence. The independent reviewer provides a review conclusion; Master gives final acceptance. Consult the [agent registry](agent-registry.md) for available reviewers and invocation methods.

### Primary review sequence

Apply this sequence to plans, candidates and each delta until Master changes the workflow. The independent reviewer must have no coordination or implementation role in this round. Give the adviser and reviewer the same versioned materials.

1. Ask Claude Code for advice in a fresh read-only session first. Disclose any test authorship to agy. Advice has no independent review or approval authority. Keep its findings outside the independent review packet. For failed calls, refusals or incomplete responses, preserve the first failure and missing scope and retry recoverable errors. If unavailable, disclose that gap to agy. Missing advice neither passes nor blocks review.
2. Local agy independently checks requirements, actual changes, callers, evidence and gaps in a separate session. Save its own findings, evidence and preliminary verdict before disclosing this round’s Claude advice. Keep that advice out of the candidate, records and PR description until then. Identify the concrete need, opportunities for deletion or reuse, and risks of coupling, competing authorities or blocked recovery.
3. agy verifies each advisory finding and explains acceptance, partial acceptance or rejection with evidence. A refusal, warning or conjecture alone cannot establish a product defect. Only the consolidated agy verdict controls review acceptance. If primary review is unavailable, preserve progress and notify Master. Claude cannot substitute.

**Full report.** Identify reviewers, materials and scope, plan revision or candidate SHA and target, independent assessment, disposition of each advisory point, locations, triggers and consequences, verification evidence, untested scope, residual risks and verdict. Use CHANGES_REQUIRED or PASS_PENDING_CI. Delta reviews may focus on the diff and affected conclusions. Record the process and a traceable PR reference in docs/fix. Keep the final report and exact SHA on the PR to avoid generating another candidate just to record the result.

**Handling findings.** Record each reviewer's actually inspected material, exact versions, findings, acceptance or disagreement, and rationale. Resolve CHANGES_REQUIRED findings and return them for review. For PASS_PENDING_CI, complete the CI actually required for that candidate. Send the corresponding changes for renewed review after additional implementation commits. When the candidate commit, target branch, or work scope changes, recheck affected review conclusions, acceptance criteria, and authorization scope.

**Verification scope.** Follow [Risk-based testing](testing.md) to check risk tiers, limits of type arguments, critical failures and forbidden effects, detection after consolidation and gaps in actual trials. Use actual verification entry points required by the current issue and approved plan. For audit, design, and planning tasks, check sources, exact versions, requirement and responsibility coverage, correspondence between evidence and conclusions, document links, and Chinese/English consistency. Perform necessary measurements under [regular development](development.md). If no documentation-check command exists, record the document checks actually performed and their results; do not add compilation, documentation-tool development, or model experiments as prerequisites for audit or documentation tasks. Apply only the CI required by the target branch and current task.

**Delivery.** In the round's corresponding Chinese and English records in [docs/fix](../docs/fix/README.md), preserve exact versions or a PR link identifying the commit, coverage, verification evidence, remaining risks, and conclusions. Check that affected current Chinese and English documents match and that `docs/fix/README.md` contains no obsolete active entries. Design documents belong in `docs/design-cn/` and `docs/design-en/`; engineering entry documents and workflows may contain corresponding Chinese and English sections in the same file, as specified in [AGENTS.md](../AGENTS.md). Report the PR, current SHA, actual changes, major revisions, verification results, and outstanding decisions to Master.

**Before merging.** Reread the current issue's acceptance criteria and latest decisions. Check the candidate SHA, target branch, independent review conclusion, applicable CI, bilingual document consistency, and `docs/fix/README.md` status, together with Master's final acceptance and merge authorization. Authorization for planning, implementation, or testing does not automatically authorize a merge.

- **No blockers and valid authorization already exists:** If Master's final acceptance and merge authorization still cover the same commit, target branch, and work scope, report the checks and have the independent reviewer perform the merge without requesting the same confirmation again.
- **Authorization is missing or its object has changed:** First complete review and verification required for the current candidate. Explain changes to the candidate, target, or scope and their impact. If existing authorization does not cover them, submit the concrete candidate and target to Master for final acceptance and merge authorization.
- **Blockers remain:** Pause merging, report unmet conditions, available evidence, and gaps, and continue resolving them within the current authorization. Refer matters outside that authorization to Master.

After verifying the merge result, clean up only work branches from this round that have been merged and are confirmed to have no other use, then report the result.
