# WP04 · Single-field tests

[中文](WP04-fields.zh-CN.md) · [Inventory](WP04.en.md) · [Inputs](WP04-fields.csv) · [v7 storage contract](../../contracts/fields-store.en.md)

124 explicit record fields and 20 entry inputs. Locate by original English line and name. Interpret ID, byte position and list inputs using their corresponding records. Filters is a logical placeholder. All 1,228 inputs are NOT_TESTED. These supplement A/B/C business decisions. Keep field and input counts separate from independent conditions.

| Object | v7 line | ID | Slots | Inputs |
|---|---|---|---|---|
| Domain | 17 | f001–f008 | 8 | 80 |
| Active_directory | 18 | f009–f013 | 5 | 50 |
| Command | 19 | f014–f023 | 10 | 92 |
| Receipt | 20 | f024–f030 | 7 | 54 |
| ObjectRef | 21 | f031–f035 | 5 | 43 |
| Backup | 22 | f036–f047 | 12 | 107 |
| Event | 32 | f048–f056 | 9 | 70 |
| Source | 33 | f057–f064 | 8 | 68 |
| SourceSpan | 34 | f065–f068 | 4 | 46 |
| Cursor | 35 | f069–f080 | 12 | 114 |
| Page | 36 | f081–f087 | 7 | 61 |
| Grant | 54 | f088–f093 | 6 | 52 |
| Detail | 55 | f094–f111 | 18 | 147 |
| TraceView | 56 | f112–f120 | 9 | 76 |
| TraceIdentity | 57 | f121–f124 | 4 | 34 |
| Append | 42 | f125–f127 | 3 | 16 |
| Withdraw | 43 | f128–f130 | 3 | 15 |
| List | 44 | f131–f134 | 4 | 32 |
| Read | 45 | f135–f138 | 4 | 37 |
| Snapshot | 46 | f139–f141 | 3 | 17 |
| Sync | 46 | f142–f144 | 3 | 17 |

## Freeze one passing sample first

Use valid or on_valid with the same row ID as control. For base use a current authorized object in the same domain with singleton nonempty lists and state-appropriate optionals, resolvable references, matching bindings and checksums. Start each mutation on a clean copy changing only the target slot. Hold other inputs and external facts fixed. Use context for conditional states. Pair on_missing with on_valid and off_present with off_missing, then compare both missing cases across states. Verify the effective logical value even if the handshake supplies omitted wire fields. Check implicit bindings for each record and response in the same domain, another domain, a prior restore epoch and a prior takeover. Historical receipts keep original identity. For f021–022 update via withdraw and create via append. For f063 append covers only Available. Reach the Withdrawn enum arm only through withdraw, reusing f064 on_valid and checking visibility and event in the same commit. For f064 check the withdrawn version through withdraw and the available original through append. For f079–080 issue body cursors through read and stream cursors through list. Compare at the same logical field check. A change of caller alone cannot prove an independent flip.

- valid passes the local check. missing omits the slot, null supplies explicit null and wrong_type supplies an incompatible logical type. Normalize equivalent forms allowed by the decoder before testing absence. reject refuses invalid input or combinations. Catch producer faults at the first real validation, publication or recovery boundary. Never issue a new receipt, partial publication or trusted evidence on that basis. Preserve existing commits and record the fault site.
- shape_ok passes only type and representation bounds. At the frozen lossless implementation range test one below minimum, minimum, minimum plus one, interior, maximum minus one, maximum, one above and a fraction. Pos starts at 1, N and Seq at 0. Seq zero is only an initial position. empty supplies an explicit empty list. Still check provenance, dependencies, completion and gaps. async_no_locator removes every locator. both_modes supplies both listing modes.
- binding keeps a trusted control while substituting a mismatched full value or losing or corrupting a dependency. Compare length, digest, version, reference, view or branch separately. Never rely on it for validity or authority. Distinguish conflict, missing, corrupt, resync and insufficient evidence per A/B/C. Do not invent mutable revisions on immutable references. no_elevation forbids broadening read or write access. off_present does not imply unspecified rejection. done with next explicitly violates the contract.
- Repeat valid for each legal enum arm and reject unrecognized tags. Use actual bindings of another ID type, domain or principal. For invalid types or states that cannot be constructed independently, record real constraints, nearest legal pairs and actual decoder or static proof. Leave absent entries without proof uncovered. Never add a bypass to create illegal business rows.

Keep raw inputs, expected and observed outcomes, refusal point, before and after rights, independent query and corrected result per the inventory. After each refusal repeat the entry with an intact control, proving prior evidence remains accessible and unrelated work can proceed. Repeat wire tests at the respective Call and client stages.

## Special preconditions and independent controls

Use v7 line references F storage fields, [P persistence](../../system/persistence.en.md), [C client](../../contracts/client-api.en.md) and [X observation](../../contracts/fixture.en.md). These states override defaults. Change only the named position. Withdrawal sequence is generated at commit. Callers cannot set it. Test f064 invalid values at first real validation or recovery, or provide type proof when unconstructible. Never inject through the test host. Check atomic event, sequence and visibility. Zero or unrelated events cannot prove withdrawal. A stream cursor needs no body binding. On a body page at byte 254 of length 3, changing to an equal-content source or changing the next offset bars continuation. Separate valid token scope mismatch from tampering.

- F44 f131/f132. Supply filters alone or manifest alone on a first page without a cursor. Omit both for the authorized current stream. Add filters to a valid manifest-only case to test rejection. Resume f134 with the same query and bound.
- F22 P58–60 f046/f047. A fully verified copy uses missing=[]. For one actual gap record a verifiable locator and complete=false. Allow only verified portions. Flip only complete to true and reject. A real missing object can have a valid locator. Use an unknown referring record for dangling_member. An empty missing list alone cannot certify completeness.
- F36 f084/f085. For a 20-member page over 20 members expect done=true without next. For 21 expect done=false and an advancing next. Reject a flipped done or removal of a required next. An intervening append preserves the original upper bound.
- F46 C11 X44 f141/f144. Start without an old watermark. Take the consistent snapshot watermark and resume whole transactions under matching grants and filters. Optional shape alone cannot authorize continuation. Use shape_ok for explicit f141 and absent f144 until the entry behavior is fixed. A stale or foreign watermark requires resynchronization. Validate any implicit bound state or restart from a snapshot.
- F20 P39 f030. Synchronous work may use followups=[]. On a real asynchronous path compare one valid locator with its removal while holding alternatives absent. A locator in subjects can suffice with empty followups. Keep untested until reachable.
- F17,54–57 X15,55,62,101. Pair f007 normal and fixture with the proper opening prerequisites, reusing f008 on_valid for fixture. Reach f090 through authorization, f094–111 through real observation capture and f112–124 via evidence.list. Empty dependencies in f108 still need explicit independence proof in f109. Without proof expose only safe missing-evidence status. Actual model output for f111 awaits WP05. Reject invalid evidence without undoing committed business. Keep internal keys private.

## First use and binding of identical text

Under the [host assignment rules](../../contracts/fields-store.en.md#host-field-assignment), these five rows keep their variant names for traceability. Here `wrong_id_type` and `wrong_ref_type` take text from a real ID of another type for first use by the trusted host in the target slot. Keep the representation valid for that slot. Verify first use and subsequent effects separately. Rejection after tampering does not imply rejection at issuance.

| Slot | First use and positive control | Required failure or prohibited effect |
|---|---|---|
| f019 command_id · valid | Use source or domain ID text as a fresh command key, commit and retrieve the receipt by that key | A different key cannot verify the original receipt. A changed intent under the same key conflicts and preserves the original |
| f054 correlation_id · valid | Use source ID text as a correlation label, commit and verify the correlation on the page | Reject a blank label or a changed correlation on a bound input. Neither failure advances the transaction head |
| f088 principal · no_elevation | Issue a grant with source ID text as a different principal | Deny access to the original principal’s receipt. A restricted empty view cannot certify completeness |
| f090 session_id · valid | Issue with source ID text as the session and use the grant as registered | Reject a different grant whose session was changed to that text. Deny use after revocation |
| f092 scope · no_elevation | Issue a grant with source ID text as a different scope | Deny main-session receipt and evidence reads under that scope |

Use an enabled isolated domain for these grant cases. Each of the three text arguments must be nonblank and at most 256 bytes. Check issuance and use separately, keep business state unchanged and repeat a valid control. For f113 still reject a changed principal continuing an old view. Existing rules still govern incompatible `wrong_type` representations, actual foreign keys and existing identity bindings. Only the five first-use expectations change. Assess older candidates against their original inventories.
