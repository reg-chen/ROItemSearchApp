//! Native v3 calculation adapter. Persisted editor state and historical
//! evidence do not acquire authorization merely because a file decodes.
use crate::{
    attack::BattleTarget,
    character::CharacterRequest,
    combat::{
        CombatCalculation, CombatError, CombatRequest, DamageModifiers, SkillUse, SkillWeights,
    },
    damage::SpecialDamage,
    io::{
        project_json::{NativeProject, StoredId},
        runtime_catalog::RuntimeCatalog,
    },
    monster::Monster,
    rune_rules::RuneSelection,
    skill_rules::SkillRuleCatalog,
    special::{CharacterExtras, LegacyAttachmentState},
    stats::StatVector,
    status::PoolInput,
    Build, Equipment, Id, MonsterId, SkillId,
};
use serde_json::{Map, Value};
use std::num::{NonZeroU32, NonZeroU64};

const STAT_KEYS: [&str; 12] = [
    "str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt",
];
const TARGET_KEYS: [&str; 12] = [
    "size",
    "element",
    "element_lv",
    "race",
    "class",
    "def",
    "defc",
    "res",
    "mdef",
    "mdefc",
    "mres",
    "monster_luk",
];
const COMBAT_KEYS: &[&str] = &[
    "size",
    "element",
    "element_lv",
    "race",
    "class",
    "def",
    "defc",
    "res",
    "mdef",
    "mdefc",
    "mres",
    "monster_luk",
    "monster",
    "monster_attack_element",
    "include_job_bonus",
    "hp_percent",
    "sp_percent",
    "use_logout_hpsp",
    "hpsp_input_widget",
    "skill_weights",
    "attack_element",
    "attack_element_auto",
    "damage_multiplier_percent",
    "betelgeuse_def",
    "betelgeuse_soul",
    "betelgeuse_reduction_percent",
    "special",
    "editor_force_search",
    // The legacy blank project may retain a null attack selection.
    "skill_id",
    "skill_level",
    "formula_override",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectTargetSource {
    /// Manual scenario without an invented monster identity.
    Manual,
    /// Explicit saved controls, associated with the original official ID;
    /// not represented as a fresh fetch of the official monster.
    SavedOfficial(u32),
    ResolvedOfficial(u32),
    Custom(u128),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectDiagnostic {
    DormantAttachment {
        slot: u16,
        socket: u8,
        requires_review: bool,
    },
    MissingLegacyProgram {
        slot: u16,
        socket: u8,
        item: u64,
    },
    DormantConfirmedAttachment {
        slot: u16,
        socket: u8,
    },
    MigrationCorrection,
    /// A persisted source field is for incoming damage, not outgoing damage.
    IncomingDamageNotCalculated,
    /// Executed effect program reported a diagnostic (full report retained).
    EffectDiagnostics {
        count: usize,
    },
}

#[derive(Debug)]
pub enum ProjectCalculationError {
    Invalid(String),
    UnverifiedEquipment { slots: Vec<u16> },
    Combat(CombatError),
}
impl std::fmt::Display for ProjectCalculationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::UnverifiedEquipment { slots } => {
                write!(f, "unverified equipment in slots {slots:?}")
            }
            Self::Combat(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for ProjectCalculationError {}

#[derive(Debug)]
pub struct ProjectCalculation {
    pub calculation: CombatCalculation,
    pub target_source: ProjectTargetSource,
    pub diagnostics: Vec<ProjectDiagnostic>,
}
impl ProjectCalculation {
    /// Completeness refers to the outgoing/status calculation, not incoming
    /// damage or whether a historical migration required review.
    pub fn complete(&self) -> bool {
        !self.diagnostics.iter().any(|d| {
            matches!(
                d,
                ProjectDiagnostic::MissingLegacyProgram { .. }
                    | ProjectDiagnostic::DormantAttachment {
                        requires_review: true,
                        ..
                    }
                    | ProjectDiagnostic::EffectDiagnostics { .. }
            )
        })
    }
}

type Result<T> = std::result::Result<T, ProjectCalculationError>;
fn invalid(field: &str) -> ProjectCalculationError {
    ProjectCalculationError::Invalid(format!("invalid or unsupported project field: {field}"))
}
fn stable_id(id: &StoredId, field: &str) -> Result<Id> {
    match id {
        StoredId::Official(n) => u32::try_from(*n)
            .ok()
            .and_then(NonZeroU32::new)
            .map(Id::Official)
            .ok_or_else(|| invalid(field)),
        StoredId::Custom(s) => s
            .strip_prefix("custom:")
            .and_then(|v| u128::from_str_radix(v, 16).ok())
            .map(Id::Custom)
            .ok_or_else(|| invalid(field)),
    }
}

fn number(value: Option<&Value>, default: f64, field: &str) -> Result<f64> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(default),
        Some(v) => v
            .as_f64()
            .or_else(|| v.as_str()?.trim().parse().ok())
            .filter(|n: &f64| n.is_finite() && n.abs() <= 9_007_199_254_740_991.0)
            .ok_or_else(|| invalid(field)),
    }
}
fn integer(value: Option<&Value>, default: i64, field: &str) -> Result<i64> {
    // Frozen numeric controls use int(float(value)); retain truncation for
    // persisted numeric strings, while rejecting non-numeric source data.
    Ok(number(value, default as f64, field)?.trunc() as i64)
}
fn flag(value: Option<&Value>, default: bool, field: &str) -> Result<bool> {
    match value {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_bool().ok_or_else(|| invalid(field)),
    }
}
fn map(value: Option<&Value>, field: &str) -> Result<Map<String, Value>> {
    match value {
        None | Some(Value::Null) => Ok(Map::new()),
        Some(v) => v.as_object().cloned().ok_or_else(|| invalid(field)),
    }
}
fn fields(object: &Map<String, Value>, allowed: &[&str], path: &str) -> Result<()> {
    if let Some(key) = object.keys().find(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(&format!("{path}.{key}")));
    }
    Ok(())
}

fn target(
    project: &NativeProject,
    build: &Build,
    resolved: Option<&Monster>,
) -> Result<(BattleTarget, f64, ProjectTargetSource)> {
    let controls = &project.combat;
    let snapshot = map(controls.get("monster"), "monster")?;
    fields(
        &snapshot,
        &[
            "monster_id",
            "name",
            "level",
            "element_id",
            "element_lv",
            "race_id",
            "class_id",
            "size_id",
            "def_before",
            "def_after",
            "mdef_before",
            "mdef_after",
            "res",
            "mres",
            "monster_f_atk",
            "monster_c_atk",
            "monster_f_matk",
            "monster_c_matk",
            "monster_LUK",
        ],
        "monster",
    )?;
    let snapshot_id = integer(snapshot.get("monster_id"), 0, "monster.monster_id")?;
    let manual = TARGET_KEYS.iter().any(|key| controls.contains_key(*key));
    let source = match build.target.as_ref().map(|id| &id.0) {
        None if resolved.is_none() && snapshot_id == 0 => ProjectTargetSource::Manual,
        Some(Id::Custom(id)) if resolved.is_none() && snapshot_id == 0 && manual => {
            ProjectTargetSource::Custom(*id)
        }
        Some(Id::Official(id)) => {
            if snapshot_id != 0 && snapshot_id != i64::from(id.get()) {
                return Err(invalid("target/saved monster ID mismatch"));
            }
            if resolved.is_some_and(|m| m.id() != build.target) {
                return Err(invalid("target/resolved monster ID mismatch"));
            }
            if manual && (snapshot_id == i64::from(id.get()) || resolved.is_some()) {
                ProjectTargetSource::SavedOfficial(id.get())
            } else if !manual {
                let m = resolved.ok_or_else(|| invalid("target requires resolved monster data"))?;
                return Ok((
                    BattleTarget::try_from(m).map_err(invalid)?,
                    m.mdef_before as f64,
                    ProjectTargetSource::ResolvedOfficial(id.get()),
                ));
            } else {
                return Err(invalid("target requires matching source identity"));
            }
        }
        _ => return Err(invalid("target identity")),
    };
    // Frozen CharacterBuild uses the explicit scenario fields, not the
    // historical monster snapshot (including its scaled LUK).
    let int = |key: &str, default| integer(controls.get(key), default, key);
    let category = |key, default| -> Result<u32> {
        u32::try_from(int(key, default)?).map_err(|_| invalid(key))
    };
    let field = |key, default| -> Result<f64> { Ok(int(key, default)? as f64) };
    Ok((
        BattleTarget {
            size: category("size", 1)?,
            element: category("element", 0)?,
            element_level: int("element_lv", 1)?.clamp(1, 4) as u32,
            race: category("race", 0)?,
            class: category("class", 0)?,
            def: field("def", 0)?,
            defc: field("defc", 0)?,
            res: field("res", 0)?,
            mdef: field("mdef", 0)?,
            mres: field("mres", 0)?,
            luk: number(controls.get("monster_luk"), 0.0, "monster_luk")?.max(0.0),
        },
        field("mdefc", 0)?,
        source,
    ))
}

impl RuntimeCatalog {
    /// Sole v3 -> calculation entry point. Callers use the formal legacy
    /// importer first, or pass a native project directly. The optional
    /// resolved target comes from a trusted official-data adapter, not a name.
    /// A custom skill editor supplies an immutable compiled rule overlay.
    pub fn calculate_project(
        &self,
        project: &NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        traced: bool,
    ) -> Result<ProjectCalculation> {
        project
            .validate()
            .map_err(ProjectCalculationError::Invalid)?;
        if project.region != "TWRO" {
            return Err(invalid("region"));
        }
        for key in project.stats.keys() {
            if !STAT_KEYS.contains(&key.as_str())
                && !matches!(key.as_str(), "base_level" | "job_level" | "mhp" | "msp")
            {
                return Err(invalid(&format!("stats.{key}")));
            }
        }
        fields(&project.combat, COMBAT_KEYS, "combat")?;
        let d = &project.details;
        if !d.unverified_equipment.is_empty() {
            return Err(ProjectCalculationError::UnverifiedEquipment {
                slots: d
                    .unverified_equipment
                    .iter()
                    .map(|item| item.slot)
                    .collect(),
            });
        }
        let build = Build {
            job_id: project.job_id,
            equipment: project
                .equipment
                .iter()
                .map(Equipment::try_from)
                .collect::<std::result::Result<_, _>>()
                .map_err(ProjectCalculationError::Invalid)?,
            skills: project
                .skills
                .iter()
                .map(|(id, lv)| Ok((SkillId(stable_id(id, "skills.id")?), *lv)))
                .collect::<Result<_>>()?,
            target: project
                .target
                .as_ref()
                .map(|id| stable_id(id, "target").map(MonsterId))
                .transpose()?,
        };
        let extras = CharacterExtras::try_from(d).map_err(ProjectCalculationError::Invalid)?;
        let rune = d
            .rune
            .as_ref()
            .map(|r| -> Result<_> {
                let item = match r.item {
                    StoredId::Official(id) => {
                        NonZeroU64::new(id).ok_or_else(|| invalid("rune.item"))?
                    }
                    _ => return Err(invalid("rune.item")),
                };
                Ok(RuneSelection {
                    item,
                    groups: r.groups,
                    refine: r.refine,
                })
            })
            .transpose()?;
        let stat = |key: &str| project.stats.get(key).copied().unwrap_or(0);
        let level = |key: &str| u16::try_from(stat(key)).map_err(|_| invalid(key));
        let c = &project.combat;
        let int = |key, default| integer(c.get(key), default, key);
        let flag = |key, default| flag(c.get(key), default, key);
        let pool = |key, percent| -> Result<PoolInput> {
            Ok(PoolInput {
                manual: i128::from(stat(key)),
                current_percent: i32::try_from(int(percent, 100)?).map_err(|_| invalid(percent))?,
            })
        };
        let (battle, mdefc, target_source) = target(project, &build, resolved)?;
        let weights = map(c.get("skill_weights"), "skill_weights")?;
        fields(&weights, &["weapon", "cart", "shield"], "skill_weights")?;
        let weight = |key| -> Result<i128> { Ok(i128::from(integer(weights.get(key), 0, key)?)) };
        let mut special = map(c.get("special"), "special")?;
        // Frozen formula derives total_SRL from actual left gear, not this
        // older editor snapshot (ro_core.py:7429).
        integer(special.remove("total_srl").as_ref(), 0, "special.total_srl")?;
        fields(
            &special,
            &[
                "wanzih",
                "poison_weak",
                "magic_poison",
                "attribute_seal",
                "sneak_attack",
                "spore_attack",
                "dark_crow",
                "rush_attack",
                "oleum_attack",
                "lex_aeterna",
            ],
            "special",
        )?;
        let special: SpecialDamage =
            serde_json::from_value(Value::Object(special)).map_err(|_| invalid("special"))?;
        for key in ["skill_id", "skill_level", "formula_override"] {
            if c.get(key).is_some_and(|v| {
                !v.is_null()
                    && v.as_i64() != Some(0)
                    && v.as_str().is_none_or(|s| !s.trim().is_empty())
            }) {
                return Err(invalid(key));
            }
        }
        let mut skills = Vec::new();
        if let Some(id) = d.attack_skill.as_ref() {
            let id = SkillId(stable_id(id, "attack_skill")?);
            let rule = rules.get(&id).ok_or_else(|| {
                ProjectCalculationError::Combat(CombatError::Skill {
                    id: id.clone(),
                    reason: "unknown damage rule".into(),
                })
            })?;
            let element_override = if flag("attack_element_auto", false)?
                || c.get("attack_element").is_none_or(Value::is_null)
            {
                None
            } else {
                Some(
                    u32::try_from(int("attack_element", 0)?)
                        .map_err(|_| invalid("attack_element"))?,
                )
            };
            skills.push(SkillUse {
                id,
                level: d.attack_level.unwrap_or(rule.spec().max_level),
                element_override,
                formula_override: d
                    .formula_override
                    .as_deref()
                    .filter(|s| !s.trim().is_empty()),
                weights: SkillWeights {
                    weapon: weight("weapon")?,
                    cart: weight("cart")?,
                    shield: weight("shield")?,
                },
            });
        } else if d.attack_level.is_some()
            || d.formula_override
                .as_ref()
                .is_some_and(|s| !s.trim().is_empty())
        {
            return Err(invalid("attack selection"));
        }
        let modifiers = DamageModifiers {
            multiplier_percent: number(
                c.get("damage_multiplier_percent"),
                100.0,
                "damage_multiplier_percent",
            )?,
            betelgeuse_reduction_percent: int("betelgeuse_reduction_percent", 0)? as f64,
            special,
        };
        // These are presentation/provenance controls, not extra formula
        // operands. Verify their shape, never execute or double-apply.
        flag("hpsp_input_widget", false)?;
        flag("editor_force_search", false)?;
        int("betelgeuse_def", 0)?;
        int("betelgeuse_soul", 0)?;
        int("monster_attack_element", 0)?;
        let calculation = self
            .calculate_combat_resolved(
                CombatRequest {
                    character: CharacterRequest {
                        build: &build,
                        base_level: level("base_level")?,
                        job_level: level("job_level")?,
                        base_stats: StatVector(STAT_KEYS.map(|key| i128::from(stat(key)))),
                        include_job_bonus: flag("include_job_bonus", true)?,
                        hp: pool("mhp", "hp_percent")?,
                        sp: pool("msp", "sp_percent")?,
                        use_logout_values: flag("use_logout_hpsp", false)?,
                        selected_buffs: &d.selected_buffs,
                        notes: &d.slot_notes,
                        attack_selections: &d.attack_selections,
                        dynamic_skills: &d.dynamic_skills,
                        rune,
                        target: None,
                        traced,
                    },
                    custom_target: None,
                    skills: &skills,
                    modifiers,
                },
                &extras,
                rules,
                battle,
                mdefc,
            )
            .map_err(ProjectCalculationError::Combat)?;
        let mut diagnostics = d
            .dormant_attachments
            .iter()
            .map(|a| ProjectDiagnostic::DormantAttachment {
                slot: a.slot,
                socket: a.socket,
                requires_review: a.requires_review,
            })
            .collect::<Vec<_>>();
        diagnostics.extend(
            d.migration_corrections
                .iter()
                .map(|_| ProjectDiagnostic::MigrationCorrection),
        );
        for a in &calculation.character.special_effects.legacy_attachments {
            match a.state {
                LegacyAttachmentState::SourceProgramMissing => {
                    diagnostics.push(ProjectDiagnostic::MissingLegacyProgram {
                        slot: a.selection.slot,
                        socket: a.selection.socket,
                        item: a.selection.item.get(),
                    })
                }
                LegacyAttachmentState::DormantHost => {
                    diagnostics.push(ProjectDiagnostic::DormantConfirmedAttachment {
                        slot: a.selection.slot,
                        socket: a.selection.socket,
                    })
                }
                _ => {}
            }
        }
        if c.contains_key("monster_attack_element") || c.contains_key("monster") {
            diagnostics.push(ProjectDiagnostic::IncomingDamageNotCalculated);
        }
        let e = &calculation.character.effects;
        let count = e
            .character
            .loadout
            .effects
            .reports
            .iter()
            .chain(&e.auxiliary.slot_reports)
            .chain(&e.auxiliary.skill_reports)
            .chain(&e.buffs.selected)
            .chain(&e.buffs.passive)
            .chain(&e.buffs.deferred)
            .map(|r| r.diagnostics.len())
            .sum::<usize>();
        if count != 0 {
            diagnostics.push(ProjectDiagnostic::EffectDiagnostics { count });
        }
        Ok(ProjectCalculation {
            calculation,
            target_source,
            diagnostics,
        })
    }
}
