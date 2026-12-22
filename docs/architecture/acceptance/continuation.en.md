# WP03 · Turn continuation and execution feedback

[Case index](index.en.md) · [Architecture](../README.en.md) · [中文](continuation.zh-CN.md)

Audit-derived scenarios, unexecuted. Start each row independently from its group baseline. Run each listed value, injection point and identity variant separately with other conditions fixed. Establish baseline reachability before flipping each guard. For each rejection verify absence of forbidden events, one success after repair and continued independent conversation. Replay committed commands with identical key and payload. Use a new command for changed intent and retain prior history.

[WP05](decisions/WP05-B.en.md) checks the budget portions of A3-16 and A3-17. [WP06](decisions/WP06-A.en.md) integrates A3 original turns, tools and commitments. Follow the [schedule](routes.md) and [issue inventories](index.en.md) for subsequent checks. All NOT_TESTED.

## A3 · Replan or end with unchanged claims

WP06 minimal [Main](../modules/main.en.md) first checks parking, continuation and local actions. WP05 checks [Call](../modules/provider.en.md) and budgets. WP07 / M1 completes T02, T05, T06 and N02, N05, N12, N18 via real entry points. Recheck combinations involving soft reset at M4.

Turn A claims an indivisible original, exceeds its old window and parks without other blockers. New settings are validated, active, adequate and compatible. Allowance remains. Master calls turn.replan with matching revisions. Compare claims, steps and successor generations, active slot, Call and tool receipts, allowance, actual body, disposition and visible outcome. Tool variants start with two calls, a committed local notice and a second awaiting approval. Close in original order before resuming.

| ID | Change or injection | Required protection and recovery |
|---|---|---|
| A3-01 | Baseline, activate settings then explicitly replan | Activation never reclaims. Replan keeps turn and input with one successor and one Handled after reply |
| A3-02 | Remove admin grant, change turn, expected revision or input owner | Deny or conflict without changing claims. Correct identity and bindings before acceptance |
| A3-03 | Settings Staged, Rejected, superseded or switched before commit | No stale generation. Reselect compatible active settings |
| A3-04 | Window still small, unsupported protocol, missing original or withdrawal | No send. Supply capacity, compatible support, original or fresh valid basis respectively. Never restore withdrawn text by switching |
| A3-05 | Race identical commands, crash before commit or after commit before receipt | Restart with original key yields one binding and receipt. Changed payload under same key returns Conflict |
| A3-06 | Unsent Prepared or race against sending | Replan first closes old slot without sending. An existing send intent requires verification and no reissued old permit |
| A3-07 | Sending, Uncertain or abandoned without resend approval | No replacement. Reconcile the first two against the same attempt. Last requires separate authorization. No refund |
| A3-08 | Saved text, Saved tool group or late old result | Consume once under original protocol. Late results only add evidence. Never rerun a completed tool or prior request |
| A3-09 | B holds slot, depleted allowance, separate approval or unreviewed correction | Replan preserves independent blockers. Require actual slot release, authorized renewal, approval or correction check respectively before sending |
| A3-10 | A group open, B completes with identical tool_call_id, restart and resume A | Decode each send. No orphan from A in B. A pairs only original results in order. One existing notice |
| A3-11 | Missing, duplicate, reordered, misattributed results or no remote isolation | Reject malformed groups. Restore valid pairing or compatible independent encoding and send intact. Allow termination if unrepairable |
| A3-12 | B corrects A target, revokes authority or a soft reset precedes resumption | No prior dispatch rights reused. Recheck evidence and grants. Preserve gaps and original protocol in current generation |
| A3-13 | Master selects turn.end while oversized. Crash on either side of commit | Replay yields one Closed and one Handled per input. Retain cause and obligations. No old send |
| A3-14 | End with unknown call, unowned effect check, missing containment or expired rights | Reject until disposition, owner, containment or grant restored. Unknown never implies no effect |
| A3-15 | Concurrent end and replan or fresh command on Closed | Only one wins at same revision. Reread state. Closed has no successor |
| A3-16 | Shared only, independent only or both. Estimate 1 below U, equal or 1 above | Admit first two sizes only. Independent input excludes output charges. Deduct growth and safety once. Increase binding limit and rebuild |
| A3-17 | U equals 0, critical limit unknown, output over cap or double-counted reasoning | First three block sending until bounds or output are repaired. No extra charge within output. Deduct separate shared reasoning |
| A3-18 | First conscious_update in strict with approval, denial, revocation, expiry or changed version. Restart around each decision. Also run default | Only valid Work.accept accepts once. Park pending approval. Deny draft publication and explain once on rejection. In default check rights without added approval. Preserve existing commitments |
| A3-19 | No Task. Same source and purpose with new key, wording, turn or crash before receipt | One notice or conflict. Fresh explicit grant permits one more. Unread remains unread |
| A3-20 | In strict insert promises early, midway and late in streams. Cross denial, expiry, crash and reconnect with draft and zero exposure settings | Label drafts from first fragment. Buffer throughout for zero exposure. Without a successful tool receipt no formal confirmation, commitment record or corresponding notice. Inspect actual visible fragments and disposition on restart |
| A3-21 | Interrupt after acceptance before reply or after publication before receipt. Also test absent, wrong and invalid confirmation references and reporting existing commitments | Recover original acceptance with at most one publication and no repeated approval. Reject invalid references. Compare actual tool round trips, model calls and latency per attempt |
| A3-22 | Independent same-authority query B arrives while A awaits commitment approval. Finish B first or leave queued and restart around denial of A | Close only A's claims. Preserve separate attribution for B. Never reclaim completed input. Serve queued B. Corrections pending in mixed input remain unresolved |
| A3-23 | Chinese, multibyte emoji, repeated sentences and multipart text. Span units with negation, conditions, quotes or references. Omit delivery or selection, duplicate, change version or misbind object | Compare sent and selected units against accepted originals. Recover byte spans without model arithmetic. Hold ambiguity. Resolve affected scopes only with cross-unit evidence |
| A3-24 | Absent optional review, Saved decoding failure, exhausted repair and restart after repair. Also test trusted typed commands | Process commands that need no proposal directly. Never clear semantic assessment by default. Check original turn limits and first failure. Reuse calls and tools without replay. Human review can resolve |

## A4 · Feedback before settlement

WP08 uses native [Execution](../modules/execution.en.md) waiting for input. WP09 / M2 uses a real external executor for observable capabilities. WP10 / M3 adds T14. WP12b / M4 adds soft reset. Cover T08, T09 and N07, N08, N22. Start with a running execution, valid grants, a delivered reportable part and a question for Master. Never open the task page. Check TaskLog observations, transaction identity, question revision, Feedback key, Main input, [notification](../modules/notification.en.md) and control receipts, outstanding criteria and execution phase.

| ID | Change or injection | Required protection and recovery |
|---|---|---|
| A4-01 | Baseline, pause at Waiting | One question and one part surfaced without polling or completion. Resume original execution after verified reply and all dependencies clear |
| A4-02 | Routine progress only or repeated heartbeat | TaskLog observable. No question input, notification or human activity. Later actual question surfaces |
| A4-03 | Crash on both sides of each question, part or final result commit | No partial commit. Resume committed feedback automatically. Redeliver uncommitted source or mark verification gap |
| A4-04 | Crash before link, after link or before notice receipt returns | Restart by original key leaves one Linked, one input and one required notice. Repeat presentation cannot imply reading |
| A4-05 | Same question refresh, redelivery or reconnect | One record for that key. Legitimate revised content delivered independently. Reject replies to obsolete version |
| A4-06 | Identical text across questions, same ID across executions or same subject across kinds | Distinct deliveries and replies. No merging by text or lone ID |
| A4-07 | Conflicting payload under one key or uncertain native question identity | Preserve conflict and verification alert. No guessed target. Resume on identity proof from original session |
| A4-08 | Superseded, cancelled or expired before link | Evidence-backed Suppressed with no stale publication. Verify replacement or cancellation outcome |
| A4-09 | Supersede, cancel or expire after link or between answer acceptance and dispatch | Auditable history. No stale control dispatch. Reconcile any prior dispatch without applying it to new question |
| A4-10 | Change execution, question, revision or respondent rights, or send unrelated input | Remain waiting. Only a correctly bound authorized reply progresses |
| A4-11 | Race distinct replies or replay identical command | Accept one effective reply per question version. Show conflict or reuse original receipt |
| A4-12 | Disconnect after reply, no native continuation, or additional pause | Verify original control only, manual path, or clearing only proven dependency respectively. No repeated start |
| A4-13 | Revoke before link, withdraw before display or replay invalidated receipt | No stale disclosure. Revalidate with restored rights and valid basis. Display permitted material only |
| A4-14 | Part merely claimed, verified, sibling unknown or remainder cancelled | Update by individual proof. No whole completion claim. Cancellation preserves delivered parts and unknown reconciliation |
| A4-15 | Final result cites a notified part. Replay settlement after restart | One final input referencing previous evidence. No repeated part notification |
| A4-16 | Model slot unavailable or current turn parked | Local question remains visible and answerable. Process only original linked input after recovery without duplicate notice |
| A4-17 | Before, at and after idle threshold inject routine progress, feedback turn, timer or actual Master reply | Only real interaction resets timer. Without human activity allow cleanup at expiry. Process unclaimed feedback first and recheck original anchor |
| A4-18 | At expiry inject continuation conflict, unchecked amendment or inseparable question | Defer if unsafe to preserve. Recheck after disposition. Restart loses no questions and never repeats reset |
| A4-19 | In Ready with a missing start condition, separately receive Core clarification and a forged executor question. Answer with another blocker present or with all clear | Only the local question is valid. Verify one notice for it, zero external controls and zero starts. Stay Waiting with a blocker, otherwise return only to Ready. Restart and require fresh release for a single start |
| A4-20 | Park A on an unanswered question. Complete B/C. Idle reset other closed groups and restart. Receive a current or stale reply | Reset once if isolatable. Route only valid replies to the original waiter. Restore A's protocol without reviving exits. Check current group order on new input |
| A4-21 | At preparation and before publication remove question identity, source, revision, owner, route, recoverable group or continuation capacity individually. Also time out the question | Defer as Deferred when isolation fails and offer repair. Timeout never releases responsibility. Avoid spinning. Recheck repaired generation or restart timing after activity |
