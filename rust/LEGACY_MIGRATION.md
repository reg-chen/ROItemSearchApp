# Legacy compatibility (independent migration branch)

Based on Core 09f016434d7b64492e887a570d131f28be1e4874. The current Phase 0 v3 example is a draft, not the complete CharacterBuild calculation contract. This branch implements reusable persistence and name resolution without modifying formula, effect, or context modules.

## Implemented interfaces

- io::read_project: dispatch standalone BOM/UTF-8 JSON and the original PNG project envelope to v0–v2 import or v3 decode. Source bytes and old metadata/fields/combat are not modified.
- io::png: validates bounds, CRCs, PNG header/end, and uncompressed ROItemSearchProject iTXt payload. Reads outer envelope version 1; writes a fresh cover without re-encoding pixels. Existing embedded metadata is not overwritten. The fixture fixtures/legacy_project_png.b64 was produced with the frozen Python project_image.py chunk writer (baseline 699d06cb35eac5f1b1651f56493b8877d01a3273) and existing build.json. Saving bytes atomically to a new path remains the desktop file service's responsibility.
- io::project_json::NativeProject: wire DTO matching the documented v3 draft. Official IDs are positive JSON integers (u64 items, u32 skills/monsters), custom IDs are custom: followed by 32 lowercase hex characters, null holes retained. Rejects unknown top-level fields, wrong schema/version, invalid IDs, duplicate slot/skill, out-of-range refine/grade and malformed shape. Numeric stats and combat object preserve data; this is not evidence Core can calculate their contents. Do not duplicate calculation types or promote this DTO to authoritative Build until final facade is agreed.
- io::adapters::names: reads frozen TWRO item display names with slot counts and user overrides; exact matching only, duplicate candidates retained, explicit suffix (ID:n) validated against name and context. Job aliases in data/json/legacy_job_names.json are a frozen projection of old job_dict.py labels, not a new formula catalog. Skill names from existing CSV. Core can inject aliases for derived items.
- io::adapters::plan: scans real v0–v2 inputs directly, returning field path, value, context, raw candidates and context-filtered result. Choices keyed by field path, checked against candidates and applied before child attachment lookup. Stale choices fail. Caller supplies actual region/slot/kind legality predicate; permissive lookup is an audit, not equipment certification.
- io::adapters::enchant_routes: positive official host/socket evidence from ItemDBNameTbl.lua and EnchantList.lua (direct, perfect, ordinary/perfect/random upgrade). Narrows ambiguity only in a known non-card socket with positive route evidence. Shield 460020, socket index 3, yields 310853 rather than 4950; unknown hosts/routes preserve ambiguity. Not an enchant simulator.
- io::adapters::migrate::migrate_representable: strict conversion of fields already represented in the draft, no output on unresolved IDs or fields without defined native mappings. Preserves physical socket indices. Test demonstrates raw legacy JSON → native v3 → reload without preconverted fixtures. Caller remains responsible for validation and choosing a new save path.

## Corpus and remaining boundary

Directly inspected all 55 anonymous raw legacy files: 2,444 name fields, 217 ambiguous and 2 missing/explicit mismatches before host-route narrowing; 211 ambiguous and 2 missing/mismatches afterward. No fixture changed or preconverted. These are name-resolution counts, not 55 successful migrations. The final Core catalog and slot rules must be applied before saving; these may narrow additional candidates or reject illegal configurations.

The documented v3 draft does not define the complete representation of selected damage skill and overrides, learned/enabled/passive skill separation, per-slot Lua effect notes versus human notes, buffs/trigger state, target overrides, special rune/pet/skill slots and other combat controls. It is unsafe to silently discard or reinterpret them. migrate_representable reports their field paths and refuses to save. Once Core provides the authoritative expanded v3 contract, extend this adapter and run all raw legacy projects through full ID conversion → actual Rust calculation → native v3 encode/reload → recalculation and compare to frozen oracle, including expected slot rejections. ROC template mapping and frozen projection are implemented below; full-character projection remains dependent on the Core facade.

No game formula, existing oracle, baseline workflow, or application UI changed by this branch. No new Cargo dependency.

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
the future Core facade must populate the complete supported projection.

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
asymmetric weapon nested-key behavior. This proves template mapping parity,
not full character calculation/export parity: final v3/Core facade projection
and real-project reference checks remain to be integrated.

## Explicit absence and hostless slot attachments

Legacy project input distinguishes an intentionally empty equipment field
(absent, null, or blank text) from a nonempty name that failed identity or
placement validation. Ordinary blank card/enchant positions are absence, not
unresolved identities. The original preset writer emits four text positions;
the standalone equipment reader also accepts an omitted/empty list and null
or blank individual positions. It still requires a real equipment ID for a
standalone equipment preset.

Only an intentionally empty costume/shadow position can enter the slot-only
attachment path. The runtime must validate the exact slot, physical socket,
item ID, job and executable program using the existing
`PlacementCatalog::validate_slot_enchant`. A real rejected host never takes
that path. Native v3 optionally stores `details.slot_enchants` separately
from equipment (no fake host ID) and rejects overlapping occupied slots.
Valid legacy refine/grade controls left behind on empty rows are retained in
`details.empty_slot_metadata` as dormant editor data, not equipment.
These fields are read-only in the current desktop session transport and
preserved in the opaque snapshot; replacing a host while preserved slot
attachments exist requires explicit resolution. No calculation behavior is
changed by this migration adapter.

Fixed 55 anonymous project audit, using actual frozen Core placement rules:
before: 1 migrated and reopened, 54 blocked, 415 diagnostic events.
After: 3 migrated and reopened, 52 blocked, 328 diagnostic events:
119 dependent-host blockers, 191 source gaps, 12 Core-rule rejects (not proof
of game illegality), 4 ambiguous identities, 2 missing identities. This
removes 69 valid hostless costume attachment events and 18 stale empty-row
metadata events. Remaining source/identity issues require evidence, not a
permissive legality override.
