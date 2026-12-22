# Black-box integration and prerequisites for measurement

[中文](black-box.zh-CN.md) · [Schedule](index.en.md) · [System tests](system-tests.en.md) · [Authorized projections](../contracts/fixture.en.md) · [Protocol](../contracts/client-api.en.md) · [Measurement](../contracts/measurement.en.md)

Core owns production interfaces, log content, authorization and system acceptance. The independent repository `ExplodeCode6324/secretary-rust-benchmark` owns its issues, implementation, versions, execution, archives and grading. Preserve the old repository and issues for historical work. B01 and B02 here are new project keys distinct from WP01 incident IDs.

In the public repository [B01 #1](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1) owns infrastructure and [B02 #2](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2) depends on B01. Establish readiness from both revisions and integration records. Retain original private questions without redaction going forward. Publish only facilities, contracts and approved references. Keep questions, reference answers, logs containing questions and secrets in authorized private storage.

## Only two runner capabilities

1. Submit through an ordinary session. Persist external question, domain, restore epoch, takeover, principal, session and command key before main.accept. Receipts are part of the submission protocol. On loss check the original key only. Preserve uncertainty. Resume by the same key only after excluding commit and outstanding effects. Never replace the key or post across epochs.
2. Read state and output from authorized fixture logs. Use snapshot / sync for committed events and watermarks, sync · answers for paged MainLog publications for the submitter’s own questions and evidence.list for granted detail, causality and coverage. Initial positioning, paging and reconnecting use read-only projections. There is no separate answer channel. The runner cannot call status, diagnose, administration or control, or parse raw segments, databases, CAS, private files, process objects or the terminal.

Only the submission connection uses session.speak_as_master and its own receipts and answers. A separate observer connection has only its observe.readonly scope. Model output requires enabled capture, observe.model_output and per-page source access. Published answers need no model output access. The host manages isolation, lifecycle, faults, grants, cutoff and archival. Authorized operators handle human approvals. A separate judge receives reference answers and rules. Observation must never refresh activity, hold business locks, mark messages read or drive system recovery. Normal default rights remain unchanged.

## What must be decidable from logs alone

| Capability and cases | Reconstruct from granted projections | Counterexample and verdict |
|---|---|---|
| Startup and scope · FX-01, 02, 19 | Readiness evidence, versions, enabled modules, observation level and coverage start after host isolation proof | Refuse startup without isolation. Restricted detail cannot be inferred. Submission alone grants no internal view |
| Admission and progress · FX-03–06 | Correlate command, input, turn, disposition and publication by opaque tokens. Distinguish queued, parked, waiting for humans, refused, no answer, answered and unknown | Complete identical questions in reverse order and bind publications by key. Lose a receipt and restart with one admission. Never match wording or order |
| Complete output · FX-11–16, 20 | One publication event and body revision, continuous byte pages through done, verified length and digest, deduplication by event | Drafts, tools, model fragments and notices cannot replace publication. Stop stitching on page loss, revision change or revocation. Refetch a provable revision or mark affected assertions UNKNOWN |
| Decisions and effects · FX-07–10, 21 | Follow actual true, false, unknown, short circuit and first failure through attempts, commits, actual sends, publication and effect evidence | Reading after answering cannot establish use. Answering cannot establish task completion. Absent send mapping leaves use unknown while retaining an independently judgeable reply |
| Cutoff and continuity · FX-17–18, 22–34 | Pin authorized transaction watermark, verified boot bounds, gaps and flush state. Deduplicate within views | Rejoin only proven continuous ranges after disconnect. End old tracking on epoch change. Separate slow readers, write failures, unsealed tails and late arrivals. Incomplete coverage cannot prove zero occurrences |

Run a known normal case first. The host then introduces each fault separately and supplies a no-observer control. Hold input, schedule and candidate fixed to verify unchanged business outcomes. If required state is invisible, record an evidence gap and have Core supply the minimum authorized projection before retesting. Never add bypass access for the runner. Credit only connected modules at each stage.

## Cross-repository handoffs

| Delivered capability | Consumer and permitted work |
|---|---|
| WP04 storage and grants, WP05 call evidence, WP06 main conversation | Test log sufficiency progressively. The new repository can prepare B01 offline with fixed protocol samples. Core condition and system tests are independent of external infrastructure |
| WP07 interface candidate | B01 connects to an isolated live process. First submission and log reconstruction enable M1 integration. B01 does not await M1 sign-off. M1 connectivity cannot establish infrastructure completion |
| Full B01 acceptance | Record passing evidence for both SHAs, protocol, grants, isolation, interruption recovery, negative cases, independent recomputation and archive replay. Use synthetic records with known outcomes only, without grading memory |
| WP09, 10 and 12b interface candidates | B01 extends task, occurrence and semantic evidence respectively. Accept each required scope before integration. M4 same-revision ablation additionally needs B02 experiment conditions. Formal comparison requires WP13 freeze and informs WP14 analysis |

**No quantitative memory evaluation before full acceptance of the new infrastructure.** Continue case correctness, system fault and recovery tests, manual trials, log sufficiency and engineering resource checks. Record raw usage, latency and test coverage. Do not calculate memory scores, recall, comparative quality or gains or run ablations. Quantitative work also requires accepted evidence for the target scope, frozen versions and conditions and current authorization. If any are missing mark NOT_TESTED. Report functional results separately and leave pending work unaccepted. Recheck invalidated evidence when versions or grants change.

[Core #2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) tracks only cleared keys, dependencies, status and evidence versions. Connect dependencies at specific producer milestones. Reciprocal links do not imply mutual prerequisites. Each repository independently assigns, reviews, publishes and closes issues. Read back state changes. Keep private evidence, questions and credentials off public tracking pages.
