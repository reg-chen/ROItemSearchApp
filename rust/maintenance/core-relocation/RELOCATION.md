# Mechanical Core layering preparation

Apply only in a clean, tested functional integration checkout; not on the baseline branch. This is a relocation, not a logic refactor. The script checks exact root file inventory and must stop for review if new files are added.

## Mapping
- `core/calculation`: attack, damage, combat tables, skill rules/formula, stats, status, timing, refinement (old root helper).
- `core/entities`: stable IDs and Build (old root data types), equipment, metadata, legality, monster, rune rules, skill tree, skill index and trigger linking.
- `core/effects`: semantic lowering, evaluator, execution, aggregation, buffs, trigger rules and raw typed trigger records.
- `core/io`: original iteminfo/enchant occurrence/placement readers join existing formats, Lua, runtime catalog, rulesets and adapters.
- `core/loadout.rs`: loadout orchestration uses existing Core APIs without creating an additional calculation facade.
- `core/tools`: unchanged; replay remains under tools and packet decoding under IO; desktop host separate.

Mixed-responsibility files (e.g. equipment source parsing + set resolution, trigger rules/source parser, skill rule data + evaluation) move intact to avoid splitting behavior. Existing crate-root modules and public types remain explicit reexports; legacy imports, internal cross-references and API consumers retain exactly the same types. Data/fixtures/oracle paths are untouched except compile-time include-relative strings needed to address the very same files after relocation. No callbacks, logic formulas or legality changes.

## Run
```sh
python /path/to/relocate_core.py /path/to/checkout > /path/to/payload-hashes.json
(cd /path/to/checkout/rust && cargo fmt --all && cargo fmt --check)
python /path/to/verify_payloads.py /path/to/checkout /path/to/payload-hashes.json
(cd /path/to/checkout/rust && cargo test --locked --lib --tests)
(cd /path/to/checkout/desktop/host-core && cargo test --locked)
git diff --stat
git diff --find-renames --summary
```

Use clean LF checkout. Hash verification reverses only changed include path literals, and checks they resolve to the same original files; split root sections omit generated module comment and normalize one separator newline. Any substantive body edit fails verification. Existing ignored oracle tests remain ignored unless supplied frozen generated data already exists; do not regenerate oracle to test a mechanical move.

## Rehearsal result

Exact functional tree `c97cfdf1aefc9f927220c1dfee8fd765dc4f89f9` (handoff commit `6fa99c54cb41b3f8750c62e828686d5b471f7232`) was archived and relocated in an isolated checkout. All 28 original moved/split module payloads matched after include path normalization; cargo fmt check passed. Core: 94 passed, 21 existing oracle-dependent tests ignored; portable host: 9 passed, none failed. No runtime, fixture, source data or formula changes are part of this preparation commit. Remove this temporary maintenance directory after applying and verifying the relocation on the then-current tested Core.
