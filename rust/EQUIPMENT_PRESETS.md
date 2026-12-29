# Standalone equipment preset JSON

The original frozen desktop methods `ItemSearchApp.save_preset/load_preset` store exactly
`equip`, four physical `cards` positions, `note`, `refine`, `grade`. The old file
does not identify a slot; its filename previously supplied the UI grouping. Its
attachment field includes BOTH cards and enchants. It is not a CharacterBuild.

The new standalone wire format has its own marker/version and reuses the native v3
StoredEquipment entry; it is **not** a v3 project file:

```json
{
  "_roitemsearch_equipment": {"schema":"ROItemSearchApp.EquipmentPreset","version":1},
  "equipment": {
    "slot":4,"item":550089,"refine":14,"grade":4,
    "cards":[300455,null,null,null],
    "enchants":[null,311458,311294,311224]
  },
  "note":""
}
```

Both attachment arrays preserve the same physical positions (zero-based internally;
each is normalized to exactly four positions). Trailing omissions are padded with null,
not compacted. An attachment must be in the correct array, determined by the host's
official slotCount, and must not overlap another attachment. Grade N/D/C/B/A => 0/1/2/3/4.
The original sample is retained in `fixtures/legacy_equipment.json` without a personal
filename/path. The material lookup table's Glacier_F_Orb_155 points to 311347, whereas the
unique provided display name resolves to actual iteminfo ID 311458; that other ID is
not substituted. No localized name is stored as an identity; note text is retained
verbatim without executing it or translating its semantics.

Call `core::io::equipment_json::read_equipment(bytes, target_slot, items, enchant_routes,
eligible)` for either schema. The user-selected slot is required; a native file with
a different slot rejects, and legacy names are resolved one by one using existing
NameIndex, Scope, and positive enchant-route ambiguity evidence. The same verified
catalog and actual placement predicate are required for
`write_equipment(&preset, target_slot, items, eligible)`, which only produces bytes.
Missing identity, unresolved ambiguity, mismatched explicit ID, unknown fields/version,
illegal placement, unknown socket count and overlong/overlapping arrays fail before
data can be applied or saved. A caller must not pass an always-true eligibility
predicate: the complete Core equipment/card/enchant legality gate is external to this
format, using the same Scope contract as full legacy project migration. Custom ID
syntax exists in the shared DTO but custom catalog validation is not available in this
numeric-ID policy yet; such entries reject explicitly rather than being guessed.
Special stone/pet/skill pseudo-slots have distinct fields/grade semantics and are not
silently represented as ordinary equipment.

Native desktop transport should project official IDs to decimal strings before they
enter JavaScript, use the same placement gate on export and import, and only update
the selected equipment slot after full validation (preserving other slots and project
state). No IPC, native file dialogs or live project mutations are implemented in this
IO module. The native UI must not claim an unverified import succeeded.

Tests (run from `rust/`):
```sh
cargo test --locked --test equipment_json --lib
cargo clippy --locked --lib --test equipment_json -- -D warnings
```
The test gate is deliberately fixture-scoped; it does not claim complete general
equipment legality parity. Tests use actual frozen iteminfo and enchant sources
to validate IDs, slotCount and the full sample, native round-trip, holes/notes,
invalid or missing IDs, ambiguity and selected slot gating.
