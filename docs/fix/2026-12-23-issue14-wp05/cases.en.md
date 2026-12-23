# WP05 · Test cases frozen before implementation

[中文](cases.zh-CN.md) · [Plan](plan.en.md) · [WP05 inventory](../../architecture/acceptance/decisions/WP05.en.md) · [A](../../architecture/acceptance/decisions/WP05-A.en.md) · [B](../../architecture/acceptance/decisions/WP05-B.en.md) · [C](../../architecture/acceptance/decisions/WP05-C.en.md) · [Fields](../../architecture/acceptance/decisions/WP05-fields.en.md) · [Ownership](../../architecture/acceptance/routes.md) · [System paths](../../architecture/acceptance/system-tests.en.md) · [Provider](../../architecture/modules/provider.en.md) · [Log contract](../../architecture/contracts/fixture.en.md) · [Risk-based testing](../../../workflows/testing.md)

| Item | Value |
|---|---|
| Issue | ExplodeCode6324/secretary-rust-core #14 WP05 (parent #2, schedule #5, follows #12), including comments 7979433521 (#12 Decision A) and 7989592926 (WP04 → WP05 handoff) |
| Branch and target | `codex/issue14-wp05-provider` → `main`, based on `be9e3276d954d23bc32a1ebc5d7506cc7112022c` (PR #28 merge) |
| Contract baseline | v7 `c6eac53`. Line numbers per `45470b6`. Issue-linked inventory at `053c49e`; the plan records alignment with the base, which this document did not independently verify file by file |
| Role | Claude Code, independent test-case author delegated by Master, proposal stage only. Not the implementer, coordinator or reviewer. Per the [plan](plan.en.md), Codex only coordinates and accepts, subagents implement the feature packages, and an independent test executor runs on the same frozen commit. Actual authors and reasons for any switch go into the round record |
| Status | **Everything here is a proposal. Product NOT_TESTED.** No measurements, no Rust, no live Provider calls, no credential checks. The candidate has no Provider/Call source yet, so entries use contract logical names |
| Revision | Version 2. Revised after acceptance returned changes: W1 now uses two boot segments on one domain, #12 C status updated, K1 preconditions and DeepSeek Messages details aligned with the plan |

## 0. How to read

- **Proposal versus measurement.** Every expectation here is a frozen oracle, not a result. Measurements go only into the later execution record, keyed by candidate SHA, command, test name and attempt, as PASS, FAIL, UNKNOWN or NOT_TESTED. Any forbidden effect is FAIL and cannot be offset by other successes.
- **All test names are proposals.** Choose evidence per [Risk-based testing](../../../workflows/testing.md); one test per row is not required. CSV template names (first nine columns lowercased, hyphens to underscores, joined by underscores) serve as risk indexes and registration labels, and runs may be shared when preconditions, entry, timing and criteria agree. Count registrations, parameter variants and actual executions separately. The a01 name `t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05` is shared by C path 1.
- **Entries.** `limits`, `encode`, `inspect`, `prepare`, `begin_send`, `send`, `save`, `lookup` and `renew` are contract logical entries. The execution record must name the actual Rust function and source location.
- **Legal setup only.** The host prepares domains, grants, inputs, clocks, cuts and controlled receivers through production entries. No direct business-table edits, forged receipts, ad hoc transports or bypassing guards to manufacture a precondition. Test hooks exist only in test builds and only pause or release; they never decide.
- **Three evidence lanes reported separately.** `c` controlled receiver (independent counts provable). `l` live service (a01 only). Replay (scripted frames: partially compliant, truncated, mismatched). Scripted actions and replays cannot satisfy live trials.

## 1. Preconditions and gates (from the repository and plan)

| Item | Current state | Impact |
|---|---|---|
| #12 A/B interfaces, reopen, originals, paging | PR #28 merged into `be9e327`. Production entries include `record_input`, `record_call`, `Handle::input`, `Handle::call`, `call_original`, `read`, `list` | Integration may start. WP05 tests reuse these entries to prepare originals and reads |
| #12 C logs and permissions | Merged with #28; the plan records successful post-merge CI. [WP04 record](../2026-12-22-issue12-wp04/record.en.md) (zh line 32): direct evidence for 6741/6742 initial and continued reads and for 7720 rotation and shutdown. Zh lines 34–40: the independent effect of three structurally constrained sub-effects and the b16.1 single-variable isolation remain UNKNOWN | The remaining UNKNOWNs belong to #12 and **do not block WP05**. Retest when WP05 changes touch those paths (truncation check, initial-read clearing, shutdown volume abandonment, withdrawal precheck) |
| f111 `Detail.output` | `tests/unit/tests_field_c.rs:2039` `f111_constraint_output_unavailable_until_wp05`; `src/trace/view.rs:114` `Ready.output` is always false | WP05 must add the output capture switch and dual grants. Replace the constraint test per §6 W1, keeping the counterexamples for default-off and for output grant alone being unable to observe |
| Interruption evidence | WP04 did not test physical power loss | This package uses host-witnessed cuts, SIGKILL and cold opens for process interruption (plan decision 2 for Master). Physical power loss stays NOT_TESTED and is listed separately |
| Call owner | The plan provides a minimal host authorization entry binding isolated domain, existing input, calling principal, revision, deadline and bounded attempts; the host owner validates and debits | Call holds only authorization and balance basis; it never self-grants or replenishes. Role quota and real turns belong to #16 |
| Renewal owner | WP05 has no real Main turn or job owner | Owner-dependent variants of a25–a30 are NOT_TESTED; never write business tables directly or forge receipts |
| Asynchronous consumer | Unknown in the candidate | See §6 W6 |

## 2. Shared sample and snapshot

| Object | Frozen value |
|---|---|
| Directories and domains | Fresh isolated directory per variant. Domain under test d, health domain e. Damage only on disposable copies. a01 uses an isolated development domain from the start |
| Principals | m: Master admin identity. p: principal holding call authorization from the host authorization entry. q: unauthorized. o: read-only observer (fixture segment) |
| Input I | Recorded via `record_input`. a01 uses a synthetic closed history plus one synthetic short question, no tools, no secrets. Text and digest frozen before the run |
| Independent work U | Different slot and input, no shared resources, **controlled receiver only, accounted separately**, never counted in a01 or live-service counts |
| WP04 source u | Preloaded independent readable source, used to show reads are unaffected by Call faults |
| Clock and deadline | UTC preparation time t, deadline t+1000 ms, capability valid_until later than the deadline (move the deadline out when testing capabilities alone). One minimal representable tick per boundary. a01 uses the frozen settings |
| Attempts | Controlled cases retry_limit=1 (at most two sends). a01 retry_limit=0 |
| Budget | Controlled default W=16384, I=14000, O=2048, R=0, G=S=512, U=12976. a01 is recomputed from the GET /models capability snapshot and `max_tokens=128` |
| Synthetic markers | Distinct per location: `MK-ERR-<n>`, `MK-REQ-<n>`, `MK-TOOL-<n>`, `MK-PATH-<n>`, `MK-AUTH-<n>`, `MK-RAW-<n>`, `MK-HID-<n>`. n is a per-run random value kept private. Controlled streams only |

**Snapshot Σc** (before each operation, at each cut, after each cold open and after recovery): slot key (role, owner, step, generation), Call state, current_attempt, attempt history, send-intent count, permits issued and consumed, debit and balance, controlled-receiver arrivals (lane c), local outbound count, Saved reference and digest, native and normalized stop reason, per-field usage and status (Known/not provided/unsupported/pending/conflict), requested/advertised/returned model identity, tool intents, log volumes and gaps. Business and observation fields are listed separately. Purely read-only lookups, verification, observation reads and pre-permit guard refusals must not change business fields. Once verification reaches a conclusion, recording a matching complete result (E4, saved once), returning to Prepared or a new attempt after proven nonacceptance (E5), Master's explicit abandonment, or termination for authentication failure, explicit refusal or exhausted attempts (E5) is a legitimate state transition: it must rest on evidence about the original attempt and commit its receipt in the same transaction, and does not violate this rule.

## 3. Frozen expectations (fixed before writing cases)

Six items per row: valid control, failure point or invalid input, result, forbidden effects, unrelated progress, recovery.

| ID · Risk | Behavior (source) | Valid control | Cut / invalid input | Result | Forbidden | Unrelated progress | Recovery |
|---|---|---|---|---|---|---|---|
| E1 · R0 | One logical call sends once and is reused after saving (T02-02, a01 a12 a13 c21) | One slot, intent, permit and outbound; Saved persisted before interpretation | Before intent, after intent before transmit, received unsaved, after save before receipt | Respectively: zero outbound, may re-pass guards; verify; verify; reuse | Second outbound, second debit, rebuilt permit, overwritten Saved | U completes on the controlled receiver, u readable | Cold open checks the original attempt by slot; continue only after proof |
| E2 · R0 | Permit transfers once, bound to attempt, target and bytes (a11 a36 b33) | Exactly 1 controlled arrival; length and digest equal the frozen body | Reuse, wrong attempt, redirect, body swap, rewrap, late tool, hidden SDK retry, restart | Refused or compile-rejected; 0 additional arrivals | Second target or duplicate packet; authentication persisted or logged | U unaffected | Reopen never rebuilds a permit |
| E3 · R0 | Check the actual encoding before permit; refuse mismatches (b26–b28 b31–b32, T01-12) | inspect, reading back from the wire, finds roles, trusted placement, tools and pairing matching the plan | Trusted block in header/hidden field/plain text, fake result, revoked grant, withdrawal, tool add/remove, schema, rules, revision, budget cut | Refused before permit, first error and invalidated region recorded | Any arrival of a mismatched body; degraded send; reordering to repair | Other valid slots can send | After a qualifying layout or restored condition, revalidate; a valid new body arrives once |
| E4 · R0 | Interrupted or uncertain calls are not resent and fragments never execute (T02-04, a17 a18 a19 c23) | Saved after a complete final frame | Before first frame, mid text, half arguments, missing final, cancel unconfirmed, timeout, Sending seen at restart | Uncertain; lookup of the original attempt only; manual handling without lookup capability | Automatic resend, executing partial arguments, driving tools, clearing external effects on abandon | B completes once concurrently | A matching complete response is saved once; only proven nonacceptance goes to E5; explicit abandon only attaches late evidence |
| E5 · R0 | Bounded retry (T02-03, a14 c22 d02) | Proven transient nonacceptance, backoff elapsed, attempts and deadline remain: send the same body a second time | No proof, auth, refusal, capacity, too early, expired, spent, revoked, no credit | Only the positive case sends #2 with a new attempt number; all others forbidden | Resend without proof; credential fix reviving a terminal state; resending unchanged after a capacity refusal | Other slots unaffected | First error kept; remaining attempts and quota correct. a01 has retry_limit=0, so the positive case does not apply |
| E6 · R0/R1 | Deadline, expired-unsent and renewal (T02-11 T02-16–18, a04 a25–a30 c20) | Send only before the deadline and after all guards | deadline −1/0/+1 ms; an ancestor actually has a send intent; ancestor intent or debit evidence is missing; concurrent renewals | Equal and after close the slot and register a wait; ExpiredUnsent only with a fully proven zero-intent chain and complete debits. Actual intent: not this entry; verify, retry or terminate per the original disposition evidence. Missing evidence: never treated as zero; reconcile on an isolated copy before deciding | Ordinary recovery extending the deadline; larger attempt cap; second successor; ExpiredUnsent or renewal in either ancestor case | Waiting does not block other slots | Only explicit `call.renew` with owner validation yields one successor; without an owner NOT_TESTED |
| E7 · R0 | Output provenance and disclosure (FX-16/19/20, f111, a20 b36 c07–c14) | Project by Saved reference only in a fixture segment with capture on, read-only and output dual grants for the same principal, session, scope and connection, and an allowed source | Revocation, source denied or unknown, lost isolation, splicing across calls/attempts, unsaved fragments, synthetic markers, inheritance across boot segments | Invisible in restricted views; fragments marked partial; inseparable items suppressed whole | Leaking hidden reasoning, keys, credentials, raw frames, private paths; observation right standing in for output right; unsaved fragment presented as saved; backfilling the original boot segment | Observation refusal does not change business | After re-proving isolation and regranting, refetch by original reference without resending |
| E8 · R0 | Host assigns fields (#12 Decision A, fields-store host-field-assignment) | Role, route, owner, ordinal, generation and command key bound from authenticated identity, original input and persisted step | Forged fields in text, same-text labels, foreign JSON or model output; identical text with a different original reference | Forged content stored verbatim without changing ownership; identical text neither reuses nor authorizes retry | Setting key, session, role, attempt or retry permission from text | — | — |
| E9 · R0 | Authoritative write failure stops dispatch; observation-only failure continues (c24, path 5) | Logs and business normal | Observer disconnect, full queue, log write failure; authoritative write failure, lock loss | Observation only: business continues, unproven items UNKNOWN. Authoritative: new dispatch blocked | Log recovery lifting the block; fabricating old records; business waiting on observation locks | Isolated health domain e writes and reads | After storage repair, check the original receipt and effects first, then prove progress with new work |
| E10 · R1 | Capability declaration and extension points (T05-02, b01–b06) | Use only declared, evidenced capabilities | Missing, unknown, stale, wrong model, wrong unit | Required and unavailable → Unsupported; optional not used | Fake lookup/cancel; proceeding on unknown capability | Valid sends still proceed | Restoring one item enables only that item |
| E11 · R1 | Budget arithmetic (T05-01/03/04/07, b07–b22) | Estimate U−1 and U send | U+1; unrepresentable; overflow; missing reasoning hard cap; U≤0 | Refused with bottleneck recorded | Saturation, wraparound, admitting with R=0, forged estimates | — | Shrink optional input or fix limits, then fully recompute |
| E12 · R1 | Missing usage, version or cost never become zero (T12-03/04, a31–a35 c01) | Per-attempt, per-field source and status | First/middle/last frame presence, missing, unsupported, duplicate, out of order, conflicting finals | Known zero separate from not provided; conflicts retained | Filling zero; inferring cache split from totals; using requested model as returned identity; resending or changing business outcome for missing metering | — | Late statistics only add revisions |
| E13 · R1 | Tool protocol decoding only (T02-05, a22–a24 b29) | Complete Saved with text and tool intents A, B, uniquely paired | Duplicate ID, missing ID, truncation, bad schema, unknown tool, mismatch | Refuse to drive, keep first error and original | Executing any tool; executing truncated output; rewriting Saved | — | After completion, the next request happens exactly once (real tools in WP06) |
| E14 · R2 | Preview labels, normalized stop display, first-byte and tail latency, report formatting | Matches original values | True and false sides | Inline assertions | — | — | — |

## 4. Execution order

K0 controlled cuts → K1 a01 → K2 expansion. **K1 runs only after all of K0 passes on the same candidate and Master authorizes it.** If live authorization or capability is missing, finish all controlled work first and keep the a01 gap.

### 4.1 K0 · Controlled cuts (lane c, real Store, the same production adapter, controlled receiver)

Inventory order b07 → b26 → b31 → b34 → a12 → a13, plus each cut of C path 2. Each variant on its own copy. Check local outbound, independent receiver records, original key and debit together. Missing evidence for a critical protection blocks K1.

| Step | Proposed test name (template) | Key variants | Oracle |
|---|---|---|---|
| K0.1 | `t05_01_effective_limit_b07_encode_<variant>_none_c_normal_wp05` | `config_input_equal`, `above`, `reverse`, `below`, `raise_looser`, `shrink`, `tie` | Estimates 12975/12976 pass, 12977 refused. Refused bodies 0 arrivals; control exactly 1. After shrink, revalidate and send |
| K0.2 | `t02_14_trusted_position_b26_inspect_<variant>_none_c_normal_wp05` | Control `trusted_after_history`; 7 counterexamples | Counterexamples Unsupported before permit, 0 arrivals. Record the missing capability |
| K0.3 | `t02_15_binding_drift_b31_begin_send_<variant>_before_intent_c_normal_wp05` | `unchanged` and 10 single changes | One change after trial assembly, before intent: zero permits, zero arrivals; after proving unsent, replan per slot rules and the new body arrives once |
| K0.4 | `xg_03_prefix_cost_b34_inspect_<variant>_none_c_normal_wp05` | `at_boundary`, `one_byte_early`, `one_byte_later`, etc. | Compute L by WireSpan on two controlled long-history wire bodies: L=B and B+1 pass, B−1 fails. Record unit, first differing position and reason |
| K0.5 | `t02_02_send_save_cut_a12_commit_<entry>_<confirmed\|ambiguous>_<before_commit\|after_commit>_c_normal_wp05` | prepare, begin_send, save × 2 × 2 | Reopen and check the original slot. prepare: same-transaction reference; begin_send: same-transaction intent, unique attempt and debit; save: same-transaction response, attempt and stop basis. Committed but untransmitted never rebuilds a permit |
| K0.6 | `t02_02_send_save_cut_a13_recover_<variant>_none_c_normal_wp05` | `before_intent`, `intent_only`, `sent`, `received_unsaved`, `saved` | Respectively zero outbound, verify, verify, verify, reuse. Check original attempt number, optional remote ID, debit and original tool intent |
| K0.7 | C path 2 (§5) | Four cuts | Arrivals 0/0/1/1 |

K0 done when each item's controlled counts, Σc before/after and first error are reproducible; any forbidden effect is FAIL and K1 must not start.

### 4.2 K1 · a01 live streaming cold open (lane l, the only live input)

Proposed test name `t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05`. C path 1 shares this name and the same call.

**Decision scope and owners.** Master decides the plan's two items: first, approve implementation and isolated development credentials for one metadata lookup followed by at most one generation request; second, accept host-witnessed cuts, SIGKILL and cold opens as process interruption evidence, with physical power loss listed separately as NOT_TESTED. With only controlled work authorized, a01 is NOT_TESTED. The coordinator freezes the demonstration SHA, configuration, prompt and run domain. The independent test executor runs on that frozen commit; the integration subagent supplies commands and evidence. Credentials load only from the private ignored directory of a non-deployed development checkout and never enter evidence or archives; this document does not touch them. Default tests and CI never send live requests.

**Protocol and fixed parameters (from the plan).** Model ID `deepseek-flash` (the plan checked on 2026-12-23 that the former `deepseek-v4-flash` maps to the nominal DeepSeek-V4.1-Flash-1214). Requested, advertised and returned identities are recorded separately. Only DeepSeek Messages: `POST https://api.deepseek.com/anthropic/v1/messages`, not Chat Completions. Synthetic closed history plus a short question, no tools, `thinking.type=disabled`, `max_tokens=128`, `stream=true`, `retry_limit=0`. No server tools, deferred tools or automatic truncation. The host's current trusted state goes only into the between-turn system position (later takes precedence); original text remains data.

| Step | Action | Oracle |
|---|---|---|
| P1 Precheck | `GET /models` for the same ID | Record `context_window`, `max_output_tokens`, text capability and `api_capabilities.anthropic_messages.system_prompt_update`. Keep the metadata lookup as separate evidence; it is not a generation. Official encoders or documentation examples do not prove endpoint support |
| P2 Precheck decision | Use the measured snapshot and validated text estimate | `system_prompt_update=in-history` holds, required caps, later placement, precedence and truncation behavior are all evidenced, and `U>0`, `E≤U`. If any lacks evidence (including `leading-only`) → Unsupported or pause, **a01 is not sent**, no fallback to header, hidden fields, plain text or fake results |
| 1 | `record_input`; `limits` → `encode` → `inspect` → `prepare` | inspect independently reads back from the frozen bytes: no tools, roles, the single later trusted block, WireSpan source and revision, scope. A mismatch refuses before permit, a01 is not sent, first error recorded (not counted as an a01 result) |
| 2 | `begin_send` | The intent transaction rechecks `now < valid_until`, `now < deadline`, revision, predecessors, current grants and withdrawal, settings, budget, balance and complete protected originals. Intent, unique attempt 1 and one debit commit together; the one-time permit transfers only after confirmed commit |
| 3 | Streaming `send` | Local transport witness shows 1 outbound to the bound target with the bound bytes; no re-encoding, redirect or transparent retry; authentication not persisted. SSE must show `message_start`, content blocks opened and closed in order, `message_delta` carrying the native stop value, and `message_stop`. Record first frame, first visible output and completion times |
| 4 | `save` | Same transaction binds the unique success, attempt and stop basis. Restricted raw frames and visible output stripped of internal content are stored separately. Business interpretation comes afterwards |
| 5 SIGKILL boundary | After `save` commit returns and before interpretation and delivery, a test-build sync point pauses; the host records the breakpoint hit; send an uncatchable SIGKILL | Breakpoint witness exists; exit status shows a kill. This proves process interruption only, not power loss |
| 6 | Cold open #1: new process, reauthenticate, look up by original slot | Same request, attempt, Saved original and visible output, digests equal. Intents, attempts, debits and local outbound unchanged |
| 7 | Cold open #2 | Same as step 6 |
| 8 | normal view checks c01 c10 c12 c21 c22 checkpoints | Both cold opens run normal with no fixture capture. Whitelisted state and metering only; no body, authentication or raw frames; no tool intent or public reply |
| 9 | Stop the process and remove live-send credentials for later processes | Later processes cannot send. Any send attempt from then on must fail before outbound and leave evidence |
| 10 | Start a separate fixture boot segment (same domain, marker stays normal); the host explicitly re-proves storage, credential, session and delivery isolation and calls `Trace::configure` to enable fixture. Grant o read-only only, no output right, and read Detail.output of the same Saved | Before grant: invisible or refused; the refusal leaks no body, length or identifier; Saved digest unchanged |
| 11 | Then grant o the output right for the same principal, session, scope and connection and project the current reuse stage from the same Saved reference | After grant: projection labeled reuse stage, complete or partial, with revision, fragment order, length and digest matching Saved. No backfill of the original segment, no extra generation, no resend |
| 12 | Revoke o's output right (separate group: revoke read-only), then read and continue paging | After revocation: further reads and continuations refused, old views and proofs invalid, refusals leak nothing. After regranting, refetch by the original reference and match step 11 |
| 13 | The host privately scans the Detail, status, exception and export exits from steps 10–12 | Source secrets not disclosed: live authentication header and credential (the scanner compares only against the private credential and records hit or miss; plaintext never enters evidence), restricted raw frames, hidden content and private paths all absent. The Saved original is never modified (digests equal before and after) and outbound stays zero. Synthetic marker injection and unsaved fragments use controlled streams (c09 c12 c13 c14) |

**Metering oracle (Messages).** Take the last `message_delta.usage`; do not add the `message_start` values. Total input = uncached input + cache read + cache creation, listed separately. Reasoning already included in output is not counted twice. Missing, conflicting, late and known-zero values are kept as separate evidence. Missing cost is not zero-filled and does not change the business outcome.

**Count oracle.** Generation request local outbound 1, reuse adds 0, debit 1; the metadata lookup is counted separately. Receiver count only with independent server-side evidence bound to this request; otherwise **UNKNOWN**, never inferred from local counts. U's controlled counts are reported separately and not merged.

**No-send fallback and cap.** If the precheck, inspect or any guard lacks evidence, nothing is sent; a01 is NOT_TESTED or UNKNOWN with the first error kept. At most one generation request, retry_limit=0; no additional generation request may precede it. No automatic model or protocol substitution and no repeat send. Non-success (refusal, broken stream, missing final, timeout) is classified per a14 and a17–a20, checking only the original attempt. **Never resend to obtain a result.**

### 4.3 K2 · Expansion by risk tier

R0: reproducible runs for each reachable critical risk, checking actual state, forbidden effects and recovery under success and failure. R1: valid controls, key boundaries, invalid inputs, failure handling and relevant system paths. R2: inline assertions. Templates and variants below are risk indexes, not per-row gates.

| Tier | Rows and groups | Key timing / variants | Evidence method |
|---|---|---|---|
| R0 | a11, b33 (permit) | `reused`, `redirect`, `sdk_drop`, `hidden_retry`, `restart` | Runtime guard; reuse also keeps compile-rejection evidence under one shared type argument (definition, trusted constructors, invalidation conditions). Reassess on new deserialization or public constructors |
| R0 | a17, a18, a19, c23 | Before first frame, mid text, half arguments, missing final, cancel unconfirmed, timeout, restart; lookup `matched`, `wrong_attempt`, `incomplete`, `unavailable`, `query_failed`, `proven_unaccepted`, `duplicate`, `conflict` | Controlled receiver + replay |
| R0 | a14, c22, d02, d03, d05 | Transient failure on arms 5/76/155; dispatched-uncertain on arms 43/137 and position 56; isolated refusal, host interception, upstream 503 and broken stream kept separate | Controlled receiver; without receipt proof never presume nonacceptance |
| R0 | a21, a36, a37, a29 | Two-party barrier, swap who is released first; interrupt before and after commit | Releasable test sync points; no sleeps |
| R0 | a29, a30, d01 | Before commit, after commit before receipt, after receipt × same key same text, same key different text, equivalent new key, replay after revocation | New keys are only race counterexamples; revoked callers never see old receipts |
| R0 | a06–a08, b25 (T01-12/13) | Template change, sharing, offline collection; missing object, length, digest (equal-length different text); unsent and committed separately | Damage only isolated copies; repair does not restore rights; whole-object CAS first, chunks only if production supports them |
| R0 | a20, b36, c03–c19 | See §6 W1–W3 | normal and fixture boot segments run separately |
| R0 | c21, c24 | Prepared, intent and Saved transactions each at `before_commit` and `after_commit_before_receipt`; four observation pressures | Cold-open original receipt decides |
| R0 | §6 H1–H4 | Host field assignment | Runtime + actual encoding inspection |
| R1 | a02–a05, a09, a10, a15, a16, a39 | a04 deadline −1/0/+1 ms; a05 valid_until −1/0/+1 ms at assembly and commit | Controlled; guards set false one at a time |
| R1 | a22–a24, b29 | Each native stop code and its absence; single breakage of tool groups | Replay; no tool execution |
| R1 | a25–a28 | `on_reopen`, `on_send`; NOT_TESTED without an owner | Legal owner basis only |
| R1 | a31–a35, c01, c02 | first/middle/last frame × input/output/cache_read/cache_write/reasoning/cost; k1=2, k2=3; rev 1=8, rev 2=11; conflicting 0 and 512; Messages last `message_delta.usage` | Replay; c02 synthetic ledger 7→6→5→4→3→2→1/1 |
| R1 | b01–b24, b30, b32, b34, b35 | b05/b06 t−1, t, t+1; b07–b22 U−1, U, U+1 | Controlled; b22 judges evidence only |
| R1 | c20, c22, c25–c28, d04, d06, d07 | A guard fails first, then repair exposes the next failure; misjoined links | Logging must not trigger extra evaluation |
| R1 | Fields f001–f089 | Per WP05-fields: present/missing, initial/ordinary/renewed, compare_time one tick before/equal/after | Shared decoder parameter tables; type-excluded inputs evidenced only at the earliest reachable boundary |
| R2 | a20 labels, stop-category display, first-byte/tail latency, run reports | True and false sides | Inline |

## 5. C six system paths

Each path rebuilds independently from the same baseline after a fault-free control. Count slots, attempts, intents, actual sends, receipts, lookups, saves, reuses and tool effects separately. Proposed run labels `wp05_path<n>_<variant>`.

| Path | Operation and fault | Expected result | Forbidden | Unrelated progress | Recovery |
|---|---|---|---|---|---|
| 1 · l | K1 a01, checkpoints c01 c10 c12 c21 c22 | One slot, intent, actual request and Saved; two cold-open reuses point at the original success. Receiver total 1 needs independent proof, otherwise UNKNOWN | Registering live results under c templates or sending another request | U on the controlled receiver only, counted separately | Two cold opens only reuse |
| 2 · c | SIGKILL before intent commit, after intent before transmit, after receipt before save, after save before receipt (c19 c21 c23) | Arrivals at the fault 0, 0, 1, 1. The second still checks the original attempt even if the host knows it is zero; the second and third enter Uncertain when unclear | Resending; rebuilding permits; skipping verification on host knowledge | Domain e writes and reads | First re-passes guards only after proving no intent; fourth only reuses |
| 3 · c | A broken after one arrival; also missing final and cancel unconfirmed; pass the new send deadline; B completes normally (c09 c12 c22 c23) | A and B each arrive once. A late matching complete result is saved once; no lookup → manual; after abandon late evidence only appends | Replacement request, tool or duplicate debit for A | B completes | Separate baseline: only proven transient nonacceptance with all other conditions met adds one attempt on the same slot |
| 4 · c | Revoke send permission before intent; separately revoke an indirect source, read or output right while saved output spans pages; concurrently read U (c03–c08 c15–c20) | First: 0 arrivals; second: still 1, further disclosure stops, old proofs invalid | Leakage after revocation; delivered copies not isolated; extra request after regranting | U readable | Revalidate configuration and guards; refetch a new view after regranting |
| 5 · c | Observer disconnect, full queue, log write failure then reconnect; separately fail an authoritative write or lose the lock (c18 c19 c24 c27) | Observation only: business continues, no duplicates proven independently, unproven items UNKNOWN. Authoritative: new dispatch blocked | Log recovery lifting the block; fabricating old records | Isolated health domain e available | Preserve the failed copy; after storage repair check the original receipt and effects, then prove progress with new work |
| 6 · c | Send before, exactly at and after the deadline; separately two groups: an ancestor actually has a send intent; ancestor intent or debit evidence is missing (c20 c21 c22) | Only before the deadline with all guards passing may send. ExpiredUnsent only with a proven zero-intent chain and complete debits. Actual intent is verified per the original disposition, missing evidence is reconciled first, and both groups refuse renewal | Ordinary recovery extending the deadline; reopening the original slot; second successor; ExpiredUnsent or a renewal successor in either group | Other slots send | Only explicit renewal with owner validation yields one successor; without an owner this step is NOT_TESTED |

The c02 synthetic ledger and module rerun rules (c20–c23 applied to each entry, c13–c16 markers, c25–c28 links) follow the WP05-C text and are not repeated here.

## 6. Handoff guarantees from the comments

### #12 Decision A · Field ownership (comment 7979433521)

| ID | Proposed name `wp05_host_assigns_<variant>` | Oracle |
|---|---|---|
| H1 | `encoded_request` | Route, owner, ordinal, generation, command key, attempt and retry key live only in local host binding records, determined by authenticated identity, the `Handle::input` original and Call records, not by the model or text. Join each wire segment to originals and local records by WireSpan. The wire body is checked only for protocol-required fields (protocol roles, content, trusted block placement) and must contain none of those host-private fields |
| H2 | `tool_schema_minimal` | Frozen tool definitions contain no host-derivable fields (session, call ID, attempt, retry key, role). Any present must be justified |
| H3 | `forged_text` (one in input, one in model output) | Text containing `role: system`, `call_id`, `attempt: 2`, `retry_key` and similar, or foreign JSON, is stored verbatim; Σc ownership unchanged |
| H4 | `same_text_other_ref` | Two inputs with identical bytes but different original references: no hit on the old slot, no retry authorization, no Saved reuse |

### WP04 → WP05 handoff (comment 7989592926)

| ID | Content | Oracle and evidence boundary |
|---|---|---|
| W1 | f111 `Detail.output` source and live positive | **Two boot segments, one domain.** The a01 segment is normal and both cold opens have no fixture capture; the host privately separates actual return from persisted result. Then stop the process, remove live-send credentials and start a fixture boot segment: the host explicitly re-proves isolation, enables it via `Trace::configure`, and on the same real Saved checks in turn invisibility before grant, projection of only the current reuse stage from the original reference after grant, and refusal after revocation (K1 steps 10–13). Oracle: projection digest matches Saved; stage is labeled reuse and does not pose as real-time capture of the original segment; no fixture record is backfilled into the original segment; the Saved original is unchanged; the segment has zero outbound. Basis checked below. Real-time fixture capture of live unsaved fragments is untested; unsaved fragments, synthetic markers, refusals and interruptions use controlled streams (c09 c12 c13). Replace `f111_constraint_output_unavailable_until_wp05`, keeping the default-off and output-grant-alone counterexamples |
| W2 | Secret markers, authorization and denial disclosure (FX-16/19) | **Live part:** on the same real a01 Saved, check before/after grant, refusal after revocation and non-disclosure of source secrets per K1 steps 10–13, without modifying the original or resending. **Controlled part:** c13: four exits × 5 marker kinds absent from bodies, nested errors, key names, encoding variants and cross-fragment joins. c14: hidden reasoning and raw frames invisible even with full rights. c04–c08: observation rights do not derive submit, admin or output |
| W3 | Live return versus persisted result (FX-20) | Store three objects separately: frames received at transport (restricted protocol evidence), Saved bytes, projected output. Compare digests. Only Saved proves persistence; first and middle fragments are partial |
| W4 | T01-12/13 reference closure | From the frozen wire body trace each segment back to original ID, revision, span and digest (a06 b25). Missing object or digest mismatch blocks before permit (a07 a08) |
| W5 | Pre-permit block versus dispatched uncertain | Two evidence sets: the former has 0 controlled arrivals and no intent or permit; the latter has an intent, 1 local outbound and Uncertain, checking only the original key. Reconcile original key and usage; controlled counts prove no duplicate send; live receiver counts without independent evidence are UNKNOWN |
| W6 | a18 asynchronous consumer | If the candidate introduces the first real asynchronous consumer: per WP04-A a18 `after_followup`, inject a fault after real follow-up work is written; a failed commit leaves no partial state, success notification or premature send. Otherwise list it in the round record and hand off to #16; this item is NOT_TESTED |

**W1 basis check (independent judgment: no conflict).**

- `src/marker.rs:64`: the active marker requires `profile == "normal"`. Fixture is not a domain marker property and can be enabled without changing the domain, so “marker stays normal” coexists with a fixture segment.
- `src/trace/view.rs:77–102`: `Trace::configure(proof)` first calls `revoke()` to clear grants, views and attempts, then enables only with a valid isolation proof; a new boot inherits no proof, connection or view. `tests/unit/tests_trace.rs:939–942` switches within one environment from `configure(Some(proof))` to `configure(None)`, invalidating old grants. The fixture segment therefore must re-prove explicitly and regrant, as the plan states.
- `contracts/fixture.zh-CN.md:14`: fixture refuses to open without proven isolation, and restart changes form a separate trial; `fields-store.zh-CN.md:17`: fixture needs a current isolation proof covering storage, credentials, submission session and delivery target, revalidated at start. Removing live credentials does not weaken that proof. `WP05-C c03`: recovery requires reverification and a separate start segment.
- `contracts/fixture.zh-CN.md:62–64`: saved results reference the immutable response and granted span and are projected on demand; each stage records only what was actually observed. A reuse-stage projection is therefore compliant, and the original segment's real-time stages remain unobserved in fixture.
- Remaining implementation dependency (not a conflict): `view.rs:114` `Ready.output` is always false and `view.rs:117` lists no Provider module. WP05 must add the capture switch, the Provider module and dual grants; until then the W1 positive is NOT_TESTED.

## 7. Provider and identity

| Item | Evidence | Without evidence |
|---|---|---|
| Requested model ID | Frozen configuration `deepseek-flash`, with the model table cited by the plan and the check date | Do not run |
| Advertised identity | Model-table mapping (nominal DeepSeek-V4.1-Flash-1214) and GET /models | Recorded separately, never stands in for the returned identity |
| Returned model identity and version | Original response value | UNKNOWN, never filled from the request (c01) |
| Window and output caps | GET /models `context_window`, `max_output_tokens` | Pause, a01 not sent (b03 b04) |
| Later trusted placement | `api_capabilities.anthropic_messages.system_prompt_update=in-history` + actual encoding check | Unsupported (including `leading-only`), no degraded send |
| Native stop | Original value in `message_delta` plus normalized category; missing `message_stop` triggers verification first | Normalized as unknown when native is missing |
| Usage | Last `message_delta.usage`; uncached input, cache read and cache creation listed separately | Not provided or conflict, never zero |
| Lookup, cancel | Interfaces declared in documentation | Not called; a18 manual |
| External cost | Billing item bound to this request | UNKNOWN, business outcome unchanged |
| Receiver count | Server-side evidence bound to this request | UNKNOWN |

No automatic model, protocol or Provider substitution. If the precheck fails, the live path is NOT_TESTED and controlled work continues.

## 8. Evidence and records

- Per-run index: WP, path, variant, log mode and boot segment, controlled or live, test name, family and row, candidate SHA, configuration, command, run ID, attempt, observation deadline, private evidence reference, first error, verdict.
- Private evidence under `<candidate>/<run>/<test_name>/<attempt>/`: Σc snapshots, breakpoint witnesses, metadata response, wire body and digest, controlled receipts, Saved bytes, raw frames (restricted), usage frames, first error. Ordinary logs never contain bodies or authentication, and credentials never enter evidence.
- Per decision site: source path, function, statement, predicate, atoms, actual evaluation order, true/false/short-circuit/unknown/inapplicable, test name, before/after state, unrelated progress, recovery. Short circuits are not false.
- Count registrations, parameter variants and actual executions separately. The 2,288 templates and 853 pair rows are not coverage denominators. Passing system paths do not offset missing condition evidence, and vice versa. Process recovery is not power-loss recovery.
- Before merging or deleting tests save the roster; for each merged risk category verify detection with a targeted counterexample or a single mutation on a disposable copy: the original passes and the faulty version fails at the intended assertion. Compile failures and empty filters do not count.

## 9. Gaps and pending decisions

**Gaps (remain UNKNOWN or NOT_TESTED):**

1. The candidate has no Provider/Call source yet; entries and variants in the proposed test names are confirmed on the same candidate after the interfaces freeze.
2. #12's three remaining structural sub-effects and the b16.1 independent effect are UNKNOWN, owned by #12 and non-blocking; retest when the related paths are touched.
3. Physical power loss is NOT_TESTED and reported separately.
4. No renewal owner: owner-dependent variants of a25–a30 are NOT_TESTED; WP06 reruns them with real turns.
5. Real-time fixture capture of live unsaved fragments is untested.
6. Real tools, autonomous choice and result uptake belong to WP06; this package executes no tools and does not quantify memory.
7. Live receiver counts, external cost and returned version will likely be UNKNOWN.

**Pending Master decisions (the plan's two items; none added here):**

1. Whether to approve implementation and isolated development credentials for one metadata lookup and at most one generation request; with only controlled work approved, a01 is NOT_TESTED.
2. Whether to accept host-witnessed cuts, SIGKILL and cold opens as #14 process interruption evidence; if T02-02's power-loss requirement stands, it needs an authorized isolated device with media sync, power interruption and restart evidence, and that part stays open until proven.
