# 分层测试 / Risk-based testing

## 中文

[开发](development.md)与[复核](review.md)共同使用本规则。即日起对当前和后续工作包生效。既有验收表、配对和 ID 用于查找风险与对照。旧版逐行命名和对账、全量语句或条件覆盖门槛由本流程取代。业务合同、禁止效果、指定边界与故障时序、系统路径和强制实试（含 `lane=l`）继续有效。无需以行数、测试数或代码比例达标。

### 先定预期，再写用例

1. 测试作者从合同和调用方列出受影响的行为。写用例前冻结正常对照、非法输入或失败切点、结果、禁止效果、无关业务进展和恢复预期。保留旧回归。按错误后果分层，同一模块可以有不同风险。
2. 每个行为另选能证明它的方式。业务优先走公开入口，重复规则可共用校验器测试、参数表或属性测试。保留关键边界与非法状态转移的确定性反例。随机测试留种子和最小失败样本。并发窗口用可解除的测试同步点控制，钩子只在测试构建生效，不代做判断。中断按本轮批准范围验证。
3. 将用例集中在 [tests/](../tests/README.md)。按风险记录合同 ID 或行为、层级、证据依据、测试名与变体、关键断言、版本与结果。前提、入口、时序和判据等价时共享执行，分别核业务及观测。登记名、参数变体和实际执行分开统计。

| 风险 | 判定依据 | 最低证据 |
| --- | --- | --- |
| R0 不可违反 | 授权、泄露、事务完整性、不可逆或重复效果、恢复一致性 | 每个可达关键风险均须可复现地实测。核正常与失败时的实际状态、禁止效果和恢复。权限、撤权和来源可见性即使在观测层也按 R0 处理。 |
| R1 业务正确性 | 功能、协议、可恢复错误、模型行为 | 验合法对照、关键边界、非法输入、失败处置及相关系统路径。检查错误隔离、后续进展和恢复。 |
| R2 辅助行为 | 不影响业务、权限或关键证据的显示与遥测 | 可随行断言。有判断时核真、假两侧，短路未求值单列。 |

### 证明边界

- 对安全 Rust 类型无法表达的内部非法状态，每种性质共用一份类型依据，注明定义、可信构造入口和何时失效。免重复变体与逐字段记账。新增解码、可选值、开放构造或绕过路径时重审。实测不可信输入、持久化解码、同类型错配、业务上限、算术溢出及失权重放。合法权限枚举也可能被错误授予。
- [程序确定字段归属](../docs/architecture/contracts/fields-store.zh-CN.md#host-field-assignment)。尽量少让模型输出字段名。实测宿主填值及伪造正文不能改归属。有模型入口时分报三类证据。检查实际编码请求中的角色、工具、受信顺序和必要字段。用受控回放检查半合规响应、错配、截断、纠错及禁止重复效果。按授权用真实模型验证自主选择、工具调用与结果采用，记录模型、提示版本和首次结果。脚本补做和回放不得抵扣自主实试。

**大模型测试预算。** 在已授权的实发范围和模型内，测试、调试及必要复测不设费用、调用次数或 token 总量预算上限。直接推进，无需为每次调用或复测请示预算，也不因节省费用缩减覆盖。保留首错和可得用量。供应商实际额度不足时，记录已执行和未测范围，通知 Master 处理。

本规则不扩大实发授权，不允许擅换模型或在默认测试、CI 中实发。单个用例的业务和实验限制仍有效，包括窗口、输出、重试上限及单次发送后复用结果的要求。在途或已发未明时，先核查原尝试，不得据此重投。修复后的实发复测另开隔离运行。

### 精简与验收

合并或删除测试前保存名册和分组。逐项说明原关键断言由何处继续证明，保留独立的架构边界检查。每类合并风险用定向反例或隔离副本的单点变异复验检错能力。正常版通过，错误版须在预期断言失败。编译失败、空匹配或未命中不算检出。核对测试发现、筛选和执行顺序，确认 CI 分组不重不漏。

各项分别写 PASS、FAIL、UNKNOWN 或 NOT_TESTED。关键不变量和业务正确性缺证不得签过。缺依赖时登记触发条件、缺失项、风险、当前责任和补验方法，保留未知或未测状态交复核。产品失败保留首错，修复后复测。关联后续单不自动转移责任。

## English

[Development](development.md) and [review](review.md) use this policy for current and future packages. Existing tables, pairs and IDs identify risks and controls. This workflow supersedes per-row naming and reconciliation and blanket statement or condition coverage gates. Preserve behavioral contracts, forbidden effects, specified boundaries and fault timing, system paths and mandatory actual runs including `lane=l`. No line, test count or code ratio target applies.

### Set expectations before writing tests

1. Identify affected behaviors from contracts and callers. Before writing cases, freeze valid controls, invalid inputs or failure points, results, forbidden effects, unrelated progress and recovery expectations. Preserve regressions. Classify by consequence within each module.
2. Select evidence separately for each behavior. Prefer public entry points for business behavior. Share validator tests, parameter tables or property tests for common rules. Keep deterministic counterexamples for critical boundaries and illegal transitions. Save seeds and minimized failures. Control races with releasable test-only synchronization points. Hooks must leave the decision to the code under test. Exercise interruptions within the approved scope.
3. Keep cases in [tests/](../tests/README.md). Record contract ID or behavior, risk, evidence basis, test name and variant, key assertions, revision and result. Share runs when preconditions, entry, timing and criteria agree. Assess business and observation separately. Count registrations, parameter variants and actual executions separately.

| Risk | Consequence | Minimum evidence |
| --- | --- | --- |
| R0 Invariant | Access, disclosure, transaction integrity, irreversible or duplicate effects, recovery consistency | Reproducible runs for each reachable critical risk. Check actual state, forbidden effects and recovery under success and failure. Treat permissions, revocation and source visibility as R0 even in the observation layer. |
| R1 Business correctness | Features, protocols, recoverable errors, model behavior | Exercise controls, key boundaries, invalid inputs, error handling and relevant system paths. Check fault isolation, subsequent progress and recovery. |
| R2 Auxiliary | Display and telemetry with no effect on business, access or critical evidence | Inline assertions suffice. For predicates check both true and false. Record unevaluated short circuits separately. |

### Evidence boundaries

- For internal invalid states unrepresentable in safe Rust, share one type argument per property with the definition, trusted constructors and invalidation conditions. Omit repeated variants and per-field bookkeeping. Reassess new decoding, optionality, public constructors or bypasses. Exercise untrusted inputs, persistence decoding, same-type mismatches, business limits, arithmetic overflow and replay after revocation. A valid permission enum can still be assigned incorrectly.
- [The host assigns fields](../docs/architecture/contracts/fields-store.en.md#host-field-assignment). Minimize field names the model must supply. Verify host values and resistance to forged fields in text. At model boundaries report three kinds of evidence separately. Inspect roles, tools, trusted ordering and necessary fields in the actual encoded request. Replay partially compliant, mismatched or truncated responses and verify correction and prevention of duplicate effects. Within authorization test autonomous choices, tool use and uptake of results with the real model. Record model, prompt version and first outcome. Scripted actions and replays cannot satisfy autonomous trials.

**Model testing budget.** Within the scope and models authorized for live calls, testing, debugging and necessary reruns have no budget cap on spending, call count or total tokens. Proceed without seeking budget approval per call or rerun. Do not reduce coverage to save money. Preserve the first error and available usage data. If the provider's actual quota is insufficient, record completed and untested coverage and notify Master for resolution.

This rule grants no additional live access. Do not switch to an unauthorized model or make live calls in default tests or CI. Per-case business and experiment limits still apply, including context windows, output limits, retry limits and requirements to send once and reuse the result. For in-flight or uncertain requests, check the original attempt first. This rule does not permit resending it. Use a fresh isolated run for live retesting after a fix.

### Simplification and acceptance

Save the roster and groups before consolidation or deletion. Map each original critical assertion to its remaining proof and preserve independent architectural boundary checks. For each merged risk category verify detection with a targeted counterexample or a single mutation on a disposable copy. The original passes and the faulty version fails at the intended assertion. Compilation failures, empty filters and missed triggers do not count. Verify discovery, filters and execution order. Check CI groups for omissions and duplication.

Report PASS, FAIL, UNKNOWN or NOT_TESTED separately. Missing evidence for critical invariants or business correctness blocks acceptance. For missing dependencies record trigger, dependency, risk, current owner and verification method. Keep unknown or untested status for review. Preserve first product failures and retest fixes. Related issues do not automatically assume responsibility.
