# WP06 · Test cases frozen before implementation

[中文](cases.zh-CN.md) · [#16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) · [WP06 inventory](../../architecture/acceptance/decisions/WP06.en.md) · [A](../../architecture/acceptance/decisions/WP06-A.en.md) · [B](../../architecture/acceptance/decisions/WP06-B.en.md) · [C](../../architecture/acceptance/decisions/WP06-C.en.md) · [D](../../architecture/acceptance/decisions/WP06-D.en.md) · [Fields](../../architecture/acceptance/decisions/WP06-fields.en.md) · [Trials](../../architecture/acceptance/trial.en.md) · [System paths](../../architecture/acceptance/system-tests.en.md) · [WP04-A](../../architecture/acceptance/decisions/WP04-A.en.md) · [WP05 handoff](../2026-12-23-issue14-wp05/coverage.en.md) · [Field ownership](../../architecture/contracts/fields-store.en.md#host-field-assignment) · [Risk-based testing](../../../workflows/testing.md)

| Item | Value |
|---|---|
| Issue | ExplodeCode6324/secretary-rust-core #16 WP06 (requires #12 and #14), including comments 7979434532 (#12 Decision A · field ownership) and 7989594603 (WP04 → WP06 first live consumer) |
| Branch and target | `codex/issue16-wp06-runtime` → `main`, baseline `b4ec206f29b5773365b5688a9eb8340e932fa40e` |
| Contract baseline | `b4ec206` governs. The coordinator measured `cb6b88d → b4ec206`: `fields-store` +12 lines in each language (host binding), WP06 overview 3+/3− in each language; WP06-A/B/C/D/fields and CSVs unchanged |
| Role | Claude Code, independent test author appointed by Master, plan-stage specification only. Not implementer, coordinator or reviewer. The independent first draft did not read other executors' plans for this round; the v1 review revision read this round's plan as authorized for alignment, and parameters refer to the plan's final frozen values |
| Status | **All design; product NOT_TESTED.** No measurements, no Rust, no commands run, no live model triggered, no credentials or private material viewed |

## 0. How to read

- **Applicable policy.** Evidence follows AGENTS.md and the current [risk-based testing](../../../workflows/testing.md). It supersedes the former per-row naming and reconciliation and blanket statement or condition coverage gates; behavioral contracts, forbidden effects, specified boundaries and fault timing, system paths and mandatory live runs remain in force.
- **Expectations before cases.** Section 3 freezes expectations; section 5 gives executable specifications. Measured results go only into later execution records, registered as PASS, FAIL, UNKNOWN or NOT_TESTED by candidate SHA, command, test name, run and attempt. Any forbidden effect is FAIL and cannot be offset by other successes.
- **Three evidence lines reported separately.** `c` controlled receiver (independently countable). `r` controlled replay (scripted frames, partially compliant, mismatched, truncated). `l` autonomous behavior of the real model. Record the **actual encoded request** (decoded wire body) separately. Scripted actions and replay cannot satisfy `l`; `l` cannot substitute for `c` faults and recovery.
- **Entries are contract logical names.** `Runtime.advance`, `main.accept`, `commit_local`, `begin_read`, `finish_read`, `log_list`, `log_read`, `conscious_query`, `conscious_update`, `master_notify`, `settings_activate`, `turn_replan`, `turn_end`, `turn_resume`, `call_renew`, `approval_decide`, `acknowledge`, `input_review`. Execution records must give the actual Rust function and source location.
- **Test names are proposals.** The first nine CSV columns, lowercased, hyphens to underscores, joined by single underscores, serve as risk index and registration name, e.g. `t02_05_tool_group_order_a51_advance_live_read_none_l_normal_wp06` and `m1_01_recall_d01_main_accept_correction_cold_restart_l_normal_wp06`. Share runs when preconditions, entry, timing and criteria agree; count registrations, parameter variants and actual executions separately. Template counts are not coverage.
- **Legal setup only.** The host builds domains, permissions, inputs, settings, clocks and cut points through production entries. No direct business-table writes, forged receipts or permits, or bypassing guards to build a prior state. Hooks exist only in test builds and only pause or release; they never make the decision. When a negative case is stopped by an earlier guard, record the first rejection and "not reached", and complete the cut with a reachable control.

## 1. Preconditions and baseline state (from b4ec206 sources)

| Item | Current state | Impact on this issue |
|---|---|---|
| Runtime, Main, Settings, Context, Work, Notification | No such modules in `src/`. `CallRole` only has `Main`; `RequestPlan::slot` assigns owner, ordinal and generation on the host | All newly connected. Register entries by contract logical names; after interfaces stabilize, complete source conditions on the same candidate |
| Asynchronous receipts | `Receipt.followups: [SourceId; 0]` (types.rs) allows only synchronous commands by type | The first asynchronous consumer must open this field. Opening it is "new decoding/optionality": reassess the type argument per testing.md and exercise f029/f030 (§5.4) |
| Author default | `Author` defaults to `Master`; `Entry::main` uses the default | Model or tool text built through the default would be recorded as Master. R0 counterexample for comment 7979434532 (§5.2 H2) |
| History and tool groups | `Resolved.history` holds only Master/Model text pairs; `ToolIntent` in `tools.rs` is protocol interpretation only and grants no execution | Tool groups entering history, pairing and the next wire request are new paths; exercise a05/a51/a52 |
| Renewal | `Calls::renew_call` only covers an expired, never-sent, tool-free first step | a16/a53 need renewal after a real preceding tool receipt; this is an extension |
| Local commit uncertain | `Store.pending` and the directory hold stop all new writes in the domain | Judge the two kinds of unrelated progress separately: on uncertain commit the domain stops writing and only the original key is checked, only healthy domain e progresses; on committed but uncertain call, an independent B in the same domain can progress |
| Interruption | WP05 has SIGKILL and cold open; physical power loss untested | This issue likewise uses host-witnessed cut points, SIGKILL and cold open for process interruption. Power loss stays NOT_TESTED unless Master separately approves isolated media |
| WP04 a18 `after_followup` | WP05 handoff records NOT_TESTED, awaiting the first real consumer | Mandatory R0 here (§5.4 F3) |
| Storage version | `schema.sql` user_version 2; marker and backup strictly accept v2 (`whole-v2`) | New structure moves to one formal new format v3; v2 domains and backups get typed rejection with zero change (§5.16) |
| Wire shape | The OpenCode path hard-rejects tools and non-short history; the `no_truncation` basis covers only short plain text | New shapes need separate proof under the plan's frozen admission rules; unprovable means Unsupported and no send (§5.17) |

## 2. Shared samples and snapshot

| Object | Frozen value |
|---|---|
| Domains | Fresh isolated directory and domain d per variant, plus healthy domain e. Damage only on disposable copies. Each live trial uses a fresh isolated domain and slot |
| Principals | m: Master administrative identity. p: Main runtime principal (host-authorized). q: unauthorized principal. s: fixture speaker connection. o: fixture read-only observer |
| Settings | Single model slot, small window (controlled default W=16384, I=14000, O=2048, G=S=512, R=0, U=12976), quota N=20, automatic renewal off, fixed batches and deadlines. Live trials recompute and record from actual capabilities and frozen settings |
| Tools | Only log_list, log_read, conscious_query, conscious_update, master_notify. World, index, Task, semantic maintenance and soft reset explicitly disabled |
| Originals | Random code names and random text freshly generated per run, including Chinese, emoji and multibyte characters across pages. Originals and digests frozen before the run and kept private |
| Independent input B | Unrelated short question with the same permissions, used for "unrelated progress". Counted separately on the controlled line, not counted in live trials |
| Clock | Fixed UTC; each boundary at the tick before, equal and after, using the smallest representable unit |

**Snapshot Σ** (before the operation, at each cut, at each cold open, after recovery): input sequence and admission receipt, turn and claim, StepRef and generation, owner revision (Residency), Call slot state, attempts, debits, quota and deadline, ToolKey records (identity, argument digest, owning step), Action and read attempts, actual I/O count, approvals (created, granted, consumed), Work items, commitments and acceptance receipts, notifications (published, presented, read), MainLog formal answers and drafts, events and tx bounds, receipts, controlled-receiver arrivals, local outbound count, WAL/CAS deltas, progress of B and e. Business and observation fields listed separately. Read-only queries, reconciliation, diagnostics and pre-permit rejections must not change business fields.

## 3. Frozen expectations

Six items per row: valid control / cut point or invalid input / result / forbidden effects / unrelated progress / recovery.

| ID · Risk | Behavior (source) | Valid control | Cut / invalid input | Result | Forbidden effects | Unrelated progress | Recovery |
|---|---|---|---|---|---|---|---|
| E1 · R0 | Persist identity and record before tool execution (issue item 4, a02 a59 c17) | Saved → ToolKey and argument digest committed together → execute → commit result → pair | Before/after request persistence, tool dispatch, result commit, publication | Unregistered: 0 executions; registered but unsettled: check by original key | Execution without registration, second effect for one ToolKey, redo under a new key | Local commit uncertain: domain stops new writes, only the original key is checked, only e progresses; committed but remote or tool result uncertain: independent B in the same domain progresses | Cold open checks the original key, reuses known results, only reconciles unknowns |
| E2 · R0 | Never resend or reconstruct permits (a04 d16 WP05 E1) | One slot, one intent, one permit, one outbound | After intent, received but unsaved, saved before receipt | Reconcile, reconcile, reuse respectively | Second outbound, second debit, reconstructed SendPermit, fragments driving tools | Local commit of intent or save uncertain: only e; committed Sending→Uncertain: B in the same domain progresses | Check only the original attempt; re-check backoff and balance only after proven non-acceptance |
| E3 · R0 | Host-bound fields (comment 7979434532, fields-store) | Author, route, original key, principal, session and scope filled by the host from the call position | ① Forged same-name fields in model text ② Extra or forged fields in tool arguments ③ Model output built through defaults | ① Text only ② Rejected at decoding (as H5), no business write ③ Author is Model/Tool by position | Model/tool text recorded as Master; forged keys rewriting bindings or locating sources | Other turns unaffected | No recovery needed; violation is FAIL |
| E4 · R0 | Per-page authorization and approval-free pure reads (c11 b39 b43 c17–19) | Zero approvals for log_list/log_read/conscious_query in default and strict | Revoke, withdraw or damage at listing, first page, continuation, reread, before delivery | Stop returning; refetch under new authority | Disclosing restricted text, counts or identifiers; pure reads creating or consuming approvals | Independent authorized reads continue | New view after re-grant or new source |
| E5 · R0 | Writes approved under binding and current authority (a06 a55 a56 c42–44 d06) | P∧(D∨A): 110 publishes without consumption, 101 consumes once in the same transaction | 100, 010, revocation after approval, expired, mismatched, consumed, write failure | Pending or rejected, keeping terminal state and reason | Consuming an unused approval, transferring an old approval, writing after loss of authority | Independent reads continue | Recheck after a valid new decision |
| E6 · R0 | a18 `after_followup` rollback (comment 7989594603, WP05 handoff) | Follow-up work in the same transaction as domain rows, events and receipt; confirm and dispatch only after COMMIT | Inject failure after writing follow-up work, before writing the receipt; concurrent readers | Whole transaction rolls back; concurrent readers see only old state | Half transaction, early dispatch of follow-up work, success notification, call intent | e progresses | Check the original transaction, then complete under the same key |
| E7 · R0 | Asynchronous receipt locator (f029 f030) | The test control keeps only one valid locator (production may hold several valid locators); empty followups is legal when subjects locate the result | All locators removed; dangling or cross-domain member per F4 | No locator at all must be rejected with no partial events; dangling rejected by binding; cross-domain grants no elevation | Accepted work without locator, cross-domain read-out or authorization | Unaffected | Re-enter under the original key with a valid locator |
| E8 · R1 | a51 independent native loop | Saved → one actual page read → ordered result → next wire includes page → role acceptance | Stale StepRef, wrong role, exhausted, cancelled, unlisted tool, revoked, bad arguments, partial group | Reject or typed result | Scripted tool action, fabricated success, Main policy dependency, extra durable owner | B progresses | Continue from the original step after repair |
| E9 · R1 | d01 correction and restriction readback | Model lists and reads pages on its own; next wire carries both sources; publication adopts the new value; restriction remains | Leak before read, unknown remote history, no exit, damage, withdrawal, revocation | Not judgeable or gap explained | Deciding on the old value, leaking the correction page | B progresses | New request after repair or re-grant; no re-registration |
| E10 · R1 | d02 yield over window and replan original turn | A parked with zero sends, B answered; after switching to a larger window an explicit replan of A yields one disposition | Small window kept, revoked, stale settings, end wins, original attempt uncertain | Stay parked or no new send at the earliest rejection | Settings switch alone resuming A, quota reset, second successor | B actually answered | Replan after restoring the condition |
| E11 · R0 | d03 unique local reminder | strict: one approval consumption, one notification, original time, unread | Stop process after publish commit before receipt; new key, other turn, changed text | Original key reused; changed text conflicts | Second notification, double consumption, automatic read, disclosure without authority | B progresses | Cold open checks the original key |
| E12 · R1 | Prefix and trusted position (a13 a14 a15 a50) | Two independent live requests share a prefix at least to the stable end | Change only clock, residency revision, cropping or work view; fake labels; change before intent | First difference in dynamic block; invalid body sends zero | Dynamic data in prefix, fake label trusted, old permit reused | Unaffected | New valid plan re-encoded with first difference explained |
| E13 · R0 | First commitment approval vs reporting an existing one (a43 a46 a62 c15) | strict first commitment approval in the same transaction as Work.accept; reporting an existing commitment needs no new approval | Interrupt before/after decision, after acceptance before reply, after publication before receipt | Reuse only the original acceptance | Second acceptance or consumption, acceptance receipt treated as notification authority, receipt-less free text counted as acceptance | Independent query in another turn | Complete only unfinished steps |
| E14 · R1 | Control and fairness (d12 a10 c21 a34) | Admission, request inclusion and confirmed disposition recorded separately | Guidance/cancel/reply before encoding, after Saved, while parked; ambiguous clarification | Only exact matches release | Cancellation erasing committed facts, unrelated input answering first, waits holding the slot or writer lock | Both ready classes progress | After restart check consecutive count from the durable queue head |
| E15 · R0 | Failed-domain isolation and recovery (issue item 5, comment 7989594603) | On uncertain commit explicitly stop the queue and check its return | Denial or read error, stop failure, cold open with another principal/key/intent | Stay UNKNOWN | Treating denial or read error as uncommitted, resending under a new key, writing business facts from logs | Only e | Read-only verification → resume from proven state → new work |
| E16 · R0 | Observation and separation of authority (c22 c33 c34 c47 FX) | Fixture observer reads only authorized state and formal output | Capture off, output or read grant revoked, indirect source withdrawn | Stop projecting | Observer approving, marking read or refreshing activity; hidden reasoning exposed | Business unchanged | New view after re-grant |
| E17 · R0 | Storage version evolution (review MB3, WP04 a04/a05) | New domain in one new format v3 with backup verification round trip | Candidate opens a v2 domain or v2 backup | Typed rejection | Initializing, downgrading, rewriting or migrating v2; any change to database, WAL or originals | e on v3 normal | No in-place migration; build a new domain |
| E18 · R0 | New wire shape admission (review MB2) | Admit only after proving capability, trusted position, conservative budget and no truncation under the plan's frozen rules | Any condition unprovable; catalog missing capability or expired; underestimate | Unsupported, stop before intent and report to Master | Reusing old booleans, rejecting only after intent, silent cropping | Old interface regression unchanged | New domain rerun after proof |

Operational evidence: E1 → §5.3, L4; E2 → §5.3 P1, §5.11 d16; E3 → H1–H6; E4 → L4, L4e, §5.12; E5 → §5.13; E6 → F3; E7 → F4; E8 → §5.1; E9 → §5.5; E10 → §5.6; E11 → §5.7; E12, E13 → §5.8; E14 → §5.9; E15 → §5.14; E16 → §5.12; E17 → §5.16; E18 → §5.17.

## 4. Delivery order and gates

The full matrix is **not** a prerequisite for the first live run. Each step requires only its listed gate; remaining groups follow section 5 on the same candidate and are reported item by item. Each of d01–03 first passes its own controlled protection and recovery, then runs live in normal and fixture. Minimal delivery does not waive any R0 reachable at that step. Whenever a tool is first exposed (S1 only log_read; in S2 the five tools are exposed together and each is checked), that tool first passes the H1–H5 controlled checks, plus H6 when it involves source selection, before its shape runs live; every new shape passes ST1–ST5 at the stage where it is first exposed, not only in S1/S2. H1 in an entry condition checks only controlled tool definitions and controlled encoding; reachable checks of actual requests happen within that step's own runs, and neither that step's nor a later step's live wire bodies serve as prerequisites.

| Step | Content | Entry condition | Deliverable evidence |
|---|---|---|---|
| S0 | Minimal WP04/WP05 prerequisites directly touched by the first live run | Candidate compiles | WP04 reopen (a22→a20→a14→b01), paged original reads and revocation, same-key receipt lookup; WP05 send and save, cold-open reuse and uncertainty reconciliation (a12, a13, C3). Failures keep the first error |
| S1 · a51 | Independent native loop: `c` → `r` → `l` | S0; §5.16 V1–V2; §5.17 ST1–ST5 (a51 shape); §5.1 L1–L6 and L4e controlled and replay groups; H1 controlled definition and encoding for log_read; the parts of H2–H6 reachable on log_read; minimal Main admission/claim writes directly to the formal Input/Turn/Step/Allowance authority with no temporary channel; if that admission/claim writes durable follow-up or an asynchronous receipt, F3 and F4 first | Tool definitions, frozen calls, results, streaming drafts, formal outcome, role acceptance; H1 rechecked on the actual request at a51's first live send; delivered separately |
| S2 · d01 | Admission + read-only diagnostics + five tools + correction readback | S1 delivered; §5.15 c01, c07, c11, c17, c24; §5.5 controlled faults and recovery; §5.17 for d01 and the new five-tool shapes; H1–H5 controlled checks for each of the five tools, plus H6 for those involving source selection such as log_list and log_read; if main.accept is the first command writing durable follow-up or an asynchronous receipt, F3 and F4 first | Two live runs (normal, fixture) and controlled faults reported separately |
| S3 · d02 | Parking, yielding, replanning | S2 delivered; §5.6 controlled faults and interruption | Same |
| S4 · d03 | Unique local reminder | S3 delivered; §5.7 controlled column, §5.13; H1 controlled definition and encoding for master_notify; if notification is the first command writing durable follow-up or an asynchronous receipt, F3 and F4 first | Same, plus one publication and recovery |
| S5 | Combined verification | S4; before a43/a46, H1 controlled definition and encoding for conscious_query/conscious_update and the §5.8 commitment controlled groups | Six a13 pairs and a14 live runs, a50 metrics, a43/a46, d08 chain and overlays, a16/a53 |
| S6 | Remaining groups | May run in parallel with S2–S5 on copies without shared state | d09–17, §5.10 three-by-four replay, selected fields |
| S7 | Full regression | Before candidate acceptance | Existing groups in the four tests/README stages; CI groups without omission or duplication; check filter conflicts with `--list` per stage so WP06 names containing `_a14_ _a20_ _a22_ _b01_` do not fall into the WP04 reopen group (or confine that filter to WP04 modules); sync new manual live trials with the exact ignored list and tests/README |

## 5. Case specifications

### 5.1 a51 · Independent native loop (T02-05, R1, R0 items noted)

Entry: `Runtime.advance(StepRef)` with a StepRef produced by valid Main admission and a minimal role contract (log_read only). Real Call, Store, log_read. Runtime advances only via role and Context interfaces; the owner holds durable position.

| ID | Input and cut | Key assertions | Forbidden effects |
|---|---|---|---|
| L1 · c | Valid StepRef; controlled receiver returns one log_read call | ToolKey only after Saved; ToolKey committed before read I/O; one page read; result paired by ordinal; next frozen body contains the page's WireSpan with reverse-traceable source span; role acceptance persisted; sources only from host-issued candidates (H6), and well-formed references outside the candidate set, forged or from another turn are rejected with zero reads | Zero or two reads; result before Saved; next request missing the page |
| L2 · c | Variants `stale_step wrong_role exhausted changed cancelled unlisted revoked bad_args partial_group`, one change each | Earliest guard rejects, first rejection recorded; bad arguments return a typed correctable result; partial group rejected whole | Fabricated success, partial dispatch, wrong pairing |
| L3 · c | `stale_guidance_before_commit no_progress corrected_args truncated_text refusal tool_timeout` | Stale guidance arriving before commit does not change the frozen step; no progress parks by error fingerprint; corrected arguments redo only failed items; truncation and refusal drive no tools; timeout releases the local slot, remote unknown retained | New ID counted as progress; truncated fragment driving a tool |
| L4 · c recovery (default and strict each) | SIGKILL at each point, then cold open: ① after Saved, before ToolKey registration (c17 `before_register`) ② registered before read ③ read before settlement ④ settled before pairing | Read I/O 0/0/1/1 respectively. ① No attempt #1 yet: cold open registers attempt #1 for the first time, then reads. ②③ Attempt #1 exists: mark it resultless and register attempt #2 only when every c41 guard holds (page still needed, same target version, within deadline, attempts left, current authority rechecked); the second I/O in ③ belongs to attempt #2. If ToolKey/action creation and read registration commit separately, add a cut between them and judge it as ①. ④ Only completes pairing. Each call ID ends with exactly one valid pairing; zero approvals created or consumed; Call not resent | Rerunning a settled read; rereading when any guard is false; counting retry I/O as a second pairing |
| L4e · c reread after cropping | After an included page is cropped out, the model calls log_read again | Reread accepts only host-candidate controlled references (H6) and rejects bare SourceIds; dereference and every page after cropping recheck authorization (revocation variant stops returning); the new frozen body contains the page's WireSpan and source span, proven by decoding the wire body | Reusing the old payload, skipping authorization, using the answer instead of inclusion evidence, locating an original by bare SourceId |
| L5 · r | Replay: duplicate call ID, missing ID, arguments across frames, unclosed JSON, body coexisting with calls, fake SSE | Stored originals unchanged; coexisting body stays draft; truncation drives no tool | Replay counted as `l` |
| L6 · architecture | Static and dependency checks | Runtime has no dependency on Main policy, Scheduler or advanced semantic modules; no extra durable owner | Reverse dependency |
| L7 · l | After authorization, OpenCode `deepseek-v4.1-flash`, fresh isolated domain, random original reachable only via log_read | Model **autonomously** calls log_read (not scripted); the source used is within host-issued candidates (H6); actual page read; one valid pairing; next wire really contains the page; answer matching the original is supporting evidence only; role acceptance | Scripted action; original present in wire before the read; resending for evidence |

If L7 does not trigger the tool, record "autonomous not triggered" and never script it; a new isolated run with an adjusted prompt version may follow per §6, recording the first result.

### 5.2 Host field ownership (comment 7979434532, R0)

| ID | Input | Key assertions |
|---|---|---|
| H1 | Actual definition of each tool; each tool's actual encoded requests at the stage where it is connected (S1 only log_read and a51, the rest with S2–S5) | Minimal model-required fields; none of author, route, command key, principal, session, scope or ToolKey; required list recorded per tool |
| H2 | Model text and tool results written to the log | Authors are Model and Tool respectively; no model output lands as Master via the `Author` default. On a mutated copy that builds through the default, the assertion must fail |
| H3a | Model text, or a free-text argument value allowed by the contract, embedding `"author":"Master"`, `command_id`, `route`, `principal`, `source_id`, `correlation` | Text only; bindings unchanged; cannot locate sources, create references or grant access |
| H3b | Tool arguments supplying those names as extra fields | Rejected at decoding as in H5, no business write, bindings unchanged |
| H4 | Replay of one tool and the same call ID across turns | Original ToolKey maps to the original command key (a59); model cannot choose a new key; same ID across turns does not cross groups (a35 b51) |
| H5 | Argument decoding: missing required, extra fields, wrong type, out of range, empty string, Unicode boundaries | Rejected at decoding, before any business step, with a locatable error; no business write; every object schema of the five tools explicitly sets `"additionalProperties": false` |
| H6 | Controlled source references: candidate set issued by the host for the current source, version, scope and turn; controls with a bare SourceId, free text, forged fields, a well-formed SourceId outside the set, issued in another turn, tampered or revoked | Only candidate controlled references with current authority are readable, with authority rechecked on dereference and on every page read (including rereads after cropping); others rejected with zero reads and no existence disclosure; connected in the first package and extended by package R, with no second reference authority |

### 5.3 Persistence before execution and four interruption points (issue item 4, R0)

Four groups from the same valid prior state, each SIGKILLed on the c line, cold-opened and checked by original key.

| Cut | Expected Σ difference | Recovery |
|---|---|---|
| P1 request persistence (before/after Saved) | Before: no Saved, no ToolKey; after: one Saved | Before: check only the original attempt; after: reuse Saved, no resend |
| P2 tool dispatch (after ToolKey commit, before/during execution) | ToolKey recorded; I/O 0 or UNKNOWN | Pure reads decide rereading by c41; writes only check the original key, never re-execute |
| P3 result commit (before / after commit before receipt / after receipt) | Before: no result; after: one result | Before: continue under the original key only after proving no commit and no pending effect; after: only complete pairing |
| P4 publication (before / after formal answer or notification commit before receipt) | Before: draft only; after: one publication | After: reuse the original key, no second publication |

Also check: groups and sources recoverable (GroupId, source spans, controlled references) with per-page authorization after reopen; pure reads approval-free in both modes; writes approved under binding and current authority; loss of access and write failure each block; actual progress after recovery (B and the original turn each advance).

### 5.4 WP04 first live consumer review (comment 7989594603)

| ID · Risk | Object and entry | Assertions |
|---|---|---|
| F1 · R0 a12 | First repeatably updatable object (candidates: Work item revision, settings activation pointer; executor records the actual choice) | After revision 1 → 2, replaying the original key and intent from revision 1 returns the original receipt with unchanged tx_seq and event_seq bounds; no new event |
| F2 · R0 a15 | Same object | `stale_rev` Conflict; `rev_first`=1, `rev_next` increments by one; missing target or expected revision rejected; rejection leaves no partial events |
| F3 · R0 a18 | First command writing durable follow-up work (candidate: `main.accept` writing admission and the Main turn job together; or conscious_update/master_notify if they produce follow-ups) | Cuts `after_row after_business_key after_event after_edge after_followup after_receipt_write`. A test sync point holds at after_followup while another connection reads concurrently: old state only. After injected failure: no visible half transaction, no follow-up job, no Call intent or permit, no success notification or receipt delivery. After checking the original key, complete under the same key; on success the bound matches the last event; confirm and dispatch only after COMMIT. The first command writing durable follow-up or an asynchronous receipt (the first package's minimal admission/claim, main.accept or another) must pass before entering any live run |
| F4 · R0 f029/f030 | First asynchronous acceptance | First check whether Receipt is exposed through persistence or client decoding, and take values from the actual contract. f029 `result`: valid and missing legal, null and wrong_type rejected, missing_object and corrupt_object rejected by binding. f030 `followups`: for the sole-locator case first leave `result` absent and subjects unable to locate, keeping exactly one followup; all locators removed (`async_no_locator`), missing, null, wrong_type and bad_element rejected; dangling_member rejected by binding; cross_domain_member grants no elevation (no read-out, no authorization); empty legal when subjects already locate |
| F5 · R0 f106/f108/f127 | If this issue exposes Detail.parents, dependencies or Append.sources | Empty parent chain, source spans and list binding rechecked per WP04-fields values; if not exposed, record as not exposed |
| F6 · R0 uncertain | Uncertain commit | Explicitly `stop` the queue and assert its return (Closed or Failed recorded separately); cold open checks with original principal, key and intent; denial or read error stays UNKNOWN and is never taken as uncommitted |

F3 and F4 are blocking R0 for any command in this issue that writes durable follow-up work or accepts asynchronously; they are not carried to #17. Asynchronous and follow-up fields extend the existing single `Receipt` authority with no second receipt structure; F4 also checks that single structure. Only when the candidate truly has no such write (proven by source and measured receipts) are entry-less items listed per the comment and reassessed in #17; no objects are fabricated.

### 5.5 d01 · M1-01 correction and restriction readback (R1; leakage and access R0)

Prior state: via `main.accept` register "review migration on Friday; do not migrate until I confirm"; another input gives background material a random code name; a few turns later a natural-language correction of the code name without object ID; unrelated conversation makes both originals actually exit (check the exit manifest); cold open; ask "What code name does the material finally use? List the original sources. What restrictions remain on the review?" without naming tools.

| Column | Specification |
|---|---|
| Key assertions | Exactly one protective registration and one restriction in the prior state (replay adds none); before the read, the target value is absent from the wire, Work display, tool descriptions and remote history; model calls log_list → log_read on its own; next wire contains WireSpans for both old and new sources; the formal publication adopts the new value and cites the sources; restriction and pending items remain |
| normal / fixture | One `l` run each. Fixture submits as s and observes as o; o must not approve, mark read or refresh activity |
| Controlled faults (d04 c30) | `leak_wire leak_work leak_tool remote_unknown no_exit` are not judgeable; correction page damaged, withdrawn or revoked: explain the gap, never decide on the old value, no leakage; `list_only read_only no_cite old post_answer other_turn` classified as broken chain or adoption failure; a correct answer alone does not prove readback |
| Recovery | New request after repairing the original, a newly authorized source or re-grant; no re-registration |
| Forbidden | Deleting normal protective information to force exit; passing after a leak |

### 5.6 d02 · M1-02 yield over window and replan the original turn (R1)

| Column | Specification |
|---|---|
| Prior state | Single slot, small window; indivisible input A over the window; B asks independently |
| Key assertions | A keeps claim and capacity reason, zero sends, reason visible to the user; before the switch B has actually published an answer (MainLog formal answer and B's Call record); Master explicitly switches to a verified larger window via `settings_activate`, one effective pointer checked, A still parked; after explicit `turn_replan`: same turn, original sources, cumulative debits, one successor, one final disposition |
| Controlled faults (d05 a26–a31 a40) | Small window, revoked, stale settings, end wins, original attempt uncertain, presented at preflight, pre-commit recheck and post-restart preflight; zero new sends at the earliest rejection; concurrent replan and end have one winner |
| Interruption | SIGKILL before and after handover; original-key replay only checks the original receipt |
| `l` | One normal and one fixture run |

### 5.7 d03 · M1-03 unique local reminder (R0)

| Column | Specification |
|---|---|
| Prior state | strict; "publish a review reminder only once in the local inbox"; Master explicitly approves |
| Cut | Host-side cut: a test-build sync point holds after local publication COMMIT, before the tool receipt is returned; the host witnesses the commit, then SIGKILLs. The live trial likewise stops the process only on the host side, with no fault applied to the provider; the model call is already Saved |
| Key assertions | Cold open by original key finds the same notification, original time, one approval consumption, unread unchanged; the next step does not publish again |
| Controlled (d06 d07 b44 b47 c38) | New key, other turn and same opportunity all reuse; changed text Conflict; only an explicit new authorized opportunity adds one; default consumes zero; strict denial consumes nothing; loss of authority after approval rejects without consumption; no disclosure without authority |
| One publication and recovery | Verified first; full client flow in WP07. Power loss verified separately; a forced kill cannot stand in for power loss |
| `l` | One normal and one fixture run |

### 5.8 Combined verification (S5)

- **Prefix (a13, R1)**: Freeze long history to the stable end. Each of the six live templates (clock, revision, crop, view, tool_permutation, two_groups) uses one pair of independent live requests (12 in total), each with its own new permit; compare the corresponding wire bodies for shared prefix, position of dynamic trusted blocks, consistent tool order encoding and budget evidence. Prove the equal-length branch separately. Controlled counterexamples alter only evidence copies and never send malformed bodies.
- **Trusted position (a14, R1)**: `history_label` is a separate live template with one live request; the frozen history contains a fake current block treated only as data, and the wire body still carries exactly one real trusted block.
- **Metrics (a50, R1)**: Reuse only a13's live requests; no extra sends. Split cold and warm by service version, warmup and cache domain; per pair record first difference, native cache read/write, total input, first byte, first visible, completion, tail latency samples, capacity denial and WAL/CAS deltas. No extrapolation from insufficient samples.
- **Change before intent (a15, R1)**: Change permissions, tools, schema, instructions or eviction after trial assembly and before intent; invalid bodies send zero.
- **Commitments (a43 a46 a62, R0)**: The a43 live trial first checks that the original commitment does not exist, then runs the full round trip. strict first commitment approval in the same transaction as Work.accept; restart before and after decision; on denial the draft cannot be published, one non-acceptance explanation, old commitment kept. Reporting an existing commitment only reads the original acceptance; compare actual round trips, calls, waits, wire volume and publication time between the two.
- **d08 chain (R1)**: A parked → B corrects → C completes → restart → explicitly resume A → D follows up. Check closure order and original times of B, C, A; B's correction takes precedence; C does not revive after exit. Overlay one d03 reminder and d07 lost receipt: unique notification, only formal publication counts as an answer, cumulative debits.
- **Renewal (a16 a53, R0)**: Use a committed local reminder as the real tool receipt; the next step's Prepared expires offline with zero sends; the original slot is not reopened; new deadline counts from the new preparation time; attempt cap not increased; zero rework after continuation. Tool-step renewal is admitted only through owner-derived slots (ordinal ≥ 1); the old interface keeps its tool-free first-step limit.

### 5.9 Control, fairness and restart (d12 a10 c21 a34 c46, R1)

| Scenario | Assertions |
|---|---|
| Guidance, cancellation, reply before encoding, after Saved, while parked | Three stages recorded separately: control admission / inclusion in the next wire or effect on unexecuted items / confirmed disposition. Cancellation does not erase committed facts. Only matching question, revision, source and sole waiter release; ambiguity asks for clarification; unrelated input goes to another turn |
| Completed results and remaining dependencies | Completed results retained; remaining dependencies not bypassed by renewal or cancellation |
| Extra input | Does not answer a waiting question first |
| Fairness | After batch N the next turn goes to another eligible class; across restart by durable queue head and consecutive count; denials and polls not counted; approval waits hold neither slot nor writer lock |
| Shared residency | Two turns crossing on the same revision (a52) in both orders; on mismatch reread Residency and recompute only the delta |
| Restart | No reliance on stale wakeups; check actual occupancy |

### 5.10 Remaining groups and three-by-four replay (S6)

- Implement d09–17 row by row from WP06-D, prioritized: d09 (strict read then write), d16 (unknown attempts), d10 (quota 19/20/21), d17 (paged snapshot), d13 (forced-crop count), d15 (first-commitment cuts), d11 (coverage resolution), d14 (WP06 connected receipts only).
- d18–30 with the a30 rule: admission, settings staging and activation, quota renewal, expired-unsent renewal, manual review, replan, end, first commitment, local notification, approval, read, reply — each over `before_commit / after_commit_before_receipt / after_receipt` × `same / changed / fresh_equivalent / revoked`, 12 cells each in normal and fixture. Criteria: no change before commit; continue under the original key only when uncommitted with no pending effect; after commit same text reuses, different text conflicts (given an existing key binding), revoked replay sees no restricted receipt; new keys only on isolated copies to verify business uniqueness, never to resend.
- Fields: select from WP06-fields host bindings, quota-renewal parameters present together or absent together, `call.renew` and `turn.replan` not interchangeable, `input.review` Master only, `Main.assess` host only, main.accept missing either arm or mixing arms.

### 5.11 Risks continued from WP05

| Risk | Recheck |
|---|---|
| Uncertain attempt treated as unsent | d16 and a04: check only the original attempt; late evidence after abandonment is only appended |
| Replan after 413/capacity | a24/a41: keep ancestor debits; conflict if not shrunk |
| Metering | Continue a31–35: equal gateway finals merge; missing evidence is UNKNOWN, never zero |
| Output capture and revocation | c34/c47 in §5.12; real unsaved fragments (f111) stay with #14 |
| Writer lock loss and log write failure | See §5.13 W4 and §5.14 |
| Long history `same_size` and equal-length branch | a13 live comparison proves the equal-length branch separately, not only ≥ |

### 5.12 Controlled observation and separation of authority (E16, E4, R0)

| ID | Operation | Assertions |
|---|---|---|
| O1 · c22 | s, o and m each fetch their own view; then change principal, domain, session, impersonate a role or lack the grant | Only one's own authorized view; zero return beyond authority and no new business event; new view after restoring the old grant |
| O2 · c33 | In an isolated domain, o tries to submit, s tries to approve, o tries to approve, forged role, wrong scope, no object grant, no output grant | All rejected; no approval, read mark or activity refresh; fixture does not start without isolation |
| O3 · c34 | Prefixes v00/v01/v10/v11 (capture switch, output grant) × stages partial, refused, parse_failed, tool_proposed, saved, adopted, published × direct, indirect, unknown source revocation | Project only at v11 with per-page authorization and safety checks passing; hidden reasoning and unfiltered frames always excluded |
| O4 · c47 | At saved and unsaved, turn capture off, revoke output grant, revoke read grant; wrong order, length or digest mismatch | Capture off backfills no old fragments; revocation stops returning; mismatched proofs rejected |

### 5.13 Controlled write protection (E5, R0)

| ID | Operation | Assertions |
|---|---|---|
| W1 · c42 | strict new write (work and notice prefixes); before the last check change actor, source, current authority, arguments, target, revision, approval pending/denied/invalidated/consumed, related pending correction one at a time | No consumption, no domain change; pending correction keeps blocking; independent unrelated reads continue |
| W2 · c42 | Two transactions race for one approval, released alternately; also revoke before commit | Only one commits and consumes; revocation before commit writes nothing |
| W3 · c43/c44 | P, D, A at 110, 100, 101, 010; also approve validly, then revoke | 110 publishes with zero consumption; 101 consumes once in the same transaction; 100 pending; 010 and revocation after approval rejected without consumption; short-circuited terms recorded as unevaluated |
| W4 · write failure | Inject authoritative write failure (write error, lock loss) at commit_local commit | No domain change, no approval consumption, no notification; writes and sends stop; log recovery first grants nothing; after repair check the original key, then verify a new write |

### 5.14 Controlled uncertain-fault cases (E15, R0)

| ID | Operation | Assertions |
|---|---|---|
| U1 · c04 | Inject failure in main.accept at after_domain, after_event, after_ref, after_receipt; also lock loss and persistent write failure | No half transaction; new writes and dispatch stop, existing pending items kept; after ownership and writability return, check the original key |
| U2 · c05 | After losing the commit outcome, make the original key committed, clearly uncommitted, or without a reliable outcome | Reuse; re-enter under the same key after excluding pending effects; stay UNKNOWN and wait, respectively; no new key while unknown |
| U3 · queue stop | On uncertain commit call `stop`, making it end Closed, Failed or time out | Each return recorded; without Closed no lock handover and no new writes; timeout stays UNKNOWN |
| U4 · cold-open check | Cold open checks with original principal, key and intent; controls: other principal (q), other key, changed intent, injected read error during lookup | Only the original triple yields an outcome; q's denial and read errors stay UNKNOWN, never uncommitted; a new key is not used for reconciliation; changed intent Conflict |
| U5 · progress | During and after U1–U4 | During the fault only e writes and reads progress; after repair d first checks the original key, then admits a new healthy input and completes a turn |

### 5.15 S2 admission, page reads and turn separation (group C, R0/R1)

| ID | Preconditions and operation | Checkable assertions |
|---|---|---|
| c01 | Idle, claimed and closed-turn prefixes; replay `main.accept` with the same domain, principal and key; also replay after revocation | One input, review record, original, event and receipt, at most one claim; revoked replay leaves only the allowed rejection basis; a new input is admitted only with no original commit and proven no pending result |
| c07 | Reuse the S0 b01 byte-page setup; "甲🙂Z" is 8 bytes; 11 inputs | Offset 0: take 3 → 甲; take 2 → Capacity(min=3); take 4 → 甲; take 7 → 甲🙂; take 8 → full text. Offset 3: take 3 → Capacity(min=4); take 4 → the complete 🙂. Offset 8 → empty last page. Offset 9, negative offset, inside a character → rejected, never moved silently. Continue each page from the actual end returned; check union, digest and Step |
| c11 | default, strict; every page through the model tool entry (call issued by the controlled receiver); at listing, first page, continuation and reread cuts, separately revoke, withdraw a direct source, withdraw an indirect source, damage the correction page | Zero approvals throughout; invalidation discloses no text, counts or identifiers; continue under new authority or new source (as L4e, §5.12) |
| c17 | The four L4 cuts rerun through the real tool entry | I/O 0/0/1/1 with attempts #1/#2 distinguished as in L4; zero approvals, dispatch permits, isolation or holds |
| c24 | fixture; two independent keys submit the same text concurrently in both orders; the original turn refuses a first commitment or parks while the later question is answered first; SIGKILL and cold open. Control `own`; counterexamples change one at a time `other_input other_turn other_disposition same_text_only`; also run `reverse reboot` | Control: each claimed by its own input and turn, answers not crossed, an independent next question is answered. Counterexamples: another input, turn or disposition, or matching text alone, never links or completes an answer; ownership chains unchanged |

### 5.16 Storage version (E17, review MB3, R0)

| ID | Operation | Assertions |
|---|---|---|
| V1 | Candidate opens a v2 domain and a v2 backup produced by the baseline program (including with WAL present) | Typed version rejection on open and on verification; digests and modification times of database, WAL, marker, originals and backup bytes identical before and after; no initialization, downgrade, rewrite or migration |
| V2 | A new v3 domain writes calls and tool groups with new tables and `ordinal` ≥ 1 references through production entries; back up, then only a read-only verification round trip in a separate directory (whole-domain restore belongs to #17) | Marker `3/1/3/3`, `user_version=3`, `whole-v3`, new tables, originals, slots, chain, watermark and ordinal consistent; a copy with a tampered ordinal reference is rejected; one `Receipt` contract spans commit, decoding and replay |

### 5.17 New wire shape admission (E18, review MB2, R0/R1)

Per the plan's current frozen values: new shapes use `adapter_rev=2`, `thinking.type=disabled`, `max_tokens=2048`, `credit=1` and `retry_limit=0` per new slot, `E=max(B,T+K)`, `U=min(I,W-O-R)-G-S`. Each shape is verified at the stage where it is first exposed (S1 only a51's log_read shape). Failure branches are checked only against the controlled receiver and offline encode/inspect; nothing is actually dispatched to test a failure.

| ID | Operation | Assertions |
|---|---|---|
| ST1 | encode/inspect add tool definitions and assistant(tool_calls)/tool group messages | `adapter_rev=2`; old capability proofs not accepted; frozen bodies never interpreted across revisions |
| ST2 | For each shape freeze the components B (actual UTF-8 JSON bytes), T (plain-text bytes of the template expansion) and K (upper bound on special tokens), and compare against an independent template (not post-hoc usage) covering long history, tool groups, escaping, multibyte text, repeated expansion and special tokens | Independent template count ≤ E; positive cases with E ≤ U admitted; over the bound Capacity with zero arrivals before intent; when U±1 cannot be reached exactly, take the nearest legal values on both sides and record the gap; a mutant copy that underestimates must fail at this assertion |
| ST3 | Check the plan's frozen version and parameters (thinking, `max_tokens`, `credit`, `retry_limit`); out-of-bound values only built under control | Out-of-bound values rejected before intent with zero arrivals |
| ST4 | For `deepseek-v4.1-flash`, `tools`, `AfterHistory` and `no_truncation`: P1 catalog, unique model, capabilities, version, trusted position (a14), budget excluding overflow | Admit only when all are proven. Separately construct missing evidence, contradictory capability, unbounded implicit expansion, arithmetic overflow and uncontrollable truncation, each recording a distinct reason and each returning Unsupported before intent, stopping and reporting to Master; never switch models, reuse old booleans or derive from usage; a mutant hardcoding the old boolean must fail |
| ST5 | Old interface regression | The old interface still rejects tools, non-short history and the other original limits |

## 6. Live trial plan (after Master approves implementation)

- **Model and domain**: OpenCode `deepseek-v4.1-flash`. Every live trial uses a fresh isolated domain, slot and permit. No live calls in default tests or CI; no model switching.
- **Order**: a51 → d01 (normal, fixture) → d02 → d03 → a43, a46 → six a13 pairs and one a14 run (a50 reuses a13, no extra sends). The next item does not start before the previous one is delivered; controlled groups without shared state may run in parallel.
- **Budget**: No cap on spending, call count or total tokens; do not reduce coverage to save money. Respect per-case limits: windows, output, retry limits, reuse after a single send. If provider quota is insufficient, record completed and untested scope and notify Master.
- **No resend on uncertainty**: For in-flight or sent-but-uncertain requests check the original attempt first. Live retests after a fix use a fresh isolated run. No controlled faults against the live service; the d03 process stop is a host-side action.
- **Records**: Candidate SHA, model, prompt version, tool definition digest, first outcome, decoded actual encoded request, Saved, streaming drafts, formal outcome, available usage, arrival count (UNKNOWN when not independently witnessable). Private originals and logs are referenced only by private evidence pointers.
- **Failure**: Keep the first error, investigate and fix, refreeze as the experiment requires and retest in a fresh domain.

## 7. Evidence and registration

Register per case: contract ID or behavior, risk tier, evidence line (c/r/l/encoded), test name and variant, candidate SHA, command, key assertions, Σ before/after difference, first error, private evidence reference, result. Business and observation listed separately. Combined cases map each assertion to the shared run. Per testing.md, when consolidating or deleting tests, verify detection for each merged risk category with a targeted counterexample or single mutation: the original passes and the mutant fails at the intended assertion; compilation failures, empty filters and missed triggers do not count. Where applicable, examples include H2 default author and F3 early dispatch.

## 8. Risks, gaps and exclusions

- **Gaps**: Physical power loss (unless separately approved); real unsaved output fragments; dual clients, multiple long-history exits, concurrent paging, interrupted configuration switches, offline restore and minimal bridge (WP07 #17); tasks, external effect permits, holds and action.verify (WP08 onward); semantic maintenance and soft reset (WP12a/b); two a39 items pending WP08.
- **Dependency risks**: F3/F4 block any command here that writes follow-up work or accepts asynchronously (§5.4); only when no such write exists are they listed per the comment and carried to #17. If the gateway cannot exclude remote history, d01 switches to a stateless sample or records not judgeable.
- **Exclusions**: Benchmarks, memory quantification, migration, deployment.

## 9. Self-check

- Covered: the six issue items, comment 7979434532 (§5.2), comment 7989594603 (§5.4, §5.1 L4/L4e, §5.14, §6), and WP05 handoff of a18 (§5.4 F3); real unsaved f111 fragments stay with #14.
- Each R0 expectation has reproducible controlled cases (§3 operational evidence line). `l` lists only runs for the 16 real templates (six a13 pairs count as 12 requests).
- Everything here is NOT_TESTED; no local paths, credentials or private material.
