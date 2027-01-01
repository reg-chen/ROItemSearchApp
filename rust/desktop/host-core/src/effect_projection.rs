//! Localized read-only presentation of evaluated Core reports. No damage
//! calculation and no parsing of raw source text to infer numeric effects.
use ro_core::{
    aggregation::{aggregate_reports, AggregateUnit, AggregatedEffects, EffectKey},
    core::io::{
        item_sources::{ActiveSetSource, SetMember},
        runtime_catalog::RuntimeCatalog,
    },
    effects::{DamageKind, DefenseKind, Direction, Flag, Metric, Pool, SelectorKind, Sign},
    execute::{EvaluatedAction, Report, ResolvedTarget},
    loadout::{
        CharacterEffectResult, EquipmentStageEntry, Invocation, InvocationPosition, LoadoutResult,
    },
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
const MAX_ROWS: usize = 2048;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectRow {
    pub id: String,
    pub label: String,
    pub label_en: String,
    pub unit: &'static str,
    pub numerator: Option<String>,
    pub divisor: Option<u32>,
    pub display: String,
    pub display_en: String,
    pub source_ids: Vec<String>,
    pub category: &'static str,
    pub sources: Vec<EffectSource>,
    pub sources_truncated: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectSource {
    pub id: String,
    pub label: String,
    pub label_en: String,
    pub display: String,
    pub display_en: String,
}
fn category(key: &EffectKey) -> &'static str {
    match key.metric {
        Metric::Parameter(47 | 140 | 200 | 243 | 245)
        | Metric::VariableCast
        | Metric::FixedCast
        | Metric::MagicReflect
        | Metric::Ignore(DefenseKind::MagicDefense | DefenseKind::MagicResistance)
        | Metric::Damage(
            DamageKind::Magical
            | DamageKind::MagicAttackElement
            | DamageKind::SpecificMonsterMagical,
        ) => "magical",
        Metric::Parameter(41 | 49 | 52 | 207 | 242 | 253)
        | Metric::GuideAttack
        | Metric::AmmoAtk
        | Metric::CannonballAtk
        | Metric::MasteryAtk
        | Metric::KamuiAtk
        | Metric::RaceCritical
        | Metric::MeleeReflect
        | Metric::Ignore(DefenseKind::PhysicalDefense | DefenseKind::PhysicalResistance)
        | Metric::Damage(
            DamageKind::Physical
            | DamageKind::Melee
            | DamageKind::Ranged
            | DamageKind::Hit
            | DamageKind::Critical
            | DamageKind::Bow
            | DamageKind::SpecificMonsterPhysical,
        ) => "physical",
        _ => "neutral",
    }
}
fn source(
    runtime: &RuntimeCatalog,
    event: &ro_core::execute::Event,
    display: String,
    display_en: String,
) -> EffectSource {
    use ro_core::effects::EffectOrigin;
    let (id, z, e) = match event.source.origin {
        EffectOrigin::Item(id) => {
            let id = id.get();
            let (z, e) = if let Some(members) = runtime.programs.set_members(id) {
                let names = members
                    .iter()
                    .copied()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .map(|member| {
                        runtime
                            .items
                            .get(member)
                            .map(|v| v.display_name())
                            .unwrap_or_else(|| format!("ID:{member}"))
                    })
                    .map(|name| format!("[{name}]"))
                    .collect::<Vec<_>>();
                if names.is_empty() {
                    pair(&format!("套裝ID {id}"), &format!("Set ID {id}"))
                } else {
                    pair(
                        &format!("套裝：{}", names.join("、")),
                        &format!("Set: {}", names.join(", ")),
                    )
                }
            } else {
                let name = runtime.items.get(id).map(|v| v.display_name()).or_else(|| {
                    runtime
                        .runes
                        .display_names()
                        .get(&std::num::NonZeroU64::new(id).expect("official item id"))
                        .cloned()
                });
                name.map(|n| (n.clone(), n))
                    .unwrap_or_else(|| pair(&format!("物品#{id}"), &format!("Item #{id}")))
            };
            (format!("item:{id}"), z, e)
        }
        EffectOrigin::Buff(id) => {
            let id = ro_core::core::entities::build::format_custom_id(id);
            let name = runtime
                .buffs
                .displays()
                .find(|b| String::from(b.id) == id)
                .map(|b| b.label)
                .unwrap_or("");
            let (z, e) = if name.is_empty() {
                pair(&format!("增益#{id}"), &format!("Buff #{id}"))
            } else {
                pair(name, name)
            };
            (id, z, e)
        }
        EffectOrigin::PassiveSkill(id) => {
            let (z, e) = target(runtime, SelectorKind::Skill, id);
            (format!("passive:{id}"), z, e)
        }
        EffectOrigin::SlotNote(slot) => (
            format!("note:{slot}"),
            format!("部位 {slot} 詞條"),
            format!("Slot {slot} note"),
        ),
        EffectOrigin::SkillTrigger(id) => {
            let id = ro_core::core::entities::build::format_custom_id(id);
            let name = ro_core::trigger_rules::TriggerId::parse(&id)
                .ok()
                .and_then(|rule| runtime.skill_triggers.source_item(rule))
                .and_then(|item| runtime.items.get(item))
                .map(|item| item.display_name());
            let (z, e) = name
                .map(|n| pair(&format!("技能觸發：{n}"), &format!("Skill trigger: {n}")))
                .unwrap_or_else(|| pair(&format!("技能觸發 {id}"), &format!("Skill trigger {id}")));
            (id, z, e)
        }
        EffectOrigin::AttackTrigger(id) => {
            let id = ro_core::core::entities::build::format_custom_id(id);
            let desc = ro_core::trigger_rules::TriggerId::parse(&id)
                .ok()
                .and_then(|id| runtime.attacks.display(id));
            let (z, e) = desc.map(|d| pair(d.label, d.label)).unwrap_or_else(|| {
                pair(&format!("攻擊觸發 {id}"), &format!("Attack trigger {id}"))
            });
            (id, z, e)
        }
    };
    EffectSource {
        id,
        label: z.chars().take(160).collect(),
        label_en: e.chars().take(160).collect(),
        display,
        display_en,
    }
}
#[derive(Debug, Serialize)]
pub struct SlotEffects {
    pub slot: u16,
    pub rows: Vec<EffectRow>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEffects {
    pub slot: u16,
    pub item_id: String,
    pub position: &'static str,
    /// Exact zero-based source vector index (not a display/route identifier).
    pub socket: Option<usize>,
    pub rows: Vec<EffectRow>,
}
#[derive(Debug, Serialize)]
pub struct SetEffects {
    pub id: String,
    pub name: Option<String>,
    pub members: Vec<SetMember>,
    pub rows: Vec<EffectRow>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectViews {
    pub slots: Vec<SlotEffects>,
    /// Evaluated custom slot notes, separate from equipment and attack triggers.
    pub notes: Vec<SlotEffects>,
    pub items: Vec<ItemEffects>,
    pub sets: Vec<SetEffects>,
    pub set_total: Vec<EffectRow>,
    pub total: Vec<EffectRow>,
    pub stage: &'static str,
    pub truncated: bool,
}
fn pair(zh: &str, en: &str) -> (String, String) {
    (zh.into(), en.into())
}
fn parameter(id: u32) -> (String, String) {
    match id {
        41 => pair("ATK", "ATK"),
        45 => pair("DEF", "DEF"),
        47 => pair("MDEF", "MDEF"),
        49 => pair("HIT", "HIT"),
        50 => pair("FLEE", "FLEE"),
        51 => pair("完全迴避", "Perfect dodge"),
        52 => pair("CRI", "CRI"),
        54 => pair("ASPD", "ASPD"),
        103 => pair("STR", "STR"),
        104 => pair("AGI", "AGI"),
        105 => pair("VIT", "VIT"),
        106 => pair("INT", "INT"),
        107 => pair("DEX", "DEX"),
        108 => pair("LUK", "LUK"),
        109 => pair("MHP", "MHP"),
        111 => pair("MHP%", "MHP%"),
        110 => pair("MSP", "MSP"),
        112 => pair("MSP%", "MSP%"),
        113 => pair("HP自然恢復%", "Natural HP recovery %"),
        114 => pair("SP自然恢復%", "Natural SP recovery %"),
        140 => pair("MATK%", "MATK%"),
        200 => pair("MATK", "MATK"),
        167 => pair("攻擊後延遲", "After-attack delay"),
        207 => pair("ATK%", "ATK%"),
        234 => pair("POW", "POW"),
        235 => pair("STA", "STA"),
        236 => pair("WIS", "WIS"),
        237 => pair("SPL", "SPL"),
        238 => pair("CON", "CON"),
        239 => pair("CRT", "CRT"),
        242 => pair("P.ATK", "P.ATK"),
        243 => pair("S.MATK", "S.MATK"),
        244 => pair("RES", "RES"),
        245 => pair("MRES", "MRES"),
        253 => pair("C.RATE", "C.RATE"),
        254 => pair("H.PLUS", "H.PLUS"),
        301 => pair(
            "(2轉以下)攻擊後延遲",
            "After-attack delay (second job or lower)",
        ),
        302 => pair("(2轉以下)ASPD", "ASPD (second job or lower)"),
        _ => pair(&format!("參數#{id}"), &format!("Parameter #{id}")),
    }
}
fn target(runtime: &RuntimeCatalog, kind: SelectorKind, id: u32) -> (String, String) {
    let labels: &[(&str, &str)] = match kind {
        SelectorKind::Size => &[("小型", "Small"), ("中型", "Medium"), ("大型", "Large")],
        SelectorKind::Element => &[
            ("無屬性", "Neutral"),
            ("水屬性", "Water"),
            ("地屬性", "Earth"),
            ("火屬性", "Fire"),
            ("風屬性", "Wind"),
            ("毒屬性", "Poison"),
            ("聖屬性", "Holy"),
            ("暗屬性", "Shadow"),
            ("念屬性", "Ghost"),
            ("不死屬性", "Undead"),
            ("全屬性", "All elements"),
        ],
        SelectorKind::Race => &[
            ("無形", "Formless"),
            ("不死", "Undead"),
            ("動物", "Brute"),
            ("植物", "Plant"),
            ("昆蟲", "Insect"),
            ("魚貝", "Fish"),
            ("惡魔", "Demon"),
            ("人形", "Demi-human"),
            ("天使", "Angel"),
            ("龍族", "Dragon"),
            ("玩家（人類）", "Human player"),
            ("玩家（貓族）", "Doram player"),
        ],
        SelectorKind::Class => &[("一般", "Normal"), ("首領", "Boss"), ("監護人", "Guardian")],
        SelectorKind::Skill => {
            return runtime
                .skills
                .name_by_id(id)
                .map(|n| pair(n, n))
                .unwrap_or_else(|| pair(&format!("技能#{id}"), &format!("Skill #{id}")))
        }
    };
    if kind == SelectorKind::Race && id == 9999 {
        return pair("全種族", "All races");
    }
    labels
        .get(id as usize)
        .map(|(z, e)| pair(z, e))
        .unwrap_or_else(|| pair(&format!("#{id}"), &format!("#{id}")))
}
fn damage(kind: DamageKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        DamageKind::Physical => ("physical", "物理傷害", "Physical damage"),
        DamageKind::Magical => ("magical", "魔法傷害", "Magic damage"),
        DamageKind::Any => ("any", "傷害", "Damage"),
        DamageKind::MagicAttackElement => {
            ("magic_attack_element", "魔法傷害", "Magic attack damage")
        }
        DamageKind::Melee => ("melee", "近距離物理傷害", "Melee physical damage"),
        DamageKind::Ranged => ("ranged", "遠距離物理傷害", "Ranged physical damage"),
        DamageKind::Hit => ("hit", "物理命中傷害", "Physical hit damage"),
        DamageKind::Critical => ("critical", "爆擊傷害", "Critical damage"),
        DamageKind::Bow => ("bow", "弓攻擊力", "Bow damage"),
        DamageKind::SkillEquipment => (
            "skill_equipment",
            "技能傷害(裝備段)",
            "Skill damage (equipment)",
        ),
        DamageKind::SkillPassive => (
            "skill_passive",
            "技能傷害(技能段)",
            "Skill damage (passive)",
        ),
        DamageKind::SkillReceived => ("skill_received", "受到技能傷害", "Skill damage received"),
        DamageKind::SpecificMonsterPhysical => (
            "specific_monster_physical",
            "特定魔物物理增傷",
            "Specific monster physical damage",
        ),
        DamageKind::SpecificMonsterMagical => (
            "specific_monster_magical",
            "特定魔物魔法增傷",
            "Specific monster magic damage",
        ),
    }
}
pub(crate) fn labels(runtime: &RuntimeCatalog, key: &EffectKey) -> (String, String, String) {
    let (metric, mut z, mut e) = match key.metric {
        Metric::Parameter(n) => {
            let (z, e) = parameter(n);
            (format!("parameter:{n}"), z, e)
        }
        Metric::Damage(k) => {
            let (id, z, e) = damage(k);
            (format!("damage:{id}"), z.into(), e.into())
        }
        Metric::Ignore(k) => {
            let (id, z, e) = match k {
                DefenseKind::PhysicalDefense => {
                    ("physical_defense", "物理防禦", "physical defense")
                }
                DefenseKind::MagicDefense => ("magic_defense", "魔法防禦", "magic defense"),
                DefenseKind::PhysicalResistance => {
                    ("physical_resistance", "物理抗性", "physical resistance")
                }
                DefenseKind::MagicResistance => {
                    ("magic_resistance", "魔法抗性", "magic resistance")
                }
            };
            (
                format!("ignore:{id}"),
                format!("無視{z}"),
                format!("Ignore {e}"),
            )
        }
        other => {
            let (id, z, e) = match other {
                Metric::AfterSkillDelay => ("after_skill_delay", "技能後延遲", "After-skill delay"),
                Metric::VariableCast => ("variable_cast", "變動詠唱時間", "Variable cast time"),
                Metric::FixedCast => ("fixed_cast", "固定詠唱時間", "Fixed cast time"),
                Metric::SkillCooldown => ("skill_cooldown", "冷卻時間", "Skill cooldown"),
                Metric::Experience => ("experience", "經驗值", "Experience"),
                Metric::DropRate => ("drop_rate", "掉寶率", "Drop rate"),
                Metric::AmmoAtk => ("ammo_atk", "箭矢/彈藥ATK", "Ammo ATK"),
                Metric::CannonballAtk => ("cannonball_atk", "砲彈ATK", "Cannonball ATK"),
                Metric::MasteryAtk => ("mastery_atk", "修練ATK", "Mastery ATK"),
                Metric::KamuiAtk => ("kamui_atk", "神威ATK", "Kamui ATK"),
                Metric::GuideAttack => ("guide_attack", "誘導攻擊", "Guide attack"),
                Metric::HealingGiven => ("healing_given", "治癒量", "Healing given"),
                Metric::HealingReceived => ("healing_received", "受到治癒量", "Healing received"),
                Metric::SpConsumption => ("sp_consumption", "SP消耗", "SP consumption"),
                Metric::ElementResistance => ("element_resistance", "攻擊抗性", "Resistance"),
                Metric::RaceCritical => ("race_critical", "CRI", "CRI"),
                Metric::MeleeReflect => ("melee_reflect", "近距離反射傷害", "Melee reflection"),
                Metric::MagicReflect => ("magic_reflect", "魔法反射傷害", "Magic reflection"),
                Metric::ReflectResistance => (
                    "reflect_resistance",
                    "反射傷害耐性",
                    "Reflection resistance",
                ),
                _ => unreachable!(),
            };
            (id.into(), z.into(), e.into())
        }
    };
    let direction = match key.direction {
        Direction::Neutral => "neutral",
        Direction::Outgoing => "outgoing",
        Direction::Incoming => "incoming",
    };
    if key.direction == Direction::Incoming
        && !matches!(key.metric, Metric::Damage(DamageKind::SkillReceived))
    {
        z = format!("受到{z}");
        e = format!("Received {e}");
    }
    let selector = match key.target {
        ResolvedTarget::Global => "global".to_string(),
        ResolvedTarget::Selected(k, n) => {
            let (tz, te) = target(runtime, k, n);
            let targetkind = match k {
                SelectorKind::Skill => "skill",
                SelectorKind::Race => "race",
                SelectorKind::Element => "element",
                SelectorKind::Size => "size",
                SelectorKind::Class => "class",
            };
            if k == SelectorKind::Skill {
                z = format!("技能【{tz}】{z}");
                e = format!("{te}: {e}");
            } else if key.metric == Metric::Damage(DamageKind::MagicAttackElement) {
                z = format!("{tz} 的{z}");
                e = format!("{te} {e}");
            } else if key.direction == Direction::Incoming {
                z = format!("受到 {tz} 對象的{}", z.trim_start_matches("受到"));
                e = format!("{e} from {te}");
            } else if matches!(key.metric, Metric::Ignore(_)) {
                z = format!("無視 {tz} 對象的{}", z.trim_start_matches("無視"));
                e = format!("{e} of {te}");
            } else {
                z = format!("對 {tz} 對象的{z}");
                e = format!("{e} vs {te}");
            }
            format!("{targetkind}:{n}")
        }
    };
    let unit = unit(key.unit);
    (format!("{metric}/{selector}/{direction}/{unit}"), z, e)
}
fn unit(u: AggregateUnit) -> &'static str {
    match u {
        AggregateUnit::Flat => "flat",
        AggregateUnit::Percent => "percent",
        AggregateUnit::Milliseconds => "milliseconds",
    }
}
fn display(n: i128, d: u32, u: AggregateUnit, english: bool) -> String {
    let abs = n.unsigned_abs();
    let sign = if n < 0 { "-" } else { "+" };
    let d = u128::from(d);
    match u {
        AggregateUnit::Milliseconds => {
            let scaled = d * 1000;
            let whole = abs / scaled;
            let frac = (abs % scaled) * 1000 / scaled;
            format!(
                "{sign}{whole}.{frac:03} {}",
                if english { "s" } else { "秒" }
            )
        }
        _ => {
            let suffix = if u == AggregateUnit::Percent { "%" } else { "" };
            if abs.is_multiple_of(d) {
                format!("{sign}{}{suffix}", abs / d)
            } else {
                format!("{sign}{}.{}{suffix}", abs / d, (abs % d) * 10 / d)
            }
        }
    }
}
fn source_ids(event: &ro_core::execute::Event) -> Option<String> {
    use ro_core::effects::EffectOrigin;
    match event.source.origin {
        EffectOrigin::Item(id) => Some(id.to_string()),
        _ => None,
    }
}
pub(crate) fn flag(f: Flag) -> (&'static str, &'static str, &'static str) {
    match f {
        Flag::UninterruptibleCast => ("uninterruptible_cast", "詠唱不中斷", "Uninterruptible cast"),
        Flag::MagicImmune => ("magic_immune", "魔法免疫", "Magic immunity"),
        Flag::NoGemstone => ("no_gemstone", "不消耗礦石", "No gemstone cost"),
        Flag::NoMadogearFuel => ("no_madogear_fuel", "不消耗魔導機甲燃料", "No Madogear fuel"),
        Flag::NoKnockback => ("no_knockback", "不會被擊退", "No knockback"),
        Flag::Clairvoyance => ("clairvoyance", "可看見隱藏敵人", "Clairvoyance"),
        Flag::Reincarnation => ("reincarnation", "復活", "Reincarnation"),
        Flag::SplashAttack => ("splash_attack", "擴散攻擊", "Splash attack"),
        Flag::PerfectSizeModifier => (
            "perfect_size_modifier",
            "無視體型懲罰",
            "Perfect size modifier",
        ),
        Flag::Investigate => ("investigate", "浸透勁", "Investigate"),
        Flag::EnergyCoat => ("energy_coat", "能量外套", "Energy Coat"),
    }
}
pub(crate) fn rows(runtime: &RuntimeCatalog, agg: &AggregatedEffects) -> (Vec<EffectRow>, bool) {
    let mut output = Vec::new();
    let mut truncated = false;
    for t in &agg.totals {
        if output.len() >= MAX_ROWS {
            truncated = true;
            break;
        }
        let (id, label, label_en) = labels(runtime, &t.key);
        let n = t.exact.numerator();
        let d = t.exact.divisor();
        let source_ids = t
            .contributions
            .iter()
            .filter_map(|v| source_ids(&v.event))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(64)
            .collect();
        let sources_truncated = t.contributions.len() > 64;
        truncated |= sources_truncated;
        let sources = t
            .contributions
            .iter()
            .take(64)
            .map(|c| {
                source(
                    runtime,
                    &c.event,
                    display(c.value.numerator(), c.value.divisor(), t.key.unit, false),
                    display(c.value.numerator(), c.value.divisor(), t.key.unit, true),
                )
            })
            .collect();
        output.push(EffectRow {
            id,
            label,
            label_en,
            category: category(&t.key),
            sources,
            sources_truncated,
            unit: unit(t.key.unit),
            numerator: Some(n.to_string()),
            divisor: Some(d),
            display: display(n, d, t.key.unit, false),
            display_en: display(n, d, t.key.unit, true),
            source_ids,
        });
    }
    let mut seen = BTreeSet::new();
    for effect in &agg.other {
        if output.len() >= MAX_ROWS {
            truncated = true;
            break;
        }
        let (id, label, label_en, unit, n, value, value_en) = match &effect.event.action {
            EvaluatedAction::Flag(f) => {
                let (id, z, e) = flag(*f);
                (
                    format!("flag:{id}"),
                    z.into(),
                    e.into(),
                    "flag",
                    None,
                    String::new(),
                    String::new(),
                )
            }
            EvaluatedAction::GrantSkill { skill, level: _ } => {
                let n = agg.granted_skills.get(skill).copied().unwrap_or_default();
                let (z, e) = target(runtime, SelectorKind::Skill, *skill);
                (
                    format!("grant_skill:{skill}"),
                    format!("可使用技能【{z}】"),
                    format!("Granted skill: {e}"),
                    "level",
                    Some(n),
                    format!("Lv.{n}"),
                    format!("Lv.{n}"),
                )
            }
            EvaluatedAction::Drain {
                pool,
                sign,
                chance,
                damage_percent,
            } => {
                let p = match pool {
                    Pool::Hp => "HP",
                    Pool::Sp => "SP",
                };
                let n = if *sign == Sign::Subtract {
                    chance.checked_neg().unwrap_or(*chance)
                } else {
                    *chance
                };
                let (z, e) = damage_percent.map_or_else(
                    || (format!("{p}吸收"), format!("{p} drain")),
                    |a| {
                        (
                            format!("{p}吸收（傷害的{a}%）機率"),
                            format!("{p} drain chance ({a}% damage)"),
                        )
                    },
                );
                (
                    format!("drain:{p}:{}", output.len()),
                    z,
                    e,
                    "percent",
                    Some(n),
                    display(n, 1, AggregateUnit::Percent, false),
                    display(n, 1, AggregateUnit::Percent, true),
                )
            }
            EvaluatedAction::Status {
                id,
                duration,
                chance,
            } => {
                let detail = format!(
                    "來源持續值：{}，來源機率值：{}",
                    duration
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "—".into()),
                    chance.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
                );
                let en = format!(
                    "Source duration: {}; source chance: {}",
                    duration
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "—".into()),
                    chance.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
                );
                (
                    format!("status:{id}:{}", output.len()),
                    format!("狀態#{id}"),
                    format!("Status #{id}"),
                    "source",
                    None,
                    detail,
                    en,
                )
            }
            _ => continue,
        };
        if !seen.insert(id.clone()) {
            continue;
        }
        let category = match effect.event.action {
            EvaluatedAction::Flag(Flag::UninterruptibleCast | Flag::MagicImmune) => "magical",
            _ => "neutral",
        };
        let sources = vec![source(
            runtime,
            &effect.event,
            value.clone(),
            value_en.clone(),
        )];
        output.push(EffectRow {
            id,
            label,
            label_en,
            category,
            sources,
            sources_truncated: false,
            unit,
            numerator: n.map(|n| n.to_string()),
            divisor: n.map(|_| 1),
            display: value,
            display_en: value_en,
            source_ids: source_ids(&effect.event).into_iter().collect(),
        });
    }
    (output, truncated)
}
fn item_view(
    runtime: &RuntimeCatalog,
    invocation: &Invocation,
    report: &Report,
) -> Result<(ItemEffects, bool), String> {
    let (position, socket) = match invocation.position {
        InvocationPosition::Equipment => ("equipment", None),
        InvocationPosition::Card(i) => ("card", Some(i)),
        InvocationPosition::Enchant(i) => ("enchant", Some(i)),
        InvocationPosition::Combo => return Err("combo is not an item occurrence".into()),
    };
    let (rows, truncated) = rows(runtime, &aggregate_reports([report])?);
    Ok((
        ItemEffects {
            slot: invocation.slot,
            item_id: invocation.item.to_string(),
            position,
            socket,
            rows,
        },
        truncated,
    ))
}
fn views(
    runtime: &RuntimeCatalog,
    loadout: &LoadoutResult,
    full: Option<&CharacterEffectResult>,
    active_sources: Vec<ActiveSetSource>,
) -> Result<EffectViews, String> {
    let pass = &loadout.effects;
    let mut slots: BTreeMap<u16, Vec<&Report>> = BTreeMap::new();
    let mut notes: BTreeMap<u16, Vec<&Report>> = BTreeMap::new();
    let mut sets: BTreeMap<u64, Vec<&Report>> = BTreeMap::new();
    let mut set_reports = Vec::new();
    let mut set_sources = BTreeMap::new();
    let mut active_indexes = BTreeSet::new();
    for active in active_sources {
        let i = active.invocation_index;
        let inv = pass.invocations.get(i).ok_or("set invocation missing")?;
        pass.reports.get(i).ok_or("set report missing")?;
        if !inv.combo
            || inv.slot != active.slot
            || inv.item.to_string() != active.source.id
            || !active_indexes.insert(i)
        {
            return Err("set source does not match its report invocation".into());
        }
        set_sources.entry(inv.item).or_insert(active.source);
    }
    let mut items = Vec::new();
    let mut item_truncated = false;
    if let Some(full) = full {
        for entry in &full.auxiliary.equipment_order {
            match *entry {
                EquipmentStageEntry::Item(i) => {
                    let inv = pass.invocations.get(i).ok_or("effect invocation missing")?;
                    let report = pass.reports.get(i).ok_or("effect report missing")?;
                    if inv.combo {
                        if !active_indexes.remove(&i) {
                            return Err("active set source missing".into());
                        }
                        set_reports.push(report);
                        sets.entry(inv.item).or_default().push(report);
                    } else {
                        slots.entry(inv.slot).or_default().push(report);
                        let (item, t) = item_view(runtime, inv, report)?;
                        items.push(item);
                        item_truncated |= t;
                    }
                }
                EquipmentStageEntry::NoteOrAttack(i) => {
                    let slot = *full
                        .auxiliary
                        .slot_report_slots
                        .get(i)
                        .ok_or("auxiliary effect slot missing")?;
                    let report = full
                        .auxiliary
                        .slot_reports
                        .get(i)
                        .ok_or("auxiliary report missing")?;
                    slots.entry(slot).or_default().push(report);
                    // Notes and attack trigger programs occupy the same ordered stage,
                    // but have distinct origins. Do not show trigger effects as notes.
                    if report.events.iter().any(|event| matches!(event.source.origin, ro_core::effects::EffectOrigin::SlotNote(id) if id == slot)) {
                        notes.entry(slot).or_default().push(report);
                    }
                }
            }
        }
    } else {
        for (inv, report) in pass.invocations.iter().zip(&pass.reports) {
            if inv.combo {
                set_reports.push(report);
                sets.entry(inv.item).or_default().push(report)
            } else {
                slots.entry(inv.slot).or_default().push(report);
                let (item, t) = item_view(runtime, inv, report)?;
                items.push(item);
                item_truncated |= t;
            }
        }
    }
    if !active_indexes.is_empty() {
        return Err("active set report not in equipment stage".into());
    }
    let (set_total, mut truncated) = rows(runtime, &aggregate_reports(set_reports)?);
    truncated |= item_truncated;
    let mut slot_rows = Vec::new();
    let mut set_rows = Vec::new();
    let mut note_rows = Vec::new();
    for (slot, reports) in notes {
        let (r, t) = rows(runtime, &aggregate_reports(reports)?);
        truncated |= t;
        note_rows.push(SlotEffects { slot, rows: r });
    }
    for (slot, reports) in slots {
        let (r, t) = rows(runtime, &aggregate_reports(reports)?);
        truncated |= t;
        slot_rows.push(SlotEffects { slot, rows: r });
    }
    for (id, reports) in sets {
        let (r, t) = rows(runtime, &aggregate_reports(reports)?);
        truncated |= t;
        let source = set_sources.remove(&id);
        truncated |= source.as_ref().is_some_and(|source| source.truncated);
        let (name, members) = source
            .map(|source| (source.name, source.members))
            .unwrap_or_else(|| (runtime.set_display_name(id), Vec::new()));
        set_rows.push(SetEffects {
            id: id.to_string(),
            name,
            members,
            rows: r,
        });
    }
    let (total, t) = if let Some(full) = full {
        rows(runtime, &full.effects)
    } else {
        rows(runtime, &aggregate_reports(pass.reports.iter())?)
    };
    truncated |= t;
    Ok(EffectViews {
        slots: slot_rows,
        notes: note_rows,
        items,
        sets: set_rows,
        set_total,
        total,
        stage: if full.is_some() {
            "evaluated"
        } else {
            "equipment_only"
        },
        truncated,
    })
}
pub fn full(
    runtime: &RuntimeCatalog,
    result: &ro_core::character::CharacterCalculation,
) -> Result<EffectViews, String> {
    views(
        runtime,
        &result.effects.character.loadout,
        Some(&result.effects),
        runtime.active_set_sources(result),
    )
}
pub fn equipment(runtime: &RuntimeCatalog, result: &LoadoutResult) -> Result<EffectViews, String> {
    views(runtime, result, None, Vec::new())
}
