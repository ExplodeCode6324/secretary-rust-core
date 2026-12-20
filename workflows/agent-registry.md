# Agent 注册表 / Agent registry

## 中文

本文件集中维护各职责的 agent 可用列表与调用方式。[AGENTS.md](../AGENTS.md) 和各工作流引用本表；职责分工、工作包交付和验收要求仍按对应工作流执行。

### 调度 agent

由 Master 指定，不设默认 agent。

### 执行 agent

| 可用 agent | 调用方式与要求 |
| --- | --- |
| agy（Antigravity CLI） | 通过 Antigravity CLI 执行工作包。 |
| Gemini 桌面应用 | 通过 `../gemini-app-cli` 项目提供的 CLI 调用桌面应用。 |
| 本机 Hermes | 使用本机 Hermes 的独立 session 执行工作包。 |
| 本机 WorkBuddy CLI | 命令入口为 `codebuddy`；使用 MiniMax M4、最高思考强度、1M 上下文，显式传入 `codebuddy --model minimax-m4 --effort max --context-window 1m`；非交互任务追加 `-p` 和任务提示。 |
| 子代理 | 调度agent支持的子代理 |

### 复核 agent

| 可用 agent | 调用方式与要求 |
| --- | --- |
| 本机 Claude Code | 默认通过本机 Claude Code CLI 复核计划与本地实现。复核者不得参与本轮调度或编码 |
| agy（Antigravity CLI） | Claude Code的fallback |

## English

This file maintains the available agents and invocation methods for each role. [AGENTS.md](../AGENTS.md) and the workflows refer to this registry; the corresponding workflows define responsibilities, package delivery, and acceptance requirements.

### Coordinator

Master appoints the coordinator; there is no default coordinator.

### Executors

| Available agent | Invocation and requirements |
| --- | --- |
| agy (Antigravity CLI) | Execute work packages through the Antigravity CLI. |
| Gemini desktop application | Invoke the desktop application through the CLI provided by the `../gemini-app-cli` project. |
| Local Hermes | Use an independent local Hermes session for the work package. |
| Local WorkBuddy CLI | Use the `codebuddy` command with MiniMax M4, maximum reasoning effort, and a 1M context window. Pass `codebuddy --model minimax-m4 --effort max --context-window 1m` explicitly; add `-p` and the task prompt for non-interactive work. |
| Subagents | Use subagents supported by the coordinator. |

### Reviewers

| Available agent | Invocation and requirements |
| --- | --- |
| Local Claude Code | By default, review plans and local implementation through the local Claude Code CLI. The reviewer must not have coordinated or implemented this round. |
| agy (Antigravity CLI) | Fallback when Claude Code is unavailable. |
