# Rust 测试 / Rust tests

从仓库根目录运行。用例使用独立临时域，故障测试会中断自己的子进程或损坏自己的测试副本。保留完整模块名，避免同名用例混淆。

Run from the repository root. Tests use disposable domains. Fault tests can kill their own child processes or damage their own copies. Keep fully qualified test names to distinguish duplicate short names.

[WP04 验收清单](../docs/architecture/acceptance/decisions/WP04.zh-CN.md) · [WP04 acceptance](../docs/architecture/acceptance/decisions/WP04.en.md) · [CI](../.github/workflows/rust.yml)

## 去哪里添加用例 / Where to add tests

- **库内用例 / Library tests** — 在 `unit/` 复用现有模块。新文件按 `tests_<topic>.rs` 命名，在 [src/lib.rs](../src/lib.rs) 以 `#[cfg(test)]`、`#[path]` 和同名模块登记。这里也包含真实文件、进程和恢复测试。

  Extend an existing module in `unit/`. Register a new `tests_<topic>.rs` in [src/lib.rs](../src/lib.rs) under its own name using `#[cfg(test)]` and `#[path]`. These modules also exercise real files, processes and recovery.
- **公开接口 / Public API** — 每个 `tests/*.rs` 文件是 Cargo 自动发现的独立测试目标，调用正常构建的库。共享辅助文件放在子目录，避免生成空测试目标。

  Cargo discovers each `tests/*.rs` as a separate target linked to the normal library. Keep shared helpers in subdirectories so they do not become empty test targets.

| 范围 / Scope | 模块或入口 / Modules or targets |
|---|---|
| 重开与中断 / Reopen and interruption | [tests](unit/tests.rs) · [support](unit/support.rs) · [probe](unit/probe.rs) |
| 存储、原件、损坏与备份 / Storage, originals, damage and backup | [store](unit/tests_store.rs) · [cas](unit/tests_cas.rs) · [damage](unit/tests_damage.rs) · [backup](unit/tests_backup.rs) |
| 日志、分页与撤回 / Logs, paging and withdrawal | [log](unit/tests_log.rs) · [pages](unit/tests_pages.rs) · [withdraw](unit/tests_withdraw.rs) |
| 队列、诊断与观测 / Queue, diagnostics and observation | [queue](unit/tests_queue.rs) · [diag](unit/tests_diag.rs) · [trace](unit/tests_trace.rs) · [rotation](unit/tests_rotation.rs) |
| 字段与架构约束 / Fields and architecture | [A](unit/tests_field_a.rs) · [B](unit/tests_field_b.rs) · [C](unit/tests_field_c.rs) · [D](unit/tests_field_d.rs) · [static](unit/tests_static.rs) |
| 串行故障组 / Serialized fault groups | [pressure](unit/tests_pressure.rs) · [lockloss](unit/tests_lockloss.rs) |
| 公开接口回归 / Public API regressions | [correlation](correlation.rs) · [pagination](pagination.rs) · [reader_health](reader_health.rs) |

## 登记与运行 / Registration and execution

先查名册。筛选结果为空也可能成功退出。CI 逐模块和逐集成目标检查至少有一项测试。按下列顺序分四阶段执行，同盘压力与失锁各自单线程运行，避免故障互相干扰。

Check registration first. A filter matching zero tests can still exit successfully. CI checks each test module and integration target for at least one case. Run the four stages in order. Run disk pressure and lock loss separately, each on one thread, to keep faults isolated.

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
