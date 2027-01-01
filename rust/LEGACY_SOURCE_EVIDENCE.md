# 規則與來源證據（台服）

本文件集中保存官方資料、匿名實測、凍結原版缺陷及無法確認的規則。它不是維護交接紀錄；驗證程序及數值帳本見 [VALIDATION.md](VALIDATION.md)。

## 舊版資料與附魔來源

This is source provenance and migration compatibility, not new calculation behavior or authoritative live-server rules. Based on the fixed legacy issue ledger and original data in the frozen reference revision. No private sample project identifiers are included.

- Official `iteminfo_new.lua`: IDs 490906/490822 explicitly describe own refinement +12 and D–A grade; 491122 explicitly describes own +13 and D–A grade. These three IDs, plus the second-pass exact IDs below, are added to the existing refinement-enabled accessory evidence (existing refinable-item Core limits unchanged). 490622 remains ordinary/nonrefinable; another item's refinement text does not qualify. 491122 and 490622 have left-side descriptors. 24753 is `影子咒術手套` (glove), 24754 `影子咒術神盾` (shield), 24309 `影子咒術士神盾` (distinct shield).
- Occupation source: exact initial job families and slash-separated base labels in the official item descriptions; `四轉及二轉上位擴充職業`, `4轉職業專用`, `除喵族之外的全職業` mapped to the existing supported job catalog, not new invented job IDs. Explicit `要求等級 : 無` means no level restriction. Explicit costume equipment descriptor and parsed slot prevent broad pet-egg name pattern from misclassifying 410029.
- Projectile 18000 is a cannonball with positive item identity and official projectile metadata only; actual legacy dagger pairing lacks positive gameplay eligibility. No global projectile allowance.
- Rune 1260024 defined as `Rt_Ep19_Glacier` in `runesystemid.lua`, display name `冰河武器` in `runeset_desc.lua`, six groups in `runeset_info.lua`, executable effects in `EquipmentProperties.lua`. Original `rune_data.py` merges the client rune descriptions into item records. The Rust name source exposes exact official ID aliases and reports missing/conflicting descriptions without changing independent group evidence.
- Skill CSV exact IDs: 2214 `WL_CHAINLIGHTNING` (not attack subrecord 2215), 2284 `SC_FATALMENACE` (not NPC 732), 382 `SN_SHARPSHOOTING` (not monster 8215). Resolve by actual job context in compatibility.
- `legacy_confirmed_attachments.json`: version 1, user-confirmed legacy provenance. M026–109 contain 84 attachment groups. Existing official host/socket route data does not prove any of these exact rejected combinations. The 73 unique exact numeric tuples are recorded as legacy-only confirmation (50 current executable programs, 23 missing program/inactive); 11 historically ambiguous same-name costume stone pairs now resolve via the unique executable attachment identity; their runtime pending entries are removed. Historical tuples remain readable for V3 provenance, not active exceptions for the current 55 imports. This is not an official enchant table, and must never be added wholesale to the normal Core placement registry. Explicit physical socket state, exact host/item IDs, and current program verification remain required. User confirmation is not evidence that an item with missing executable program has a zero numerical effect.
- M121–168 are preconfigured legacy attachment values; the original source audit found 28 exact positive host/socket routes, with many normal positives recovered after source parser fixes. Preserve only scoped data, not universal gameplay grants; inactive cosmetic effects and missing-host projectile contexts remain distinct.

Frozen original source tests plus exact per-item regression cover these changes; original placement/rune oracle-dependent tests require existing frozen reference exports and remain ignored otherwise.

## Second-pass enhancement evidence

- Official TWRO EP19 event [黯淡冰晶武器精煉挑戰](https://event.gnjoy.com.tw/Ro/ACT_20240508_ep19/refineSnow) explicitly states the A-grade +13 competition condition and lists the exact weapon display names, including 550089. The source item is weapon level 5; the [official grade guide](https://ro.gnjoy.com.tw/notice/guide_view.aspx?id=216542) identifies five-level weapons and two-level armor as eligible categories. The same official event explicitly enumerates 26 dark glacier weapons, not only the wand 550089. Resolve all 26 exact names to unique official frozen item IDs (listed numerically in placement_profiles.json); all are level-5 weapons. Mark the entire evidenced set grade-eligible even if the host description has no own grade bonus. No generic grade eligibility change. In particular 510076, plus the source script 311458 (Magical_Grade_5), proves the attachment's D/C/B/A bonuses apply to the eligible host's actual grade. Retain invalid-grade clamping for unsupported equipment. Eight currently independent unresolved occupation cases remain: 540056 (賢者/祭司/拳聖), 550090 (召喚師(喵族)), 700059 (弓箭手/流氓), 800015/810015/820011/830015/840010 (叛亂者系列). Grade evidence does not grant unknown job eligibility; these are separate source-normalization gaps.
- Exact IDs 490905, 490961, 491015, 490893, 490818, 490958 have both own +12 and A-grade descriptions and executable own-location refine/grade reads. Reuse the existing refinable-item cap; this is positive classification, not a newly asserted game maximum.
- 470129 is armor level 1 and no own grade evidence; 490704 has no own refine/grade effect or own-location refinement call. The user explicitly confirmed 470129 A grade is impossible and 490704 +12 is impossible/stale. The latest owner direction is to retain requested enhancement values as editor preferences. The separately validated effective Core piece uses supported refinement/grade only; these requested values survive saving and future item substitutions. No source eligibility grant or destructive reset.

- Further exact IDs 491123 (墮落熾天使之戒-LT, right accessory) and 490976 (凱渥寶樂格勳章) have frozen own refinement lines and executable own-location refinement/grade conditions. 491123 explicitly describes each +7, +9, +13 and D–A grade; 490976 describes `[A階級] 精煉+12時` and implements `temp_G > 3 and temp > 11`. Add only these IDs to the profile; recognize this explicitly scoped A-grade refinement description. Existing refine caps unchanged.

## Frozen placement-reference census

The unchanged frozen Python extractor (699d06cb) enumerates 13,291 iteminfo rows with raw equipment programs. Comparison against the improved native source parser finds 752 rows with differences: 728 occupation only, 13 minimum-level only, 11 both. No differences in kind, parsed slot, or socket count. The 739 occupation differences are exclusively empty frozen results with exact recognized source occupation fields; 24 level differences are explicit `要求等級 : 無` fields, not arbitrary malformed levels. The test-side reviewed vocabulary is independent of runtime placement profile data. Exact known predecessor names/family tokens, three documented group phrases and explicit no-level fields are resolved from those source strings; any unrecognized occupation token or malformed level still fails closed. Frozen output remains unchanged and all unchanged fields retain strict equality. The resulting checks cover 238,522 positive/negative native placement candidates, including below-minimum rejection. These source facts are not claims of live-server equipment eligibility beyond the source policy.

- M026 (owner-confirmed follow-up): frozen `enchant.py` / `ro_core.py` Stage 13 maps DBName `Strength1` to 4700; the original exact display-name fallback for STR+1。 also resolves 4700. Both 4700 and 4768 have that display name, but only 4700 has an executable program (`AddExtParam(0, 103, 1)`). The frozen tool has no official enchant route for host 19482. The owner originally approved legacy-only restoration of (slot 10, socket 3, host 19482, item 4700); after the 2026-12-30 clarification it is registered as a scoped supplemental placement rule, not claimed to be present in the official client table. A unique exact confirmed tuple can resolve ambiguous legacy candidates; competing confirmations or mismatched host/socket remain pending, and positive official validation takes priority.

- M042 (owner-confirmed follow-up): host 19484, slot 10, socket 3, has legacy display name LUK+1。; IDs 4750 and 4783 share the name. Frozen ItemDBNameTbl maps Luck1 to 4750 and EquipmentProperties contains its executable AddExtParam(0, 108, 1); 4783 has no executable source. The owner originally confirmed the exact legacy restoration to 4750 on 2026-12-29; the 2026-12-30 clarification now permits the corresponding scoped supplemental route, without assuming every Time Circlet socket accepts it. A very old manually entered custom effect is possible, but not established.

## Owner-confirmed legacy observations and visual-only records

- Owner confirmed these eleven fourth-socket costume attachment IDs are appearance only: 29161, 29225, 29226, 300152, 300385, 300566, 310322, 314172, 314212, 314213, 314813. The versioned evidence profile classifies them as non-calculating only in costume slots 41–44, socket 3, if there is no item program, set membership, or attack/skill trigger dependency. Unknown programs and other slots remain unresolved. This does not create a new valid placement or modify the source item. Current legacy migration takes the shared fourth-socket appearance rule and visual item evidence as its preservation source, independent of a historical host-specific M tuple; exact historical records remain solely to validate previously saved V3 provenance. The visual item identity remains independently verified, and the no-program/set/trigger guard still applies.
- Owner confirmed case-018's cannonball 18000 paired with dagger 510139 (job 4260) is a stale preset. The original exact tuple is superseded by a common rule: only a preserved, known typed projectile with positive current WrongJob evidence, valid right-hand equipment, zero enhancements and no independent attachment/note can be treated as inactive. It stays in the project data; unknown or otherwise eligible projectiles are not exempted.
- Cross-job skill observations are not necessarily learned: the owner confirmed teammates may cast these skills. Frozen item 480471 grants PA_GOSPEL (369); 490818 grants CD_MEDIALE_VOTUM (5269) at A grade, with 4372 granting CD_ARGUTUS_VITA (5271) and CD_ARGUTUS_TELUM (5272). Frozen combo 480602/300382 is a source for AG_DEADLY_PROJECTION (5214). When actually granted, the normal grant takes precedence. Otherwise the exact frozen active skill, maximum level and target description establish a legacy external observation, not a player's learned or granted skill. AC_CHARGEARROW (148, max 1, target attack) and GC_DARKCROW (5001, max 5, target debuff) have the same independent official active-skill evidence. The observed action does not by itself apply a damage multiplier: separately selected buffs and target effects are still the calculation inputs. Off-tree zero-level official observations (e.g. 5382) are preserved but do not allocate points or enable skill availability. Ordinary native skill validation is unchanged.

### Source-verified visual-only IDs

Official `data/iteminfo_new.lua` descriptions identify 29144 (縮小效果; explicitly changes only character appearance), 300419 (山茶花煙霧效果), 300714 (黑暗之王星陣效果), and 314214 (神聖光芒腳印) as appearance effects. These IDs are kept separately from user-confirmed visual entries in `source_visual_only_item_ids`. The existing Core guard still requires costume effect socket 4 and absence of current equipment/set/attack/skill-trigger sources; no equip authorization or numerical effect is invented.

## NPC buff sources
- NPC entries now live in the unified `buff_entries.json` custom_entries section; the original frozen entries remain independently validated. The two DAIDAI selection IDs keep their effects/exclusivity, only category changes.
- Official client `stateiconinfo.lua` EFST_CONTENTS_4 through _10 and `EFSTIDs.lua` 1462–1468 name the Lunafoma seven blessings and state their bonuses. The speed status explicitly identifies after-attack delay, not a potion-category rate. Race bonuses use official numerical race IDs (human-type monster = demi-human 7, not player race 10). All seven may be selected; no invented skill IDs or exclusivity.
- Official [2026-06-23 maintenance notice](https://ro.gnjoy.com.tw/Notice/Notice_View?id=218498) and client EFST_CONTENTS_23/24/25 (1481/1482/1483) establish the three diamond buff scopes; 35% physical and 20% magical, excluding MVP. Frozen navigation source maps `cmd_bhole`, `moc_akhet`, `nif_fild03`; `bl_depth1`; `for_dun01`, `for_dun02` to 28, 16, 32 non-MVP monster IDs respectively. Parse the packed low 16 bits, exclude all type 301 IDs; no label matching or guessed mobs. Core applies existing specific-monster pools only when the verified target ID is in the selected rule's allowlist; manual or custom targets do not receive the effect. No new arithmetic.

- M061/M073/M063/M057: ItemInfo confirms 29727 (轟鳴效果), 29160 (藍光圈特效), 313724 (七彩六芒星效果), and 314171 (沒牙腳印效果). Their corresponding effect stones 1001252, 25176, 1001927, and 1002239 (沒牙腳印效果石(披肩)) source explicitly describe costume fourth-slot visual effects. No current equipment program, attack/skill trigger, or set dependency was found for these exact four IDs. They are classified as source-verified visual-only IDs, still requiring legal costume slot/socket and absence of numerical dependencies at runtime. The anonymized case-008 comparison now completes without fabricating an effect or changing frozen Python results; its previous four missing-program diagnostics become visual-only evidence.

### Legacy slot recovery and supplemental enchant routes (2026-12-30)

The source priority is the local `EnchantList.lua`, `ItemDBNameTbl.lua`, ItemInfo and executable equipment programs; the lookup, import and placement catalog share the unique code resolver (only when DBName has no entry may a unique resource identity be used). Missing source routes are supplemented by versioned numeric data, not per-case code. GNJOY [enchant guide 216543](https://ro.gnjoy.com.tw/notice/Guide_View?id=216543) confirms physical 4→1 numbering and named equipment families; [85036](https://ro.gnjoy.com.tw/notice/notice_view.aspx?id=85036) confirms the Time Circlet special second-slot group and gemstone identities; [125158](https://ro.gnjoy.com.tw/notice/notice_view.aspx?id=125158) confirms the costume garment casting stones; [3306](https://ro.gnjoy.com.tw/notice/notice_view.aspx?id=3306) confirms the battle helmet enchant system. Where the official page does not publish an exact socket/result, the supplemental route records the owner-confirmed historical observation (2026-12-30), not a claimed official table or complete family. For the LT cape, the client table fixes the other two enchant slots, so the owner-confirmed INT+3 has a unique remaining non-card socket. The Time Circlet LUK gemstone similarly occupies the remaining third slot after the verified second-slot special and confirmed fourth-slot stat. All are still subject to current executable program and positive host/card-hole validation.

Legacy equipment row relocation is independent of item ID: attempt unique vacant destinations, reciprocal swaps, and unambiguous closed cycles; whole rows follow the item. Collapse an exact duplicate only when the wrong row has no independent attachments/note, matching controls and a unique legal destination. Unknown, competing or ambiguous rows remain unresolved. Ordinary attachment migration enumerates the four physical sockets, keeps non-card assignments and identity unambiguous, and preserves relative card order where equivalent. Logical costume row attachments are not forced into another row or first socket. Old V3 ledger records remain readable; newly imported 55 true legacy projects use no numeric exact M tuple, versus 50 distinct tuples/102 occurrences before recovery. No frozen Python calculation result changed. The runtime pending list for M099–109 is now empty; a source-backed hostless regression checks all 11 pairs without explicit ID suffixes.


### Crimson Arrow controlled TWRO observations (2026-12-30)

- IDs 5235 (initial hit) and 5236 (two-hit explosion) are distinct recorded
  damage events. The original skill CSV contains the ordinary and doubled
  combo formulas with activation ID 5232; the Core selector evaluates the combo
  trigger independently of a main special formula. Enchant 311290 explicitly
  lists +10% at +0 for each of 5235 and 5236 in EquipmentProperties.lua. The current
  frozen equipment source contains 18 programs with these selectors, all
  80 calls forming adjacent identical-value ID pairs. The controlled
  recording establishes that the pair does not stack across a single
  damage segment; it does not independently measure an unequal or
  one-ID-only custom effect.
  [Anonymous numerical observations](fixtures/crimson_arrow_rrf.json)
  confirm those independent effects, and specifically support the known
  legacy differences in 002/035. Both damage stages gain 10%, never 20% or
  21%, and climax doubles only the explosion. No formula or frozen oracle
  was changed. The source-proven initial/imported state does not include
  the rune monument; the player-supplied ice glacier rune (1260024), six
  groups, +10 matches both recorded trait-attack panel values and the
  initial and explosion damage with the recorded target. Do not infer
  unidentified rune selections from observed panel differences.


- Independent Comet recording (2213): the target's EFST 1142 is explicitly
  applied after the initial hit. The first recorded total 646721290 and
  repeated poisoned total 970085500 are both reproduced exactly with the
  same manually supplied rune and confirmed target. The anonymous
  [damage projection](fixtures/twro_skill_damage_projection.json)
  contains only numerical Core inputs, applicable effect terms and
  observed/expected damage; the private replay/gear IDs are not included.

## Supplemental combat rules: evidence and limitations

Historical source review against the frozen original and the reviewed Rust source snapshot; the verified tables and fixed regressions are the durable evidence.
Reference: [ROCalculator skill data](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/data/skills.json),
[physical accuracy](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/js/physical_hit.js),
[normal attack expectation, DoubleAttackInfo and monsterFlee](https://github.com/landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/index.html).
Official client evidence: the base commit's `data/SkillInfoList.lub` (MaxLv and SpAmount) and
`data/SkillDescript.lub` (level multipliers, conditions, weapon requirements).
The reference is corroborating evidence, not an in-game oracle.

### Skill coverage

`rust/data/json/skill_rule_supplements.json` records the review of all 24 requested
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

### Public accuracy, critical and resource contract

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

### Destructive Hurricane (5215): authoritative single hit

The original author confirmed that the original coefficient and single-hit
semantics are correct. The two Landgris comparisons were evidence of that
calculator's own tenfold output, not ten actual in-game hits. They do not
justify overriding the original formula. The current rule preserves one hit and compares the
entire frozen trace without any exception. Preserve the separately evidenced
wind element (official SkillDescript.lub explicitly describes wind, source
CSV says earth); the frozen magic-override fixture overrides its element.
The 8/9 point external per-hit difference is not evidence of a formula defect.

#### Rounding investigation (no formula change)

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

### Concentration (45): separate eligible-stat snapshot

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

## Selected skill Buff level evidence

### Source and semantics

- Official TWRO client descriptions: `data/SkillDescript.lub`, keyed by official Skill Code. Existing output lanes and max-level values are retained. Only described level-dependent magnitudes are changed; missing effects and unknown interactions are not inferred from name or level.
- `data/EFSTIDs.lua`: EFST 118 = CARTBOOST (WS_CARTBOOST, 387), 461 = GN_CARTBOOST (2478), 31 = ENERGYCOAT (MG_ENERGYCOAT, 157).
- TWRO GN_CARTBOOST: ATK 10/20/30/40/50, movement 50/50/75/75/100%. The existing movement delay conversion remains unchanged. WS_CARTBOOST supplies movement only.
- Official set 2000001379, items 400039 + 300066, grants GN_CARTBOOST Lv.3. The author's separate trigger adds ATK +50; do not combine or replace these two effect sources.
- User-provided RRF observations (anonymous skill/status facts only): three captures contain EFST 461 parameter 3; one also contains GN_CARTBOOST Lv.3 and the above equipment pair. A separate capture contains EFST 31 parameter 1. Raw replays are not distributed. Only EFST 461 parameter interpretation is enabled for level extraction; other EFST parameters are not assumed to be levels.
- Legacy JSON used 118 for the genetic checkbox incorrectly. Preserve that checkbox meaning in legacy import, retaining the original Buff ID. RRF status import uses actual EFST identities instead. A saved native V3 Buff ID is unaffected.

### Level policy

Selected Buff programs can declare `LevelPolicy = {skill_id, max_level, preset_level, external_only?}` and use `GetBuffLevel()` in their effect expressions. Resolution: explicit observed/user-specified level, then valid learned/equipment-granted level (unless teammate-only), otherwise existing manual preset. Explicit levels are persisted in `details.selected_buff_levels` (Buff ID → level). They never modify the learned/granted skill map and never activate an unselected Buff. Absent level in an old/manual checkbox retains its previous preset; it is not evidence about an actual caster.

Regressions evaluate every modified program over its complete level domain and verify exact max-level effect events against the frozen catalog. In addition, specific numeric results and status transitions are asserted.

#### Source-backed level-dependent fields adjusted

| Skill IDs | Existing fields scaled by verified table |
|---|---|
| 66, 34, 29, 33 | ATK/MATK; STR/INT/DEX/HIT; AGI/ASPD; HP |
| 5281, 5282, 5272, 5271, 5275, 2053, 5290 | traits, resistance/defense bypass, critical damage |
| 5423, 5419, 2598, 5420, 2599, 5432, 5431 | property damage, P.ATK/S.MATK, ATK/MATK, melee/ranged/magic |
| 5002, 321, 322, 329, 2350, 309, 5007, 2434, 2428 | existing ranged/ASPD/cast delay/HP/CRI/ATK/magic fields; party/course-dependent extra components are unchanged |
| 285, 286, 287, 5366, 2451, 2478, 113 (self and party), 486 | documented non-linear ground property damage, S.MATK, ATK and guided attack, weapon mastery ATK, physical damage bonuses |
| 5012, 543, 5035, 5441, 5440, 5448 | existing cast reduction and psychic skill damage, STR/INT, AGI, traits |

#### Reviewed and left unchanged

- Explicit status/level variants (2315 Lv.3, 2456 Lv.1, 2465–2468 Lv.3, 5232 variants, fixed Lif movement variants and other explicit statuses): a different level often represents a different state, not a proportional amount.
- Single-level skills, fixed magnitudes or only duration/chance differences (155, 112, 2027 variants, 5328, 5351, 5375–5379, 3015–3018, 3025, 5403, 504, 5040, 5055 and fixed status/item/food/appearance effects): do not scale simply because a number is present. Some descriptions do not quantify the damage magnitude across levels; retain the author's behavior rather than assuming proportionality.
- 2041 / 2042: effects depend on underlying Blessing / Increase AGI and caster Job level, not just the selected skill level. 5278: official table only quantifies HP/SP recovery, not trait bonus scaling. 2346: level table is for HP cost and sphere creation, not skill damage bonus magnitude. 380: HIT percent versus current flat lane and CRI scale need independent measurement; no blind conversion. 2381 / 2352 / 2431 / 5364 / 5362: caster lesson, Job level or party composition affect the amount. 2428: source supports ranged damage scaling, not the existing fixed ASPD field. 3022 / 3026: official descriptions do not quantify the relevant MATK or skill-level term; retain the author formula pending verification.
- Existing level-dependent scripts and passive effects already use actual skill levels; the selected-level feature does not automatically rewrite a different skill's dependency or a triggered ability. Further missing effects (e.g. Angelus VIT defense, additional soul bonuses, ground area contextual bonuses) are separate coverage gaps.

### Energy Coat

Official MG_ENERGYCOAT description: incoming physical and magical reduction, at current SP 1–20 / 21–40 / 41–60 / 61–80 / 81–100% = 6 / 12 / 18 / 24 / 30%; per-hit SP cost = 1 / 1.5 / 2 / 2.5 / 3% maximum SP. Zero current SP has no reduction. Apply once to full melee, ranged and magic multipliers; do not double-apply to the back-physical-only stage. Expose `CharacterCalculation::energy_coat_profile()` with integer percentage and tenths-percent cost. This is a snapshot, not simulation of each hit's SP debit/rounding or depletion timing. RRF confirms identity. The desktop import restores the last coherent current/max SP before the sampled outgoing hit using ZC_PAR_CHANGE 7/8 and the original max-SP input. That snapshot selects the documented energy-coat band; it does not establish a controlled incoming damage/SP-debit sequence. The scenario percentage remains editable.

Do not change frozen Python, frozen reference data or normal calculation rules to conceal these source-backed differences.

### RRF passive observation cross-check

- Three original TWRO captures have EFST 1408 parameter 5 and 1409 parameter 10, matching learned HN_SELFSTUDY_TATICS (5449) Lv.5 and HN_SELFSTUDY_SOCERY (5450) Lv.10. An independent TWRO capture with self-study magic Lv.8 has parameter 8 for 1409 and parameter 5 for 1408. The user accepts 1408 provisionally as tactics. Both are recognized only if the raw active parameter matches the learned skill, and never applied a second time as selected Buff effects.
- Other recordings lacking these EFST states do not prove the skills are absent. The regional supplemental IO catalog stores this evidence; no private RRF is distributed.

## 移動速度（TWRO 實測推導）

- 左下角新欄顯示相對普通行走速度（實測推導值以約等於符號標示），滑鼠提示顯示 SP_SPEED 延遲（以 ms/格呈現，單位來自玩家錄影時間驗證的推定；不是官方公開公式）。普通走路以 150 為基準。台服 RRF 玩家實測：[移動速度簡單討論，2026-09-06](https://www.ptt.cc/bbs/RO/M.1788655059.A.918.html)。例如加速術為 112、一般坐騎與加速術 75、基因手推車加速 Lv.1 75／Lv.3 60、果凍 60。Core 依觀測推導一般移動增益取最大值、與坐騎累加、緩速扣回，基礎延遲整數化並以 60 為下限；相對實際跑速為 150／延遲，而不是把技能的移速描述視為真實速度百分比。果凍的官方文字雖為 200%（[官方公告 218484](https://ro.gnjoy.com.tw/notice/notice_view.aspx?id=218484)），RRF 實測為 60（相對基準 250%）。低等手推車使用特殊倍率在果凍搭配存在實測誤差，因此該狀態未完整。魔導機甲部分以實測固定值呈現。
- 泥沼地依台服技能說明及使用者確認解除暫時加速術（Skill ID 29）之 AGI／攻速／移速效果；不取消裝備永久加速，亦不改寫讀入的原始專案。未確認的異常狀態效果不猜測。
- `rust/data/json/movement_rules.json` 為版本化、由外部 manifest 校驗載入的穩定 ID 規則資料（不是官方 GRF 檔案）；對明確寫出永久移動加速的道具（含精煉、套裝、寵物條件），依使用者對該效果的確認套用與加速術相同的移速區，**不給 AGI 或 ASPD**。其他只有「移動速度增加」文字的道具保留未確認；裝備觸發僅使用明確選擇的已知變身規則，不把有裝備等同持續觸發。
- 風精靈、隱匿／潛遁、偽裝、偽裝強化及偽裝戰術的官方技能敘述及等級可指出移動限制或描述值，但尚缺直接的台服 SP_SPEED 實測及疊加驗證；不可移動明確為 0%，可移動姿態則顯示來源描述、正式值暫缺。其他未覆蓋特殊狀態及地圖因素也不自行補值。
- `combat.movement` 可選的嚴格型別狀態，舊檔缺少時按一般狀態；坐騎、手推車、果凍、風精靈等手動狀態整合至增益技能／料理清單，已有正式 Buff 直接共用（手推車加速自動帶入使用手推車）。左下角只保留跑速與隱匿／偽裝等姿態；穿戴即生效的裝備無需手動勾選，學會技能不代表效果已發動；複方料理的額外移速須自行啟用，不能由所選成員反推。Core 透過既有有效裝備、核驗的技能及 Buff 重新計算，UI 只負責選項及呈現；移速的不完整不干擾原傷害及減傷。

## 生存摘要與共通技能

生存頁預設顯示簡短承傷摘要與角色生存資訊，原減傷詳情及比對預設展開且可收合；生存摘要由 Core `calculation::survival` 提供，在既有角色素質、HP/SP 與效果聚合結果上計算，與傷害及減傷公式隔離。自然恢復與迴避的基準參考 [Landgris/ROCalculator 台服模型](https://github.com/Landgris/ROCalculator/blob/358c75f518c72950acf72f14dc09a6e8651de4e8/index.html#L11994-L12048)；快速恢復、禪心依官方 `SkillDescript.lub` 每等級 0.2% 與每 10 秒計算，不套用固定滿等比例；知識藥水依官方描述僅加成 HP 藥水。聖母之頌歌由共用 Buff Catalog 記錄有效技能狀態，SP 自然恢復量採加成後兩倍模型。此摘要是無負重、站立、不含恢復阻斷及特定藥品的參考值，不能視為伺服器實測所有狀態。缺少有效 HP/SP 時不顯示假恢復量。

技能表另有唯讀 `common_nodes` 顯示投影，依官方初學者技能定義顯示基本技能、緊急治療、裝死，與職業點數、實際習得及合法性圖分離；不因顯示而自動授予技能或扣點。
