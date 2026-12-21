# Excerpt · Short-lived original spans

[Working memory](consciousness.en.md) · [中文](conscious-excerpt.zh-CN.md) · [D07](../decisions/architecture-decisions.en.md)

Excerpt retains bounded references to versioned [Log](log.en.md) originals. Prefer Master's exact wording, corrections and easily lost qualifications cited by current work. Core selects by verified source links and current topic, normally without model calls.

```mermaid
stateDiagram-v2
    [*] --> Selected: linked source
    Selected --> Retained: verified and admitted
    Selected --> Released: unavailable or over budget
    Retained --> Released: stale or cold or displaced
    Released --> [*]
```

- When [Context](context.en.md) proposes departing groups or the topic changes, Excerpt selects complete passages with direct relevance. Check readability, order, revision, access, minimum necessary length and separate capacity. Rank by relevance, recency and stable identity. Deduplicate overlapping ranges and omit originals already present. Simulations never publish. Commit exit-dependent selections with exit or reconstruct later from receipts.
- Reauthorize and expand from originals on each use. Render as historical data and bind actual spans. Never split live tool protocols or fabricate results. Only valid original spans actually in the request affect forced gaps. When a complete qualification cannot fit, offer only authorized read access. Context protects required evidence. Excerpts cannot replace unfinished input.
- Excerpts have a shorter independent retention period. Release references on lost relevance, expiry, budget reclamation, withdrawal or correction. Originals and obligations stay intact. Recheck links, originals and expiry after restart. Mask missing material immediately and flag gaps. Renewed relevance requires fresh selection.

**Acceptance.** Retain “hold off on migration”. Withdraw the source after assembly and reject the original payload before sending. After release verify that [Work](conscious-work.en.md) retains a restriction pending review. Never infer permission to migrate.
