# Invariants and falsifiable acceptance criteria

[Architecture](../README.en.md) · [中文](invariants.zh-CN.md) · [D01–D18](../decisions/architecture-decisions.en.md)

IDs are for [WP03][wp3]. Each row names the basis, protection observable under fault and actual progress required after recovery. All are specifications awaiting verification.

| ID · Owner · Basis | Protection assertion | Proof of continued work |
|---|---|---|
| N01 Store / Log · A01 T01 | Power cuts across CAS publication, commit and receipt leave no dangling acceptance or duplicate command | Reopen to one result by key and export by source offline after repair |
| N02 Call / Settings · A05 B02a T02 | Crash after saved success and switch. No resend or stale grant | Reuse old reply and execute once under current rights. New turn uses new version. Failed application keeps prior version |
| N03 Context · A06 B04 X02 T03 | After two real evictions hang semantic services. Keep safe eviction and block forced steps even on mixed paths | On cold restart the model enumerates and pages both originals without search. Match to actual later requests. Restore forced eligibility only with health |
| N04 Maintenance · B05 B05a T04 | Invalid IDs, quotations or structure leave view intact. Bound retries, keep tuning and chat | Fill only gaps and publish once. Separate publication, request adoption and answer time |
| N05 Context / Provider · P02 T05 T06 | Huge inputs and tool results preserve protocol without unchanged loops | After resizing or segmentation match sent body to estimate input and resume pages without gaps after restart |
| N06 Action · A03 B06 T07 | Lose receipt after write. Fence unknown effects without resend and verify successive overwrites per revision | Unrelated due task advances. Release after effect and process checks and handle remaining scope |
| N07 Execution · A07 B07 B08 T08 T09 | Acceptance, pending approval and lost contact never imply completion. Unsupported control cannot succeed | Settle against objective after native or manual evidence. Find full history from Main after uninstall |
| N08 Schedule / Main · A01 A03 T10 T14 | Duplicate triggers and restart cause no duplicate effective dispatch. TIMER lacks Master rights | Advance after missed-trigger decision and observe acceptance, display and read separately |
| N09 conscious::work / World · A04 X03 X05 T11 | Commitments survive working view loss. Stale snapshots cannot revive superseded facts or closed tasks | After rebuild read corrected fact by effective time, settle obligation on evidence and publish report |
| N10 Call / Log · B03 B05b T12 | Keep revisions separate with 19, 20, 21 concurrent paged items. Preserve final frames despite missing usage. Lost writes cannot imply zero | Complete one revision or resync. Late metrics get a new revision without replay. Check [FX](../acceptance/fixture.en.md) output and answer attribution |
| N11 Supervisor / Index · P04 P05 T13 | Backlog cannot starve Main. Stable polling creates no business events | Observe waits and resources. Resume contiguous progress without duplicate commits |
| N12 Main / Call · B01 B02b B11 P03 | With quota 20 yield at 21. Separately test uncertain sends. Neither loses claim | Answer unrelated inputs. Resume original step with renewed quota. Investigate unknown requests first. Separate first fault from later refusals |


**N13 · Scope / Execution (A03, B06, B08, extending T07, T09).** On permanent contact loss list verification history, unresolved targets and holds through the administrative interface. Reject stale or unauthorized discontinuation. Restart after Master confirms Discontinued. Check that task closure is possible, original effect remains unknown, resending with a different key fails and work on an independent root completes. After late proof clears risk verify Scope lifts the fence without repeating the original action. See [runtime](../modules/execution.en.md).

[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5

## Cross-checking requests and authority

| ID · Owner · Basis | Failure to prevent | Proof of progress |
|---|---|---|
| N14 Context / Call · D06 T03 T04 | Logging alone, false settlement on later none or forged status controls | Decode none, safe, forced, mixed. Cold restart across requests 100–102. Reads reduce missing pages only. Settle frozen intersections, separate withdrawals and reset boot count with pending spans intact. Unrelated answers continue |
| N15 Supervisor / Context · D05 T04 T05 | Mixed plan commits after degradation, dropping status to fit or endlessly shrinking pages | Change health epoch at commit and allow only safe cuts. Explain overflow without sending. Verify successful reassembly after recovery probe and progress |
| N16 Main / Executor · D03 D11 T09 | Role escape, ambient privilege escalation or external registration changing approval mode | Verify actual tools. Main lacks files and send, Task lacks cross-domain reads and maintenance has no tools. In strict check every pure read page without approval, then deny and approve writes and verify progress |
| N17 Work / World · D07 D08 T11 | Working view outage loses promises or cached receipts, export or dispatch bypass corrections or withdrawals | Read outstanding obligations directly after restart. Reject stale evidence after withdrawal. Reassess only with fresh valid requirements |
| N18 Runtime / Scope · D12 D14 T02 T07 | Replay a whole response group or reissue a permit after an earlier call committed and a later one waits | Reuse first result on restart. Resolve second under current rights and advance once with a complete ordered group. Independent resources still progress |

These are prospective requirements. WP03 should assign real entry, fault point, observation watermark and positive post-repair action to each. Decoding proves request content only. Inspect behavior and outcome separately for correct history use.

**N12 recovery evidence.** Under [send allowances](../modules/agent-runtime.en.md) interrupt after saved success 20 with another step required. Restart cannot create attempt 21. Verify an independent answer and one QuotaGranted on repeated identical Master renewal. Resume the original step without rerunning tools. Another Uncertain dependency still prevents sending. Separately obtain one maintenance successor grant after repair. Require actual gap progress before restoring forced eviction.

## Working memory, windows and entities

| ID · Owner and basis | Injection and protection | Required observable recovery |
|---|---|---|
| N19 Work / Metadata · D07 | Register reconsideration with original migration prohibition. Repeat reads and paraphrases, pass decay thresholds and drop derived segments. Ordinary background can fade. Protected open work and restrictions stay queryable | Rebuild preserves activity time. Duplicate progress applies once. Only complete proof or Master release permits protected retirement |
| N20 Maintenance · D09 B05a | Repeated malformed output on one summary still lets independent segments publish. Check retry bounds, prior version, gap and foreground availability | Repair and reauthorize as needed. Fill only gaps. Restart cannot republish. Recompute consolidation on dependency changes |
| N21 Alignment / Scheduler · D09 | Work due after three months has an unlinked date change. Damage a later page and replay attention. No dispatch using stale date | Repair and verify from gap through current boundary. Restore only valid context. Also discover omissions from an empty view and track owner decisions. Confirm no business plan created |
| N22 Context · D17 | Idle 4 hours at low occupancy. Inject alignment failure, new input and crashes around swap. Never block conversation, drop pending protocols or switch twice | After recovery and eligible idle time, switch once per generation. Verify sent continuation, reset notice, missing pages and forced spans outside summary coverage |
| N23 World / Executor · D18 | Two namesakes, first Agent lacks Computer Use, second probe times out. No identity guess or assumption from registration | Resolve contact, restore probes, verify evidence, current account and approvals, then select an allowed route. No raw credentials in model inputs or diagnostics |
| N24 Task / Action · D18 B06 | Rebinding the account or correcting the target after delegation blocks the old route. Separately lose a send receipt and change Agent. No resend | Reconcile original operation, entity, channel account and content. Late evidence applies only to the original. Distinguish sent, delivered, read and reported. Never reassign historical results |

## v4 · Deciding audit counterexamples

[WP03 candidate cases](../acceptance/index.en.md) retain N identifiers. The following are additional necessary conditions for existing assertions.

| Assertions | Required decision |
|---|---|
| N21, N24 · [A1](../modules/action.en.md) | Cover every potentially relevant accepted input through final permit commit. Pause unresolved effects, continue demonstrably independent work. Later corrections require separate mitigation and reconciliation |
| N06, N18, N24 · [A2](../modules/task.en.md) | Consume the same authorized delivery occurrence at most once across tasks. Revision, rekeying or release cannot replenish it. No refunds on uncertainty |
| N05, N12, N18 · [A3](../modules/main.en.md) | Permit explicit replan or evidenced end after parking. One turn owns input. No mixed exchanges, lost usage or abandoned verification |
| N07, N08 · [A4](../modules/execution.en.md) | Relay questions and reportable partial results before settlement. Deduplicate per revision and accept only valid replies. Partial results cannot prove full fulfillment |
