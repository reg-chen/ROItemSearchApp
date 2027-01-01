# Selected skill Buff level evidence

## Source and semantics

- Official TWRO client descriptions: `data/SkillDescript.lub`, keyed by official Skill Code. Existing output lanes and max-level values are retained. Only described level-dependent magnitudes are changed; missing effects and unknown interactions are not inferred from name or level.
- `data/EFSTIDs.lua`: EFST 118 = CARTBOOST (WS_CARTBOOST, 387), 461 = GN_CARTBOOST (2478), 31 = ENERGYCOAT (MG_ENERGYCOAT, 157).
- TWRO GN_CARTBOOST: ATK 10/20/30/40/50, movement 50/50/75/75/100%. The existing movement delay conversion remains unchanged. WS_CARTBOOST supplies movement only.
- Official set 2000001379, items 400039 + 300066, grants GN_CARTBOOST Lv.3. The author's separate trigger adds ATK +50; do not combine or replace these two effect sources.
- User-provided RRF observations (anonymous skill/status facts only): three captures contain EFST 461 parameter 3; one also contains GN_CARTBOOST Lv.3 and the above equipment pair. A separate capture contains EFST 31 parameter 1. Raw replays are not distributed. Only EFST 461 parameter interpretation is enabled for level extraction; other EFST parameters are not assumed to be levels.
- Legacy JSON used 118 for the genetic checkbox incorrectly. Preserve that checkbox meaning in legacy import, retaining the original Buff ID. RRF status import uses actual EFST identities instead. A saved native V3 Buff ID is unaffected.

## Level policy

Selected Buff programs can declare `LevelPolicy = {skill_id, max_level, preset_level, external_only?}` and use `GetBuffLevel()` in their effect expressions. Resolution: explicit observed/user-specified level, then valid learned/equipment-granted level (unless teammate-only), otherwise existing manual preset. Explicit levels are persisted in `details.selected_buff_levels` (Buff ID → level). They never modify the learned/granted skill map and never activate an unselected Buff. Absent level in an old/manual checkbox retains its previous preset; it is not evidence about an actual caster.

Regressions evaluate every modified program over its complete level domain and verify exact max-level effect events against the frozen catalog. In addition, specific numeric results and status transitions are asserted.

### Source-backed level-dependent fields adjusted

| Skill IDs | Existing fields scaled by verified table |
|---|---|
| 66, 34, 29, 33 | ATK/MATK; STR/INT/DEX/HIT; AGI/ASPD; HP |
| 5281, 5282, 5272, 5271, 5275, 2053, 5290 | traits, resistance/defense bypass, critical damage |
| 5423, 5419, 2598, 5420, 2599, 5432, 5431 | property damage, P.ATK/S.MATK, ATK/MATK, melee/ranged/magic |
| 5002, 321, 322, 329, 2350, 309, 5007, 2434, 2428 | existing ranged/ASPD/cast delay/HP/CRI/ATK/magic fields; party/course-dependent extra components are unchanged |
| 285, 286, 287, 5366, 2451, 2478, 113 (self and party), 486 | documented non-linear ground property damage, S.MATK, ATK and guided attack, weapon mastery ATK, physical damage bonuses |
| 5012, 543, 5035, 5441, 5440, 5448 | existing cast reduction and psychic skill damage, STR/INT, AGI, traits |

### Reviewed and left unchanged

- Explicit status/level variants (2315 Lv.3, 2456 Lv.1, 2465–2468 Lv.3, 5232 variants, fixed Lif movement variants and other explicit statuses): a different level often represents a different state, not a proportional amount.
- Single-level skills, fixed magnitudes or only duration/chance differences (155, 112, 2027 variants, 5328, 5351, 5375–5379, 3015–3018, 3025, 5403, 504, 5040, 5055 and fixed status/item/food/appearance effects): do not scale simply because a number is present. Some descriptions do not quantify the damage magnitude across levels; retain the author's behavior rather than assuming proportionality.
- 2041 / 2042: effects depend on underlying Blessing / Increase AGI and caster Job level, not just the selected skill level. 5278: official table only quantifies HP/SP recovery, not trait bonus scaling. 2346: level table is for HP cost and sphere creation, not skill damage bonus magnitude. 380: HIT percent versus current flat lane and CRI scale need independent measurement; no blind conversion. 2381 / 2352 / 2431 / 5364 / 5362: caster lesson, Job level or party composition affect the amount. 2428: source supports ranged damage scaling, not the existing fixed ASPD field. 3022 / 3026: official descriptions do not quantify the relevant MATK or skill-level term; retain the author formula pending verification.
- Existing level-dependent scripts and passive effects already use actual skill levels; the selected-level feature does not automatically rewrite a different skill's dependency or a triggered ability. Further missing effects (e.g. Angelus VIT defense, additional soul bonuses, ground area contextual bonuses) are separate coverage gaps.

## Energy Coat

Official MG_ENERGYCOAT description: incoming physical and magical reduction, at current SP 1–20 / 21–40 / 41–60 / 61–80 / 81–100% = 6 / 12 / 18 / 24 / 30%; per-hit SP cost = 1 / 1.5 / 2 / 2.5 / 3% maximum SP. Zero current SP has no reduction. Apply once to full melee, ranged and magic multipliers; do not double-apply to the back-physical-only stage. Expose `CharacterCalculation::energy_coat_profile()` with integer percentage and tenths-percent cost. This is a snapshot, not simulation of each hit's SP debit/rounding or depletion timing. RRF confirms identity. Dot integration restores the last coherent current/max SP before the sampled outgoing hit using ZC_PAR_CHANGE 7/8 and the original max-SP input. That snapshot selects the documented energy-coat band; it does not establish a controlled incoming damage/SP-debit sequence. The scenario percentage remains editable.

Do not change frozen Python, frozen reference data or normal calculation rules to conceal these source-backed differences.

## RRF passive observation cross-check

- Three original TWRO captures have EFST 1408 parameter 5 and 1409 parameter 10, matching learned HN_SELFSTUDY_TATICS (5449) Lv.5 and HN_SELFSTUDY_SOCERY (5450) Lv.10. An independent TWRO capture with self-study magic Lv.8 has parameter 8 for 1409 and parameter 5 for 1408. The user accepts 1408 provisionally as tactics. Both are recognized only if the raw active parameter matches the learned skill, and never applied a second time as selected Buff effects.
- Other recordings lacking these EFST states do not prove the skills are absent. The regional supplemental IO catalog stores this evidence; no private RRF is distributed.
