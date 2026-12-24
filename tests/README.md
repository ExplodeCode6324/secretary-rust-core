# Rust 测试 / Rust tests

从仓库根目录运行。用例使用独立临时域，故障测试会中断自己的子进程或损坏自己的测试副本。保留完整模块名，避免同名用例混淆。

Run from the repository root. Tests use disposable domains. Fault tests can kill their own child processes or damage their own copies. Keep fully qualified test names to distinguish duplicate short names.

[WP04 验收清单](../docs/architecture/acceptance/decisions/WP04.zh-CN.md) · [WP04 acceptance](../docs/architecture/acceptance/decisions/WP04.en.md) · [CI](../.github/workflows/rust.yml)

[WP05 验收清单](../docs/architecture/acceptance/decisions/WP05.zh-CN.md) · [WP05 acceptance](../docs/architecture/acceptance/decisions/WP05.en.md)

[WP06 检查范围](../docs/fix/2026-12-24-issue16-wp06/coverage.zh-CN.md) · [WP06 evidence map](../docs/fix/2026-12-24-issue16-wp06/coverage.en.md)

[WP06 冻结预期](../docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md) · [WP06 test expectations](../docs/fix/2026-12-24-issue16-wp06/cases.en.md)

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
| 独立 Runtime 与工具 / Runtime and tools | [登记 / Registration](unit/tests_wp06.rs) · [受控回放 / Controlled replay](unit/wp06/control.rs) · [恢复 / Recovery](unit/wp06/recovery.rs) · [字段 / Fields](unit/wp06/fields.rs) · [准入 / Admission](unit/wp06/admission.rs) · [首演 / Trial](unit/wp06/live.rs) |
| Main 文本与恢复 / Main text and recovery | [更正回读 / Correction recall](unit/wp06/text_trial.rs) · [超窗让槽与重拟 / Capacity and replanning](unit/wp06/text_d02.rs) · [唯一提醒 / Unique local reminder](unit/wp06/text_d03.rs) · [写入保护 / Write safeguards](unit/wp06/text_write.rs) · [受理与分轮 / Admission and turns](unit/wp06/text_controls.rs) · [读页 / Pages](unit/wp06/text_paging.rs) · [故障 / Faults](unit/wp06/text_fault.rs) · [五工具 / Five tools](unit/wp06/text_bind.rs) · [实发准入 / Wire checks](unit/wp06/text_admission.rs) |
| 联验与重放 / System checks and replay | [跨轮恢复与续办 / Recovery and renewal](unit/wp06/text_continuity.rs) · [控制与公平 / Controls and fairness](unit/wp06/text_roles.rs) · [原键重放 / Key replay](unit/wp06/text_replay.rs) · [核结 / Review](unit/wp06/text_review.rs) · [未明尝试 / Uncertain attempts](unit/wp06/text_unknown.rs) · [共享状态 / Shared state](unit/wp06/text_state.rs) · [承诺 / Commitments](unit/wp06/text_promise.rs) · [诊断 / Diagnostics](unit/wp06/text_diagnostics.rs) · [字段 / Fields](unit/wp06/text_contract.rs) · [前缀 / Prefix](unit/wp06/text_prefix.rs) |
| 存储格式与回执 / Storage format and receipts | [旧域 / Legacy domains](unit/wp06/versions.rs) · [新域 / New domains](unit/wp06/storage.rs) |
| 字段与架构约束 / Fields and architecture | [A](unit/tests_field_a.rs) · [B](unit/tests_field_b.rs) · [C](unit/tests_field_c.rs) · [D](unit/tests_field_d.rs) · [static](unit/tests_static.rs) |
| 串行故障组 / Serialized fault groups | [pressure](unit/tests_pressure.rs) · [lockloss](unit/tests_lockloss.rs) · [调用写锁丢失 / Call writer lock loss](unit/tests_call_output.rs) |
| 公开接口回归 / Public API regressions | [correlation](correlation.rs) · [pagination](pagination.rs) · [reader_health](reader_health.rs) |

## 登记与运行 / Registration and execution

WP05 K1 与 WP06 a51、d01–03 和 S5 的受控预演仅用本机回环，默认测试和 CI 都运行。CI 核对整个库的忽略名册，只允许下列 19 个手动入口。不要批量运行被忽略的测试。

The default suite and CI run the WP05 K1 and WP06 a51, d01–03 and S5 rehearsals on loopback only. CI checks that the library ignores exactly the 19 manual entries below. Do not run ignored tests in bulk.

| 手动入口 / Manual entry point | 条件 / Conditions |
|---|---|
| `tests_call_live::t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05` | K1 真实首演需要单独授权。The K1 live trial requires separate authorization. |
| `tests_call_live::t02_02_send_save_cut_a01_steps_9_to_13_offline_k1_copy_fixture_wp05` | K1 步骤 9–13 仅离线使用私有副本，禁用供应商凭据。不可逆撤回另用全新副本。K1 steps 9–13 run offline on a private copy without provider credentials. Use a separate fresh copy for irreversible withdrawal. |
| `tests_wp06::versions::v1_storage_v2_fixture_refused_zero_change_c_normal_wp06` | V1 离线核验真实 v2 域与备份。用 [生成器](unit/wp06/make_v2.rs)在独立 `b9b061b` 快照制备，`SECRETARY_WP06_V2_FIXTURE` 指向其输出目录。V1 checks a v2 domain and backup offline. Use the [generator](unit/wp06/make_v2.rs) on a separate `b9b061b` snapshot. Point `SECRETARY_WP06_V2_FIXTURE` to the generated directory. |
| `tests_wp06::live::t02_05_tool_group_order_a51_advance_live_read_none_l_normal_wp06` | a51 L7 仅限获批的真实试用，先过 S0、S1 受控检查与回放。Live a51 L7 requires authorization and passing the S0 and S1 controls and replay first. |
| `tests_wp06::text_trial::m1_01_recall_d01_main_accept_correction_cold_restart_l_normal_wp06` | d01 正常入口。Use `SECRETARY_WP06_LIVE=d01-normal` for ordinary text input. |
| `tests_wp06::text_trial::m1_01_recall_d01_main_accept_correction_cold_restart_l_fixture_wp06` | d01 获权投题与观察分离。Use `SECRETARY_WP06_LIVE=d01-fixture` for separately authorized fixture input and observation. |
| `tests_wp06::text_d02::m1_02_capacity_d02_park_replan_l_normal_wp06` | d02 正常入口。Use `SECRETARY_WP06_LIVE=d02-normal` for ordinary text input. |
| `tests_wp06::text_d02::m1_02_capacity_d02_park_replan_l_fixture_wp06` | d02 独立授权。Use `SECRETARY_WP06_LIVE=d02-fixture` for the authorized fixture. |
| `tests_wp06::text_d03::m1_03_notice_d03_publish_recover_l_normal_wp06` | d03 正常入口。Use `SECRETARY_WP06_LIVE=d03-normal` for ordinary text input. |
| `tests_wp06::text_d03::m1_03_notice_d03_publish_recover_l_fixture_wp06` | d03 独立授权。Use `SECRETARY_WP06_LIVE=d03-fixture` for the authorized fixture. |
| `tests_wp06::text_promise::a43_first_commitment_approval_live_l_normal_wp06` | 首次承诺审批 / Approval for the first commitment · `SECRETARY_WP06_LIVE=a43` |
| `tests_wp06::text_promise::a46_existing_commitment_report_live_l_normal_wp06` | 已有承诺汇报 / Existing commitment report · `SECRETARY_WP06_LIVE=a46` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_clock_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-clock` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_revision_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-revision` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_crop_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-crop` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_view_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-view` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_tool_permutation_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-tool-permutation` |
| `tests_wp06::text_prefix::t02_13_prefix_history_a13_inspect_live_two_groups_none_l_normal_wp06` | 前缀对照 / Prefix pair · `SECRETARY_WP06_LIVE=a13-two-groups` |
| `tests_wp06::text_prefix::t02_14_trusted_position_a14_inspect_live_history_label_none_l_normal_wp06` | 伪历史标签 / False history label · `SECRETARY_WP06_LIVE=a14-history-label` |

**手动运行。** 仅按单个完整名称运行 `cargo test --locked --lib -- --ignored --exact "$name" --test-threads=1`，确认实际命中一项。a51 用 [L7](unit/wp06/live.rs) 的显式开关 `SECRETARY_WP06_LIVE=a51-live-read`，`SECRETARY_WP06_LIVE_DIR` 指向全新空目录（0700），`SECRETARY_WP06_KEY_FILE` 指向目录外的私有凭据文件（0600）。两者均用绝对路径。用 `SECRETARY_WP06_CANDIDATE` 记录冻结 SHA。复核原尝试后再决定如何恢复，已发未明不得重投。仅保留回环预演证据时使用 `SECRETARY_WP06_REHEARSAL_ROOT`，不传实试变量。

**Manual runs.** Select one fully qualified name with `cargo test --locked --lib -- --ignored --exact "$name" --test-threads=1` and verify exactly one test ran. For a51, [L7](unit/wp06/live.rs) uses the explicit switch `SECRETARY_WP06_LIVE=a51-live-read`. Set `SECRETARY_WP06_LIVE_DIR` to a fresh empty directory (0700) and `SECRETARY_WP06_KEY_FILE` to a private credential file outside that directory (0600). Use absolute paths for both. Record the frozen SHA in `SECRETARY_WP06_CANDIDATE`. Check the original attempt before recovery. Never resend an uncertain attempt. To retain loopback evidence alone, set `SECRETARY_WP06_REHEARSAL_ROOT` without live variables.

**d01。** 按[冻结用例](../docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md)先验 c01/07/11/17/24、H1–6、ST1–5、d04 和两条受控预演。获批后先 normal，再 fixture。每次用对应开关和上述单项命令，新建独立空域（0700），凭据文件在域外（0600）。路径必须是规范绝对路径，不得经由符号链接。必填 `SECRETARY_WP06_CANDIDATE` 与 `SECRETARY_WP06_TEST_REV`，分别标识候选和用例版本。逐次核两组原文退出、冷开、读前无泄题、主动列举与读页、下一请求中的两份依据、正式采用更正、禁令及未决事项。远端历史未排除或已泄题时记不可判。

**d01.** Run c01/07/11/17/24, H1–6, ST1–5, d04 and both controlled rehearsals per the [frozen cases](../docs/fix/2026-12-24-issue16-wp06/cases.en.md). With approval, run normal first and fixture second. For each, use its switch, the single-test command above and a fresh empty isolated directory (0700) with the credential file outside (0600). Use canonical absolute paths without symlinks. Required candidate and test revision labels are `SECRETARY_WP06_CANDIDATE` and `SECRETARY_WP06_TEST_REV`. Check eviction of both sources, cold reopen, no pre-read disclosure, autonomous listing and page access, both sources in the next request, adoption of the correction, the prohibition and the open issue. Disclosure or unresolved remote history makes the result inconclusive.

**d02。** 用 `cargo test --locked --offline --lib -- tests_wp06::text_d02::` 复核两种配置的回环、重拟守卫、并发和交接前后中断。获批后沿用 d01 的独立目录、凭据和两项版本标签要求，按表中开关逐条运行 normal 和 fixture。核对 A 超窗零发送、B 先答、切窗不自动恢复、显式同轮重拟和唯一发布。Cargo 的离线选项仅限制依赖下载。

**d02.** Use `cargo test --locked --offline --lib -- tests_wp06::text_d02::` to check both rehearsals, replan guards, concurrent decisions and interruptions on either side of the handoff. Once authorized, follow the d01 requirements for separate directories, credentials and both revision labels. Use the switches above to run normal and fixture individually. Verify zero sends for oversized A, B answering first, no automatic resumption when the window changes, explicit replanning on the same turn and a single publication. Cargo offline mode only constrains dependency downloads.

**d03。** 用 `cargo test --locked --offline --lib -- tests_wp06::text_d03:: tests_wp06::text_write::` 验两种回环、审批和失写恢复。先验五工具绑定、受理回滚与回执，再沿用 d01 的路径、授权与两项版本标签要求，逐条实试 normal、fixture。只中断已提交本地通知、尚未交回执的测试子进程。核对原键、首次时间、唯一批准消费、一份未读通知和后续推进。原域保留查证，不得重跑。

**d03.** Run `cargo test --locked --offline --lib -- tests_wp06::text_d03:: tests_wp06::text_write::` for both rehearsals, approval and recovery from write failure. Verify five-tool bindings, admission rollback and receipts before running normal and fixture separately under the d01 path, authorization and revision requirements. Interrupt only the test child after local publication commits and before the receipt returns. Verify the original key and time, a single approval consumption, one unread notice and further progress. Preserve the original domain for inspection without replaying the trial.

**S5。** 先用 `cargo test --locked --offline --lib -- tests_wp06::text_promise:: tests_wp06::text_prefix::` 跑回环与拒绝对照。沿用 d01 路径与版本标签要求，每个手动入口用独立目录。a46 单独以回环建立已接受承诺，只有汇报轮实发。历史与两组工具在各自隔离域准备，只有目标请求实发。依次核 a43 首承诺的实际批准与接受回执、a46 已有承诺的原回执与正式汇报，再跑 a13 六对及 a14 一次。每对取两个独立许可。a50 复用相同请求，缺失计量保留 UNKNOWN。第一臂返回后先核已保存状态、响应身份、完整原生流、无额外推理和原件落盘，任一失败都要保留首错并停发。第二臂与 a14 同样核验。某一臂中断时先查原尝试，不能整对重发。

**S5.** Run `cargo test --locked --offline --lib -- tests_wp06::text_promise:: tests_wp06::text_prefix::` for loopback and rejection checks first. Use d01 path and revision requirements with a fresh directory per manual entry. For a46 only the reporting turn goes live after controlled acceptance. For the prefix comparisons, isolated setup builds history and any tool groups on loopback. Only the target probes go live. Check a43 approval and acceptance for the first commitment, then the existing receipt and published report in a46. Run the six a13 pairs with separate permits and the single a14 probe. Reuse these requests for a50. Missing metrics remain UNKNOWN. Before sending the second arm, check Saved state, returned identity, complete native stream, absence of unexpected reasoning and durable evidence. Preserve the first failure and stop. Apply the same checks to the second arm and a14. If an arm stops, check the original attempt before recovery. Never resend the pair.

**分组。** 先查名册，空筛选也可能成功退出。CI 检查顶层测试模块、集成目标和指定子模块，包括 `tests_rotation::rotation_windows`、`tests_call::recover`、`tests_call::recovery`、`tests_call::system`、`tests_call_output::tests_lockloss`，以及 `tests_wp06` 的 control、versions、storage、recovery、admission、live、fields、text_trial、text_admission、text_controls、text_bind、text_paging、text_fault、text_d02、text_d03、text_write、text_continuity、text_roles、text_replay、text_review、text_unknown、text_state、text_promise、text_diagnostics、text_contract 和 text_prefix。另核对 `tests_static` 下的 a51 独立依赖检查。第一组以 WP04 模块及用例前缀选取重开测试，避免跨包编号重名。核对分组时在每条库内命令的 `--` 后加 `--list`，仅取 `: test` 行，四份名册拼接排序后须与全库名册一致，WP06 当前均在第二组。第三、四组分开单线程运行。

**Groups.** Check discovery first. Empty filters can exit successfully. CI checks top-level modules, integration targets and the nested suites `tests_rotation::rotation_windows`, `tests_call::recover`, `tests_call::recovery`, `tests_call::system`, `tests_call_output::tests_lockloss` and control, versions, storage, recovery, admission, live, fields, text_trial, text_admission, text_controls, text_bind, text_paging, text_fault, text_d02, text_d03, text_write, text_continuity, text_roles, text_replay, text_review, text_unknown, text_state, text_promise, text_diagnostics, text_contract and text_prefix under `tests_wp06`. CI also checks the a51 dependency boundary case under `tests_static`. Stage 1 selects WP04 reopen cases by module and test prefix to avoid case ID collisions across packages. To check the groups, add `--list` after `--` in each library command. The sorted concatenation of all four rosters (only `: test` rows) must match the full sorted library roster. WP06 currently belongs to stage 2. Run stages 3 and 4 separately on a single thread each.

```sh
cargo build --locked
cargo test --locked --lib -- --list
cargo test --locked --lib -- --ignored --list
cargo test --locked --test '*' -- --list

# 1. 重开 / Reopen
cargo test --locked --lib -- tests:: tests_store::t01_05_commit_unknown_a20_ \
  tests_withdraw::t01_02_intent_route_target_rev_a14_ tests_log::t06_01_utf8_offsets_b01_ \
  --skip tests_pressure:: --skip tests_lockloss::

# 2. 其余库内用例、公开接口和文档 / Remaining library, integration and doc tests
cargo test --locked --lib -- --skip tests:: --skip tests_store::t01_05_commit_unknown_a20_ \
  --skip tests_withdraw::t01_02_intent_route_target_rev_a14_ --skip tests_log::t06_01_utf8_offsets_b01_ \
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
