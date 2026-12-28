//! Versioned, independently replaceable numeric combat data.
//! Load once from the data directory and share an immutable instance
//! across requests. The Core never embeds or silently reloads this file.
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const COMBAT_TABLE_SCHEMA_VERSION: u32 = 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ElementRow {
    level: u32,
    percent: [[u16; 10]; 10],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeRow {
    weapon_class: u32,
    percent: [u16; 3],
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UngradedRefine {
    level: u32,
    pub base_per_refine: u16,
    pub extra_after_safe: u16,
    pub over_refine_base: u16,
    pub safe_threshold: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GradeRefine {
    grade: u32,
    attack_per_refine: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefinementRows {
    graded_min_level: u32,
    over_refine_start: u16,
    variance_min: u16,
    trait_per_refine: u16,
    ungraded: Vec<UngradedRefine>,
    grades: Vec<GradeRefine>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EquipmentSkillDamageTarget {
    selected_skill_id: u32,
    additional_damage_id: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CombatRows {
    schema_version: u32,
    #[serde(default)]
    equipment_skill_damage_targets: Vec<EquipmentSkillDamageTarget>,
    element: Vec<ElementRow>,
    size: Vec<SizeRow>,
    dex_weapon_classes: Vec<u32>,
    refinement: RefinementRows,
}

pub struct CombatTables {
    equipment_skill_damage_targets: HashMap<u32, u32>,
    elements: HashMap<u32, [[u16; 10]; 10]>,
    sizes: HashMap<u32, [u16; 3]>,
    dex_weapons: HashSet<u32>,
    ungraded: HashMap<u32, UngradedRefine>,
    grades: HashMap<u32, f64>,
    pub(crate) graded_min_level: u32,
    pub(crate) over_refine_start: u16,
    pub(crate) variance_min: u16,
    pub(crate) trait_per_refine: u16,
}

fn unique<K: std::hash::Hash + Eq + std::fmt::Debug, V>(
    rows: impl IntoIterator<Item = (K, V)>,
    category: &str,
) -> Result<HashMap<K, V>, String> {
    let mut result = HashMap::new();
    for (key, value) in rows {
        if result.contains_key(&key) {
            return Err(format!("{category}: duplicate ID {key:?}"));
        }
        result.insert(key, value);
    }
    Ok(result)
}

impl CombatTables {
    /// An explicitly linked damage record for equipment skill modifiers only.
    /// The selected cast ID remains valid (including request-local effects);
    /// never infer links from names, suffixes, or numeric adjacency.
    pub(crate) fn equipment_skill_damage_target(&self, selected: u32) -> Option<u32> {
        self.equipment_skill_damage_targets.get(&selected).copied()
    }

    pub(crate) fn validate_equipment_skill_damage_targets(
        &self,
        known: impl Fn(u32) -> bool,
    ) -> Result<(), String> {
        for (&selected, &damage) in &self.equipment_skill_damage_targets {
            if !known(selected) || !known(damage) {
                return Err(format!(
                    "unknown equipment skill damage target: {selected} -> {damage}"
                ));
            }
        }
        Ok(())
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn read(json: &str) -> Result<Self, String> {
        let rows: CombatRows = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if rows.schema_version != COMBAT_TABLE_SCHEMA_VERSION {
            return Err(format!(
                "unsupported combat table schema {}",
                rows.schema_version
            ));
        }
        let equipment_skill_damage_targets = unique(
            rows.equipment_skill_damage_targets
                .into_iter()
                .map(|r| (r.selected_skill_id, r.additional_damage_id)),
            "equipment skill damage target",
        )?;
        if equipment_skill_damage_targets
            .iter()
            .any(|(selected, damage)| {
                *selected == 0
                    || *damage == 0
                    || selected == damage
                    || equipment_skill_damage_targets.contains_key(damage)
            })
        {
            return Err("invalid or chained equipment skill damage target".into());
        }
        let elements = unique(
            rows.element.into_iter().map(|r| (r.level, r.percent)),
            "element level",
        )?;
        if elements.len() != 4 || !(1..=4).all(|level| elements.contains_key(&level)) {
            return Err("combat elements require levels 1..=4".into());
        }
        let sizes = unique(
            rows.size.into_iter().map(|r| (r.weapon_class, r.percent)),
            "weapon size",
        )?;
        if sizes.is_empty() {
            return Err("missing weapon size data".into());
        }
        let count = rows.dex_weapon_classes.len();
        let dex_weapons: HashSet<_> = rows.dex_weapon_classes.into_iter().collect();
        if dex_weapons.len() != count {
            return Err("duplicate DEX weapon class".into());
        }
        let refine = rows.refinement;
        let ungraded = unique(
            refine.ungraded.into_iter().map(|r| (r.level, r)),
            "ungraded refinement",
        )?;
        if refine.graded_min_level < 2
            || ungraded.len() != (refine.graded_min_level - 1) as usize
            || !(1..refine.graded_min_level).all(|level| ungraded.contains_key(&level))
            || refine.over_refine_start == 0
        {
            return Err("invalid ungraded refinement levels or threshold".into());
        }
        let grades = unique(
            refine
                .grades
                .into_iter()
                .map(|r| (r.grade, r.attack_per_refine)),
            "graded refinement",
        )?;
        if !(0..=4).all(|grade| grades.contains_key(&grade))
            || grades
                .values()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err("invalid graded refinement coefficients".into());
        }
        Ok(Self {
            equipment_skill_damage_targets,
            elements,
            sizes,
            dex_weapons,
            ungraded,
            grades,
            graded_min_level: refine.graded_min_level,
            over_refine_start: refine.over_refine_start,
            variance_min: refine.variance_min,
            trait_per_refine: refine.trait_per_refine,
        })
    }

    pub fn element_percent(
        &self,
        attacker: u32,
        defender: u32,
        level: u32,
    ) -> Result<u16, &'static str> {
        self.elements
            .get(&level)
            .and_then(|table| table.get(attacker as usize))
            .and_then(|row| row.get(defender as usize))
            .copied()
            .ok_or("invalid combat element or level")
    }

    pub fn size_multiplier(&self, weapon_class: u32, target_size: u32) -> f64 {
        self.sizes
            .get(&weapon_class)
            .and_then(|penalties| penalties.get(target_size as usize))
            .map_or(1.0, |percent| f64::from(*percent) / 100.0)
    }

    pub fn is_dex_weapon(&self, weapon_class: u32) -> bool {
        self.dex_weapons.contains(&weapon_class)
    }

    pub(crate) fn ungraded_refine(&self, level: u32) -> Option<UngradedRefine> {
        self.ungraded.get(&level).copied()
    }

    pub(crate) fn grade_attack(&self, grade: u32) -> f64 {
        self.grades.get(&grade).copied().unwrap_or(0.0)
    }
}
