//! Landgris' native save contract, pinned to the verified source snapshot.
//! This exports scenario inputs, not precomputed aggregate effects. The
//! receiving calculator evaluates game items with its own rule version.
use super::{encode_roc, map_template, Object, RocCodes, RocProjection};
use crate::{
    aggregation::{aggregate_reports, AggregateUnit, EffectKey},
    core::calculation::diagnostics::{Impact, Issue, Severity},
    core::calculation::stats::Stat,
    core::io::adapters::project_calculation::{ProjectCalculation, ProjectTargetSource},
    effects::{DamageKind, DefenseKind, Direction, EffectOrigin, Metric, SelectorKind},
    execute::ResolvedTarget,
    io::project_json::{NativeProject, StoredId},
    io::runtime_catalog::RuntimeCatalog,
    loadout::InvocationPosition,
    special::LegacyAttachmentState,
    Id,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
struct Contract {
    support: BTreeMap<String, (u16, bool, u8, bool)>,
    skills: BTreeMap<String, u16>,
    manual_skill_triggers: BTreeSet<String>,
    manual_passive_skills: BTreeSet<u32>,
    foods: BTreeMap<String, u64>,
    lineage: BTreeMap<String, Vec<String>>,
    tree: BTreeMap<String, String>,
}

// Application buff IDs are stable, labels are never used as calculation keys.
const ANGELUS: &str = "custom:38d88c3bcdae5054b14eb3c590710d5b";
const CONCENTRATION: &str = "custom:3d126485aefb507e9253259c5b4d93aa";
const CRISIS: &str = "custom:1b2727bd4acd56f1aa98b157dbfa66b9";
const DEATHLESS: &str = "custom:44bd6bcd20d05c3e82408bc5c4d91a05";

// The receiver's loader uses array index, not the label or the item ID.
const PARTS: [(&str, Option<u16>); 46] = [
    ("weaponr", Some(4)),
    ("weaponl", Some(3)),
    ("helm", Some(10)),
    ("helm1", Some(11)),
    ("helm2", Some(12)),
    ("armor", Some(2)),
    ("robe", Some(5)),
    ("shoes", Some(6)),
    ("acc1", Some(7)),
    ("acc2", Some(8)),
    ("shadow", Some(30)),
    ("costume", Some(41)),
    ("cardset", None),
    ("other", None),
    ("weaponrcard", None),
    ("weaponlcard", None),
    ("helmcard", None),
    ("helm1card", None),
    ("helm2card", None),
    ("armorcard", None),
    ("robecard", None),
    ("shoescard", None),
    ("acc1card", None),
    ("acc2card", None),
    ("shadowenchant", None),
    ("costumeenchant", None),
    ("cardset2", None),
    ("other2", None),
    ("pet", Some(101)),
    ("runetablet", Some(100)),
    ("weaponrcard", None),
    ("weaponrcard", None),
    ("weaponrcard", None),
    ("costumemid", Some(42)),
    ("costumelow", Some(43)),
    ("costumegarment", Some(44)),
    ("shadowglove", Some(31)),
    ("shadowshoes", Some(33)),
    ("shadowshield", Some(32)),
    ("shadowearring", Some(34)),
    ("shadowpendant", Some(35)),
    ("shadowgloveenchant", None),
    ("shadowshoesenchant", None),
    ("shadowshieldenchant", None),
    ("shadowearringenchant", None),
    ("shadowpendantenchant", None),
];

fn part(slot: u16) -> Option<usize> {
    PARTS.iter().position(|(_, s)| *s == Some(slot))
}

fn element(id: u32) -> Result<u32, String> {
    // RO official (water, earth, fire, wind) vs calculator (fire, water, wind, earth).
    [0, 2, 4, 1, 3, 5, 6, 7, 8, 9]
        .get(id as usize)
        .copied()
        .ok_or_else(|| format!("ROC cannot represent element {id}"))
}

fn item_id(id: &crate::ItemId) -> Option<u64> {
    match id.0 {
        Id::Official(id) => Some(id.get()),
        Id::Custom(_) => None,
    }
}
fn stored_id(id: &StoredId) -> Option<u64> {
    match id {
        StoredId::Official(id) => Some(*id),
        StoredId::Custom(_) => None,
    }
}
fn game_item(id: u64, refine: u8, grade: u8, slots: [u64; 4]) -> Value {
    json!({"id":id, "refine":refine, "grade":grade, "slots":slots, "runeOpen":0})
}
fn warn(issues: &mut Vec<Issue>, field: &str, msg: impl Into<String>) {
    issues.push(
        Issue::new(
            "roc_native_unrepresented",
            Severity::Warning,
            Impact::Unavailable,
            field,
        )
        .message(msg),
    );
}

// These are explicit receiver effect keys, not a parallel damage engine.
// Only manual sources not already represented by a game item/support skill
// may use this mapping. Unknown semantics remain a warning.
fn manual_effect(key: &EffectKey, codes: &RocCodes, value: f64) -> Option<Value> {
    use AggregateUnit::{Flat, Milliseconds, Percent};
    use DamageKind as D;
    use Metric as M;
    use ResolvedTarget::{Global, Selected};
    use SelectorKind as S;
    let target = match key.target {
        Global => None,
        Selected(S::Race, 9999) | Selected(S::Element, 10) => None,
        Selected(S::Race, id) if id <= 11 => Some(format!("race:{id}")),
        Selected(S::Size, id) if id <= 2 => Some(format!("size:{id}")),
        Selected(S::Class, id) if id <= 1 => Some(format!("level:{id}")),
        Selected(S::Element, id) => Some(format!("element:{}", element(id).ok()?)),
        Selected(S::Skill, id) => Some(codes.skills.get(&id)?.clone()),
        _ => return None,
    };
    let mut amount = value;
    let id = match (&key.metric, key.direction, &key.unit) {
        (M::Parameter(id), Direction::Neutral, Flat) => match id {
            103 => "STR",
            104 => "AGI",
            105 => "VIT",
            106 => "INT",
            107 => "DEX",
            108 => "LUK",
            234 => "POW",
            235 => "STA",
            236 => "WIS",
            237 => "SPL",
            238 => "CON",
            239 => "CRT",
            41 => "Atk",
            200 => "Matk",
            45 => "DEF",
            47 => "MDEF",
            49 => "HIT",
            50 => "FLEE",
            51 => "PerfectFlee",
            52 => "Cri",
            54 => "ASPD",
            109 => "HP",
            110 => "SP",
            242 => "PATK",
            243 => "SMATK",
            253 => "CRIDR",
            _ => return None,
        },
        (M::Parameter(id), Direction::Neutral, Percent) => match id {
            111 => "HPPercent",
            112 => "SPPercent",
            113 => "HPRegenPercent",
            114 => "SPRegenPercent",
            140 => "MatkPercent",
            207 => "AtkPercent",
            167 => {
                amount = -amount;
                "AspdPercent"
            }
            _ => return None,
        },
        (M::Damage(D::Physical), Direction::Outgoing, Percent) => match key.target {
            Selected(S::Race, _) => "RaceAtkPercent",
            Selected(S::Size, _) => "SizeAtkPercent",
            Selected(S::Class, _) => "LevelAtkPercent",
            Selected(S::Element, _) => "ElementalAtkPercent",
            _ => return None,
        },
        (M::Damage(D::Magical), Direction::Outgoing, Percent) => match key.target {
            Selected(S::Race, _) => "RaceMatkPercent",
            Selected(S::Size, _) => "SizeMatkPercent",
            Selected(S::Class, _) => "LevelMatkPercent",
            Selected(S::Element, _) => "ElementalMatkPercent",
            _ => return None,
        },
        (M::Damage(D::MagicAttackElement), Direction::Outgoing, Percent) => "ElementalMagicPercent",
        (M::Damage(D::Melee), Direction::Outgoing, Percent) => "MeleeDamagePercent",
        (M::Damage(D::Ranged), Direction::Outgoing, Percent) => "RangedDamagePercent",
        (M::Damage(D::Hit), Direction::Outgoing, Percent) => "HitAtkDamagePercent",
        (M::Damage(D::Critical), Direction::Outgoing, Percent) => "CriDamagePercent",
        (M::Damage(D::Bow), Direction::Outgoing, Percent) => "BowDamagePercent",
        (M::Damage(D::SpecificMonsterPhysical), Direction::Outgoing, Percent) => {
            "MonsterAtkPercent"
        }
        (M::Damage(D::SpecificMonsterMagical), Direction::Outgoing, Percent) => {
            "MonsterMatkPercent"
        }
        (M::Damage(D::SkillEquipment), Direction::Outgoing, Percent) => "SkillDamagePercent",
        (M::Ignore(kind), Direction::Outgoing, Percent) => match kind {
            DefenseKind::PhysicalDefense => "BypassDEFPercent",
            DefenseKind::MagicDefense => "BypassMDEFPercent",
            DefenseKind::PhysicalResistance => "BypassRESPercent",
            DefenseKind::MagicResistance => "BypassMRESPercent",
        },
        (M::AfterSkillDelay, Direction::Neutral, Percent) => {
            amount = -amount;
            "GCDPercent"
        }
        (M::VariableCast, Direction::Neutral, Percent) => {
            amount = -amount;
            if target.is_some() {
                "SPSkillVariableCastPercent"
            } else {
                "VariableCastPercent"
            }
        }
        (M::VariableCast, Direction::Neutral, Milliseconds) => {
            amount = -amount / 1000.0;
            "VariableCastSecond"
        }
        (M::FixedCast, Direction::Neutral, Percent) => {
            amount = -amount;
            "FixedCastPercent"
        }
        (M::FixedCast, Direction::Neutral, Milliseconds) => {
            amount = -amount / 1000.0;
            "FixedCast"
        }
        (M::SkillCooldown, Direction::Neutral, Milliseconds) => {
            amount = -amount / 1000.0;
            "CDTime"
        }
        (M::SpConsumption, Direction::Neutral, Percent) => "SPConsume",
        (M::SpConsumption, Direction::Neutral, Flat) => "SkillSPCost",
        _ => return None,
    };
    if !amount.is_finite() {
        return None;
    }
    Some(json!({"EffectNumber":amount,"EffectType":{"id":id},"Enable":true,"targetId":target}))
}

// Official costume head sockets correspond to upper/middle/lower (0/1/2);
// socket 3 is the visual/effect socket. The receiver ignores occupied rows,
// so one physical costume must carry the sockets of all its occupied parts.
type MovedAttachments = BTreeSet<(u16, usize, u64)>;

fn shared_costume_parts(
    runtime: &RuntimeCatalog,
    calculated: &ProjectCalculation,
) -> BTreeMap<usize, usize> {
    let player = crate::legality::Player {
        job_id: calculated.job_id,
        base_level: calculated.base_level,
    };
    let mut shared = BTreeMap::new();
    // Use positive official occupancy, not only duplicated rows migrated
    // from old saves. New projects may already store the physical item once.
    for gear in &calculated.effective_equipment {
        if !(41..=43).contains(&gear.slot) {
            continue;
        }
        for occupied in 41..=43 {
            if runtime
                .placements
                .catalog
                .shared_costume_occupancy(player, gear.slot, occupied, &gear.item)
            {
                shared.insert(part(occupied).unwrap(), part(gear.slot).unwrap());
            }
        }
    }
    shared
}

fn merge_costume_head_sockets(
    rows: &mut [Value],
    shared: &BTreeMap<usize, usize>,
    issues: &mut Vec<Issue>,
) -> MovedAttachments {
    let mut moved = BTreeSet::new();
    // Normalize each physical row before merging anything into it, even
    // when it was selected in a lower rather than the top occupied part.
    let mut head_slots = [41, 42, 43];
    head_slots.sort_by_key(|&slot| shared.contains_key(&part(slot).unwrap()));
    for slot in head_slots {
        let pi = part(slot).unwrap();
        let anchor = shared.get(&pi).copied().unwrap_or(pi);
        let Some(original) = rows[pi]["gameItem"]["slots"].as_array().cloned() else {
            continue;
        };
        if anchor != pi && rows[anchor]["gameItem"]["id"].as_u64().unwrap_or(0) == 0 {
            warn(
                issues,
                "equipment",
                format!("ROC missing costume anchor for slot {slot}"),
            );
            continue;
        }
        // Old saves sometimes put a single stone into socket 0 regardless
        // of its part. Normalize it without guessing based on item names.
        let stones = original[..3]
            .iter()
            .filter(|v| v.as_u64().unwrap_or(0) != 0)
            .count();
        if stones > 1 {
            warn(issues, "equipment", format!("ROC costume slot {slot} has multiple stones; retaining noncanonical sockets where possible."));
        }
        for (i, value) in original.iter().enumerate() {
            let Some(id) = value.as_u64().filter(|&id| id != 0) else {
                continue;
            };
            let dest = if i < 3 && stones == 1 {
                usize::from(slot - 41)
            } else {
                i
            };
            if anchor == pi && dest == i {
                continue;
            }
            let existing = rows[anchor]["gameItem"]["slots"][dest]
                .as_u64()
                .unwrap_or(0);
            if existing == 0 {
                rows[anchor]["gameItem"]["slots"][dest] = json!(id);
            } else if !(i == 3 && existing == id) {
                // Different effect stones cannot share the single fourth
                // socket. Keep the anchor's effect, leave the ignored row
                // for explicit warning/numeric fallback instead of replacing it.
                warn(
                    issues,
                    "equipment",
                    format!(
                        "ROC costume slot {slot} socket {} conflicts with its anchor socket {}.",
                        i + 1,
                        dest + 1
                    ),
                );
                continue;
            }
            rows[pi]["gameItem"]["slots"][i] = json!(0);
            if anchor != pi {
                moved.insert((slot, i, id));
            }
        }
    }
    moved
}

// Preserve the already executed contribution only when the receiver cannot
// consume an attachment natively, or for an additional confirmed equipment
// skill trigger. No separate interpreter or character-wide correction.
fn append_occurrence(
    rows: &mut [Value],
    index: usize,
    report: &crate::execute::Report,
    codes: &RocCodes,
    issues: &mut Vec<Issue>,
    source: &str,
) -> Result<(), String> {
    let effects = aggregate_reports(std::iter::once(report))?;
    for bucket in &effects.totals {
        for contribution in &bucket.contributions {
            if let Some(mapped) = manual_effect(&bucket.key, codes, contribution.value.as_f64()) {
                rows[index]["effectlist"]
                    .as_array_mut()
                    .unwrap()
                    .push(mapped);
            } else {
                warn(
                    issues,
                    "manual_effect",
                    format!("ROC cannot translate {source}: {:?}", bucket.key.metric),
                );
            }
        }
    }
    if !effects.other.is_empty() {
        warn(
            issues,
            "manual_effect",
            format!("ROC cannot translate all nonnumeric effects from {source}."),
        );
    }
    Ok(())
}

fn append_receiver_missing_occurrences(
    out: &mut Object,
    reference: &Contract,
    codes: &RocCodes,
    costume: (&BTreeMap<usize, usize>, &MovedAttachments),
    runtime: &RuntimeCatalog,
    calculated: &ProjectCalculation,
    issues: &mut Vec<Issue>,
) -> Result<(), String> {
    let (shared, moved) = costume;
    let rows = out["Equip"]
        .as_array_mut()
        .ok_or("ROC missing equipment rows")?;
    let mut suppressed = BTreeSet::new();
    let mut received = BTreeSet::new();
    for (i, row) in rows.iter().enumerate() {
        let ids = std::iter::once(&row["gameItem"]["id"])
            .chain(row["gameItem"]["slots"].as_array().into_iter().flatten())
            .filter_map(Value::as_u64)
            .filter(|id| *id != 0);
        if shared.contains_key(&i) {
            suppressed.extend(ids);
        } else {
            received.extend(ids);
        }
    }
    let effects = &calculated.calculation.character.effects;
    for (inv, report) in effects
        .character
        .loadout
        .effects
        .invocations
        .iter()
        .zip(&effects.character.loadout.effects.reports)
    {
        if inv.combo {
            // A set whose required member exists only on an ignored sub-slot
            // is active in Core but cannot activate at the receiver. Preserve
            // its own evaluated contribution in the receiver's set row.
            if runtime
                .programs
                .set_members(inv.item)
                .is_some_and(|members| {
                    members
                        .iter()
                        .any(|id| suppressed.contains(id) && !received.contains(id))
                })
            {
                append_occurrence(
                    rows,
                    12,
                    report,
                    codes,
                    issues,
                    &format!("set {} with occupied attachment", inv.item),
                )?;
                rows[12]["equipname"] = json!("多部位服飾套裝（數值轉譯）");
            }
            continue;
        }
        if let Some(&anchor) = part(inv.slot).and_then(|pi| shared.get(&pi)) {
            if let InvocationPosition::Card(socket) | InvocationPosition::Enchant(socket) =
                inv.position
            {
                if moved.contains(&(inv.slot, socket, inv.item)) {
                    continue;
                }
            }
            append_occurrence(
                rows,
                anchor,
                report,
                codes,
                issues,
                &format!("occupied slot {} attachment {}", inv.slot, inv.item),
            )?;
        }
    }
    for (activation, report) in effects
        .auxiliary
        .active_skill_triggers
        .iter()
        .zip(&effects.auxiliary.skill_reports)
    {
        let rule = String::from(activation.rule);
        if !reference.manual_skill_triggers.contains(&rule) {
            continue;
        }
        let origins: BTreeSet<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let item = &row["gameItem"];
                let matched = item["id"].as_u64() == Some(activation.item)
                    || item["slots"].as_array().is_some_and(|slots| {
                        slots.iter().any(|s| s.as_u64() == Some(activation.item))
                    });
                matched.then_some(shared.get(&i).copied().unwrap_or(i))
            })
            .collect();
        if origins.len() == 1 {
            append_occurrence(
                rows,
                *origins.iter().next().unwrap(),
                report,
                codes,
                issues,
                &format!("trigger {rule}"),
            )?;
        } else {
            warn(
                issues,
                "manual_effect",
                format!("ROC cannot resolve a unique equipment slot for trigger {rule}."),
            );
        }
    }
    Ok(())
}

fn append_manual_sources(
    out: &mut Object,
    codes: &RocCodes,
    calculated: &ProjectCalculation,
    unmatched: &BTreeSet<u128>,
    manual_passives: &BTreeSet<u32>,
    shared: &BTreeMap<usize, usize>,
    issues: &mut Vec<Issue>,
) {
    let Some(rows) = out.get_mut("Equip").and_then(Value::as_array_mut) else {
        return;
    };
    let mut unmapped = BTreeSet::new();
    let mut deathless = BTreeMap::<u32, f64>::new();
    for bucket in &calculated.calculation.character.effects.effects.totals {
        for contribution in &bucket.contributions {
            let origin = contribution.event.source.origin;
            let index = match origin {
                EffectOrigin::Buff(id) if unmatched.contains(&id) => 13,
                EffectOrigin::SlotNote(slot) => part(slot)
                    .map(|pi| shared.get(&pi).copied().unwrap_or(pi))
                    .unwrap_or(27),
                EffectOrigin::PassiveSkill(id) if manual_passives.contains(&id) => 13,
                _ => continue,
            };
            if let EffectOrigin::Buff(id) = origin {
                if crate::core::entities::build::format_custom_id(id) == DEATHLESS {
                    if let (
                        Metric::Parameter(stat @ 103..=108),
                        Direction::Neutral,
                        AggregateUnit::Flat,
                        ResolvedTarget::Global,
                    ) = (
                        &bucket.key.metric,
                        bucket.key.direction,
                        &bucket.key.unit,
                        &bucket.key.target,
                    ) {
                        *deathless.entry(*stat).or_default() += contribution.value.as_f64();
                        continue;
                    }
                }
            }
            if let Some(mapped) = manual_effect(&bucket.key, codes, contribution.value.as_f64()) {
                if let Some(list) = rows[index]["effectlist"].as_array_mut() {
                    list.push(mapped);
                }
                if index == 13 {
                    rows[index]["equipname"] = json!("自訂增益（數值轉譯）");
                }
            } else {
                unmapped.insert(format!("{:?}: {:?}", origin, bucket.key.metric));
            }
        }
    }
    if !deathless.is_empty() {
        let first = deathless.get(&103).copied().unwrap_or_default();
        if deathless.len() == 6 && deathless.values().all(|v| *v == first) {
            rows[13]["effectlist"].as_array_mut().unwrap().push(
                json!({"EffectNumber":first,"EffectType":{"id":"AllStatus"},"Enable":true,"targetId":null})
            );
        } else {
            // Unexpected future changes retain individual verified contributions.
            for (id, amount) in deathless {
                let effect_id = ["STR", "AGI", "VIT", "INT", "DEX", "LUK"][(id - 103) as usize];
                rows[13]["effectlist"].as_array_mut().unwrap().push(
                    json!({"EffectNumber":amount,"EffectType":{"id":effect_id},"Enable":true,"targetId":null})
                );
            }
        }
        rows[13]["equipname"] = json!("自訂增益（數值轉譯）");
    }

    for key in unmapped {
        warn(
            issues,
            "manual_effect",
            format!("ROC cannot translate {key}."),
        );
    }
}

pub struct NativeRoc {
    pub encoded: String,
    pub issues: Vec<Issue>,
}

pub fn export_native(
    template: &Object,
    input: &RocProjection,
    codes: &RocCodes,
    runtime: &RuntimeCatalog,
    native: &NativeProject,
    calculated: &ProjectCalculation,
    skill_index: usize,
) -> Result<NativeRoc, String> {
    let reference: Contract = serde_json::from_str(include_str!("landgris_contract.json"))
        .map_err(|e| format!("ROC reference contract: {e}"))?;
    // Retain the old manual weapon metadata and status schema, but never
    // serialize aggregated equipment effects alongside native item IDs.
    let mut shell = input.clone();
    shell.effects = Default::default();
    shell.weapon_mastery_atk = None;
    let mut out = map_template(template, &shell, codes)?;
    let mut issues = Vec::new();
    let skill = calculated
        .calculation
        .skills
        .get(skill_index)
        .ok_or("ROC missing skill")?;
    let job = codes
        .jobs
        .get(&calculated.job_id)
        .ok_or("ROC missing job code")?;
    let skill_code = codes
        .skills
        .get(&input.selected_skill_id.ok_or("ROC missing skill ID")?)
        .ok_or("ROC missing skill code")?;
    if !reference.skills.contains_key(skill_code) {
        warn(
            &mut issues,
            "selected_skills",
            format!("Landgris has no built-in formula for {skill_code} in the reference catalog."),
        );
    }
    out.insert(
        "Skill".into(),
        json!({"id":skill_code, "level":skill.level}),
    );
    out.insert("SkillEdit".into(), json!({"level":skill.level}));
    let selected_element = element(skill.inputs.attack_element)?;
    out["SkillOption"]["AttackElementalIdx"] = json!(selected_element);
    // The receiver calculates its own elemental multiplier from this field.
    out["SkillOption"]["WeaponMasteryATKInput"] = json!(0);
    if let Some(v) = native
        .combat
        .get("skill_weights")
        .and_then(|w| w.get("cart"))
    {
        out["SkillOption"]["CarWeight"] = v.clone();
    }
    let chara = &calculated.calculation.character;
    out["Status"]["UseJobMaxPoint"] = json!(chara
        .effects
        .character
        .final_stats
        .job
        .0
        .iter()
        .any(|&n| n != 0));
    for (name, pool) in [("HP", chara.status.hp), ("SP", chara.status.sp)] {
        if [pool.current, pool.maximum, pool.adjusted_manual]
            .iter()
            .any(|x| x.unsigned_abs() > 9_007_199_254_740_991u128)
        {
            return Err(format!("ROC cannot safely represent {name}"));
        }
        out["Status"][name] = json!(pool.current);
        out["Status"][format!("M{name}")] = json!(pool.maximum);
        // Clear any preceding imported correction. Preserve a manual base if
        // the source had one; its normalized value is already pre-stat.
        let base = if pool.adjusted_manual > 0 {
            pool.adjusted_manual
        } else {
            0
        };
        out.insert(format!("{name}Fix"), json!([base, 0, 1]));
    }
    let target = skill.inputs.target;
    let target_id = match calculated.target_source {
        ProjectTargetSource::SavedOfficial(id) | ProjectTargetSource::ResolvedOfficial(id) => id,
        _ => 0,
    };
    let monster = runtime.monster_snapshot(target_id).ok();
    let name = monster.map(|m| m.name.as_str()).unwrap_or("自訂");
    out.insert("EnemyName".into(), json!(name));
    let enemy = out
        .get_mut("Enemy")
        .and_then(Value::as_object_mut)
        .ok_or("ROC missing enemy")?;
    for (key, value) in [
        ("id", json!(target_id)),
        ("name", json!(name)),
        ("level", json!(monster.map(|m| m.level).unwrap_or(1))),
        ("race", json!(target.race)),
        ("leveltype", json!(target.class)),
        ("size", json!(target.size)),
        ("elemental", json!(element(target.element)?)),
        ("elementallevel", json!(target.element_level)),
        ("StatusDEF", json!(target.defc)),
        ("WeaponDEF", json!(target.def)),
        (
            "StatusMDEF",
            json!(native
                .combat
                .get("mdefc")
                .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()))
                .or_else(|| monster.map(|m| m.mdef_before as f64))
                .unwrap_or(0.0)),
        ),
        ("WeaponMDEF", json!(target.mdef)),
        ("RES", json!(target.res)),
        ("MRES", json!(target.mres)),
        ("LUK", json!(target.luk)),
    ] {
        enemy.insert(key.to_owned(), value);
    }
    let mut rows: Vec<_> = PARTS
        .iter()
        .map(|(id, _)| json!({"id":id,"equipname":"","effectlist":[],"gameItem":null}))
        .collect();
    for gear in &calculated.effective_equipment {
        let Some(id) = item_id(&gear.item) else {
            warn(
                &mut issues,
                "equipment",
                format!(
                    "Custom item in slot {} is not representable as a Landgris game item.",
                    gear.slot
                ),
            );
            continue;
        };
        if gear.slot == 110 {
            out.insert("GameAmmo".into(), json!({"id":id}));
            continue;
        }
        let Some(pi) = part(gear.slot) else {
            warn(
                &mut issues,
                "equipment",
                format!("Unmapped equipment slot {}", gear.slot),
            );
            continue;
        };
        let mut slots = [0; 4];
        for (i, item) in gear
            .cards
            .iter()
            .enumerate()
            .chain(gear.enchants.iter().enumerate())
        {
            let Some(item) = item else { continue };
            if i >= 4 || slots[i] != 0 {
                warn(
                    &mut issues,
                    "equipment",
                    format!("Unrepresentable socket {} in slot {}", i, gear.slot),
                );
            } else if let Some(id) = item_id(item) {
                slots[i] = id;
            } else {
                warn(
                    &mut issues,
                    "equipment",
                    format!("Custom attachment in slot {} socket {}", gear.slot, i),
                );
            }
        }
        rows[pi]["gameItem"] = game_item(id, gear.refine, gear.grade, slots);
        if let Some(name) = runtime.items.get(id) {
            rows[pi]["equipname"] = json!(name.display_name());
        }
    }
    if !out.contains_key("GameAmmo") {
        out.insert("GameAmmo".into(), Value::Null);
    }
    for a in &chara.special_effects.slot_enchants {
        if let Some(pi) = part(a.slot).filter(|_| a.socket < 4) {
            if rows[pi]["gameItem"].is_null() {
                rows[pi]["gameItem"] = game_item(0, 0, 0, [0; 4]);
            }
            rows[pi]["gameItem"]["slots"][a.socket as usize] = json!(a.item.get());
        } else {
            warn(
                &mut issues,
                "equipment",
                format!("Unrepresentable separate attachment in slot {}", a.slot),
            );
        }
    }
    // ROC uses a shared numeric socket array without attachment kind.
    // Export the original positions with an empty body (no fictitious item);
    // the receiving calculator determines whether it accepts these IDs.
    for a in &chara.special_effects.detached_attachments {
        if let Some(pi) = part(a.slot).filter(|_| a.socket < 4) {
            if rows[pi]["gameItem"].is_null() {
                rows[pi]["gameItem"] = game_item(0, 0, 0, [0; 4]);
            }
            let current = rows[pi]["gameItem"]["slots"][a.socket as usize]
                .as_u64()
                .unwrap_or(0);
            if current == 0 || current == a.item.get() {
                rows[pi]["gameItem"]["slots"][a.socket as usize] = json!(a.item.get());
            }
        }
        warn(&mut issues, "equipment", format!(
            "ROC may not preserve the effect or type of detached attachment {} in slot {} socket {}.",
            a.item, a.slot, a.socket
        ));
    }
    // Visual-only fourth sockets are intentionally omitted by Core's
    // effective calculation; preserve their validated identities in ROC.
    for outcome in &chara.special_effects.legacy_attachments {
        let a = &outcome.selection;
        if outcome.state != LegacyAttachmentState::VisualOnly
            || a.socket != 3
            || !(41..=44).contains(&a.slot)
        {
            continue;
        }
        let pi = part(a.slot).unwrap();
        if rows[pi]["gameItem"].is_null() {
            rows[pi]["gameItem"] = game_item(0, 0, 0, [0; 4]);
        }
        let current = rows[pi]["gameItem"]["slots"][3].as_u64().unwrap_or(0);
        if current == 0 || current == a.item.get() {
            rows[pi]["gameItem"]["slots"][3] = json!(a.item.get());
        } else {
            warn(
                &mut issues,
                "equipment",
                format!(
                    "ROC costume slot {} has conflicting fourth socket effects.",
                    a.slot
                ),
            );
        }
    }
    let shared = shared_costume_parts(runtime, calculated);
    let moved = merge_costume_head_sockets(&mut rows, &shared, &mut issues);
    if let Some(rune) = &native.details.rune {
        if let Some(id) = stored_id(&rune.item) {
            rows[29]["gameItem"] = game_item(id, rune.refine, 0, [0; 4]);
            rows[29]["gameItem"]["runeOpen"] = json!(rune.groups);
        } else {
            warn(
                &mut issues,
                "equipment.rune",
                "Custom rune cannot be exported.",
            );
        }
    }
    if let Some(pet) = chara.special_effects.pet {
        rows[28]["gameItem"] = game_item(pet.item.get(), 0, 0, [0; 4]);
        // Use a representative value in the exact external ordinal interval,
        // never invent an exact raw intimacy observation.
        rows[28]["gameItem"]["intimacy"] = json!([1, 100, 250, 750, 1000][pet.intimacy as usize]);
    }
    out.insert("Equip".into(), json!(rows));
    let mut tree = BTreeMap::<String, BTreeMap<String, u16>>::new();
    let stages = reference.lineage.get(job).cloned().unwrap_or_default();
    for stage in &stages {
        tree.insert(stage.clone(), BTreeMap::new());
    }
    for (id, lv) in &native.skills {
        let Some(code) = stored_id(id)
            .and_then(|id| u32::try_from(id).ok())
            .and_then(|id| codes.skills.get(&id))
        else {
            warn(&mut issues, "skills", "Unmapped skill-tree ID.");
            continue;
        };
        if let Some(stage) = stages.iter().find(|stage| {
            reference
                .tree
                .get(*stage)
                .is_some_and(|list| list.split_whitespace().any(|s| s == code))
        }) {
            tree.get_mut(stage).unwrap().insert(code.clone(), *lv);
        } else if *lv > 0 && !reference.support.contains_key(code) {
            warn(
                &mut issues,
                "skills",
                format!("Skill {code} not on the Landgris job tree."),
            );
        }
    }
    out.insert("SkillTree".into(), json!(tree));
    let selected: BTreeSet<_> = native
        .details
        .selected_buffs
        .iter()
        .map(|id| String::from(*id))
        .collect();
    let mut support = BTreeSet::new();
    let mut levels = BTreeMap::new();
    let mut concentration = None;
    let mut foods = BTreeSet::new();
    let mut unmatched = BTreeSet::new();
    for buff in runtime
        .buffs
        .displays()
        .filter(|b| selected.contains(&String::from(b.id)))
    {
        let id = String::from(buff.id);
        if id == ANGELUS {
            // Player-confirmed intentional omission for this external calculator.
            continue;
        }
        if id == CONCENTRATION {
            if let Some(&(fixed, false, 2, _)) = reference.support.get("AC_CONCENTRATION") {
                let lv = chara.enabled_skills.get(&45).copied().unwrap_or_default();
                if lv == i128::from(fixed) {
                    let stats = chara.effects.character.final_stats;
                    concentration = stats
                        .concentration_basis(Stat::Agi)
                        .zip(stats.concentration_basis(Stat::Dex));
                    continue;
                }
            }
        }
        if let Some(food) = reference.foods.get(&id) {
            foods.insert(*food);
            continue;
        }
        let mut matched = false;
        for sid in buff.skill_ids.iter().filter(|_| buff.skill_ids.len() == 1) {
            let Some(code) = codes.skills.get(sid) else {
                continue;
            };
            let Some(&(fv, editable, args, _)) = reference.support.get(code) else {
                continue;
            };
            let lv =
                if let Some(policy) = buff.level_policy.filter(|policy| policy.skill_id == *sid) {
                    i128::from(policy.resolve_level(
                        native.details.selected_buff_levels.get(&buff.id).copied(),
                        &chara.enabled_skills,
                    ))
                } else {
                    chara
                        .enabled_skills
                        .get(sid)
                        .copied()
                        .unwrap_or(i128::from(fv))
                };
            if args == 0 && lv > 0 && (editable || lv == i128::from(fv)) {
                support.insert(code.clone());
                if editable {
                    levels.insert(code.clone(), lv);
                }
                matched = true;
            }
        }
        if !matched {
            unmatched.insert(buff.id.get());
            if id != CRISIS && id != DEATHLESS {
                warn(&mut issues,"buffs",format!("Buff {} lacks an exact native mapping: compatible numeric effects translated, nonnumeric effects may not carry over.",buff.label));
            }
        }
    }
    for (&id, &lv) in &chara.enabled_skills {
        if reference.manual_passive_skills.contains(&id) {
            continue;
        }
        let Some(code) = codes.skills.get(&id) else {
            continue;
        };
        let Some(&(fv, editable, args, passive)) = reference.support.get(code) else {
            continue;
        };
        if passive && args == 0 && lv > 0 && (editable || lv == i128::from(fv)) {
            support.insert(code.clone());
            if editable {
                levels.insert(code.clone(), lv);
            }
        }
    }
    let mut support_wire: Vec<Value> = support.iter().map(|s| json!(s)).collect();
    if let Some((agi, dex)) = concentration {
        // Landgris uses consecutive positional arguments: skill, equip AGI,
        // equip DEX. Use Core's reviewed intrinsic equipment basis, not the
        // aggregate equipment scripts, enchants or buffs.
        // The receiver handles its own skill contributions, including Owl's Eye.
        support_wire.extend([
            json!("AC_CONCENTRATION"),
            json!(agi.intrinsic_equipment),
            json!(dex.intrinsic_equipment),
        ]);
    }
    out.insert("SupportSkill".into(), json!(support_wire));
    out.insert("SupportSkillLv".into(), json!(levels));
    out.insert("Consumable".into(), json!(foods));
    append_manual_sources(
        &mut out,
        codes,
        calculated,
        &unmatched,
        &reference.manual_passive_skills,
        &shared,
        &mut issues,
    );
    append_receiver_missing_occurrences(
        &mut out,
        &reference,
        codes,
        (&shared, &moved),
        runtime,
        calculated,
        &mut issues,
    )?;
    if !native.details.slot_notes.is_empty() {
        warn(&mut issues,"equipment.slot_notes","Custom Lua notes export supported numeric effects in their respective slots; arbitrary script and trigger semantics are not carried over.");
    }
    if !native.details.confirmed_legacy_attachments.is_empty() {
        warn(
            &mut issues,
            "equipment.confirmed_legacy_attachments",
            "Legacy-only attachment rules may differ in the receiving catalog.",
        );
    }
    if native.combat.get("special").is_some_and(|v| {
        v.as_object()
            .is_some_and(|o| o.values().any(|x| x == &Value::Bool(true)))
    }) {
        warn(
            &mut issues,
            "combat.special",
            "Explicit combat flags are not all represented by the receiver.",
        );
    }
    Ok(NativeRoc {
        encoded: encode_roc(&out).map_err(|e| e.to_string())?,
        issues,
    })
}

#[cfg(test)]
mod costume_tests {
    use super::*;

    #[test]
    fn head_costume_positions_and_all_occupancy_combinations() {
        for occupied in [
            vec![41, 42],
            vec![41, 43],
            vec![42, 43],
            vec![41, 42, 43],
            vec![42, 41],
            vec![43, 41, 42],
        ] {
            let anchor = part(occupied[0]).unwrap();
            let shared: BTreeMap<_, _> = occupied
                .iter()
                .skip(1)
                .map(|&slot| (part(slot).unwrap(), anchor))
                .collect();
            let mut rows: Vec<_> = PARTS.iter().map(|_| json!({"gameItem":null})).collect();
            for slot in 41..=43 {
                let pi = part(slot).unwrap();
                // Historical single-stone saves use the first socket in
                // every editor row; each shares an identical visual effect.
                rows[pi]["gameItem"] = game_item(
                    if shared.contains_key(&pi) {
                        0
                    } else {
                        12345 + u64::from(slot)
                    },
                    0,
                    0,
                    [u64::from(slot), 0, 0, 999],
                );
            }
            let moved = merge_costume_head_sockets(&mut rows, &shared, &mut vec![]);
            let slots = rows[anchor]["gameItem"]["slots"].as_array().unwrap();
            for slot in 41..=43 {
                let idx = usize::from(slot - 41);
                if occupied.contains(&slot) {
                    assert_eq!(slots[idx], json!(slot));
                    if slot != occupied[0] {
                        assert!(moved.contains(&(slot, 0, u64::from(slot))));
                        assert_eq!(
                            rows[part(slot).unwrap()]["gameItem"]["slots"],
                            json!([0, 0, 0, 0])
                        );
                    }
                } else {
                    assert_eq!(slots[idx], json!(0));
                    assert_eq!(
                        rows[part(slot).unwrap()]["gameItem"]["slots"][idx],
                        json!(slot)
                    );
                }
            }
            assert_eq!(slots[3], json!(999));
        }
    }

    #[test]
    fn conflicting_fourth_effect_keeps_anchor_and_reports_loss() {
        let mut rows: Vec<_> = PARTS.iter().map(|_| json!({"gameItem":null})).collect();
        rows[11]["gameItem"] = game_item(123, 0, 0, [41, 0, 0, 100]);
        rows[33]["gameItem"] = game_item(0, 0, 0, [0, 42, 0, 200]);
        let mut issues = vec![];
        let moved = merge_costume_head_sockets(&mut rows, &BTreeMap::from([(33, 11)]), &mut issues);
        assert_eq!(rows[11]["gameItem"]["slots"], json!([41, 42, 0, 100]));
        assert_eq!(rows[33]["gameItem"]["slots"], json!([0, 0, 0, 200]));
        assert!(moved.contains(&(42, 1, 42)));
        assert!(!moved.contains(&(42, 3, 200)));
        assert_eq!(issues.len(), 1);
    }
}
