# secretary-rust-core

这是 [Secretary](https://github.com/ExplodeCode6324/Secretary) 的 Rust 重构仓库。原仓库是基于 Pi 的设计原型，为本次重构提供功能经验、冻结实现和故障证据。

## 设计理念

Secretary 是一位持续存在型的个人秘书。它通过唯一的主会话延续与 Master 的对话，用工作记忆跟进手头的任务，并长期记住已经确认的事实。

当 Master 暂时离开时，Secretary 仍能被定时任务和外部状态输入唤醒，继续跟进工作，并在需要时主动汇报进展。

## 重构目标

1. **继承能力，重新组织实现。** 采用单个或少量 Rust 进程、SQLite 与 CAS，继承经审查确认的核心用户能力和有效保证。根据旧代码审计与故障分析，逐项决定旧行为的保留、重写或废弃，降低隐式依赖和不必要的协调成本。
2. **保持 Main 连续性，让 Context 独立管理容量。** 记忆体系由 World、Consciousness、Context 和 Log 组成。持续存在的是 Main 的会话身份、历史、必要指令与未决事项；Context 可按容量退出、重组或恢复。退出内容须已可靠保存、具有稳定来源并可由模型实际回读，退出不以语义维护成功为前置。
3. **解耦主会话与任务执行。** Main 使用 Core 自身控制的原生 AgentRuntime。任务以 Scope、Task、Execution 组织，通过 Executor Adapter 选择原生 Runtime 或外部 Agent，Scheduler 按计划推动任务执行。Adapter 映射执行器的真实能力、进度与结果，保留原生会话和可用的继续入口，不假定 Core 能管理外部 Agent 的全部内部步骤或审批。
4. **明确权威归属与故障边界。** 每类权威状态具有唯一写入所有者，状态变更与对应事件在明确的原子边界内提交。Consciousness 提供工作看板；World、Consciousness 或索引故障时，Main 可依赖 Log 与任务权威记录继续基础工作，恢复后追赶。持久化失败时不得宣称可靠受理或产生无法追踪的新外效，暂停范围限定在依赖失效能力的路径。
5. **让代码承担机械工作，让模型负责语义。** 稳定 ID、修订号、来源映射、序列化和确定性校验由 Core 管理，模型提出语义候选与判断。结构化输出的反馈和重试有界；代码不通过猜测改写语义，校验失败不阻断基础 Context 管理。
6. **用类型约束和实测验证可靠性、性能与收益。** 使用 Rust 类型与所有权表达可静态检查的状态和接口，通过真实执行路径、故障场景与恢复验证业务正确性。重新审视冻结版本的错误处理逻辑，以明确的状态和事务边界减少冗余错误处理与跨模块协调。内存、CPU、响应时间、模型与维护成本，以及完整记忆相对 Log 基线的实际收益，通过受控测量评估。
7. **保障个人积累的长期自主性。** 原始记录、已接受事实、任务历史与必要配置保存在本地权威存储，具有备份、恢复及直接读取或导出路径。更换模型或执行器后，既有积累仍可访问和复用。

## 工作安排与权威入口

- [#2：Rust Core 重构总计划](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2)：工作包索引与分阶段交付。
- [#3：WP01 旧代码审计、历史故障与性能分析](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3)：证据、问题与待决取舍。
- [#4：WP02 目标架构、权威状态、状态机与不变量](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4)：设计约束与架构决策。
- [#5：WP03 实施排期、测试场景与后续 Issue 定版](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5)：实现顺序、验收场景与里程碑。
- [Rust 测试](tests/README.md)包含用例索引、登记方法和分组运行命令。

README 概述产品目标；详细约束以对应工作项及其后续引用的仓库文档为准。

## 许可

本项目采用 [MITNC-1.0（MIT + NO CLAUDE）](LICENSE)。使用和再分发须遵守许可全文，包括第 2 节的排除条款。

## English

This is the Rust rewrite of [Secretary](https://github.com/ExplodeCode6324/Secretary). The original Pi-based prototype supplies functional experience, a frozen implementation, and failure evidence for this rewrite.

### Design philosophy

Secretary is a continuously present personal secretary. A single Main session carries its conversation with Master, working memory tracks ongoing work, and long-term memory retains accepted facts.

While Master is away, scheduled tasks and external state inputs can wake Secretary to continue agreed work and report progress when needed.

### Rewrite goals

1. **Preserve reviewed capabilities and reorganize the implementation.** Use one or a small number of Rust processes, SQLite, and CAS to retain the core user capabilities and guarantees accepted through review. Code audits and failure analysis determine which old behaviors to retain, rewrite, or retire, reducing implicit dependencies and unnecessary coordination.
2. **Preserve Main continuity and give Context independent capacity management.** The memory system comprises World, Consciousness, Context, and Log. Main's session identity, history, essential instructions, and unresolved matters persist; Context may evict, rebuild, or restore its resident contents. Evicted content must already be durably stored, have stable provenance, and be accessible through a read path the model can actually use. Eviction does not depend on successful semantic maintenance.
3. **Separate the Main session from task execution.** Main uses a native AgentRuntime controlled by Core. Tasks are organized as Scope, Task, and Execution, use an Executor Adapter to select the native Runtime or an external Agent, and are advanced by Scheduler as planned. Adapters map actual executor capabilities, progress, and results, retaining native sessions and available continuation entry points. They do not assume Core can manage every internal step or approval of an external Agent.
4. **Define state ownership and failure boundaries.** Each authoritative state has one write owner. State changes and their corresponding events commit within defined atomic boundaries. Consciousness provides a working view; when World, Consciousness, or indexes fail, Main can continue basic work using Log and authoritative task records, then catch up after recovery. Failed persistence must not be reported as durable acceptance or allow new, untraceable external effects. Pauses are confined to paths that depend on the failed capability.
5. **Assign mechanical work to code and semantic judgments to the model.** Core manages stable IDs, revisions, provenance mappings, serialization, and deterministic validation. The model proposes semantic candidates and judgments. Feedback and retries for structured output are bounded; code does not guess or rewrite meaning, and validation failures do not block basic Context management.
6. **Verify reliability, performance, and benefit through type constraints and measurements.** Rust types and ownership express statically checkable state and interfaces; real execution paths, failure scenarios, and recovery checks validate business correctness. Reassess the frozen implementation's error handling and use explicit state and transaction boundaries to reduce redundant error handling and coordination across modules. Controlled measurements assess memory, CPU, latency, model and maintenance costs, and the practical benefit of full memory over a Log baseline.
7. **Keep personal data independently usable over time.** Original records, accepted facts, task history, and necessary configuration remain in local authoritative storage with backup, recovery, and direct reading or export paths. Existing accumulated data remains accessible and reusable when models or executors change.

### Work plan and authoritative references

- [#2: Rust Core rewrite plan](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2): work package index and staged delivery.
- [#3: WP01 code audit, historical failures, and performance analysis](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3): evidence, findings, and pending tradeoffs.
- [#4: WP02 architecture, state ownership, state machines, and invariants](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4): design constraints and architectural decisions.
- [#5: WP03 implementation sequencing, test scenarios, and follow-up issues](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5): implementation order, acceptance scenarios, and milestones.
- See [Rust tests](tests/README.md) for modules, registration and grouped commands.

This README summarizes product goals. Detailed requirements live in the corresponding work items and the repository documents they subsequently reference.

### License

This project uses [MITNC-1.0 (MIT + NO CLAUDE)](LICENSE). Use and redistribution are subject to the full license, including the exclusions in Section 2.

## 暂命名（与工程无关） / Working name (unrelated to engineering)

1. 正式名称 / Name：**AYNIX**
2. 全称 / Full name：**Autonomous Yielding Nonvolatile Interactive eXecutive** — 半自律型非易失交互执行中枢
3. 又称 / Also known as：**Ain't Your Normal unIX** — 这不是你家的普通unIX
4. 记忆体系降级 / Memory degraded，或 benchmark 成绩很烂 / benchmark scores look terrible：**Allegedly Yoked Notably Incompetent eXecutive** — 据称已耦联（很健壮）的显著失能执行中枢
