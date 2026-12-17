# secretary-rust-core

这是 [Secretary](https://github.com/ExplodeCode6324/Secretary) 的 Rust 重构仓库。原仓库为基于Pi的设计原型，实现了 Secretary 的核心功能。Rust 重构版本旨在：
1.更换技术栈，使用单个或少量rust进程 + SQLite + CAS，实现原有功能
2.保持基本设计理念：
-a 记忆体系由World、Consciousness、Context、Log组成，Context上下文不重置或无感重置
-b main session与实际任务执行解耦，使用task schedluler管理任务执行，并采用Scope、Task、Execution三层分类确保任务可追踪、可续跑
3.功能调整：
-a Consciousness从权威状态降级为看板，维护失败不阻断agent loop
-b 针对task scheduler设计agent adapter, 内置agent loop为可选原生agent，用于需要高度控制的任务；外部agent可通过adapter接入，并回报任务执行结果。不强制要求外部agent所有执行过程和审批管理由secretary负责。
4.性能优化：
-a 通过Rust特性，减少内存占用、提高指令执行效率，并确保绝大多数程序错误在编译期被捕获
-b 降低原实现的隐式依赖，减少内部状态的互相耦合依赖关系导致记忆体系的复杂性和不稳定性
-c 整理权威归属，避免权威状态被多个模块同时持有，防止任意一个模块出错阻断整体运行
-d 增强容灾能力，设计中world、consciousness、log和context应该互相解耦，记忆体系出错不应影响系统可用性。唯一例外为原始log不得丢失或记录失败。
-e 对pi实现的送测冻结版本的大量错误处理逻辑进行重新审视，使用更好的顶层设计减少不必要的错误处理逻辑。
-f 降低模型本身使用secretary的成本。模型应尽可能少的承担结构化输出错误的代价，这部分能力应该由代码来承担。

## 设计理念

Secretary 是一位持续存在型的个人秘书。它通过唯一的主会话延续与 Master 的对话，用工作记忆跟进手头的任务，并长期记住已经确认的事实。
当 Master 暂时离开时，Secretary 仍能被定时任务、外部状态输入唤醒，继续跟进工作，并在需要时主动汇报进展。

## 暂命名-与工程无关
1.正式名称：AYNIX
2.全称：Autonomous Yielding Nonvolatile Interactive eXecutive 半自律型非易失交互执行中枢
3.又称：Ain't Your Normal unIX 这不是你家的普通unIX
4.记忆体系降级/benchmark成绩很烂：Allegedly Yoked Notably Incompetent eXecutive 据称已耦联(很健壮)的显著失能执行中枢
