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

Use valid or on_valid with the same row ID as control. For base use a current authorized object in the same domain with singleton lists, valid optionals, resolvable references, matching bindings and checksums. Start each mutation on a clean copy changing only the target slot. Hold other inputs and external facts fixed. Use context for conditional states. Pair on_missing with on_valid and off_present with off_missing, then compare both missing cases across states. Verify the effective logical value even if the handshake supplies omitted wire fields. Check implicit bindings for each record and response in the same domain, another domain, a prior restore epoch and a prior takeover. Historical receipts keep original identity.

- valid passes the local check. missing omits the slot, null supplies explicit null and wrong_type supplies an incompatible logical type. Normalize equivalent forms allowed by the decoder before testing absence. reject refuses invalid input or combinations. Catch producer faults at the first real validation, publication or recovery boundary. Never issue a new receipt, partial publication or trusted evidence on that basis. Preserve existing commits and record the fault site.
- shape_ok passes only type and representation bounds. At the frozen lossless implementation range test one below minimum, minimum, minimum plus one, interior, maximum minus one, maximum, one above and a fraction. Pos starts at 1, N and Seq at 0. Seq zero is only an initial position. empty supplies an explicit empty list. Still check provenance, dependencies, completion and gaps. async_no_locator removes every locator. both_modes supplies both listing modes.
- binding keeps a trusted control while substituting a mismatched full value or losing or corrupting a dependency. Compare length, digest, version, reference, view or branch separately. Never rely on it for validity or authority. Distinguish conflict, missing, corrupt, resync and insufficient evidence per A/B/C. Do not invent mutable revisions on immutable references. no_elevation forbids broadening read or write access. off_present does not imply unspecified rejection. done with next explicitly violates the contract.
- Repeat valid for each legal enum arm and reject unrecognized tags. Use actual bindings of another ID type, domain or principal. For invalid types or states that cannot be constructed independently, record real constraints, nearest legal pairs and actual decoder or static proof. Leave absent entries without proof uncovered. Never add a bypass to create illegal business rows.

Keep raw inputs, expected and observed outcomes, refusal point, before and after rights, independent query and corrected result per the inventory. After each refusal repeat the entry with an intact control, proving prior evidence remains accessible and unrelated work can proceed. Repeat wire tests at the respective Call and client stages.
