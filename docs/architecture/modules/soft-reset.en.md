# Soft reset · A fresh window in the same Main session

[Architecture](../README.en.md) · [Decision D17](../decisions/architecture-decisions.en.md) · [Context](context.en.md) · [中文](soft-reset.zh-CN.md)

Repeatedly carrying stale reasoning may interfere with continuation even in a mostly empty window. During one idle interval, aim to retire all closed Main history groups including the normally retained recent tail. Keep session identity, parked turns, tasks, Log, protected obligations and reconciliation records. WP03 evaluates effectiveness.

## Eligibility

[Main](main.en.md) measures from the later of accepting real foreground input or the corresponding foreground turn yielding the active slot. New foreground activity advances a durable activity generation. Maintenance, automatic recall, timer scans and independent background tasks do not refresh it. Use verifiable elapsed time. Across restart reuse reliable time evidence or restart the timer on unexplained clock jumps, retaining the generation.

[Settings](settings.en.md) can disable reset or choose a threshold, initially proposed at 4 hours. The application checks at expiry and startup. Skip without prior foreground activity, eligible groups or live ownership after restore, or after success in that generation. Require no Active turn, unclaimed input or ready higher-priority continuation. Isolate pending tool groups and input ownership for Parked turns or defer.

**Long unanswered questions.** For every waiter, check at preparation and publication that question identity, source, current revision, waiting owner and usable reply route are durable. After restart the owning turn or execution, original protocol group and saved receipts must be recoverable independently. The wait pointer and required evidence must fit the minimal continuation. Only then reset other closed history. Route late replies by original question, revision and current authority. No new turn may intercept them or restore old residency from a checkpoint.

On any failure defer as Deferred. Identify the affected question and route to repair, clarification or explicit disposition. Timeout never releases responsibility. Recheck changed dependencies without looping on unchanged evidence.

## States and commit point

```mermaid
stateDiagram-v2
    [*] --> Waiting
    Waiting --> Preparing: idle threshold
    Preparing --> Maintaining: freeze eligible groups
    Maintaining --> Aligning: segments ready
    Aligning --> Verifying: scoped evidence
    Verifying --> Published: atomic switch
    Preparing --> Deferred: cannot isolate
    Maintaining --> Deferred: interrupted or failed
    Aligning --> Deferred: gap or foreground
    Verifying --> Deferred: stale or unsafe
    Deferred --> Preparing: repaired and still idle
    Deferred --> Superseded: activity changed
    Waiting --> Superseded: activity changed
    Published --> [*]
    Superseded --> [*]
```

[Context](context.en.md) alone writes reset state. Deduplicate by session and activity generation. Derive Waiting from time and success receipts. Published and Superseded terminate that generation. Start a new timer for the next one. Persist verifiable progress and dependencies only. No long operation holds a foreground lock.

| Phase | Evidence for advancement and prohibited actions |
|---|---|
| Preparing | Freeze activity generation, residency revision, visible source boundary, settings and whole candidate groups. Verify handled status, locators and usable authorized readback per group. Protect effective inputs, required instructions and live tool exchanges. Defer on any unmet target. Partial cleanup is not success |
| Maintaining | [Maintenance](maintenance.en.md) reuses valid results for retiring ranges, fills required summaries and pending leads, and selects a few relevant [excerpts](conscious-excerpt.en.md). No global resummarization |
| Aligning | [Bidirectional alignment](alignment.en.md) checks originals against affected work for omissions, additions, corrections and withdrawals. Retain actual coverage and decisions needed for continuation. Proposed repairs, missing required evidence or unresolved critical conflicts cannot suffice |
| Verifying | Check the continuation contents below and readback, trial-assemble a minimal next turn for the current model. Require working dependencies and no unresolved handoff gaps. Defer on overflow or version mismatch. No model call or send permit |
| Published | In [one transaction](../system/persistence.en.md) recheck idleness, generation, relevant revisions, grants and health. Switch window generation, exit map and continuation references together with the event and unique success receipt. Prior version is audit only. Re-measure with the actual next input |
| Deferred | Preserve reason and resumable step. Recheck on repair, renewed allowance or bounded backoff. Refreeze changed scope. Stop identical retries without progress. Prioritize input and end obsolete generations as Superseded |

## What carries over

| Content | Treatment |
|---|---|
| Essentials | Regenerate instructions, tools, time and provenance under current grants. Disclose idle reset for this generation and require checking originals for exact history |
| Continuation | Read current goals, remaining criteria, dependencies and reconciliation links from [Work](conscious-work.en.md) and linked domains. Preserve authorized omission counts and paging. Live groups and checkpoints remain with their turns |
| Recent memory | Retain necessary topic summaries and a few justified verbatim excerpts. Retrieve old dialogue, closed tool exchanges and Task details by reference. Never reinsert the entire history as a long summary |

**Interaction with cropping.** Record separate reason and generation. Reset cannot solve current-turn overflow. As recent tail may leave, require at least [forced eviction health](context.en.md) at publication plus functioning maintenance and alignment. On failure retain the prior window and never escalate automatically to forced eviction. Ordinary safe exits remain independent.

**Pending forced ranges.** The window swap neither counts as a forced exit nor clears pending ranges. Retain settlements by [Summarize](maintenance.en.md) even if reset later defers. Reusing an older summary cannot settle a later forced exit. Leave unrelated pending segments for later processing and disclose them using the latest revision at the next assembly. With maintenance disabled skip new resets and defer existing candidates for revalidation.

**Race walkthrough.** Foreground ends at 09:00 and reset is due at 13:00. If input commits during alignment at 13:01, defer and invalidate the old candidate. Main proceeds immediately on the current window. Reuse only valid segments. Save late responses against the original Call without publishing the obsolete candidate. If the switch commits first, the next turn uses the new generation. After any crash check the generation receipt first. Skip completed resets and revalidate incomplete ones against frozen revisions. Never count the same reset twice.

**Feedback boundary.** Only genuine Master interaction and foreground turns handling that input refresh the timer. Feedback, Timer, environment input and turns handling only these sources preserve the human activity generation even when publishing notices. A real user reply refreshes it. Ordinary progress stays outside Main's queue. Process unclaimed feedback first when due and immediately recheck using the original idle anchor. Defer if pending questions, conflicts or unchecked amendments relevant to continuation cannot be safely preserved. Recheck after resolution.
