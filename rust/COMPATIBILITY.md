# Native projects, legacy migration, RRF and ROC

## Project format boundary

- `io::read_project` dispatches BOM/UTF-8 JSON and the original PNG envelope.
  Legacy v0-v2 enters name/ID and positive source resolution; V3 is decoded
  directly into `io::project_json::NativeProject`. The native DTO is a wire and
  persistence representation, not the calculation domain.
- V3 stores positive official numeric IDs (u64 items, u32 skills/monsters)
  and stable `custom:<32 lowercase hex>` references, retains null socket
  holes, and rejects invalid schema/version, duplicate slots/skills or
  malformed identity. The renderer receives decimal-string IDs to preserve
  precision. The optional combat/details records distinguish skill selection,
  learned levels, equipment attachments, buff/trigger state, custom formulas,
  rune/pet, target controls and known source evidence. Unknown data is
  retained only through the explicit loss-aware adapter.
- PNG `io::png` validates bounded length/CRC/header/end and reads the original
  uncompressed ROItemSearchProject iTXt envelope version 1. Writing embeds a
  canonical project into a fresh cover without re-encoding its pixels or
  overwriting existing embedded data.
- `io::adapters::names`, `plan`, `enchant_routes`, `migrate` and
  `compatibility` perform exact-name legacy translation with explicit candidates,
  contextual positive host/socket evidence and checked user choices.
  Misplaced physical equipment rows are repaired only through positive unique
  legal destinations, reciprocal swaps or unambiguous closed cycles; independent
  row data is retained. Attachment sockets are normalized using the same
  executable placement catalog and verified supplemental routes, never by fixture
  ID. Identical historical copies without independent data may collapse to one
  physical item. Previously saved V3 provenance remains readable.
  Ambiguous, missing, invalid and dormant observations stay distinguishable;
  no fake IDs, loose name inference or permissive eligibility fallback.
  Shield 460020, zero-based socket 3, resolves 310853 rather than 4950 only
  with positive evidence. Other user-confirmed evidence is recorded in
  [LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md).
- Empty/nil/blank equipment or attachment fields are intentional absence, not
  an unresolved ID. Valid legacy requested refine/grade can remain in dormant
  editor metadata without activating effects on an absent or ineligible host.
  Slot-only attachments require exact position/socket, owner, item and
  executable program evidence; an illegal real host never becomes a fake
  empty-slot attachment. Shared costume occupancy counts one physical host,
  retaining independent slot attachments without double execution.
  Legacy JSON uses separate logical costume rows; earlier writers can put
  a middle/lower stone in that row's first field. The import preserves those
  row-relative observations and checks their actual logical part. ROC uses
  physical sockets 1/2/3 for upper/middle/lower. For legacy fourth-socket
  visual effects, a known visual ID and verified costume association now
  preserve the observation without requiring an exact per-host M-ledger
  entry. The generic provenance is `costume_visual_only` /
  `costume_visual_effect`; historical V3 exact tuples remain readable.
  Core still verifies that no executable effect, set or trigger exists.
  Unknown IDs or unresolved hosts are not granted eligibility by socket number.
- Explicit Save of a safely representable legacy JSON converts in place to
  V3; Save As writes a new file without changing its source. PNG export renders
  a local report raster (or an explicitly selected custom image), embeds the same
  canonical V3 snapshot, and does not change the current save destination or
  dirty state. An incomplete calculation is marked as such in the report.
  Ctrl+S preserves JSON or PNG according to the opened source and verifies the
  original bytes before replacement. Duplicated sessions require Save As.
  Native IO owns safe replacement and file dialogs. Preset naming, migration and scope are described in
  本文件下方「Standalone equipment preset JSON」。

## Forced placement and detached attachments

Normal placement uses Core strict legality. Forced mode relaxes only the placement/socket restrictions; it does not waive valid IDs, occupation/level eligibility or structural conflicts. Hostless forced cards/enchantments persist separately as `details.detached_attachments`; legal `slot_enchants` remain independent. The absent body contributes no refine/grade or effects. Re-equipping moves attachments atomically, rejecting occupied sockets instead of overwriting or double counting. Strict mode does not calculate detached effects. JSON/PNG preserve typed attachment kind/ID/position; ROC exports physical positions with body ID zero and a receiver compatibility warning.

## RRF

`io::rrf::read(&[u8])` consumes a bounded local v5 snapshot, validates
header/table/date and descriptor ranges, preserves offsets and unknown or
partial raw bytes. Known malformed frames are not counted as observed hits.
Little-endian XOR transport decoding, actor/party names (CP950/Big5 and UTF-8),
packet/hit/ground observations and incremental stable-prefix comparison are
separate from `core/tools/replay` attribution/viewer/HP/status analytics.
The latter never parses arbitrary binary offsets or runs combat simulation.
Attribution preserves confirmed, candidate and unresolved sources.

The replay tool receives a native selected file as an opaque session and
queries bounded, paginated Rust projections; refresh retains the last valid
snapshot on failure. Chart geometry is presentation-only. Unsupported data
or auxiliary integrations stay visibly unavailable, never fabricated.

Replay-to-project import is a separate adaptation of observed character,
gear, refine/grade, skill, buff, random option and attachment data into a
canonical V3 project. Unobserved or ambiguous state retains evidence and
diagnostics. Reviewed omissions and visual-only accessories are not inferred
combat bonuses. Damage may be shown as incomplete while reviewing; export
and other complete-only operations must reject unresolved numerical inputs.
A mirrored two-handed weapon is one physical occurrence only if both wire
rows agree in all observed fields and the catalog proves an exclusive
right-hand placement. Raw rows remain evidence; differing rows or ordinary
dual-wield weapons are not silently discarded. Buff state uses the
existing typed EFST decoder (including 0x0984 snapshots and explicit
activation/removal) through the first observed outgoing damaging hit;
without one it uses the last available stream observation. Initial gear
and learned skill snapshots remain separate: later gear changes are not
reconstructed. The sample timestamp, P.ATK/S.MATK observations and all
observed status IDs are retained separately from the active buff selection.
Rune monument choice, groups and enhancement are not available in the
supported RRF observations; the editor must supply them explicitly, never
infer a bonus or a specific rune from a panel discrepancy.
Editor defaults (e.g. small manual target, first available damage skill)
are simulation choices, not claims of observed replay state. Raw recordings
may contain identifying information; do not commit or publish private captures.

## ROC third-party adapter

`io::roc::export(template, projection, codes)` accepts a typed transport
projection independently of native v3. The caller uses the final stat/effect
calculation result, not a second calculator. In particular, the flat armor
ATK/MATK values exclude weapon ATK/MATK, the base stats exclude equipment/job
bonuses, selected-skill equipment damage is the selected official skill ID
bucket, targeted enemy race/size/class/element effects (and any all-target
bucket) must already be resolved by Core, and the weapon size factors are
percentages before the target-specific formula. The projected numeric inputs
are optional only to mirror omitted variables in the frozen desktop exporter;
the formal project facade now populates the complete supported projection.

The adapter covers the original 41 ordered equipment effects, character
status, skill option, selected skill code, main-hand and off-hand mappings.
Job codes derive from the frozen job ID table and skill codes from the original
CSV; no Chinese display name is used for identity. Missing/unknown official
codes are errors when the template consumes them. Custom IDs without an
external calculator code cannot be guessed. The adapter keeps unrelated
template keys and existing effects and emits standard padded base64 of
UTF-8 JSON (decoded JSON equivalent to the original; whitespace/object order
need not match the Python serializer). It performs no file I/O; saving a new
.roc path belongs to the desktop file service. Original nonzero effects in
an absent/malformed effectlist are explicitly rejected rather than silently
lost; malformed optional sections also receive a clear error.

`rust/generate_roc_reference.py <frozen checkout>` extracts and runs the
original `add_effects_from_variables` method and dictionary assignments in
isolation with synthetic inputs and a noninteractive file dialog. Four
checked-in cases compare decoded exports to Rust, including negatives,
fractions, zero omission, preserving unknown fields, omitted branches and
asymmetric weapon nested-key behavior. This proves template mapping parity.

For calculated projects, `RuntimeCatalog::roc_projection(&ProjectCalculation,
skill_index)` uses the existing effective character/status, selected skill,
attack values, and shared target-specific effect selectors. It exports the raw
weapon size factors and the exact official skill identity. The complete
calculation must be supplied, with an explicit selected index. Incomplete
projects, missing selections, fully custom skill IDs, invalid numeric values,
and missing external codes fail explicitly; an official skill with a custom
formula still uses its official code, because ROC does not carry that formula.
The host is responsible for presenting that format limitation and saving the
independent .roc file, never overwriting the original project.

`roc_calculation_reference.py <frozen checkout> <cached real-builds.json>
<fixture> --check` verifies the generated fixed 40-build ROC oracle (frozen
global assignments and exporter AST, no repeated character/damage evaluation).
The formal calculation audit compares every mapped field and checks actual
V3 reload projection. 34/40 match in the updated gap ledger; six first differences are recorded
separately from damage parity in the gap ledger. Case 018: 40 vs 41 small
monster magical damage, because frozen skill 5312 executes at learned Lv.0
when the right weapon class is 1 (Lua `or`/ `and` precedence); general positive
learned-level validation prevents that phantom effect in Rust. This is not
the stale cannonball ATK issue. Cases 042/054 preserve only effective weapon
grade/refine, not empty-slot editor preferences. Cases 007/043/045 reflect the reviewed Concentration stat-source change (DEX +1). The frozen outputs remain
unchanged. The legacy compatibility projection has its own regression, distinct from the native external format below.

See [VALIDATION.md](VALIDATION.md) for the fixed real-build and RRF reference checks.


### Current Landgris native transport

The desktop uses `io::roc::export_native` with the canonical project, its
effective calculation and the existing projection. It maps actual equipped
IDs, cards, attachments, refinements, skills and supported Buffs into the
receiver's positional format, independently of V3. The external calculator
evaluates its own game data and version; this is **not** an assertion that
every external damage formula matches Rust. The previously flattened legacy
projection is retained for compatibility verification, not the primary
desktop export.

For costume headgear, upper/middle/lower stones occupy sockets 1/2/3,
while socket 4 carries the effect. For a multi-part costume, the adapter
merges the occupied parts' stones into the single physical item; the
receiver can then calculate both the original attachment and its set
effects natively. The bundled official iteminfo identifies 430001 as
upper/middle, 310665 as a middle stone and 300419 as the camellia visual
effect; the receiver's [occupied-row handling](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/index.html#L18999)
omits the occupied rows. Confirmed visual-only fourth socket IDs are preserved,
with conflicting distinct fourth effects reported rather than overwritten.
For remaining confirmed receiver omissions (e.g. unsupported shadow effects), the adapter
translates the relevant already-executed occurrence into supported numeric
effects at the appropriate destination, not a second effect interpreter.
It uses Core's `concentration_basis()` for Concentration, translates known
no-death reward and Conquering Crisis effects, and intentionally omits the
externally unsupported Angelus case as reviewed. Unsupported effects or
custom formulas receive scoped warnings; unsupported essential input remains
an error. The external editor cannot store all original native conditions.
The source JSON/PNG is never overwritten by ROC export.

## Standalone equipment preset JSON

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

## PNG raster and skill-allocation files

Project save/save-current validates the original source bytes; new paths are committed atomically without clobbering a file that appeared after selection. Replacement uses a final expected-bytes guard before atomic rename, not an OS compare-and-swap. Independent PNG export preserves the source path and dirty state. Native owns a one-use scope-bound output token, validates dimensions and CRC, embeds canonical V3, and commits. Report dimensions: 1,320–3,200 px wide, 200–12,000 px high, up to 16 MiB. Custom cover inputs are bounded to 4,096 × 4,096 and 16 MiB; user images are local, excluded from V3 and retained in recovery separately. Combined PNG preserves the original normalized cover in private chunk `roCV`; custom-only can save without a damage result. Project and skill-allocation PNG formats use distinct iTXt metadata (`ROItemSearchProject` and `ROItemSearchSkillAllocation`); allocation schema `ROItemSearchApp.SkillAllocation` imports/exports stable job/skill IDs and levels without replacing outside-tree observations.

Standalone preset names are `<name>.<slot_code>.json` under the executable-adjacent `equip_presets/`. No dots in user-chosen names; explicit save of a legacy preset first verifies the canonical target and then removes only the unchanged corresponding old file. No deletion on read, preview, cancel or failed write. Batch migration scans only the selected directory, previews without writes, revalidates each source and target at confirmation, and skips a changed/conflicting/unsupported item while continuing other valid items.
