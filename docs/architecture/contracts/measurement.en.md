# Observation, accounting and comparisons

[Architecture](../README.en.md) · [中文](measurement.zh-CN.md) · [D16](../decisions/architecture-decisions.en.md)

Core links raw evidence by input, role, turn, call, attempt, tool and execution. Record requested and returned identity, stable prefix length, budget and estimate, sent digest, first frame and completion times, waits and local time, call and retry counts, tool round trips, stop reason and available input, output, cache, reasoning and cost. Distinguish observed values including zero, absent, unsupported, conflicting and unresolved. Keep hidden external bytes and precise steering adoption unknown. Exclude originals, paths and credentials from public telemetry.

[Independent benchmark][bench] uses [fixture mode](fixture.en.md). Its runner only submits questions and reads system state and published output from authorized logs. No quantitative memory evaluation before full acceptance of the new infrastructure. All memory comparisons, ablations and grading below require the quantitative prerequisites. The wider benchmark project owns isolation proof, frozen datasets and candidates, run and judge identities, grading and denominators. Separate ingestion, answers, Task, maintenance, executor and judge. Count completion, observability, valid evidence, adjudicability and scores separately. Gaps affect only dependent judgments. Separate host refusals, transport, parsing and judge issues from B09, B10, X01 and X04. Following P01–P05 report service waits, cost, cold start, CPU, RSS, commit tail latency, checkpoints and incremental bytes. For semantic benefit fix Rust revision, model, budget, tools, permissions, input order and direct read paths. Toggle only semantic capabilities. Report shared adjudicable cases, missing observations and counterexamples. Seal different candidates and later LongMemEval results separately.

Also freeze normal or fixture, output capture, grants and rotation policy. Record segments, bytes written, backlog, flush latency, gaps and coverage denominators. Compare provider output, proposed tools, adoption and published answers through authorized projections alone. Retain originals under Master-managed capacity. Mark affected judgments UNKNOWN on missing evidence.

[bench]: ../acceptance/black-box.en.md

## Evidence for one history-dependent answer

| Observation | Join | Cannot infer |
|---|---|---|
| Discovery | Tool version, role, visible definitions, context_status and manifest revision | Model read any page |
| Retrieval | Invocation, grant, source, revision, actual span, cursor and gap reason | Span reached a later model input |
| Actual input | Call → sent body → source span map for originals, order, crop strategy and gaps | Provider adoption or comprehension |
| Attributed use | Answer or operation → saved response → matching attempt, plus citations and target evidence | Later retrieval establishes earlier use |
| Correctness | Criteria, real outcome and independent grade with version and cutoff | One success proves memory benefit |

Use visible membership at a specified revision as the population. Sort by stable key and digest length-prefixed members in a versioned canonical encoding. Require coverage without duplicates or gaps. Missing pages, digest mismatch or grant changes invalidate that proof. Record request digest and observed delivery stage. Label intent-only evidence explicitly without inferring service receipt.

## Evaluating working memory

Use identical inputs, model, window and task conditions. Compare reset enabled versus disabled and whole versus segmented maintenance separately, changing only the designated factor. Retain missing responses, incomplete and indeterminate cases. Report denominators per candidate, workload and condition.

| Question | Separate observations |
|---|---|
| Long-term recovery | Count protected items due for attention, signals, valid later evidence read, accepted corrections, actual model receipt and correct continuations. Separate unlinked amendments and damaged pages |
| Segmentation | Match source coverage. Compare calls, first format errors, failed segments, repeated ranges, valid publications, usage and foreground wait. Measure omissions and incorrect repairs separately |
| Reset | Eligible idle periods, deferrals, successful switches, next request size, superseded constraint errors, outstanding obligation recall and continuation accuracy. Smaller requests alone cannot establish improved quality |

## Verify the prefix from the first protocol

1. At WP05 freeze protocol, encoder, model and version, instructions, role, tool definitions and order, grants, window and history groups and contents. Retain authorized original request references. Use [Provider](../modules/provider.en.md) inspect in actual encoded order and locate the fixed history boundary via WireSpan. Compare the longest equal prefix in visible encoded bytes. Record the boundary, first differing field and cause. Never reorder, normalize or discard visible differences. An unverifiable visible position is unsupported.
2. At WP06 check structure using [T02-13 through T02-15](../acceptance/foundation.en.md) before comparing cost. Match input order and warm-up count by layout. Separate cold and warm samples and verifiable cache domains. Record actual model, native cache reads and writes, total input including cached tokens, monotonic request start to first byte and completion times, retries and eligible counts. Separate first byte from first visible output. Compute read share only with a matching nonzero denominator. Mark unavailable server tokenization, caching or timing UNKNOWN. Without a comparable layout still check the current one and declare the missing comparison. Never reuse stale authority for a control or substitute hit rate for a prefix check.

## Historical denominators and new measurements

| [WP01](../../audit/performance.en.md) evidence | Interpretation and limits |
|---|---|
| P01 · HTTP 200 | Main cached reads 163611136 / input 183093084 ≈ 89.36%, summary 239232 / 4151383 ≈ 5.76%. Different roles and requests cannot isolate layout or predict a multiplier |
| P04 · 108 arms | Request context 641852890 B and final payload 576274819 B together represent 51.84% of 2349897205 B of logical CAS bytes deduplicated within each store. Different semantics preclude a savings estimate |
| P05 · retain all at turn 256 | New snapshot and manifest metadata 136825 B / new message object 1078 B ≈ 127×. No model request occurred in the synthetic probe. This cannot measure request size or physical SSD amplification |

For matched workloads report new unique bytes for Request.wire, checkpoints, manifests and originals, shared sets and the deduplicated union. Separate SQLite, WAL, runtime logs and measurable physical usage. Record readback, verification and cold reopen latency and failure denominators. Reconstruct identical logical requests byte-for-byte from whole and any chunked layouts. Count missing parts as failures.
