# Startup, fault scope and recovery

[Architecture](../README.en.md) · [中文](recovery.zh-CN.md) · [D02 · D12 · D15](../decisions/architecture-decisions.en.md)

## What pauses on failure

| Fault and basis | Pause and remaining work | Recovery owner and evidence |
|---|---|---|
| Lost writes or unclear commit A01 | Stop acceptance, confirmation and new dispatch. Existing effects may continue. Preserve verified reads and process status | Store restores exclusivity, verifies database and originals and looks up receipts. Action reconciles dispatched work and Scope decides release per hold |
| Low observation headroom | Stop runtime log writes, preserve originals and independent alerts. Continue business while authoritative writes work | At recovery watermark with successful preflight, probe a new segment and record provable gaps |
| Original or readback failure A06 B04 | No forced eviction or removal of affected sources. Other groups remain eligible for safe eviction. Pause dependent requests | Log restores from backup and checks access, digest and real pages for the affected ID |
| Model, network or configuration B01 B02a B02b B09 B11 | Pause the step. Distinguish quota, rejection, uncertain send and incompatibility. Keep other turns and manual controls | Call reuses success or retries within bounds after proof of nonacceptance. Verify or explicitly abandon uncertainty, preserving unknown cost. Settings repairs version issues |
| Proven unsent expiry | Close original call and retain claim. Automatic retry and quota grants do not extend deadlines | Only [call.renew](../modules/provider.en.md) can authorize one revalidated successor. Preserve step and receipts |
| World, working view or maintenance B05 B05a | Use only verifiable versions. Omit invalid views and disable forced eviction on failure. Main uses Log, conscious::work and domains | Owners rebuild decisions into current state or fill gaps and recheck versions and sources before publication |
| Index failure A04 A06 | Suspend indexed recall and forced eviction. Keep direct reads, conversation and safe eviction | Index catches up idempotently from committed watermark or switches to verified generation |
| Unknown effect B06 | Block duplicates, conflicting writes and dependent settlement. Allow queries, unrelated timers and Main | Action checks before and after state, trusted receipts or evidence in the same session for none, partial or full effect |
| Unknown process A07 B08 | Keep leases even with known effects. Allow observation and control | Action verifies liveness or stop by launch identity. Execution reconciles the session. Scope releases after all related risks clear |

## Reopen order

1. Start independent [diagnostics](../contracts/diagnostics.en.md). Check the domain lock, active directory pointer and format compatibility per the [storage contract](persistence.en.md) before WAL and key tables. Distinguish creation, restart, format upgrade and offline restore. Never replace a missing database with an empty domain. Offer only verified read-only access on failure.
2. Load active Settings, withdrawals, outstanding Action records and Scope holds and fences. Reconstruct conflict checks before new dispatch. If scope is ambiguous, withhold affected capabilities conservatively. Check command receipts before retries. Queries and diagnostics remain available while fencing recovers.
3. Recover [Main](../modules/main.en.md) active slot, waiting turns, Input, Feedback and [Work](../modules/consciousness.en.md) through indexes. Atomically park Active work with unresolved dependencies and retain its inputs. Inspect [Call](../modules/provider.en.md) slots for sends and saved replies, check individual tool receipts and then rebuild unsent requests. Reassembly retains forced gaps.

   Restore [Context](../modules/context.en.md) pending indexes and start a fresh boot count. For out-of-transaction pure reads check results, rights, deadlines and retries per [Action](../modules/action.en.md). Verify [runtime log](persistence.en.md) tails independently. Missing segments affect related observation only. Never truncate or fabricate evidence.
4. Release basic capabilities individually in the original domain. Schedule checks occurrence, Execution checks start reference and notifications check publication key first. Independent tasks need not wait on all unresolved items. Optional maintenance, indexes and working view fill versioned gaps. Restored copies also obey offline takeover rules.

On shutdown stop new acceptance and dispatch while retaining receipt collection and verification. Save positions and outstanding work within a deadline. Leave uncertified attempts for same-domain recovery. Release the domain lock only after writes cease. Timeout exit cannot prove child termination.

## Resuming after reset or restoration

Read [Work](../modules/conscious-work.en.md) and durable acceptance, release and pending verification evidence first. Then read the last published [Context](../modules/soft-reset.en.md) generation and success receipt. Isolate inconsistent continuations and repair from a consistent snapshot. Trial assemblies without receipts cannot replace the active window. Power loss, offline status and restored copies cannot finalize original operations.

Offline, verify work sources, unread pages, attention times, segment receipts, alignment cursors and gaps. Check only restricted credential references. Do not signal attention, probe devices or reset automatically before takeover. After takeover rebuild the attention index, filter memory by current withdrawals and grants, reuse saved job responses and reconcile proposal deliveries. Recheck [live capabilities](../modules/executor.en.md) from Unknown. Rebuild progress changes neither commitments nor actual usage times.

## First checks after reopening

1. Rebuild review ranges and positions from accepted inputs and requeue missing wakeups. Rotate from durable positions. Revalidate expired claims before requeueing. Check run generation, restore_epoch and takeover_id. Freeze only scopes whose exposure cannot be excluded.
2. Reconcile delivery counts, issued permits, original attempts and late effects per item. Query by original key. An empty queue cannot prove non-application. Preserve claims, quotas and pending actions of parked turns. Recover committed replans or endings by receipt.
3. Check sent feedback, withdrawals and pending replies per question or item revision. Reconcile missing publication receipts first and requeue valid unpublished feedback by original key. See the [acceptance index](../acceptance/index.en.md) for retries.
