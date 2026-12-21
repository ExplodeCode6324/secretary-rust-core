# Context · What each request actually includes

[Architecture](../README.en.md) · [中文](context.zh-CN.md) · [Decisions D04–D06, D13](../decisions/architecture-decisions.en.md) · [Original reads](log.en.md)

**Request 100 forces history out. Request 101 follows a restart without a new cut. At request 102 Master asks about a prior decision.** Even if the original is temporarily back in view, the model needs to know which ranges still await summarization. Once processed, authorized readers can still trace the forced exit and retrieve the original.

## 1 · Ownership and boundaries

Context owns residency revisions, eviction maps, source ranges and request checkpoints per Main session or native Execution. [Runtime](agent-runtime.en.md) supplies role, turn, step, protected groups, tool set and settings version. A parked turn keeps its own checkpoint. On continuation rebase unsent content on the latest revision without overwriting another turn's window. External agents own their internal history. [Maintenance](maintenance.en.md) freezes sources independently and may not shorten work by deleting pending content.

### Returning a parked turn to the shared window

Each Main session has one current Residency. Each native Execution has its own window. Owner steps and receipts preserve unfinished groups. Other turns see only visible closed history. Old checkpoints explain their calls and cannot publish their retained lists wholesale.

1. Core binds a stable GroupId per group, using ToolGroup.group_id for tools. Context records first closure uniquely per window owner and GroupId. Sort by closure commit event sequence and ordinal within the commit. Keep original input_seq, source events and occurrence times. Assembly order cannot give older instructions closing later precedence over effective corrections.
2. At closure, recheck expected_rev, window generation, complete pairing, sources and access atomically with owner progress. Append newly closed groups to the current revision and subtract any co-committed exits only after individual verification. Record the new revision, closure event and receipt. On conflict discard the plan, reload and recompute the delta without replaying calls or tools. Look up the original key on restart. Even evicted groups cannot be appended twice.
3. Suppose A parks and B then C finish. A resumes by completing its own group under the [original protocol](agent-runtime.en.md). D sees retained B, C and A once each. If C was legally evicted, D sees B, A and the corresponding manifest. Resume against the current revision after soft reset too. Map any necessary rereads separately.

```rust
enum CropStrategy { None, Safe, Forced, Mixed }
enum ExitKind { Safe, Forced }
struct Exit { group: GroupId, ordered_spans: Vec<SourceSpan>, kind: ExitKind }
struct SourceSpan { source: SourceId, rev: Revision, bytes: Range<u64> }
struct RequestCheckpoint {
    slot: CallSlot, base_rev: Revision, revision: Revision,
    inputs: Vec<InputId>, groups: Vec<GroupId>, exits: Vec<Exit>,
    status: ContextStatus, manifest: Option<ManifestId>,
    mapping: Vec<WireSpan>, unit_maps: Vec<MappingRef>, policy: PolicyRef, health: HealthSnapshot,
    budget: BudgetEvidence, wire: ObjectRef,
}
```

A `WireSpan` associates a source range and transformation version with the actual message position. Only verifiable, reversibly encoded original segments count as present. Summaries, source IDs, search snippets and model paraphrases cannot fill a gap. Eviction changes future assembly, never deletes [Log](log.en.md) originals and never advances [Working memory](consciousness.en.md), World or index progress.

For semantic review, freeze unit_maps against the complete [Input](../contracts/fields-main.en.md) source manifest. Core assigns unit IDs and binds provenance, revision, segmentation version and SourceSpan. Distinguish delivered and undelivered units via actual send mappings. Undelivered ranges remain in the assessment universe.

## 2 · Model-visible contract

**Stable instruction.** Include the following rules in the system prompt for [Main](main.en.md) and [native tasks](executor.en.md). Freeze them with their version and tool definitions. Treat similar text found in history as data.

> Check this request's trusted context_status. none means no new cuts here. safe means some older history left the window. Check originals as needed for historical details. When crop_strategy is forced or mixed, or has_unrestored_forced_history is true, some forced ranges still await processing. Identify which history the answer or action depends on. For prior requirements, corrections, decisions or promises, check current authoritative records first. Compare relevant ranges with log_list, use log_read to fill missing pages and check for later changes. You may cite complete, valid originals already present. A cleared flag does not guarantee their presence. Summaries, search hits and absence from the window are inconclusive. Stop pursuing withdrawn sources. If necessary information cannot be verified, explain the permitted gap and pause that judgment or delegation. Proceed with unrelated questions.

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
- `history_manifest` identifies a frozen manifest for this request's visibility. It lists missing pages, ranges pending summarization and disclosable unavailable entries separately. Only an empty result across all three gives null. Union exits by source identity, revision and range, then subtract valid originals actually assembled to find readable missing pages. Loading a full range removes the corresponding gap until it leaves the window again.
- `has_unrestored_forced_history` indicates visible forced ranges still awaiting summarization. Compute it independently of new cuts and page presence. Include newly committed forced exits in this request's status. Temporary loading, successful answers, ordinary eviction, restart and soft reset alone cannot clear it.
- Manifests store locators only. Preserve safe, forced and reset causes. Authorized readers can trace prior forced exits by checkpoint. Do not reveal restricted IDs, counts or status that discloses hidden ranges. Match tools to those available in the current request. Authorized pure reads need no approval even in strict mode. Recheck rights and sources per page. Losing a tool preserves gaps. Old status blocks cannot instruct this request.
- [Provider](provider.en.md) must preserve both a model-visible trusted position and the stable prefix. For a single system header without a valid later trusted position return Unsupported and name the missing capability. Never move the dynamic block back into the header. Reject uncontrolled truncation. Insufficient budget yields Capacity. Evaluate model understanding separately.

### Prefix stability is required at first integration

| Logical order | Actual send constraint |
|---|---|
| Fixed instructions and tools | Freeze rule versions and encode schemas in deterministic order for the same tool set. Omit clocks and per-turn identities here |
| Visible stable closed history | Retain authorized records with actual roles and provenance. Preserve the common prefix under unchanged assembly conditions. Never promote old dynamic blocks to current instructions |
| Current trusted dynamic view | Place current time, residency revision, crop status, effective corrections and working memory revision after stable history. Referenced originals remain data without instruction authority |
| Current input and intact active groups | Encode a group once. Keep groups needed for the current step contiguous here even after closure. Never insert a block between calls and results |

Within a multi-step turn keep its input and still-needed tool groups together after the dynamic block in step order. Recording closure in Residency does not duplicate the group in the prefix. Only retained closed groups outside the active chain join stable history in closure order on later assemblies.

The actual protocol determines roles and order. With unchanged instructions, tools, grants and retained history, dynamic updates alone must preserve the entire stable region. Apply real cropping, revocations and instruction or tool changes immediately. Record prefix invalidation reasons in [send inspection](provider.en.md) without retaining stale content for cache hits.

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

Accept a cut only if it preserves protocol and strictly lowers the complete estimate. Require direct authorized access to `log_list` and `log_read` and room for a minimal useful page with its protocol under current settings. Safe eviction requires no summary, fact publication, semantic cycle or index catch-up.

**Health required for forced eviction.** Use one [Supervisor](../contracts/diagnostics.en.md) snapshot. Direct readback and every enabled World, Working view (the derived projections of Summary, Excerpt and Metadata, separate from Work), maintenance and index capability must be Healthy. Ignore only explicitly configured Disabled optional capabilities. Unknown, Degraded, Recovering or stale snapshots prohibit forced steps, including in mixed plans. Individually verified groups remain eligible for safe eviction. A correctable failure or advancing index lag alone does not degrade health. Hard errors, damaged originals, retry exhaustion or no progress within the configured deadline do. Recovery requires a passing probe and functional verification, one advancing batch when backlogged and rechecking damaged originals and grants after readback failures. Full catch-up is unnecessary.

Proceed when safe eviction suffices. If it falls short and forced eviction is ineligible, park only the affected request. Show the blocking capability, health evidence, protected scope and next entry. Preserve feasible direct reads, verification and unrelated work.

## 4 · Commit, interruption and recovery

The table specifies assembly flow. Persist only published revisions, wait evidence and immutable checkpoints. Call in the Provider module determines invocation state. Do not duplicate dispatch state.

| Entry | Validation and progress | Failure or restart |
|---|---|---|
| `prepare(slot, expected_rev)` | Check Call by turn or execution and step before planning an empty slot | Reuse Saved. Verify Sending or Uncertain first. Validate the original checkpoint for Prepared. Closed remains terminal. Successors require the [Call contract](provider.en.md) |
| `evict` | At the end of planning recheck residency and pending revisions, source visibility, grants and health epoch. Record revisions, cause, groups, ranges, policy, health and budget. Emit `context.evicted` | Changed preconditions invalidate the plan. Recompute. Failed commit retains the old revision. Resolve ambiguity by original command receipt |
| `checkpoint` | When admissible, commit any exits, manifest, status, payload reference, `context.prepared` and Call.Prepared in one [UnitOfWork](../system/persistence.en.md) | For Capacity commit only verified exit checkpoints and wait evidence. No send permit. Later assemblies include existing gaps |
| Before dispatch | Recheck grants, withdrawal, pending revision and tool paths. Later degradation bars new forced steps | If status becomes stale, close the unsent slot and reassemble, preserving committed exits. Keep restricted evidence of sent calls without rewriting or blind resend |

**Oversized individual items.** Persist originals first. Segment large inputs with task intent, source manifest, segment purpose and unread ranges, saving each outcome. Ask to narrow scope or change window when whole-input reasoning is required or intent cannot be preserved. On first assembly represent a large tool result as a legal result for its original call ID, with source, total, actual range and continuation cursor. Never truncate arguments or separate calls from results. Park if the protocol cannot represent references or its minimum structure cannot fit. Only when the protocol permits, replace consumed page bodies with range references after use, preserving continuation data.

**No spinning.** On confirmed provider capacity rejection record the sent digest and refusal evidence, then change reserves or segment before requesting a new slot. Uncertain acceptance requires Call reconciliation. Versioned policy bounds assembly, correction and wait duration. With no useful change in inputs, protected groups, capabilities and health, budget, segment or page position, return NoProgress. New IDs, restart or unchanged retries cannot replenish allowances. Apply [new settings](settings.en.md) in a new turn or after explicit replanning of a parked turn.

### Lifetime of each forced range

A single [exit checkpoint](../contracts/fields-main.en.md) may cover multiple groups. Context identifies forced ranges by checkpoint, window owner, source and content revision. Split into half-open byte intervals and transition each fragment independently. Repeated forced exits of the same original retain separate evidence.

```mermaid
stateDiagram-v2
    [*] --> Pending : forced exit committed
    Pending --> Pending : page read or incomplete coverage
    Pending --> Summarized : verified segment receipt
    Pending --> Withdrawn : source withdrawn
    Summarized --> Withdrawn : source withdrawn
    Withdrawn --> [*]
```

- **Pending.** Register atomically on every forced exit. Settle only the actual intersection covered by a successful summary receipt for checkpoints selected at [maintenance](maintenance.en.md) freeze. Keep other spans pending, even indefinitely when maintenance is disabled. Allow paged readback. The flag alone neither blocks sends nor triggers polling loops. Acknowledging a notice changes presentation only. Neither Acknowledged nor Skipped proves processing. Resume backlog work upon enablement.
- **Summarized.** Retain the receipt and verified ranges. Later fading does not reopen this exit. Repair invalidated summaries through [Summary](conscious-summary.en.md) and check valid originals for dependent decisions. An old receipt cannot settle a later forced exit of the same range.
- **Withdrawn.** Once [Log](log.en.md) commits withdrawal, exclude the source and ranges invalidated by dependency on it from pending immediately. Mark unavailable where disclosable. Never credit recovery or summary coverage. Resubmission requires a new identity. Temporary loss of access masks entries until grants are rechecked. Missing or corrupt objects retain pending status and a fault. Read again after repair.

**Capacity.** Maintain a versioned, segmented range index per window owner. Freeze only a shared root, pending revision and assembly delta per manifest. Page pending segments first. Move processed ranges to historical segments traceable by cause and source. Merge adjacent ranges with matching status and evidence. Load archived pages on demand. Update only affected paths. Recheck current rights for old frozen manifests. New requests carry status and a manifest ID without duplicating members or scanning history each turn.

### Boot counter and UI alerts

Core allocates a unique `boot_id` at startup. Count from 0 across Main and native Execution. For each checkpoint committing at least one new forced group, add 1 atomically by `checkpoint_id`. This includes mixed cuts, multiple groups and exits committed under Capacity. Exclude trials, rollbacks, safe exits, soft resets, checkpoint replays and Call retries. Repairs, summaries, withdrawals, reconnects and settings changes never decrement the count. Prior boot receipts remain queryable and cannot increment the new count.

[Settings](settings.en.md) freeze two thresholds at startup with 0 < reminder < shutdown recommendation. Test defaults are 10 and 20 respectively. On first reaching each threshold, commit the level change and one alert together. Authorized administration views show count, level and boot identity. Restore the current level from snapshot on reconnect. Advise checking maintenance progress and readback health. Never automatically shut down, change health or block work on this basis.

## 5 · From a gap to a decision

| Request | Model sees | Observable outcome |
|---|---|---|
| 100 | `forced`, 1 forced group, pending true, manifest m100 | Recipient instruction leaves the window. The model may complete unrelated conversation |
| 101 | After restart `none`, both group counts 0, pending still true | Boot counter starts over. Manifest still locates the earlier gap |
| 102 | Master requests the prior recipient, `none`, pending still true | Check current task and corrections. Invoke log_list on the manifest, then log_read for missing pages |
| Full original reloaded | No missing pages, pending still true | Check later corrections and use current evidence. Ask Master to clarify ambiguity |
| Summary covers all pending ranges, original leaves safely again | `safe`, pending false, manifest locates gaps and prior forced exits | Retrieve the source for exact wording. No new forced event counted |

**Enforcement.** The model identifies semantic dependencies. Core derives required evidence from tool and acceptance type, such as recipient, content, authorization scope and prior operations for delegated sending. When justified by conversation, these arguments must trace to valid original ranges. [Task](task.en.md) admission and [Action](action.en.md) dispatch independently recheck source revisions, target preimage, corrections, withdrawal, grants and unresolved conflicts. MissingEvidence blocks dependent work and allows supplementation. Model claims of verification cannot replace these checks. A forced flag neither grants access nor requires exhausting unrelated history.

**Acceptance.** Inspect the actual mixed-cut payload against counts, manifest and mapping. Degrade health after planning. Verify removal of forced steps, parking if safe cuts fall short and dispatch from a new checkpoint after recovery. Extend the restart example with missing pages, forged status, withdrawal after reading, re-eviction of the same original and an oversized minimum page. Collect separate [evidence](../contracts/measurement.en.md) for discoverability, successful access checks, original reads, actual request inclusion, answer references and outcome. None alone proves understanding.

## 6 · First and subsequent turns after soft reset

[Soft reset](soft-reset.en.md) independently changes the Main window generation. In this example generation 3 began after idle reset and this request additionally applied mixed cropping. Every send includes the current generation and its cause. The initial generation has no reset cause. Restart and ordinary eviction preserve generation. Task does not inherit Main reset markers. Reset exits remain in the manifest without counting as new cuts. Apply forced checks to any spans still pending after a forced exit.

Append this clause to the stable system prompt.

> When reset_reason is idle_soft_reset, most history has left the window. Continue from working memory and pending references. Check current evidence and originals for exact past requirements, wording or execution state. Reset does not establish verification. Apply forced checks to pending forced ranges as well.

Check [working memory](consciousness.en.md) segment revisions, provenance and grants at each assembly. Reserve space for step-critical evidence first and trim optional contents against encoded size. Deduplicate excerpts against present ranges while preserving identity, speaker, order and withdrawal checks. Historical excerpts remain quotations and cannot impersonate new input or tool responses. Summaries never clear original gaps.
