# Rust 测试 / Rust tests

从仓库根目录运行。用例使用独立临时域，故障测试会中断自己的子进程或损坏自己的测试副本。保留完整模块名，避免同名用例混淆。

Run from the repository root. Tests use disposable domains. Fault tests can kill their own child processes or damage their own copies. Keep fully qualified test names to distinguish duplicate short names.

[WP04 验收清单](../docs/architecture/acceptance/decisions/WP04.zh-CN.md) · [WP04 acceptance](../docs/architecture/acceptance/decisions/WP04.en.md) · [CI](../.github/workflows/rust.yml)

[WP05 验收清单](../docs/architecture/acceptance/decisions/WP05.zh-CN.md) · [WP05 acceptance](../docs/architecture/acceptance/decisions/WP05.en.md)

先读[分层测试](../workflows/testing.md)并冻结预期。改名或合并时核对下方分组、CI 与子进程精确名称。

Read [Risk-based testing](../workflows/testing.md) and freeze expectations first. Check the groups below, CI and exact child process names when renaming or consolidating.

## 去哪里添加用例 / Where to add tests

- **库内用例 / Library tests** — 在 `unit/` 复用现有模块。新增顶层库内模块按 `tests_<topic>.rs` 命名，在 [src/lib.rs](../src/lib.rs) 以 `#[cfg(test)]`、`#[path]` 和同名模块登记。这里也包含真实文件、进程和恢复测试。

  Extend an existing module in `unit/`. Register a new top-level library test module `tests_<topic>.rs` in [src/lib.rs](../src/lib.rs) under its own name using `#[cfg(test)]` and `#[path]`. These modules also exercise real files, processes and recovery.
- **嵌套用例 / Nested tests** — 扩展既有模块时，可由父模块用 `#[path]` 引入单独的子模块文件。例如 `tests_rotation.rs` 引入 `rotation_windows.rs`。文件名避开顶层的 `tests_*.rs`，无需在 `src/lib.rs` 重复登记。

  To extend an existing module, the parent can include a child file with `#[path]`, as `tests_rotation.rs` does for `rotation_windows.rs`. Keep the child outside the top-level `tests_*.rs` naming pattern and register it only in the parent.
- **公开接口 / Public API** — 每个 `tests/*.rs` 文件是 Cargo 自动发现的独立测试目标，调用正常构建的库。共享辅助文件放在子目录，避免生成空测试目标。

  Cargo discovers each `tests/*.rs` as a separate target linked to the normal library. Keep shared helpers in subdirectories so they do not become empty test targets.

| 范围 / Scope | 模块或入口 / Modules or targets |
|---|---|
| 重开与中断 / Reopen and interruption | [tests](unit/tests.rs) · [support](unit/support.rs) · [probe](unit/probe.rs) |
| 存储、原件、损坏与备份 / Storage, originals, damage and backup | [store](unit/tests_store.rs) · [cas](unit/tests_cas.rs) · [damage](unit/tests_damage.rs) · [backup](unit/tests_backup.rs) |
| 日志、分页与撤回 / Logs, paging and withdrawal | [log](unit/tests_log.rs) · [pages](unit/tests_pages.rs) · [withdraw](unit/tests_withdraw.rs) |
| 队列、诊断与观测 / Queue, diagnostics and observation | [queue](unit/tests_queue.rs) · [diag](unit/tests_diag.rs) · [trace](unit/tests_trace.rs) · [rotation](unit/tests_rotation.rs) · [分卷与收尾时序 / Rotation and shutdown](unit/rotation_windows.rs) |
| 模型调用与恢复 / Provider calls and recovery | [受控对端与故障 / Controlled receiver and faults](unit/tests_call.rs) · [编码与预算 / Encoding and budget](unit/tests_call_wire.rs) · [能力查询 / Capability lookup](unit/tests_call_catalog.rs) · [流与计量 / Streaming and usage](unit/tests_call_stream.rs) · [首演 / Live trial](unit/tests_call_live.rs) |
| 调用状态与原件 / Call state and originals | [核查、重试与续办 / Verification, retry and renewal](unit/call_controlled/recovery.rs) · [观测故障与历史回归 / Observation faults and incident regressions](unit/call_controlled/system.rs) · [上限、预算与工具配对 / Limits, budgets and tool pairing](unit/tests_call_budget.rs) · [输出采集与撤权 / Output capture and revocation](unit/tests_call_output.rs) · [备份与修复 / Backup and repair](unit/tests_call_backup.rs) |
| 字段与架构约束 / Fields and architecture | [A](unit/tests_field_a.rs) · [B](unit/tests_field_b.rs) · [C](unit/tests_field_c.rs) · [D](unit/tests_field_d.rs) · [static](unit/tests_static.rs) |
| 串行故障组 / Serialized fault groups | [pressure](unit/tests_pressure.rs) · [lockloss](unit/tests_lockloss.rs) · [调用写锁丢失 / Call writer lock loss](unit/tests_call_output.rs) |
| 公开接口回归 / Public API regressions | [correlation](correlation.rs) · [pagination](pagination.rs) · [reader_health](reader_health.rs) |

## 登记与运行 / Registration and execution

WP05 受控测试与首演预演仅使用本机回环。默认测试和 CI 运行预演。CI 核对整个库的忽略名册，只允许下列两个手动入口。不要批量运行被忽略的测试。

WP05 controlled tests and the rehearsal use loopback only. The default suite and CI run the rehearsal. CI checks that the entire library's ignored list contains exactly the two manual entry points below. Do not run ignored tests in bulk.

| 手动入口 / Manual entry point | 条件 / Conditions |
|---|---|
| `tests_call_live::t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05` | K1 真实首演需要单独授权。The K1 live trial requires separate authorization. |
| `tests_call_live::t02_02_send_save_cut_a01_steps_9_to_13_offline_k1_copy_fixture_wp05` | K1 步骤 9–13 仅离线使用私有副本，禁用供应商凭据。不可逆撤回另用全新副本。K1 steps 9–13 run offline on a private copy without provider credentials. Use a separate fresh copy for irreversible withdrawal. |

先查名册。筛选结果为空也可能成功退出。CI 检查每个顶层库内测试模块和集成目标至少有一项测试，并单独检查嵌套模块 `tests_rotation::rotation_windows`、`tests_call::recover`、`tests_call::recovery`、`tests_call::system` 和 `tests_call_output::tests_lockloss` 非空，避免父模块仍有用例时漏掉整组时序测试。按下列顺序分四阶段执行，同盘压力与失锁各自单线程运行，避免故障互相干扰。

Check registration first. A filter matching zero tests can still exit successfully. CI checks each top-level library test module and integration target for at least one case. It also checks that `tests_rotation::rotation_windows`, `tests_call::recover`, `tests_call::recovery`, `tests_call::system` and `tests_call_output::tests_lockloss` are nonempty so other tests in their parents cannot mask the loss of a timing suite. Run the four stages in order. Run disk pressure and lock loss separately, each on one thread, to keep faults isolated.

```sh
cargo build --locked
cargo test --locked --lib -- --list
cargo test --locked --test '*' -- --list

# 1. 重开 / Reopen
cargo test --locked --lib -- tests:: _a22_ _a20_ _a14_ _b01_ \
  --skip tests_pressure:: --skip tests_lockloss::

# 2. 其余库内用例、公开接口和文档 / Remaining library, integration and doc tests
cargo test --locked --lib -- --skip tests:: --skip _a22_ --skip _a20_ --skip _a14_ --skip _b01_ \
  --skip tests_pressure:: --skip tests_lockloss::
cargo test --locked --test '*'
cargo test --locked --doc

# 3. 同盘压力 / Same-disk pressure
cargo test --locked --lib -- tests_pressure:: --skip tests_lockloss:: --test-threads=1

# 4. 写锁丢失 / Writer lock loss
cargo test --locked --lib -- tests_lockloss:: --test-threads=1
```

### 单独复验时序 / Targeted timing checks

第 2 组含初读、续读，以及轮转和关闭时补写缺口的成功与失败。先核对子模块名册，再按完整名称精确运行这六项。确认实际通过六项，零忽略。

Stage 2 includes initial and continuation reads plus success and failure of gap writes at rotation and shutdown. List the child module, then select these six cases by exact name. Confirm six passed and zero ignored.

```sh
cargo test --locked --lib -- --list tests_rotation::rotation_windows::
cargo test --locked --lib -- --exact \
  tests_rotation::rotation_windows::trace_window_6741_6742_freeze_c_fixture_wp04 \
  tests_rotation::rotation_windows::trace_window_6741_6742_continuation_c_fixture_wp04 \
  tests_rotation::rotation_windows::trace_window_7720_rotate_gap_written_c_normal_wp04 \
  tests_rotation::rotation_windows::trace_window_7720_rotate_gap_failed_c_normal_wp04 \
  tests_rotation::rotation_windows::trace_window_7720_finish_gap_written_c_normal_wp04 \
  tests_rotation::rotation_windows::trace_window_7720_finish_gap_failed_c_normal_wp04
```
