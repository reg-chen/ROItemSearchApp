# Verification and frozen reference

The immutable Python reference is
[`699d06cb35eac5f1b1651f56493b8877d01a3273`](BASELINE).
CI checks out this exact revision; retain it even when grouping later commits.
The original JSON inputs and frozen oracle results are not edited to make a
Rust regression pass. Goal: the same valid inputs and correct domain semantics,
not reproduction of known Python errors.

## What is verified

- The bounded Lua parser and lowering preserve source identity, opcode
  operands, condition priority, control flow, intermediate values, effects and
  order. Character/skill/equipment tests compare individual effect and damage
  stages, not only the final damage.
- Fixed real anonymized projects validate original JSON import, V3 encoding
  and reopen, canonical calculation and recorded refusal/partial diagnostics.
  The checked-in [gap ledger](fixtures/real_build_calculation_gaps.json) records
  55/55 roundtrips with comparable results or rejection; 40 frozen-calculable
  cases include 35 equal and five reviewed differences, and defense/ROC
  projections match 40/40 and 37/40 respectively. Fourteen frozen placement
  rejections and one empty project remain distinct. Do not interpret the
  ledger as proof that every possible build or optional source is complete.
- Known reviewed differences: 002/035 avoid erroneous legacy skill-name
  substring collision; 018 excludes stale cannonball selection and the
  phantom Lv.0 skill 5312 effect; 042/054 preserve dormant editor settings
  but calculate only effective equipment. The original results and evidence
  remain unchanged. Source confirmations and unresolved IDs are documented
  in [LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md).
- Retain legal seeded loadout differentials and permanent minimized
  regressions. Equipment removal, job switching, trigger/skill overlays,
  concurrent calculation and fresh Context equivalence are required.
  Compare errors and diagnostics as well as successful values; incomplete
  results must not appear complete.
- RRF synthetic transport/analytics/viewer tests retain malformed/partial
  observations rather than invent values. Real private recordings are
  acceptance inputs only and are never committed. A reviewed capture is not
  proof that all game state was present in that capture.
- Desktop Node tests and portable native-host/renderer integration validate
  real Core and persistence contracts; native Windows WebView2, file dialogs,
  geometry, focus and visual acceptance remain separate.

## How to verify

Run the locked Core and desktop-host tests plus Clippy and fmt checks; run
`npm --prefix rust/desktop test` for the desktop renderer. The workflow
[`rust-baseline.yml`](../.github/workflows/rust-baseline.yml) is the complete
ordered reference/evaluation/desktop/fuzz verification recipe and builds the
portable Windows artifact.

The frozen checkout must match the BASELINE SHA:

```sh
python rust/prepare_data_profiles.py --source frozen --check
python rust/verify.py frozen
```

These are checks, not instructions to regenerate checked-in expected outputs.
The formal real-build calculation audit uses the cached original calculations
and checks the gap ledger rather than silently updating it. If a difference
is discovered, retain the source, first divergent stage, seed/minimal case,
reason and whether it is an original defect, a source ambiguity, or a new
Rust problem. Fix general rules and scope, not individual fixture exceptions.

Cache fixed Python oracle data and legal inputs once against their full
identity, source tree, dependencies and hashes; verify cache integrity
before use and rerun Rust against the cached inputs. Never cache a pass/fail
result, relax coverage, or repeatedly regenerate the same fixed Python
samples. Additional fresh fuzz seeds are an explicit verification operation.
Keep CI bounded, with all required tests, Windows build and artifacts. No
regeneration of original references or changes in formula semantics during
mechanical file moves or history cleanup.

## Optional expanded legal scenarios (2026-12-29)

Independent local Core-only audit of exact integrated calculation baseline
`7b49f8a1140edbeaab759ba9b673e29d6d4668c1`. Fresh seed `20261229075856`;
the frozen Python source was unchanged.

- Equipment effects: all 2,491 legally placeable set IDs from the existing
  frozen generator, each targeted once with random filler, plus 512 random
  loadouts (3,003 total). Actually executed all 2,491 targeted sets, all 20
  occupations and all 13 generator slots; 3,582/4,226 eligible equipment IDs,
  1,134/1,135 eligible card IDs, 86 traced opcodes, 830 typed effect keys,
  300,855 trace steps and 162,897 effect events.
- Existing comparator: 2,992/3,003 passed, including 620 cases with already
  reviewed legacy deviations. Eleven new first differences were traced to
  actual frozen sources: six cases merge distinct Skill IDs 5316 and 5382
  under the same display label (item 700066 and related set rules); five
  cases emit invalid combo strings such as `MHP% --12%` or
  `SP消耗 +-19%`, which the frozen combo aggregation skips. An additional
  test-only projection verified the exact source opcode, operand, label,
  target and signed scalar without changing the frozen raw expectations.
  All eleven rechecked cases passed to completion. A focused native
  regression asserts separate Skill IDs, MHP +12% and SP consumption -19%.
- Random legal learned skills and Buffs: all 3,003 original loadouts passed
  the stricter Core placement and allocation checks. Deterministic legal
  allocations covered 1,094 skill IDs, 20 occupations and 215 selected Buff
  IDs; the real Buff catalog enforced mutual exclusion. A separate 512-case
  differential of actual randomly learned skill levels and equipment
  execution passed after applying the reviewed legacy projection.
- Ten fixed complete local monster snapshots:
  21064, 20381, 21955, 21379, 22155, 22144, 22146, 22148, 21981, 22178.
  Every loadout used the same set, not randomly changing targets between
  runs. Covers three sizes, normal/boss classes, varied races, elements,
  DEF/MDEF/RES/MRES; these ten snapshots do not cover every element or monster.
- 30,030/30,030 Core responses marked complete before the later source-gap
  audit; 59,980 individual skill results (239 distinct accepted IDs). They passed exact damage
  single-vs-multiple skill equivalence, character context isolation, no-buff
  replay and defense calculation checks. Twenty skill/target timing results
  reported optional timing unavailable; damage calculation still completed.
  Source review subsequently identified 1,550 scenarios including at least one
  official row missing its main formula or explicit level; 28,480 scenarios
  contained only fully sourced rules. Such incomplete rows must not be counted
  as successful formula coverage. This is **not** a claim of 30,030 Python damage differentials: randomized
  full combat exercised Core completeness and invariants; only the equipment
  effect tests used the frozen Python comparator.

The generator does not randomly populate enchantment, pet, rune, ammunition
or arbitrary costume slots; eligible-item figures refer to its source-proven
pool, not every official item. A selected map-specific Buff may be inactive
on a target outside its scope. No production rules were changed to fit this
run. Extra coverage is opt-in, not a new automatic Windows CI job.

To repeat the ten-target invariant check without recalculating Python, use a
previously generated legal loadout JSONL (including the existing fixed
oracle-loadouts corpus) or its gzip version:

```sh
cargo build --locked --release --manifest-path rust/Cargo.toml --example coverage_scenarios
python rust/scenario_audit.py <previous-corpus.jsonl.gz> --probe rust/target/release/examples/coverage_scenarios --out <new-output-dir>
```

On Windows append `.exe` to the probe path. Keep optional fresh oracle caches
and large per-scenario reports outside Git, with source identity and hashes;
do not save test pass/fail as a reusable oracle. The original fixed CI
corpus remains unchanged.

### Expanded coverage metrics and enchantment supplement

- Frozen eligible program corpus: 7,852 source programs; 9,573/10,063
  conditional decision sites observed (95.13%), and
  14,422/20,126 static true/false outcomes (71.66%).
  Some static outcomes may be unreachable in a legal build. 35,296/40,796
  original call sites observed (86.52%), 86/86 distinct
  top-level opcode types. Combines the first 3,003 and 512 learned-skill
  equipment differential cases; not a census of all Buff or passive scripts.
- Damage-source audit: the original reader admitted 256 candidate CSV rows,
  of which 33 lack an explicit level or main formula. Across the 20 jobs,
  all 217/217 rows with both fields were exercised; 239/246 accepted IDs
  included incomplete source rows and must not be treated as formula coverage.
  Actual special-main formula 53/86, combo 12/12, special-combo 2/5,
  selected critical-formula rules 69/74, special-ATK 1/1 and round-bonus
  2/2 of eligible configured rules. Critical/ATK rule selection is not a
  claim that the resulting numerical bonus was nonzero. The two optional
  timing gaps are Skill IDs 421 and 368 (ten targets each).
- Supplemental enchant sampling kept the original gear, learned skills,
  Buffs and fixed targets, selecting only source-resolved, Core-validated
  free sockets with preference for unseen IDs. 2,129 builds gained
  enchantments; 1,921/2,169
  reachable output IDs were sampled (88.57%),
  or 1,921/2,429
  source-resolved executable output IDs (79.09%).
  30,030/30,030 additional combat scenarios returned complete before source-gap
  reclassification; the same restriction regarding incomplete rule rows applies.
  This was a Core invariant check, not another Python oracle generation.
  The opt-in audit command accepts `--sample-enchants` for this mode.
- All 42 damage stages were visited, 34 actually changed at least one
  numerical lane. Not changed in these sampled scenarios: AttributeSeal,
  Betelgeuse, Cannonball, ElementTolerance, LexAeterna, MagicSpecial,
  PhysicalSpecial, TargetMultiplier. Targeted positive/negative fixture
  design is needed to cover these conditions; random sampling alone is
  not proof of complete branch or rule coverage.

The table records executed segment-stage occurrences, not percentages of
characters or independent formulas. A stage is effective only when the
rounded output differs from the preceding value in at least one min/max lane.
The two columns are the original and enchant-supplemented 30,030-scenario runs.

| Stage | Base changed / visited | Enchant changed / visited | Combined effective |
| --- | ---: | ---: | ---: |
| `AtkPercent` | 69,560/88,720 | 71,660/88,720 | 79.59% |
| `AttributeSeal` | 0/154,240 | 0/154,240 | 0.00% |
| `AuraBlade` | 3,410/88,720 | 3,410/88,720 | 3.84% |
| `Betelgeuse` | 0/154,650 | 0/154,650 | 0.00% |
| `Cannonball` | 0/88,720 | 0/88,720 | 0.00% |
| `Class` | 35,732/154,240 | 37,266/154,240 | 23.66% |
| `CriticalDamage` | 9,899/88,720 | 11,259/88,720 | 11.92% |
| `CriticalRate` | 23,110/88,720 | 23,110/88,720 | 26.05% |
| `Def` | 69,943/88,970 | 69,943/88,970 | 78.61% |
| `DefFlat` | 88,500/88,970 | 88,500/88,970 | 99.47% |
| `DelayedRanged` | 430/88,720 | 450/88,720 | 0.50% |
| `Edp` | 3,130/88,720 | 3,130/88,720 | 3.53% |
| `ElementMultiplier` | 31,966/154,490 | 32,032/154,490 | 20.71% |
| `ElementTolerance` | 0/154,490 | 0/154,490 | 0.00% |
| `FrontAtk` | 88,677/88,720 | 88,677/88,720 | 99.95% |
| `HitDamage` | 2,590/88,720 | 3,050/88,720 | 3.18% |
| `KamuiAtk` | 4,540/88,720 | 4,540/88,720 | 5.12% |
| `LexAeterna` | 0/154,240 | 0/154,240 | 0.00% |
| `MagicElement` | 48,810/65,520 | 50,300/65,520 | 75.63% |
| `MagicSpecial` | 0/65,520 | 0/65,520 | 0.00% |
| `MasteryAtk` | 29,000/88,720 | 29,000/88,720 | 32.69% |
| `MatkPercent` | 55,400/65,520 | 56,210/65,520 | 85.17% |
| `Mdef` | 54,752/65,520 | 54,752/65,520 | 83.57% |
| `MdefFlat` | 65,520/65,520 | 65,520/65,520 | 100.00% |
| `Mres` | 48,901/65,520 | 48,901/65,520 | 74.64% |
| `NearFar` | 69,613/88,970 | 71,813/88,970 | 79.48% |
| `Patk` | 88,677/88,720 | 88,677/88,720 | 99.95% |
| `PhysicalSpecial` | 0/88,720 | 0/88,720 | 0.00% |
| `Race` | 51,048/154,240 | 59,918/154,240 | 35.97% |
| `Res` | 67,684/88,970 | 67,684/88,970 | 76.08% |
| `SgHate` | 2,820/88,720 | 2,820/88,720 | 3.18% |
| `Size` | 84,344/154,240 | 89,678/154,240 | 56.41% |
| `SkillEquipment` | 14,920/154,490 | 15,140/154,490 | 9.73% |
| `SkillMultiplier` | 151,695/154,490 | 151,695/154,490 | 98.19% |
| `SkillPassive` | 160/154,490 | 160/154,490 | 0.10% |
| `SkillSpecialAtk` | 600/154,650 | 600/154,650 | 0.39% |
| `Smatk` | 64,595/65,520 | 64,625/65,520 | 98.61% |
| `SpecificMonster` | 2,176/154,240 | 2,176/154,240 | 1.41% |
| `SplitHits` | 22,200/22,250 | 22,200/22,250 | 99.78% |
| `TargetElement` | 60,891/154,240 | 65,216/154,240 | 40.88% |
| `TargetMultiplier` | 0/154,650 | 0/154,650 | 0.00% |
| `TkPower` | 3,560/88,720 | 3,560/88,720 | 4.01% |

### Directed small-denominator coverage and source gaps

The optional [directed coverage inputs](fixtures/directed_coverage_cases.jsonl)
are synthetic legal loadouts and explicit source-derived test requests;
`directed_coverage` uses the same Core rather than implementing formulas.
Execute locally with:

```sh
cargo run --locked --release --manifest-path rust/Cargo.toml --example directed_coverage < rust/fixtures/directed_coverage_cases.jsonl
```

Separate actual catalog-backed combat from a rule-unit check that supplies
an explicitly declared used-skill condition. The latter proves formula
execution, not that an actual user-facing activation is already available.

- After strict source validation, the same fixed corpus used 3,003 legal
  builds × 10 fixed targets: 30,030/30,030 complete combat results, exact
  single/multi consistency, isolated contexts and defense checks; zero
  optional timing gaps. No Python oracle was regenerated. Random selection
  covered 216/217 fully sourced, learnable attack rules; directed skill 5225
  and five official elemental variants (parent 5380) complete 222/222
  genuine attack IDs, excluding ID 1 (basic explicit zero).
- Combined strict-random and directed actual special-main coverage is 79/90
  (including five elemental variants); explicitly declared-condition rule
  execution is 89/90. Skill 2336 has a special formula but no declared
  activation. Ten remaining catalog activation gaps are 2233, 2236, 2284,
  2317, 2332, 2413, 2414, 5244, 5355, 5356 (used-skill trigger IDs
  2234, 5314, 2320, 2328, 5357, 5241). Do not invent Buff effects.
- Special-combo coverage is now 5/5. Core correction 2170610 decouples
  the special-combo selector from main-special formula availability: skill
  IDs 5235 and 5316 both produce actual SpecialCombo results. Preserve the
  frozen legacy output and record the corrected divergence (including case
  035); the 30,030 strict run preceded this targeted selector correction.
- Seven manual controls individually changed their previously unobserved
  damage stage: attribute seal, target multiplier, Betelgeuse reduction,
  Lex Aeterna, element tolerance, physical special and magic special.
  Cannonball 18000 initially failed placement at slot 110 despite actual
  program metadata. Source-backed cannonball registration and real learned cannon skills
  2261, 2477 and 6508 (two legal builds each) provide the eighth stage; all
  42/42 stages have at least one positive directed/random case. The existing
  frozen case 018 (job 4260/right weapon 510139/18000) remains dormant and
  produces identical damage when the dormant field is removed. Other
  unsupported projectile types must still be reported explicitly.

These directed outcomes are distinct from the statistical random-run
frequencies in the preceding table.

The loader now retains 33 incomplete official source records (27 missing both main formula and max level, 6 with a formula but no explicit max) separately from the 223 executable official rules; a real user override must explicitly provide a complete validated rule. The earlier coverage counts are preserved with the source-gap correction rather than retroactively changing the measured corpus.
