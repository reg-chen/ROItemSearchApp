# Core module structure

The mechanical relocation from functional handoff commit `40834c90ff0ff1d8f1e1d30348552408d280356c` (tree `46fe8f7cbf098e77db7480040969c02b91758269`) separates existing modules according to their responsibilities. It changes no calculation, source data, validation rules, fixtures, or oracle.

- `src/core/calculation/`: attack, damage, combat tables, skill rules/formula, stats, status, timing, refinement.
- `src/core/entities/`: stable IDs and Build, equipment, metadata, legality, monsters, rune rules, skill tree, skill index and trigger linking.
- `src/core/effects/`: semantic lowering, evaluator, execution, aggregation, buffs, trigger rules and typed trigger records.
- `src/core/io/`: readers, formats, Lua, item and enchant sources, source placements, runtime catalog, search, rulesets and compatibility adapters.
- `src/core/loadout.rs`: existing loadout orchestration.
- `src/core/tools/`: query and replay application tools; raw RRF decoding stays within IO.
- `data/{lua,json,binary}`: unchanged data assets; desktop shell/host/UI live in `desktop/` (inside `rust/`), separate from Core.

Mixed-responsibility modules move intact to preserve current behavior. The crate-root paths and exported types remain explicit reexports, preserving existing consumers. All 28 moved/split payloads matched the original SHA-256 after normalizing only relative compile-time include paths (which resolve to the same files) and split-root wrapper lines; `cargo fmt --check` passed. The one-time preparation scripts remain in history (`dd05c5619cd77a1373f9426a6311d19073eff72c`), not in the post-migration runtime tree.
