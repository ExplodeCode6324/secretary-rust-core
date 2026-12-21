# A1 and A2 · Dispatch and fulfillment acceptance

[Scenario index](index.en.md) · [中文](dispatch.zh-CN.md) · [Architecture](../README.en.md)

WP03 candidate from audit counterexamples at 914f527. These are expected observations for implementation. A1 maps to N21 and N24, A2 to N06, N18 and N24, extending T07, T09, T10 and T14.

## Executable case expansion

- WP08 creates an authorized immediate write through normal entry and inspects actual versions in an isolated root. WP09 repeats external branches with an Agent whose delivery can be independently verified. WP10 adds scheduling, WP11 entity rebinding, WP12 lagging alignment. Claim only actual entry points exercised at each stage.
- Start with one open task, one unused item, one Ready execution and satisfied conditions. Role, sources, target, preimage, revisions, grant, capabilities, time and holds all allow dispatch. Prepare a disjoint read. Keep all other guards passing except stated changes. Run each listed value separately. Flip each conjunct independently to change the result. Split mutually exclusive variants.
- For each durable transition also crash before commit and after commit before receipt, then replay the same key. Only complete rollback permits reentry under current authority. Committed commands return the original receipt. Reconcile unobserved effects after permit commit without rebuilding permits. For each case, variant and fault record input sequence, decision and review scope, transaction, business key, Task and Execution, Action, approval, holds, actual delivery count, target before and after, and user explanation. Unknown counts cannot be reported as zero.
- In each blocked case also verify a disjoint read completes, with no new effect permit, approval consumption or partial acquisition. Retry after the stated repair. Only still authorized and unapplied items can continue. For permanent refusals prove the original stays closed and independent valid work succeeds.

## A1 · [Final dispatch transaction](../modules/action.en.md)

| ID | Change or injection | Protection and recovery evidence |
|---|---|---|
| A1-01 | All pass, review exactly reaches latest possible input, no pending range | One commit records review boundary, attempt and holds. One handoff. Reopen against original attempt |
| A1-02 | Accept “do not send today” without task ID after queueing before release. Restart before parsing | Block old send, continue independent work. Once corrected, keep old plan disabled and reassess revised instruction |
| A1-03 | Unparsed input precedes Task creation, scope unknown | New target also waits. Only release after proven Unrelated |
| A1-04 | Only a proven disjoint scope changes and stays pending | Current action proceeds without global catch-up. Other scope still waits |
| A1-05 | Review behind by one possible input. Separately inject a required gap despite sufficient upper boundary | Block each. Restore originals and verify continuously through current boundary before reassessment |
| A1-06 | Two sends potentially affected. Main records NeedsDecision, then Master holds just one | Both wait before decision. Only excluded target proceeds afterwards |
| A1-07 | Earlier correction unresolved, later same-scope input unrelated. Separately advance only background alignment | No skipping gaps or clearing on background watermark. Resolve earlier input to progress |
| A1-08 | Fail between clearing Applied dependency and invalidating old grant | Commit both or neither. Reopen never exposes usable old grant with cleared dependency |
| A1-09 | Insert relevant input after scope read before final transaction without changing old revisions | Discover insertion. Persist wait and yield. Recompute after review |
| A1-10 | Correction after permit commit. Separately prove prevented handoff, completed handoff or lost contact | Establish no late delivery for first, verify effects for second, keep last unknown until proven. Freeze new effects throughout |
| A1-11 | Accept correction after native start before effectful tool | Keep start record, hold tool. Resume only original run after clearance |
| A1-12 | External start enables two effects, one pending | No handoff or partial tracking dispatch. After explicit split and recheck deliver only cleared scope |
| A1-13 | Pause before a continuation, steering or reply that could enable pending effect | Block each enabling control, permit verification and mitigation. Reconcile original control after clearance without restart |
| A1-14 | Independently change source visibility, withdrawal, correction revision, requirement revision, target preimage or control revision | Each mismatch blocks. Reread evidence and target. Replan if needed. Old payload invalid |
| A1-15 | Independently lose role rights, active settings grant, Scope grant, required tool or executor capability | Deny unauthorized action. Separate unsupported from unknown. Recheck current scope and capabilities after repair |
| A1-16 | For strict writes test pending, denied, expired, revoked, wrong target, wrong content and consumed approval separately. Also match grant | Only a valid matching unused grant permits one release. Otherwise require a valid new decision without reusing approval |
| A1-17 | Occupy root, target or shared desktop separately, also test Fenced | No partial acquisitions. Compete again after holder risk clearance evidence, never by timeout |
| A1-18 | Due condition Met changes to NotMet, Unknown, expired proof or disabled rule | Hold or reject each. Require refreshed conditions before deadline, otherwise apply expiry rules |
| A1-19 | Rebind WeChat recipient, switch sender, replace session or revoke control independently | No stale route. Verify identity, session and grant before choosing route again. Post-handoff change only reconciles original |
| A1-20 | Target lacks required conditional write or readiness passes but endpoint cannot preserve target binding | Reject each explicitly. Recheck a route that can enforce required conditions |
| A1-21 | A clear first mandate without task ID. Create immediately and by schedule in both modes. Also pend or deny strict approval | Commit Applied, list and ownership together. The first execution needs no manual review. Without approval no creation or self-grant. After denial unrelated plans advance |
| A1-22 | Before a due plan ask only “Why is it stopped now?” or append “Do not send today”. Keep Provider offline | Settle the pure query at acceptance without a model. Never apply the whole-input rule to mixed text. Hold the send until resolved. Master can decide directly |
| A1-23 | Chat and a non-template question without task ID. Supply complete semantic proposals in a Saved final response and a read-only tool group | Main.assess records Unrelated from originals including future targets. No added tool, dedicated send or renewal. Replay cannot double-settle |
| A1-24 | Omit proposal, clause, original or basis separately. Also overlap spans, use wrong turn, subject or stale revision, or mistake a stop for chat | None settles intersecting scopes. Expose gaps and keep the block. Recheck after valid evidence or Master's decision |
| A1-25 | Unresolved free text faces parking, quota exhaustion, Provider outage or restart alongside trusted disjoint work | Hold possible intersections including future targets of unknown scope. Resume review at the original step. Also verify Master can resolve by scope via input.review without model or quota |
| A1-26 | Combine a new mandate with a correction to old work. Also apply only one of two directives in the same scope | Creation cannot erase another pending review. Freeze old permission with the correction. Advance only after every intersecting clause resolves |
| A1-27 | Race automatic review with a manual ruling. Also revoke access, withdraw or change target revision before settlement | Only current evidence can commit. Stale proposals cannot overwrite rulings. Reread scope and receipts before reassessment |
| A1-28 | Separately register Work, issue a local reminder, query records and add an occurrence. Also pend approval or fail writes | Settle by corresponding receipt and continue proven unrelated work. Review alone consumes no approval. No Applied for uncommitted writes |
| A1-29 | In both modes read originals, page and probe capabilities read-only. Revoke before the next page or change the probe to a possible write | No individual approval for pure reads. Deny revoked access. Unproven reads cannot take this exemption. Recheck current scope on restoration |
| A1-30 | First strict commitment in the middle of a tool group or final answer. Pend then deny, revoke, expire or mismatch. Keep prior delegation and pending correction | Parked while awaiting approval. On failure commit one nonacceptance explanation with Closed and Handled. Preserve earlier results and skip later calls without another model request. Restart and check disposition, delegation and outstanding correction |

## A2 · [Delivery opportunities](../modules/task.en.md) and [clock](../modules/scheduler.en.md)

| ID | Change or injection | Protection and recovery evidence |
|---|---|---|
| A2-01 | First immediate grant with all guards true | Claim once. Available to Reserved on release, Spent on effect proof. One effect |
| A2-02 | Concurrent equivalent delegations under one grant, different command keys | One Ready per delivery. Other returns existing reference. Reverse order yields same count |
| A2-03 | Replay same command with identical payload or change payload under same key | Original receipt or Conflict. No extra occurrence. Continue via original receipt |
| A2-04 | After success and release change call key, task, wording, Agent or native session separately | Spent still blocks. Refer to matching existing proof without second delivery |
| A2-05 | Bump requirement revision without new count before release, after release or after completion | Transfer only authorized unused items. Reconcile dispatched work first. No refund for completion. Old plan invalid |
| A2-06 | Identical text with independent grants or ambiguous repetition | One per proven grant. Wait for Master on ambiguity. Content hashing cannot merge or add grants |
| A2-07 | Replay explicit “send once more” grant after success | One additional occurrence with predecessor, source and separate proof. Reject third delivery |
| A2-08 | Model changes item ID, invents count, omits source or exceeds authorized targets separately | Reject unresolvable mapping. Verify original authority and bind original opportunity |
| A2-09 | Competing path reserves after availability read before commit | One reservation. Other transaction gets no permit and follows original attempt |
| A2-10 | Fail commit after resource or delivery reservation for external group and native tool separately | Roll back together. Native start consumes no delivery count. Recheck to one effect only |
| A2-11 | Lose receipt, time out, request cancellation, discontinue or restore older copy after reservation | Reconcile each first. No refund without proof. Fence same target. Spend on original channel proof |
| A2-12 | Remove either non-application or late-delivery exclusion, then satisfy both | Missing either retains reservation. Return only with both. Recheck grant before another attempt |
| A2-13 | Multi-target task with success, proven non-application and unknown outcome | No repeat of success. Reauthorize unapplied item only after excluding late delivery. Fence unknown until resolved |
| A2-14 | Sent without delivery, delivered unread, completed unreported. Require next evidence level each time | Report proven scope only. No resend. Settle remaining condition on proof or reporting |
| A2-15 | One item complete. Test remainder cancelled, independently failed or possibly applied separately. Also complete all before cancellation | Cancelled retains partial delivery, Failed states failure scope, uncertainty stays under review. Prior full completion yields success without erasure |
| A2-16 | Duplicate notifications, concurrent scans or restart after enqueue at same periodic instant. Also test next valid period | One valid dispatch in original period. Independent next opportunity after prior settlement |
| A2-17 | Switch immediate to scheduled, duplicate plans for one authorized instant, replay catch-up or rescan old instant under revised rule | Never reclaim occurrence. Continue unused opportunity by original identity. Only authorized new period permits separate dispatch |
| A2-18 | Periodic candidates before, at and after activation. Repeat around revision | First eligible instant includes activation. Exact revision boundary stays with old rule. New rule only afterwards |
| A2-19 | Register one-off Work before due, exactly due, between due and deadline, exactly at deadline and afterwards. Also set deadline no later than due | Wait, eligible, eligible, missed, missed respectively. Reject invalid interval. Require valid explicit catch-up interval or skip |
| A2-20 | No deadline, unknown condition through deadline, pending approval crossing deadline after enqueue, previous execution overlapping | No deadline still requires valid conditions. Miss unqueued expiry or overlap. Settle queued unsent expiry. Approval cannot extend interval |
| A2-21 | Clock rollback, jump forward, unreliable time, timezone revision mismatch, repeated or nonexistent local instant | Never rewind cursor. Scan jumps in batches. Suspend uncertain time or mismatched version for verification. Distinguish repeats by UTC, record gaps as skipped. Recheck occurrence identity after restart |
| A2-22 | Race late Wake with cancellation in both orders and replay notification after restart | One late TIMER or effective cancellation. Never grant delivery. New ordinary input progresses |
| A2-23 | Vary reservation ownership, live attempt and absence of retriggering one at a time. Test missing proof and explicit mismatch, then all satisfied | On any uncertainty or mismatch only reconcile and mitigate. Continue the original attempt only with all conditions and other guards valid. Reopen and verify the original permit, reservation and single effect |
| A2-24 | Race different offsets, aliases, wording, call keys or clause boundaries on one unstructured grant | One frozen list and first occurrence. Reuse the verified target and deny added items. Reopen and check complete source and unique claim |
| A2-25 | Multiple recipients on one source. Test independent conditions, missing item, wrong account, ambiguous match and unauthorized splitting | Commit only a complete one-to-one match. No partial enqueue on ambiguity. Recheck after Master identifies items. Prove each separately |
| A2-26 | After success restate via new input, correct target only, explicitly grant independent work or substitute a model claim of addition for the original | Restatement and correction give no refund. Only independent authority creates a fresh opportunity. Reject missing original and check historical effects after relinking |
| A2-27 | “Send once more” has no predecessor, multiple candidates or a unique reference. Race new keys and replay the same additional input after restart | First two await a ruling. A unique reference adds one successor with predecessor and original additional basis. First occurrence stays spent |
| A2-28 | Without Task, race local reminders on one source, switch turns, shift evidence offsets and change body. Test both modes | One notice. Same body returns receipt, changed body gives Conflict. Consume one approval in strict and none in default. Presentation and read state stay unchanged |
| A2-29 | Two independently authorized reminder criteria share one source. Select each, supply only source, invent purpose or borrow external delivery evidence | Publish each explicit choice once. Clarify ambiguity and deny unauthorized use. After supplying registered criteria handle only unpublished items |
| A2-30 | Explicitly add after first local publication. Cite first, additional, mixed or withdrawn evidence | First still returns prior result. Addition gives only one more. Never guess mixed intent. On withdrawal return only permitted status without publication |
| A2-31 | Invalidate approval, change list or withdraw source before local commit. Also crash after commit before receipt | First three create no publication or approval consumption. Recheck on valid evidence. For committed work find original notice by authorized item without resending on lost receipt |
