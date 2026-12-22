# 逐族排期 / Schedule by family

[验收与分工](index.zh-CN.md) · [Acceptance and roles](index.en.md) · [WP04 中文](decisions/WP04.zh-CN.md) · [WP04 English](decisions/WP04.en.md) · [WP05 中文](decisions/WP05.zh-CN.md) · [WP05 English](decisions/WP05.en.md) · [WP06 中文](decisions/WP06.zh-CN.md) · [WP06 English](decisions/WP06.en.md)

[WP02 v7](https://github.com/ExplodeCode6324/secretary-rust-core/tree/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture) · 284 families · **NOT_TESTED**

04–15 全队列验收设计定版。另见[后续执行规则](decisions/Series.zh-CN.md)和[升级](decisions/Upgrade.zh-CN.md)。两种语言共用一张归属表，防止变更不同步。点编号或 EN 进入对应套表，按稳定 ID 查原行。依次验可达部分，末项收齐全行证据。04+ 每个模块接入或改动都验，upgrade 由首次真实格式升级的 Issue 补测。判断位置含内部观察点，从正常入口触达。测试词根与各批清单的结构化列关联。逐阶段报告证据。

Acceptance design finalized for 04–15. See [later execution rules](decisions/Series.en.md) and [upgrade](decisions/Upgrade.en.md). One bilingual table keeps assignments synchronized. Follow the ID or EN to the suite and look up the stable ID. Check reachable parts in order and collect evidence for the whole row at the final stage. Repeat 04+ at every module addition or change. The first real format upgrade Issue owns upgrade. Reach internal observation points through normal callers. Join stems to each stage’s structured manifest columns. Keep evidence separate by stage.

## T01 · 13

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T01-01](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | append | `replay` |
| [T01-02](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | append | `intent_route_target_rev` |
| [T01-03](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | append | `publish_cut` |
| [T01-04](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | append | `tx_cut` |
| [T01-05](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | receipt | `commit_unknown` |
| [T01-06](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 07 | log.read | `object_fault` |
| [T01-07](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 07 | backup | `concurrent_manifest` |
| [T01-08](foundation.zh-CN.md) · [EN](foundation.en.md) | 07 → 15 | restore | `takeover_fence` |
| [T01-09](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | sync | `reconnect_scope` |
| [T01-10](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 | Store.open | `format_floor` |
| [T01-11](foundation.zh-CN.md) · [EN](foundation.en.md) | upgrade | Store.open | `activation_cut` |
| [T01-12](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 05 → 07 | Store.read | `wire_closure` |
| [T01-13](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 05 → 07 | Store.read | `graph_fault_send_state` |

## T02 · 18

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T02-01](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | prepare | `slot_limits_age` |
| [T02-02](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | save | `send_save_cut` |
| [T02-03](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | begin_send | `rejection_retry` |
| [T02-04](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | lookup | `partial_uncertain` |
| [T02-05](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | save → advance | `tool_group_order` |
| [T02-06](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 | advance | `second_tool_approval` |
| [T02-07](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | settings.activate | `switch_cut` |
| [T02-08](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 08 | turn.resume | `quota_19_20_21` |
| [T02-09](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 08 | advance | `auto_renew_guard` |
| [T02-10](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 08 → 12a | advance | `slot_fairness` |
| [T02-11](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 08 → 12a | prepare | `timeout_per_role` |
| [T02-12](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 08 | advance | `renew_policy` |
| [T02-13](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | inspect | `prefix_history` |
| [T02-14](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | inspect | `trusted_position` |
| [T02-15](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | begin_send | `binding_drift` |
| [T02-16](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | call.renew | `expired_step` |
| [T02-17](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | call.renew | `predecessor_chain` |
| [T02-18](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 | call.renew | `authority_race` |

## T03 · 15

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T03-01](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | Context | `crop_modes` |
| [T03-02](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | Context | `safe_guard` |
| [T03-03](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 12a | Context | `health_matrix` |
| [T03-04](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12a | Context | `recheck_generation` |
| [T03-05](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12a | Context | `checkpoint_debt` |
| [T03-06](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12a | log.withdraw | `dependencies` |
| [T03-07](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12a → 12b | Context | `disabled_vs_hung` |
| [T03-08](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | Context | `count_once` |
| [T03-09](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 08 | Context | `boot_threshold_race` |
| [T03-10](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | settings.activate | `threshold_config` |
| [T03-11](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | begin_send | `source_drift` |
| [T03-12](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12a | Context | `overlapping_ranges` |
| [T03-13](foundation.zh-CN.md) · [EN](foundation.en.md) | 12a | Context | `settlement_order` |
| [T03-14](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | turn.replan | `closure_order` |
| [T03-15](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12b | Context | `concurrent_rebase` |

## T04 · 15

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T04-01](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Maintenance | `invalid_segment` |
| [T04-02](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Maintenance | `publish_cut` |
| [T04-03](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Maintenance | `required_optional` |
| [T04-04](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Maintenance | `quota_race` |
| [T04-05](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | maintenance.reauthorize | `bounded_retry` |
| [T04-06](memory.zh-CN.md) · [EN](memory.en.md) | 12b | Alignment | `unlinked_change` |
| [T04-07](memory.zh-CN.md) · [EN](memory.en.md) | 12b | SoftReset | `readiness` |
| [T04-08](memory.zh-CN.md) · [EN](memory.en.md) | 12b | SoftReset | `idle_race` |
| [T04-09](memory.zh-CN.md) · [EN](memory.en.md) | 12a | Maintenance | `independent_segments` |
| [T04-10](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Maintenance | `debt_credit` |
| [T04-11](memory.zh-CN.md) · [EN](memory.en.md) | 12a | Maintenance | `frozen_overlap` |
| [T04-12](memory.zh-CN.md) · [EN](memory.en.md) | 12a | Maintenance | `tx_withdrawal` |
| [T04-13](memory.zh-CN.md) · [EN](memory.en.md) | 12b | SoftReset | `partial_settlement` |
| [T04-14](memory.zh-CN.md) · [EN](memory.en.md) | 12b | Alignment | `incremental_tail` |
| [T04-15](memory.zh-CN.md) · [EN](memory.en.md) | 12b | Alignment | `periodic_rescan` |

## T05 · 7

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T05-01](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | encode | `effective_limit` |
| [T05-02](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | limits | `model_shapes` |
| [T05-03](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | encode | `reasoning_reserve` |
| [T05-04](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | encode | `envelope_cost` |
| [T05-05](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 | Context | `split_reference` |
| [T05-06](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | lookup | `capacity_vs_unknown` |
| [T05-07](foundation.zh-CN.md) · [EN](foundation.en.md) | 05 → 06 → 07 | prepare | `signed_usable` |

## T06 · 6

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T06-01](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | log.read | `utf8_offsets` |
| [T06-02](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | log.list | `empty_progress` |
| [T06-03](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | log.read | `cursor_binding` |
| [T06-04](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | log.read | `crop_reopen` |
| [T06-05](foundation.zh-CN.md) · [EN](foundation.en.md) | 04 → 06 → 07 | log.read → begin_read | `policy_each_page` |
| [T06-06](foundation.zh-CN.md) · [EN](foundation.en.md) | 06 → 07 → 12b | advance | `group_reset` |

## T07 · 9

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T07-01](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 → 09 | commit_local → Action | `permit_effect_cut` |
| [T07-02](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | action.verify | `late_possible` |
| [T07-03](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | action.verify | `process_effect` |
| [T07-04](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Scope | `alias_lock_order` |
| [T07-05](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | execution.discontinue | `evidence_fence` |
| [T07-06](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 → 10 | Action | `independent_due` |
| [T07-07](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 | settings.activate | `strict_union` |
| [T07-08](operations.zh-CN.md) · [EN](operations.en.md) | 06 | conscious_update | `acceptance_cut` |
| [T07-09](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Action | `edit_preimage` |

## T08 · 3

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T08-01](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | log.list | `task_attempts` |
| [T08-02](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | log.read | `executor_offline` |
| [T08-03](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | log.read | `history_gap` |

## T09 · 15

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T09-01](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 → 11 | Executor | `route_policy` |
| [T09-02](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 → 09 → 12a | Main → Executor | `role_tools` |
| [T09-03](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Execution | `proof_by_goal` |
| [T09-04](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Executor | `start_outcome` |
| [T09-05](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | task.control | `capability_matrix` |
| [T09-06](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | task.control | `late_control` |
| [T09-07](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Execution | `question_identity` |
| [T09-08](operations.zh-CN.md) · [EN](operations.en.md) | 09 → 11 | Executor | `live_route` |
| [T09-09](operations.zh-CN.md) · [EN](operations.en.md) | 09 → 11 | Executor | `binding_challenge` |
| [T09-10](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 → 09 | begin_read | `read_capability` |
| [T09-11](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 → 09 | finish_read | `authority_drift` |
| [T09-12](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 08 → 09 | finish_read | `deadline_race` |
| [T09-13](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | begin_read | `mixed_effect` |
| [T09-14](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 09 | Action | `edit_parity` |
| [T09-15](operations.zh-CN.md) · [EN](operations.en.md) | 11 → 15 | Executor | `headless_credentials` |

## T10 · 5

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T10-01](operations.zh-CN.md) · [EN](operations.en.md) | 10 | Scheduler | `activation_bounds` |
| [T10-02](operations.zh-CN.md) · [EN](operations.en.md) | 10 | Scheduler | `clock_transition` |
| [T10-03](operations.zh-CN.md) · [EN](operations.en.md) | 10 | Scheduler | `predicate_freshness` |
| [T10-04](operations.zh-CN.md) · [EN](operations.en.md) | 10 | Scheduler | `occurrence_cut` |
| [T10-05](operations.zh-CN.md) · [EN](operations.en.md) | 10 | schedule.resolve | `overlap_miss` |

## T11 · 11

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T11-01](memory.zh-CN.md) · [EN](memory.en.md) | 06 | conscious_update | `draft_vs_accept` |
| [T11-02](memory.zh-CN.md) · [EN](memory.en.md) | 08 → 09 → 12a | conscious.resolve | `proof_grade` |
| [T11-03](memory.zh-CN.md) · [EN](memory.en.md) | 06 → 12a | conscious.resolve | `release_revision` |
| [T11-04](memory.zh-CN.md) · [EN](memory.en.md) | 12a | Work | `decay_clock` |
| [T11-05](memory.zh-CN.md) · [EN](memory.en.md) | 12a | Excerpt | `span_reclaim` |
| [T11-06](memory.zh-CN.md) · [EN](memory.en.md) | 11 | world.decide | `bitemporal` |
| [T11-07](memory.zh-CN.md) · [EN](memory.en.md) | 11 | world.decide | `admission` |
| [T11-08](memory.zh-CN.md) · [EN](memory.en.md) | 11 → 15 | World | `entity_credentials` |
| [T11-09](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Context | `combined_loss` |
| [T11-10](memory.zh-CN.md) · [EN](memory.en.md) | 06 → 12b | conscious_update | `backfill_discovery` |
| [T11-11](memory.zh-CN.md) · [EN](memory.en.md) | 12a → 12b | Work | `fulfillment_dispute` |

## T12 · 5

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T12-01](memory.zh-CN.md) · [EN](memory.en.md) | 04 → 07 → 12a → 14 | evidence.list | `cardinality` |
| [T12-02](memory.zh-CN.md) · [EN](memory.en.md) | 04 → 07 → 14 | evidence.list | `broken_page` |
| [T12-03](memory.zh-CN.md) · [EN](memory.en.md) | 05 → 07 → 14 | save | `usage_frames` |
| [T12-04](memory.zh-CN.md) · [EN](memory.en.md) | 05 → 07 → 14 | save | `candidate_denominator` |
| [T12-05](memory.zh-CN.md) · [EN](memory.en.md) | 04 → 06 → 07 → 08 | log.list | `mutable_snapshot` |

## T13 · 5

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T13-01](memory.zh-CN.md) · [EN](memory.en.md) | 07 → 10 → 12a → 13 | diagnose | `idle_poll` |
| [T13-02](memory.zh-CN.md) · [EN](memory.en.md) | 07 → 11 → 12a → 13 | Supervisor | `progress_probe` |
| [T13-03](memory.zh-CN.md) · [EN](memory.en.md) | 11 → 12a → 13 | Index | `generation_gap` |
| [T13-04](memory.zh-CN.md) · [EN](memory.en.md) | 06 → 08 → 12a → 13 | advance | `queue_opportunity` |
| [T13-05](memory.zh-CN.md) · [EN](memory.en.md) | 04 → 07 → 13 | Store | `wal_progress` |

## T14 · 4

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [T14-01](operations.zh-CN.md) · [EN](operations.en.md) | 06 | master_notify | `local_replay` |
| [T14-02](operations.zh-CN.md) · [EN](operations.en.md) | 06 → 07 → 10 | notification.acknowledge | `display_read` |
| [T14-03](operations.zh-CN.md) · [EN](operations.en.md) | 10 | Scheduler | `timer_cancel` |
| [T14-04](operations.zh-CN.md) · [EN](operations.en.md) | 08 → 10 | main.accept | `non_master` |

## A1 · 33

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [A1-01](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Action | `input_frontier` |
| [A1-02](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 10 | Action | `pause_before_permit` |
| [A1-03](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Action | `creation_unknown` |
| [A1-04](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Scope | `disjoint` |
| [A1-05](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Action | `hole_or_lag` |
| [A1-06](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | input.review | `multi_target` |
| [A1-07](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 12b | Action | `unresolved_interval` |
| [A1-08](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | input.review | `invalidation_cut` |
| [A1-09](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Action | `phantom_input` |
| [A1-10](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `late_correction` |
| [A1-11](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | advance | `before_tool` |
| [A1-12](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 09 | Executor | `grouped_start` |
| [A1-13](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | task.control | `effectful_control` |
| [A1-14](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `version_drift` |
| [A1-15](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `permission_guard` |
| [A1-16](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 → 09 | Action | `strict_approval` |
| [A1-17](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Scope | `conflicting_resources` |
| [A1-18](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `condition_drift` |
| [A1-19](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 09 → 11 | Executor | `account_rebinding` |
| [A1-20](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Executor | `conditional_write` |
| [A1-21](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 10 | Main.assess | `delegation_atomicity` |
| [A1-22](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 10 | Main.assess | `question_negation` |
| [A1-23](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Main.assess | `casual_review` |
| [A1-24](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Main.assess | `invalid_units` |
| [A1-25](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Main.assess | `deferred_free_text` |
| [A1-26](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Main.assess | `partial_application` |
| [A1-27](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | input.review | `disposition_race` |
| [A1-28](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Main.assess | `local_independence` |
| [A1-29](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 → 09 | begin_read | `pure_or_mixed` |
| [A1-30](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 | conscious_update | `first_approval` |
| [A1-31](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Main.assess | `span_identity` |
| [A1-32](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 | Action | `unresolved_guard` |
| [A1-33](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 → 08 → 09 | log.read → action.verify | `mitigation_only` |

## A2 · 37

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [A2-01](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `one_shot` |
| [A2-02](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `semantic_duplicate` |
| [A2-03](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `key_replay` |
| [A2-04](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Task | `rename_route` |
| [A2-05](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `revision_not_grant` |
| [A2-06](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `independent_authority` |
| [A2-07](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `explicit_increment` |
| [A2-08](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `forged_item` |
| [A2-09](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `reservation_race` |
| [A2-10](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `rollback_batch` |
| [A2-11](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 → 15 | Action | `lost_receipt` |
| [A2-12](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | action.verify | `release_guard` |
| [A2-13](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Task | `mixed_effects` |
| [A2-14](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Task | `delivery_grade` |
| [A2-15](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Task | `cancel_remainder` |
| [A2-16](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `period_identity` |
| [A2-17](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `schedule_rebind` |
| [A2-18](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `revision_bounds` |
| [A2-19](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `work_deadline` |
| [A2-20](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `pending_overlap` |
| [A2-21](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `local_time` |
| [A2-22](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 10 | Scheduler | `wake_race` |
| [A2-23](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `continuation_identity` |
| [A2-24](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `source_alias` |
| [A2-25](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 11 | Task | `recipient_items` |
| [A2-26](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `restated_intent` |
| [A2-27](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 | Task | `predecessor_selection` |
| [A2-28](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 | master_notify | `same_basis` |
| [A2-29](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 | master_notify | `independent_conditions` |
| [A2-30](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 | master_notify | `additional_notice` |
| [A2-31](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 06 | master_notify | `approval_cut` |
| [A2-32](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `draft_sequence` |
| [A2-33](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `edit_guard` |
| [A2-34](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `edit_race` |
| [A2-35](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | action.verify | `edit_uncertain` |
| [A2-36](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Execution | `partial_edits` |
| [A2-37](dispatch.zh-CN.md) · [EN](dispatch.en.md) | 08 → 09 | Action | `irreversible_disguise` |

## A3 · 24

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [A3-01](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `activate_vs_replan` |
| [A3-02](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `ownership` |
| [A3-03](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `active_pointer` |
| [A3-04](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `material_guard` |
| [A3-05](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `command_cut` |
| [A3-06](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `send_race` |
| [A3-07](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `uncertain_attempt` |
| [A3-08](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `saved_result` |
| [A3-09](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.replan | `pending_dependencies` |
| [A3-10](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | advance | `turn_local_group` |
| [A3-11](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | advance | `protocol_gap` |
| [A3-12](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 → 12b | turn.replan | `correction_reset` |
| [A3-13](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.end | `capacity_cut` |
| [A3-14](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 → 08 | turn.end | `residual_owner` |
| [A3-15](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | turn.end | `replan_race` |
| [A3-16](continuation.zh-CN.md) · [EN](continuation.en.md) | 05 → 06 → 07 | encode | `limit_edges` |
| [A3-17](continuation.zh-CN.md) · [EN](continuation.en.md) | 05 → 06 → 07 | encode | `invalid_reserve` |
| [A3-18](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 | conscious_update | `approval_states` |
| [A3-19](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 | master_notify | `notice_identity` |
| [A3-20](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | sync | `preview_visibility` |
| [A3-21](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | sync | `acceptance_publish_cut` |
| [A3-22](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 07 | Main.assess | `concurrent_refusal` |
| [A3-23](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 08 | Main.assess | `unicode_units` |
| [A3-24](continuation.zh-CN.md) · [EN](continuation.en.md) | 06 → 08 | Main.assess | `repair_limits` |

## A4 · 21

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [A4-01](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Execution | `waiting_feedback` |
| [A4-02](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Execution | `heartbeat` |
| [A4-03](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Execution | `feedback_cut` |
| [A4-04](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `link_cut` |
| [A4-05](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `duplicate_push` |
| [A4-06](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `question_key` |
| [A4-07](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | task.control | `native_identity` |
| [A4-08](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `superseded_before` |
| [A4-09](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | task.control | `superseded_after` |
| [A4-10](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | task.control | `reply_guard` |
| [A4-11](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | task.control | `answer_race` |
| [A4-12](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | task.control | `uncertain_delivery` |
| [A4-13](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `revoked_display` |
| [A4-14](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Task | `partial_evidence` |
| [A4-15](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `final_replay` |
| [A4-16](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Main | `slot_unavailable` |
| [A4-17](continuation.zh-CN.md) · [EN](continuation.en.md) | 10 → 12b | Main → SoftReset | `idle_activity` |
| [A4-18](continuation.zh-CN.md) · [EN](continuation.en.md) | 12b | SoftReset | `conflict_defer` |
| [A4-19](continuation.zh-CN.md) · [EN](continuation.en.md) | 08 → 09 | Execution | `local_clarification` |
| [A4-20](continuation.zh-CN.md) · [EN](continuation.en.md) | 12b | SoftReset | `isolated_reply` |
| [A4-21](continuation.zh-CN.md) · [EN](continuation.en.md) | 12b | SoftReset | `isolation_guard` |

## FX · 34

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [FX-01](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | Store | `profile_isolation` |
| [FX-02](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 06 → 07 | Grant → Client | `role_separation` |
| [FX-03](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 06 → 07 | receipt | `disconnect_key` |
| [FX-04](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 | Main | `independent_turns` |
| [FX-05](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 → 08 | sync | `answer_kind` |
| [FX-06](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 | sync | `cutoff` |
| [FX-07](fixture.zh-CN.md) · [EN](fixture.en.md) | 04+ | Decision | `guard_result` |
| [FX-08](fixture.zh-CN.md) · [EN](fixture.en.md) | 04+ | Decision | `commit_boundary` |
| [FX-09](fixture.zh-CN.md) · [EN](fixture.en.md) | 04+ | Attempt | `retry_chain` |
| [FX-10](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 → 12b | log.read | `use_chain` |
| [FX-11](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | evidence.list | `page_integrity` |
| [FX-12](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 → 15 | evidence.list | `reconnect_epoch` |
| [FX-13](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 → 13 | Store | `sink_failure` |
| [FX-14](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | Coverage | `completeness` |
| [FX-15](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | evidence.list | `revoked_view` |
| [FX-16](fixture.zh-CN.md) · [EN](fixture.en.md) | 04+ | Detail | `secret_markers` |
| [FX-17](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 → 13 | diagnose | `reader_overhead` |
| [FX-18](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 → 08 | sync | `observer_toggle` |
| [FX-19](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 05 → 06 → 07 | Grant → Client | `capability_separation` |
| [FX-20](fixture.zh-CN.md) · [EN](fixture.en.md) | 05 → 06 → 07 | save | `output_provenance` |
| [FX-21](fixture.zh-CN.md) · [EN](fixture.en.md) | 04+ | Detail | `dependency_closure` |
| [FX-22](fixture.zh-CN.md) · [EN](fixture.en.md) | 06 → 07 | sync | `answer_pages` |
| [FX-23](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | Supervisor | `independent_sink` |
| [FX-24](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `segment_edges` |
| [FX-25](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `utc_restart` |
| [FX-26](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `frame_edges` |
| [FX-27](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `segment_cut` |
| [FX-28](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `retention` |
| [FX-29](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 13 | Store | `correlated_loss` |
| [FX-30](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 | Store | `manifest_damage` |
| [FX-31](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 | Store | `gap_overflow` |
| [FX-32](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 → 13 | Store | `free_space` |
| [FX-33](fixture.zh-CN.md) · [EN](fixture.en.md) | 04 → 07 → 13 | Store | `budget_race` |
| [FX-34](fixture.zh-CN.md) · [EN](fixture.en.md) | 07 → 13 | evidence.list | `slow_reader` |

## XG · 4

| 中文 · English | WP | 判断位置 / Decision site | 测试词根 / Test stem |
|---|---|---|---|
| [XG-01](index.zh-CN.md) · [EN](index.en.md) | 13 | Supervisor | `combined_faults` |
| [XG-02](index.zh-CN.md) · [EN](index.en.md) | 12b → 14 | Benchmark | `paired_ablation` |
| [XG-03](index.zh-CN.md) · [EN](index.en.md) | 05 → 06 → 14 | inspect | `prefix_cost` |
| [XG-04](index.zh-CN.md) · [EN](index.en.md) | 15 | restore | `takeover` |
