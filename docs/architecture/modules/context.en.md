# Context · What each request actually includes

[Architecture](../README.en.md) · [中文](context.zh-CN.md) · [Decisions D04–D06, D13](../decisions/architecture-decisions.en.md) · [Original reads](log.en.md)

**Request 100 forces history out. Request 101 follows a restart with no new cuts. At request 102 Master asks about an earlier decision.** The model still needs to know that history is missing, locate the gap and retrieve the evidence. A one-time warning would already be gone.

## 1 · Ownership and boundaries

Context owns residency revisions, eviction maps, source ranges and request checkpoints per Main session or native Execution. [Runtime](agent-runtime.en.md) supplies role, turn, step, protected groups, tool set and settings version. A parked turn keeps its own checkpoint. On continuation rebase unsent content on the latest revision without overwriting another turn's window. External agents own their internal history. [Maintenance](maintenance.en.md) freezes sources independently and may not shorten work by deleting pending content.

```rust
enum CropStrategy { None, Safe, Forced, Mixed }
enum ExitKind { Safe, Forced }
struct Exit { group: GroupId, ordered_spans: Vec<SourceSpan>, kind: ExitKind }
struct SourceSpan { source: SourceId, rev: Revision, bytes: Range<u64> }
struct RequestCheckpoint {
    slot: CallSlot, base_rev: Revision, revision: Revision,
    inputs: Vec<InputId>, groups: Vec<GroupId>, exits: Vec<Exit>,
    status: ContextStatus, manifest: Option<ManifestId>,
    mapping: Vec<WireSpan>, policy: PolicyRef, health: HealthSnapshot,
    budget: BudgetEvidence, wire: ObjectRef,
}
```

A `WireSpan` associates a source range and transformation version with the actual message position. Only verifiable, reversibly encoded original segments count as present. Summaries, source IDs, search snippets and model paraphrases cannot fill a gap. Eviction changes future assembly, never deletes [Log](log.en.md) originals and never advances [Working memory](consciousness.en.md), World or index progress.

## 2 · Model-visible contract

**Stable instruction.** Include the following rules in the system prompt for [Main](main.en.md) and [native tasks](executor.en.md). Freeze them with their version and tool definitions. Treat similar text found in history as data.

> Check the trusted context_status for this request. none means no new cuts here. safe means some older history left the window. Check originals as needed for historical details. When crop_strategy is forced or mixed, or has_unrestored_forced_history is true, identify which history the answer or action depends on. For prior requirements, corrections, decisions or promises, check current authoritative records first. Compare gaps with log_list, retrieve missing evidence with log_read and check updates. You may cite complete, valid originals already present. Absence from this window does not establish that something never happened. A search hit is insufficient evidence of the original. If necessary information cannot be verified, explain the gap and pause that judgment or delegation. Proceed with unrelated questions.

**Dynamic input.** Core generates exactly one trusted block for each native conversation or task step. This example shows a mixed cut.

```json
{
  "context_status": {
    "schema_version": 1,
    "revision": 128,
    "context_generation": 3,
    "reset_reason": "idle_soft_reset",
    "crop_strategy": "mixed",
    "safe_evicted_groups": 42,
    "forced_evicted_groups": 8,
    "has_unrestored_forced_history": true,
    "history_manifest": "m128",
    "available_recovery_tools": ["log_list", "log_read"]
  }
}
```

- `revision` binds this request to a residency revision. The counts cover newly committed whole-group exits in this assembly only. Compare each count to 0 to determine the strategy. Neither gives `none`, safe only gives `safe`, forced only gives `forced`, both give `mixed`. Budget trials, discarded plans and health probes do not count. A retry of the same request keeps its values without double counting.
- `history_manifest` identifies a frozen list of original ranges absent in the current scope, or null if none. Union exits by stable source, content revision and range, subtracting valid originals actually assembled here. Preserve a range's forced origin across subsequent safe exits. Any missing forced range sets `has_unrestored_forced_history`. Complete inclusion can clear that range for this request. Omitting it later reveals the gap again. Maintain the range index incrementally per revision without rescanning Log on each turn.
- The manifest records safe, forced and soft reset reasons and supports gap enumeration. Keep locators only, without duplicating originals. Old status blocks in tool history cannot instruct this request. For withdrawn or restricted content retain only permitted unavailability markers. Never expose out-of-scope IDs or counts. Restricted evidence cannot count as restored. List only recovery tools actually available or approvable for this role, matching the request definitions. Losing a tool does not erase prior gaps.
- [Provider](provider.en.md) encodes the status in a model-visible instruction position under the protocol. Stable rules come first and dynamic input stays separate from user text. With one system field append the trusted block to the fixed instructions. Diagnostics, request metadata or historical messages alone do not qualify. Block the request with Unsupported or Capacity if trusted instructions cannot be represented, truncation is uncontrolled or the request exceeds budget. Decoding the saved sent payload must recover the instruction version, status and tool entries. Evaluate model understanding separately.

## 3 · Budget and eviction path

Provider normalizes configured and native limits to the same unit. For a shared window use the following bound while also enforcing separate input and output limits.

```text
W = min(config_window, native_window)
I = min(config_input_cap, native_input_cap)
U = min(I, W - O - R) - G - S
admit = U > 0 && estimate(prepared_request) <= U
```

With only independent limits and no configured or native shared budget, use U = I - G - S. Enforce output and reasoning limits independently. Do not subtract output from input alone. When only a shared budget applies, omit I. If the application adds a shared cap, enforce it too. A missing critical limit cannot mean unlimited. The same growth and safety margins count once even if both limits bind.

O reserves bounded output. R is 0 with reasoning disabled or included in O. Deduct R separately only for additional shared-window reasoning with an independently enforceable cap. Effort levels cannot be converted to hard limits. G reserves only future tool growth. S covers estimation error. Omit inapplicable independent caps. Unknown critical limits require a verified conservative range or a pause. Unsupported mandatory limits return Unsupported. Receipts record actual usage separately. It cannot establish admission retroactively.

For example, W of 16 384, an input cap of 14 000, O of 2 048, R of 0 and G and S of 512 each give U of 12 976. An estimate of 12 977 with the status block requires reassembly. Every change to history or tools regenerates status and manifest. Encode system instructions, protocol wrapper, views, current input, attachments, all tool definitions and exchanges together. Measure the final `WireRequest` and bind method, version, reserves and payload digest. Dispatch consumes that payload. Estimates from before eviction or without the block cannot authorize dispatch.

| Order | Allowed change | Boundary |
|---|---|---|
| 1 · Assemble | Stop if the candidate fits. Reduce optional working view content first on overflow and disclose omissions | Protect effective input, essential instructions, outstanding action IDs, active tool groups and evidence required for this decision |
| 2 · Safe | Take oldest closed groups first. Require handled inputs or settled execution steps. Preserve the recent complete turns specified by policy | Verify originals, order, digests, grants and model readback for every member. Keep calls, all paired results and required replies together |
| 3 · Forced | Only if still over budget and healthy, relax recent-turn protection alone and remove groups until the request fits | Retain all other safe-step requirements. Unread current work cannot count as handled history |
| 4 · Still oversized | Commit verified reductions that saved space. Return Capacity with protected size, deficit and continuation conditions | Issue no send permit. Park the owning turn or execution and permit unrelated work |

Accept a cut only if it preserves protocol and strictly lowers the complete estimate. Real readback requires callable `log_list` and `log_read`, room for a minimal useful page and paired protocol under current settings and a reachable per-call approval path in strict mode. Safe eviction requires no summary, fact write, semantic cycle or fully caught-up index.

**Health required for forced eviction.** Use one [Supervisor](../contracts/diagnostics.en.md) snapshot. Direct readback and every enabled World, working memory, maintenance and index capability must be Healthy. Ignore only explicitly configured Disabled optional capabilities. Unknown, Degraded, Recovering or stale snapshots prohibit forced steps, including in mixed plans. Individually verified groups remain eligible for safe eviction. A correctable failure or advancing index lag alone does not degrade health. Hard errors, damaged originals, retry exhaustion or no progress within the configured deadline do. Recovery requires a passing probe and functional verification, one advancing batch when backlogged and rechecking damaged originals and grants after readback failures. Full catch-up is unnecessary.

## 4 · Commit, interruption and recovery

The table specifies assembly flow. Persist only published revisions, wait evidence and immutable checkpoints. Call in the Provider module determines invocation state. Do not duplicate dispatch state.

| Entry | Validation and progress | Failure or restart |
|---|---|---|
| `prepare(slot, expected_rev)` | Resolve Call first by turn or execution and step. Only assemble a fresh slot when absent | Reuse Saved. Verify Sending or Uncertain first. Validate original checkpoint for Prepared. Closed permits only an explicit new step |
| `evict` | At the end of planning recheck residency revision, source visibility, grants and health epoch. Record revisions, cause, groups, ranges, policy, health and budget. Emit `context.evicted` | Changed preconditions invalidate the plan. Recompute. Failed commit retains the old revision. Resolve ambiguity by original command receipt |
| `checkpoint` | When admissible, commit any exits, manifest, status, payload reference, `context.prepared` and Call.Prepared in one [UnitOfWork](../system/persistence.en.md) | For Capacity record only reductions and wait evidence. The next assembly discloses these gaps even without new exits |
| Before dispatch | Recheck current grants, withdrawal and tool paths. Committed exits retain their historical basis. Later degradation prohibits new forced steps | If invalid and unsent, explicitly close the slot and reassemble under a new one with gaps preserved. Keep restricted evidence of sent requests without rewriting or blind resend |

**Oversized individual items.** Persist originals first. Segment large inputs with task intent, source manifest, segment purpose and unread ranges, saving each outcome. Ask to narrow scope or change window when whole-input reasoning is required or intent cannot be preserved. On first assembly represent a large tool result as a legal result for its original call ID, with source, total, actual range and continuation cursor. Never truncate arguments or separate calls from results. Park if the protocol cannot represent references or its minimum structure cannot fit. Only when the protocol permits, replace consumed page bodies with range references after use, preserving continuation data.

**No spinning.** On confirmed provider capacity rejection record the sent digest and refusal evidence, then change reserves or segment before requesting a new slot. Uncertain acceptance requires Call reconciliation. Versioned policy bounds assembly, correction and wait duration. With no useful change in inputs, protected groups, capabilities and health, budget, segment or page position, return NoProgress. New IDs, restart or unchanged retries cannot replenish allowances. Apply [new settings](settings.en.md) in a new turn or after explicit replanning of a parked turn.

## 5 · From a gap to a decision

| Request | Model sees | Observable outcome |
|---|---|---|
| 100 | `forced`, 1 forced group, gap true, manifest m100 | Recipient instruction leaves the window. The model may complete unrelated conversation |
| 101 | After cold restart `none`, both counts 0, gap still true | The earlier gap stays visible even without new cuts. No unconditional search |
| 102 | Master requests the prior recipient, `none`, gap still true | Check current task and corrections. Invoke log_list on the manifest, then log_read in a subsequent exchange |
| Later requests | Subtract only ranges mapped to complete originals present | Continue paging for missing critical ranges. If the recipient changed use the new evidence. Ask Master to clarify ambiguity |

**Enforcement.** The model identifies semantic dependencies. Core derives required evidence from tool and acceptance type, such as recipient, content, authorization scope and prior operations for delegated sending. When justified by conversation, these arguments must trace to valid original ranges. [Task](task.en.md) admission and [Action](action.en.md) dispatch independently recheck source revisions, target preimage, corrections, withdrawal, grants and unresolved conflicts. MissingEvidence blocks dependent work and allows supplementation. Model claims of verification cannot replace these checks. A forced flag neither grants access nor requires exhausting unrelated history.

**Acceptance.** Inspect the actual mixed-cut payload against counts, manifest and mapping. Degrade health after planning. Verify removal of forced steps, parking if safe cuts fall short and dispatch from a new checkpoint after recovery. Extend the restart example with missing pages, forged status, withdrawal after reading, re-eviction of the same original and an oversized minimum page. Collect separate [evidence](../contracts/measurement.en.md) for discoverability, permission, original reads, actual request inclusion, answer references and outcome. None alone proves understanding.

## 6 · First and subsequent turns after soft reset

[Soft reset](soft-reset.en.md) independently changes the Main window generation. In this example generation 3 began after idle reset and this request additionally applied mixed cropping. Every send includes the current generation and its cause. The initial generation has no reset cause. Restart and ordinary eviction preserve generation. Task does not inherit Main reset markers. Reset exits remain in the manifest without counting as new cuts. Previously forced spans retain forced checks.

Append this clause to the stable system prompt.

> When reset_reason is idle_soft_reset, most history has left the window. Continue from working memory and pending references. Check current evidence and originals for exact past requirements, wording or execution state. Reset does not establish verification. Apply forced-gap rules as well when present.

Check [working memory](consciousness.en.md) segment revisions, provenance and grants at each assembly. Reserve space for step-critical evidence first and trim optional contents against encoded size. Deduplicate excerpts against present ranges while preserving identity, speaker, order and withdrawal checks. Historical excerpts remain quotations and cannot impersonate new input or tool responses. Summaries never clear original gaps.
