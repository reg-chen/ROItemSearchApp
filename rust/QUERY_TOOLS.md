# Independent Core tools

The query services are under `src/core/tools` and do not evaluate damage or mutate a V3 project.
The replay domain is also under `core/tools/replay`; existing `core::replay` and crate-level
`replay` paths are re-exported for compatibility. Raw replay decoding remains in
`core/io/rrf`. The data-only lookup table reader is in `core/io/query_tables.rs` and
never evaluates Lua.

## Lookup host contract

Load one `Catalog::load(data_dir)` and reuse it across list/detail requests. It reads the
actual client data; no copied full data tables, generated gameplay formulas, or Python runtime.
The same `NameIndex` used by legacy compatibility resolves display labels. Item IDs remain
the identity where known; unresolved DB names are explicitly namespaced `db:`, and a
non-unique resource name cannot authorize an apply operation. Lapine box keys retain the
original stable internal key, not its localized title. The existing migration enchant index
uses the same parsed records, retaining the occurrence-level positive evidence used before.

- `targets(kind, query, show_all)` => list of `{id,label}`.
- `routes(kind,target,show_all)` => list of `{id,label,groupId,groupLabel}`.
  Enchant group is numeric table ID; route ID is table ID + physical slot. Lapine show-all
  affects both targets and routes. Reform routes use numeric Reform ID.
- `detail(kind,target,route)` => title, summary, rows, materials, resetMaterials,
  description, canRandom/canEditProbability/canReload, probabilityKey. Row IDs
  identify a row in this catalog snapshot; itemId and slotId identify actual equipment
  outputs where available. Row-specific material records are retained. No hidden
  mutation: `enchant_output` resolves a selected row to the official item ID and
  physical slot; the eventual project host must explicitly apply and validate that action.
- `enchant::candidates/pick` mirrors random-upgrade priority and grade duplicate
  weights; caller provides a uniform integer roll. `lapine::roll` mirrors independent
  groups, missing probability mass, weights over 100%, exact value choices and display/
  effect templates; caller provides uniform unit samples.
- `lapine::ProbabilityStore::read/encode` supports the original V2 store and preserves
  unknown fields. The profile owner for reform is the **control item ID**
  `REFORM_TAB_ITEM::<id>`, not the input or output equipment. The final host must implement
  profile editor persistence/reload and project write-back; these services do not claim
  desktop IPC or an interactive editor exists.

## Differential verification

Run from `rust/` with the frozen baseline Python data and functions unchanged:
```sh
cargo run --locked --release --example query_tools -- ../data > /tmp/query-tools.json
python query_tools_reference.py .. /tmp/query-tools.json
cargo test --locked --test query_tools --test replay_viewer --test rrf --test rrf_analytics --lib
```
The reference script invokes the actual frozen pure parser functions (AST extraction of
only the functions involved avoids importing Qt), compares all records, and checks the
actual source when the old regex dropped valid data. Frozen baseline:
`699d06cb35eac5f1b1651f56493b8877d01a3273`.

Verified 199 enchant tables / 25,539 original entries with 78 additional client-defined
Zeny-only calls the original Python regex excluded; 207 Lapine boxes, all 254 display
and 203 effect templates; 1,437 reforms, including 16 records with bracketed material
keys omitted by Python; 43 rune stones with all original activation/rune/upgrade lists.
Three enchant table IDs occur twice (160/161/162): final metadata and accumulated slot
rows follow frozen Python. The non-standard three-field BF_Att_Box_TW target row has no
documented pair layout; it remains excluded as in the original, rather than falsely
treating its value 1 as an item ID. These are data-query parity checks, not proof that
all game's rules are represented by the client tables.

No updater work; no main calculation/equipment/skill formula change. Replay UI transport
is separate: see replay viewer API and tests. Native host attachment, editor/write-back,
full replay HUD/map/status timeline and live desktop smoke remain integration work.
