# Supplemental combat rules: evidence and limitations

Reviewed against Rust revision `6e88d9f7e8ac29dadd573e375598d9a01bcc2172` and the frozen original.
Reference: [ROCalculator skill data](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/data/skills.json),
[physical accuracy](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/js/physical_hit.js),
[normal attack expectation, DoubleAttackInfo and monsterFlee](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/index.html).
Official client evidence: the base commit's `data/SkillInfoList.lub` (MaxLv and SpAmount) and
`data/SkillDescript.lub` (level multipliers, conditions, weapon requirements).
The reference is corroborating evidence, not an in-game oracle.

## Skill coverage

`rust/data/json/compiled/skill_rule_supplements.json` records the review of all 24 requested
IDs, their exact official code, known level and individual limitation. Complete
source rules cannot be replaced by this supplement. Raw CSV and frozen oracle
are unchanged. The runtime compiles the supplement into its immutable rules
snapshot; no fake skill IDs. A custom override is independent.

- 13 executable new main rules (2005, 400, 2204, 5214, 2450, 2448, 2518,
  2481, 542, 2566, 2554, 421, 2579).
- 2 previously incomplete rules (2278, 2445) preserve original formula and
  recover official max level. 2278's base multiplier differs from the official
  description; 2445 still assumes a level-ten bolt.
- 9 remaining formula gaps (2017, 2310, 2454, 2446, 271, 2476, 2483, 490, 5033).
  Do not treat these source drafts as usable damage formulas.
- 2204 explicitly means **frost** (結霜), not Frozen; 2448 requires cloud poison;
  2566 requires Crimson Marker. These are target facts not a caster's learned
  or used skill IDs.
- 421 only models ordinary kick, 2450 one periodic tick. 2566 uses the official
  level progression rather than the external reference's incorrect lower levels.
  Exact scale factors, hit displays and partial rules still require real game
  confirmation. `reviewed_coverage` and `capability_issues()` expose evidence.
- For a mixed-kind combo, optional kind/ranged/critical/SP-independent special
  ATK metadata is in `ComboRuleSpec`. Explicit split combo is emitted once,
  not duplicated as the frozen same-kind display convention does. Distinct
  kind recalculates its attack base for the segment element. Existing legacy
  rules and numerical order remain unchanged.

## Public accuracy, critical and resource contract

Use the same `CalculationCatalog` and independent request:
`calculate_resolved_combat_with_scenario(request, extras, rules, scenario)`.
`CombatScenario` has optional `enemy_flee`, optional
`enemy_critical_requirement`, and target conditions. For a known monster,
`EnemyFlee::MonsterStats { level, agility }` derives 100 + level + AGI, or
`Explicit { flee }` provides actual FLEE. The CRI threshold is expressed
**after** weapon CRI multiplier; provide
`EnemyCriticalRequirement::Explicit { required_cri }` or
`MonsterLuck { luck }` only for a resolved raw LUK. No enemy information
is mandatory; missing fields do not reject or change a skill damage result.
No placeholder LUK/FLEE is interpreted as target accuracy evidence.

The result exposes `accuracy.hit`, `raw_cri`, `cri_weapon_multiplier`,
`normal_hit`, `double_hit`, `critical_probability` (required/current/deficit
and pre-weapon threshold), per-skill `physical_hit`, `segment_critical_probability`, `sp_cost`, and
`reviewed_coverage`. Read optional capability diagnostics separately from
legacy damage completeness. A hit probability is NOT hit-damage increase.
`physical_hit_rules.json` carries reviewed official ID corrections;
the Bash and Sonic Acceleration percentages are from client descriptions.
Default unlisted rules assume no documented specific correction, not
independent in-game confirmation.

`skill_critical_rules.json` is the official SkillDescript.lub probability
classification, separate from the damage-side `Critical_hit` coefficient.
30 skills have the documented full-rate behavior, one has full rate +50
points (382), and six have half-rate behavior. Weapon-restricted critical
segments still follow the selected skill plan. A half-rate skill with
nonzero target resistance returns `unverified_skill_critical_resistance_order`:
the client text does not establish whether resistance is applied before or
after halving. Unclassified critical-capable skills return a typed gap;
the existing damage path does not change. Same-skill probability and damage
are compared between isolated/batched requests.

SP uses official per-skill, per-level amounts and signed global percentage,
selected percentage and selected flat modifiers. The explicit model floors
the combined percent subtotal before flat correction and clamps at zero.
This ordering must be validated against game measurements; it is not a
new claim about the frozen Python oracle. Missing cost or dynamic consumption
(Asura) is typed unavailable; Spell Fist activation is not its repeated-hit SP.

`normal_attack::calculate_normal_attack_expectation` accepts mutually
exclusive attack events and verified per-hit ordinary/critical ranges.
`CombatCalculation::normal_attack_expectation` derives chance of single/double
attack, hit, CRI and ASPD itself. Crit bypasses FLEE, ordinary miss contributes
zero. Return joint ordinary, critical and missed event probabilities and
weighted damage in addition to total expectation. The public reference frontend obtains raw normal ranges from an external
`/compute-atk` backend, whose formula implementation is not in the pinned repo.
The verified ordinary/critical range provider (including heterogeneous dual
weapon hits and other proc dependencies) is **not completed** here.
Do not substitute a generic 100% damage skill or fake damage ranges. The
expectation interface returns MissingDamageRange until a verified provider is
available. No UI math or change to project serialization is required.

## Destructive Hurricane (5215): authoritative single hit

The original author confirmed that the original coefficient and single-hit
semantics are correct. The two Landgris comparisons were evidence of that
calculator's own tenfold output, not ten actual in-game hits. They do not
justify overriding the original formula. The current rule preserves one hit and compares the
entire frozen trace without any exception. Preserve the separately evidenced
wind element (official SkillDescript.lub explicitly describes wind, source
CSV says earth); the frozen magic-override fixture overrides its element.
The 8/9 point external per-hit difference is not evidence of a formula defect.

### Rounding investigation (no formula change)

- [2017 TWRO magic damage controlled tests](https://forum.gamer.com.tw/Co.php?bsn=4212&sn=2819240)
  and [2020 TWRO formula summary](https://forum.gamer.com.tw/C.php?bsn=4212&gothis=2847658&page=1&snA=424078)
  describe truncation for increasing multipliers and upward rounding for
  decreasing multipliers. The evidence is historical; it does not establish
  current TWRO behavior for every modifier.
- [2024 Test RO formula summary](https://forum.gamer.com.tw/Co.php?bsn=4212&sn=2899668)
  puts attack-element magic bonus and target elemental tolerance after the
  skill and elemental multipliers. The frozen Rust pipeline applies both
  earlier, so moving these stages changes intermediate rounding.
- Sensitivity replay of 57 existing magic segment traces from anonymous
  `real-builds.json` (no new oracle): the current operation sequence
  reproduced all 57 per-hit values. Isolating the move of these two stages
  to immediately after elemental multiplier changed 57/57, with current
  values greater in 47 and smaller in 10. Changing only factors below one
  from floor to ceil raised damage in 35 and decreased none. Thus ceil on
  reductions alone is not an explanation for the observed positive Rust
  gap. Stage order is a plausible hypothesis; the exact A/B delta cannot
  be established without the actual inputs and first divergent stage.
  The reference frontend passes inputs to `/compute-matk`; the pinned
  repository does not expose that backend's stage-rounding implementation.
  Keep the validated shared formula and all raw oracle outputs unchanged.

## Concentration (45): separate eligible-stat snapshot

Current TWRO RRF: at skill Lv.10, with Owl's Eye Lv.10 and the player-confirmed
no-death reward, AGI 100→111 and DEX 159→176. The original static-only inputs
would produce +10/+15; adding every equipment effect and Owl's Eye would
produce +10/+17. The supported eligible-source model produces +11/+17 from
focus AGI 95 and DEX 146.

Retain the intrinsic equipment baseline and add only reviewed eligible
sources: the evaluated DEX from passive skill 43 and AGI/DEX from the
existing stable no-death reward ID. Do not import the full equipment or
Buff aggregate into focus. Other equipment script bonuses, card, enchant,
refine and set bonuses are excluded in the model, consistent with the
[Landgris TWRO explanation](https://forum.gamer.com.tw/C.php?bsn=4212&gothis=2855953&page=2&snA=424409)
and [iRO's documented eligible sources](https://irowiki.org/wiki/Improve_Concentration).
The RRF proves the observed aggregate, not every possible equipment category.
The focus-dependent Buff stage consumes the actual executed source reports;
selection and aggregate order remain unchanged. No player RRF, names,
gear IDs or full build are committed. An anonymous synthetic effect fixture
reproduces the measured panel delta; a separate regression tests excluded
effects, selection removal and independent recalculation. Frozen Python
and its expected results remain unchanged.

For ROC projection, read `final_stats.concentration_basis(Stat::Agi)` and
`Stat::Dex`: base, Job, intrinsic equipment, eligible permanent effects,
and total. Intrinsic equipment is the requested equipment-only baseline.
The existing public `base_equip` and `focus` vectors remain available.
The frozen formula is retained in the source comment. Three anonymous
legacy cases (007/043/045) now record the expected +1 DEX first difference
(including ROC projection); the original oracle is unchanged. The other
cases retain their original classification.
