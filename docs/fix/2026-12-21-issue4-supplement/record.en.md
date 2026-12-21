# WP02 v7 · Disposition and handoff

[中文](record.zh-CN.md) · [Plan](plan.en.md) · [#4 addendum][i] · [WP03 #5][w] · [Candidate and review][pr]

Local and remote main both matched 8addee0316c7bff0ed76949e66a19d1e44d60270 at start. Compared the 2026-12-21 addendum in #4 to merged v6. A, B and R on the left identify addendum items separately from test families on the right. These are decisions and implementation targets. The [architecture](../../architecture/README.en.md) governs behavior.

| #4 | Assessment and owner | Acceptance |
|---|---|---|
| A1 | Preserve legacy stable layout and remove dynamic header fallback. [Provider](../../architecture/modules/provider.en.md) inspects real encoding | WP05–WP06 · T02-13–15, XG-03 |
| A2 | Specify shared-window closure order and conflict recomputation in [Context](../../architecture/modules/context.en.md). No stale replacement | WP06–WP07 · T03-14–15 |
| A3 | Single [Work](../../architecture/modules/conscious-work.en.md) entry. Distinguish draft, acceptance, publication and later registration | WP06 · A3-18, A3-20–21, T11-10 |
| A4 | [Main](../../architecture/modules/main.en.md) binds whole originals and stable units. Resolve meaning in the same turn | WP06, WP08 · A3-23–24, A1-31 |
| A5 | [Log writer](../../architecture/system/persistence.en.md) checks headroom per batch. Keep originals. Races can still exhaust storage | WP04 · FX-32–33 |
| A6 | [Store](../../architecture/contracts/fields-store.en.md) separates versions from physical reads and logical requests from storage layout | WP04–WP07 · T01-12–13, T12-05, T13-05, FX-34 |
| B2 | Keep forced-crop health gates. Test sufficient and insufficient safe exits | WP06, WP12 · T03-03, T03-07 |
| B4 | [Soft reset](../../architecture/modules/soft-reset.en.md) isolates only resumable questions | WP12 · A4-20–21 |
| B7 | Keep incremental and periodic [alignment](../../architecture/modules/alignment.en.md) distinct | WP12 · T04-14–15 |
| B8 | Keep scoped holds. Clarify reconciliation, containment, reads and human resolution | WP06, WP08 · A1-31–33 |
| B10 | Preserve pending work. Disabled maintenance alone cannot block independent sends | WP06, WP12 · T03-07, T04 |
| B12b | [World](../../architecture/modules/world.en.md) degrades locally on credential failure. Select backend at deployment | WP11, WP15 · T11-08, T09-15 |
| R1 | [Task](../../architecture/modules/task.en.md) reserves outcomes and checks each edit. Deduplicate sends separately | WP08–WP09 · A2-32–37, T07-09, T09-14 |
| R2 | Only explicit Master call.renew for proven unsent expiry | WP05–WP06 · T02-16–18 |
| R3 | Separate turns for independent inputs. Refusal ends only its own turn | WP06 · A3-22, FX-04 |
| R4 | Rust format compatibility and activation. Test interruption upon first real migration | WP04 · T01-10–11 |
| R5 | Preserve Fulfilled history and link a sourced dispute review | WP12 · T11-11 |

## Checks and remaining scope

Compared main-loop.ts, turn-context.ts, #123 stability tests and Stage E evidence at legacy main 6b12f725 and frozen 0fd78858. Checked write preimages, uncertain effects and recovery. Legacy behavior supplies precedents. New counterexamples remain design analysis. Recomputed 89.36%, 5.76%, 51.84% and about 127× from [WP01](../../audit/performance.en.md) denominators. See [interpretation](../../architecture/contracts/measurement.en.md).

Persistence review focuses on decisions that cannot be inferred. Store owns format activation, Context closure order, Call renewal decisions and predecessors, Main the intake set and Work actual acceptance and dispute responsibility. Recover from the version, event and receipt contracts in each chapter. Assembly trials, notice acknowledgment and WAL diagnostics add no business authority.

Claude Code advice and independent then consolidated agy review passed the plan. Applied feedback on B8 ownership, R4 recovery, denominators and translations. Integration removed a duplicate acceptance in an intermediate diagram and completed record links. Check bilingual lines, fields, diagrams, links, JSON, consecutive IDs, legacy mappings and git diff --check. 44 architecture pairs, 22 modules, 36 Mermaid diagrams, 244 → 284 candidate families. See PR for the exact revision and final review.

Keep #4 closed. #5 expands the [index](../../architecture/acceptance/index.en.md) into predicates, real entry points, protection and recovery. Product, live prefix checks, online outcomes, shared-disk failures, migrations and deployment remain NOT_TESTED. No experiments started.

Initial review of ba05459 against 8addee0 covered the supplement diff separately in both languages with Claude Code and agy. Consolidated agy verdict CHANGES_REQUIRED. Adding layout had dropped ModelLimits.valid_until, risking stale capabilities. Restored expiry with T02-01 assembly and commit boundaries and added intra-turn groups to T02-13. Clarified Main ownership, task material placement, per-call and cumulative limits, initial state and PR references. Compared all three v6 field tables. The other substitutions use Residency.owner for session or execution and separate Work.registered_at from the commitment receipt.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/10
