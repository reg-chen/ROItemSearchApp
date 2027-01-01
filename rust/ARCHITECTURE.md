# Architecture and runtime data

## Responsibility boundaries

- `src/core/calculation/`: character, attack, damage, defense, refinement,
  timing, skill formulas, rotation and exact comparisons. Calculation consumes
  typed inputs and an immutable catalog; every request owns an independent
  Context.
- `src/core/entities/`: stable Build and IDs, equipment metadata, occupation,
  skill tree and allocation, monster and rune domain types and legality.
- `src/core/effects/`: bounded expression AST interpretation, semantic opcode
  lowering, execution, aggregation, buff and trigger rules. Equip, sets,
  notes, skills and triggers use the same effect pipeline.
- `src/core/io/`: fixed source capture, format parsing, versioned data,
  compatibility/adapters, source-backed validation inputs, and NativeProject
  <-> typed calculation requests. Decode Lua syntax or RRF bytes here; do not
  execute arbitrary Lua or move gameplay opcode semantics into IO.
- `src/core/tools/`: independent reference-data queries, buff listing and
  replay analysis. RRF packet decoding belongs to IO; replay statistics and
  attribution consume observed frames and are not simulated damage.
- `desktop/host-core/`: application sessions, persistence workflow, read-only
  projections, scoped tool services and native-host integration. `src-tauri`
  owns platform window lifecycle, native file selection, IPC capability scopes,
  credential storage and platform network integration; `ui/` owns input,
  events, rendering and display. No renderer-side game formula engine.

The loadout facade separates catalog construction, planning, character state and
execution. The project calculation adapter separates input, request resolution and
projection, while the runtime catalog separates loading, assembly, queries and
skill-tree preparation. Domain data file parsing resides in `io/domain_loaders.rs`.
These internal boundaries preserve the existing public API.

Desktop editor data follows two explicit lifetimes: the loaded Catalog generation
owns name/enchant/lapine/source/rune/skill lookup caches and their pending requests;
each open project owns its draft-related registries, timers and previews. Catalog
replacement invalidates old replies before publishing a new result; closing a
project releases every registered project/slot resource together. Cached DTOs
remain read-only and UI does not derive game eligibility. Movement activation
links, mutual exclusions and dispel policies, and selectable target conditions
are projected from the existing Core identities through BuffOrder. The renderer
applies these descriptors, not independent game rules.

Native user-selected and preset files share a same-directory staged writer and
explicit publication policy (new-only or authorized replacement). New-only
publication is atomic no-clobber on supported filesystems; replacement compares
expected bytes immediately before atomic rename but is not an OS compare-and-swap.
Temporary RagnaPlace cache entries are cleaned on expired access and through a
bounded startup sweep; persistent user-managed monster/drop data remains separate.


Use the canonical public calculation contract rather than adding a second
evaluator or creating a renderer dependency in Core. The short crate-level
module paths are compatibility re-exports of the same modules. No Tauri,
WebView2, Python runtime, spawned process, DLL loader or WASM interpreter is
needed by Core. Mature special rules live in the appropriate Core module;
data-driven rules use validated stable IDs and typed semantic operations.

## Source capture and versioned data

`io::source_snapshot::SourceSnapshot` captures the fixed official-input
manifest (`data/official-inputs.txt` relative to the Rust crate) and bounded
numeric monster snapshots once. Its fingerprint identifies the raw captured
official inputs, independently of ruleset identity. Runtime, lookup tools,
legacy name/route adapters and official skill rules use that same capture.
Catalog replacement validates inputs before replacing the loaded bundle;
an incomplete optional source is explicitly unavailable, not guessed. The
original ROC `data/default.txt` travels in the portable source manifest and
is parsed once with the catalog snapshot; Host never embeds or reparses the
template. If absent or invalid, ROC export is unavailable without blocking
other calculation services. `io/combat_fields.rs` classifies persisted
combat keys and editor wire shapes once: Host keeps transport bounds and
opaque evidence, while Core alone owns calculation semantics.

`rust/data/json` contains numeric calculation profiles, structured custom
static food/NPC buff declarations, stable mappings and the ruleset registry;
the repository-root `data/USER_EquipmentProperties.lua`,
`data/USER_AttackTriggers.lua`, and `data/USER_SkillTriggers.lua` are the single
authored sources of equipment and triggers; skill buffs retain
`rust/data/lua/custom/skill_buffs.lua`. The IO layer prefers stable IDs and
accepts unique legacy Chinese bindings only as fallback. IO normalizes declarations
into the existing typed catalogs once; there is no Lua runtime or second rule engine. `data/binary` stores portable replay name tables.
Original official decoded client tables are currently single-source in the
repository-root `data/` directory; the ruleset manifest records logical
source locations rather than duplicating the client catalog. A later data
updater must switch loader, paths and verified manifest together without
altering the frozen reference or loading both old and new copies of a rule.

External ruleset assets (formal schema v1) are bounded, contained and checked
against registered version/hash metadata. Movement, hit, critical, skill
corrections and supplements are validated external profiles owned by the
immutable catalog, not process-global mutable settings. `monster_aliases.json` is the common embedded transport-name normalization table; its external manifest asset must match the executable rather than silently ignoring a replacement. Only the verified TWRO profile is currently provided.
Regional/time-version differences should select compatible data tables
(element, size, refinement, job statistics, skill rules) without adding
localized keys or duplicating formulas. Unknown, ambiguous and explicitly
invalid input are different states. Do not invent positive placement evidence.
Display labels in migrated declarations do not participate in numerical
identity. New custom IDs are allocated once and retained across rename/copy.

## Concurrency and API deployment

The in-process calculation contract is documented in
[CORE_CALCULATION_CONTRACT.md](CORE_CALCULATION_CONTRACT.md). Desktop and an
eventual Linux/Windows HTTP adapter can share immutable validated rule/data
snapshots. Per-request context, project input, user skill overlay and derived
state must stay isolated. Resolve user data under any necessary session lock,
then use a stable read-only calculation snapshot; do not hold a global
project or catalog mutation lock over independent server calculations.

The HTTP adapter does not yet exist. Default to loopback binding; non-loopback
exposure is an explicit deployment choice. Require documented TLS/reverse
proxy/authentication setup, server-side keys (never a browser-bundled secret),
trusted proxy boundaries, configurable CORS allowlists, body and structural
limits, per-client and global rate limits, bounded queues/concurrent work,
deadlines, and comparison/rotation caps. Reject unexpected methods/content
types. No arbitrary filesystem paths, remote Lua execution, or unbounded
uploads. Do not disclose paths, credentials, raw files or sensitive request
data in errors, logs or health/readiness endpoints. Versioned schemas,
ruleset/source identities and completeness diagnostics are API contracts.

Provide actual endpoint examples, frontend integration, authentication,
deployment, error responses and limits for Linux and Windows when implementing
that adapter. Neither the in-process facade nor Desktop IPC is itself a public
HTTP service.
