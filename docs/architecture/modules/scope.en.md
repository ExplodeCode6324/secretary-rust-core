# Scope · Access, resource holds and fencing

[Architecture](../README.en.md) · [中文](scope.zh-CN.md) · [D12](../decisions/architecture-decisions.en.md)

Only Scope grants access boundaries and records resource holds. A grant determines whether access is permitted. A hold determines whether concurrent access is safe now. Even two valid grants held by the same actor can require queuing.

```rust
struct ScopeRef { id: ScopeId, rev: Revision, root: Option<RootIdentity> }
enum ResourceKey { Root(RootIdentity), Object(ObjectIdentity), Destination(Channel, TargetId) }
enum Hold { Active(Owners), Fenced(RiskSet), Released(ProofSet) }
enum Owner { Run(ExecutionId), Operation(ActionId) }
```

## Versioned grants and enforcement

- Only Master can import or expand a scope through the [administrative entry](../contracts/client-api.en.md) using display digest and expected_rev. import / revise verify root identity, read and write rights, permitted programs and destinations. Commit ScopeChanged and receipt together. Revocation preserves earlier revisions while preventing fresh dispatch under that grant. Models can only discover authorized scopes through [task_query](task.en.md).
- [Execution](execution.en.md) pins its root reference. Dispatch uses only the intersection of frozen and current rights. Continue conflict checking held old roots. No automatic relocation. If original identity cannot be confirmed or intersection is empty, stop affected access and explicitly create a successor task before using another root.
- Anchor workspace access to a held root handle. Reject absolute paths, traversal, link aliases and substitution after checks for reads, writes and deliverables. For creation claim parent identity and canonical name. For existing objects also check physical identity, nested roots, casing and aliases. Reject when safe addressing or required version conditions cannot be enforced.
- Subprocesses require OS isolation limited to the working root and permitted inputs. Isolate HOME, temporary directories, Core data, sibling workspaces, credentials and internal services. Restrict network access to destinations granted for the capability. Remote systems receive authorized material only. [Executors](executor.en.md) unable to establish required capabilities return Unsupported. Both default and strict share this floor.
- Approval-free reads never expand access. On each page check the intersection of original and current grants, resource identity, content version and visibility. Discard invalidated content on root change, revocation or session switch during a read. Never follow a replacement automatically. [Read-only observation](action.en.md) cannot create, release or bypass conflicting holds. Refuse the read if isolation or version consistency cannot be established.

## Hold transitions

| Command | Evidence and atomic change |
|---|---|
| acquire · ∅ → Active | In the [dispatch](action.en.md) transaction validate all resources and acquire the full canonical key set or wait for all. Record HoldAcquired. Reentry reuses only the same owner's same operation |
| quarantine · Active → Fenced | On discontinuation retain risky subjects and targets atomically with HoldFenced. During restore fence uncertain scopes before allowing other scopes to recover |
| release · Active or Fenced → Released | Remove each holder only on original Action evidence clearing effect and process risks. Record HoldReleased after the last clearance. Root release also requires its run already finished or finishing atomically. Released is read only. Later acquisition uses a new record |

A run shares its root internally. Targets still receive individual exclusive checks. Other runs cannot hold overlapping roots concurrently. Check physical identity and business targets, including channel and destination for sends. Changed keys or message text cannot bypass fences. Separately authorized queries, checks on the original operation and mitigation controls may proceed during holds without introducing new business effects.

For successive writes to an [editable artifact](task.en.md) in one execution, retain the root hold. Release the previous step’s target hold only after clearing effect and process risk, then reacquire at the next dispatch. After creation, link parent and name to the actual object via the verified postimage. Replacements also require evidence of the corresponding write. A matching path alone cannot establish preimage continuity. Reserved substitutes for neither a hold nor a grant.

Wait with existing holds only, never with a subset of newly requested locks. Detect cycles using holders and requested keys. Reject the expansion with Conflict and visible blocker references. Withdraw the expansion and select independent scope or settle runs already safe to finish. No unchanged reacquisition loop.

**Recovery assertion.** Rebuild conflict checks from durable holds and linked operations. Timeouts, restart, relocation or PID disappearance cannot lift fences. Exercise overlapping roots, concurrent overwrite and mutual waits. Observe no conflicting dispatch and continued independent work. Once the run has ended and late evidence clears risks, the original scope becomes usable again.

**Shared devices.** Account custody in [World](world.en.md) helps locate resources. Scope independently checks device, application, operator and permitted destination. Computer Use dispatch must hold both interactive session and destination. Resolve conflicts by the actual shared desktop. Two agents sharing a desktop cannot compete for focus even for distinct contacts. Changing devices cannot bypass outstanding destination fences.

## Business checks after release

Release allows eligible operations to compete again for the resource. [Task](task.en.md) durably retains authorization and consumption evidence for each delivery. For new tasks, sessions, renewed grants or reconnected devices, check pending corrections, business opportunities and intersecting holds in the same [dispatch transaction](action.en.md). Even a fresh grant permits no new delivery while the destination is fenced. Reconcile first. Prior successes remain spent after risk clearance.
