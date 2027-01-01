//! Translate normalized editor inputs into a request-local, typed combat request.
use super::{
    input::{
        fields, flag, integer, invalid, invalid_scenario, map, number, stable_id, ProjectEvidence,
        STAT_KEYS,
    },
    ProjectCalculationError, ProjectSkillSelection, ProjectTargetSource, Result,
};
use crate::{
    attack::BattleTarget,
    buffs::BuffId,
    character::CharacterRequest,
    combat::{
        CombatError, CombatScenario, DamageModifiers, ResolvedBattleTarget, ResolvedCombatRequest,
        SkillUse, SkillWeights,
    },
    core::calculation::movement::{Debuff, MovementState},
    damage::SpecialDamage,
    io::{
        project_json::{NativeProject, StoredId},
        runtime_catalog::RuntimeCatalog,
    },
    loadout::SlotNote,
    monster::Monster,
    rune_rules::RuneSelection,
    skill_rules::SkillRuleCatalog,
    special::CharacterExtras,
    stats::StatVector,
    status::PoolInput,
    trigger_rules::AttackSelection,
    Build, Id, SkillId,
};
use serde_json::Value;
use std::{borrow::Cow, num::NonZeroU64};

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
            "monster_base_atk",
            "monster_f_matk",
            "monster_c_matk",
            "monster_base_matk",
            "monster_LUK",
            "raw_luck",
            "agility",
            "flee",
            // Legacy Python lookup snapshots retain query provenance and
            // display-only stats. Preserve them at the IO boundary; they
            // are not combat inputs and must never trigger a network read.
            "api_server",
            "api_language",
            "sprite_url",
            "monster_stats",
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
                return Err(invalid_scenario(
                    "saved_target_identity_mismatch",
                    "target",
                    "target/saved monster ID mismatch",
                ));
            }
            if resolved.is_some_and(|m| m.id() != build.target) {
                return Err(invalid_scenario(
                    "resolved_target_identity_mismatch",
                    "target",
                    "target/resolved monster ID mismatch",
                ));
            }
            if manual && (snapshot_id == i64::from(id.get()) || resolved.is_some()) {
                ProjectTargetSource::SavedOfficial(id.get())
            } else if !manual {
                let m = resolved.ok_or_else(|| {
                    invalid_scenario(
                        "target_source_unavailable",
                        "target",
                        "target requires resolved monster data",
                    )
                })?;
                return Ok((
                    BattleTarget::try_from(m)
                        .map_err(|message| invalid_scenario("invalid_target", "target", message))?,
                    m.mdef_before as f64,
                    ProjectTargetSource::ResolvedOfficial(id.get()),
                ));
            } else {
                return Err(invalid_scenario(
                    "target_source_identity_required",
                    "target",
                    "target requires matching source identity",
                ));
            }
        }
        _ => {
            return Err(invalid_scenario(
                "invalid_target_identity",
                "target",
                "target identity",
            ))
        }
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

pub(super) struct PreparedProject<'a> {
    pub(super) build: Build,
    pub(super) evidence: ProjectEvidence,
    pub(super) extras: CharacterExtras,
    pub(super) target: ResolvedBattleTarget,
    pub(super) target_source: ProjectTargetSource,
    pub(super) scenario: CombatScenario,
    pub(super) incoming_element: Option<u32>,
    pub(super) base_level: u16,
    pub(super) job_level: u16,
    pub(super) movement: MovementState,
    pub(super) region: &'a str,
    base_stats: StatVector,
    include_job_bonus: bool,
    hp: PoolInput,
    sp: PoolInput,
    use_logout_values: bool,
    pub(super) selected_buffs: Cow<'a, [BuffId]>,
    notes: &'a [SlotNote],
    attack_selections: &'a [AttackSelection],
    pub(super) dynamic_skills: Cow<'a, [u32]>,
    rune: Option<RuneSelection>,
    skills: Vec<SkillUse<'a>>,
    modifiers: DamageModifiers,
}

impl PreparedProject<'_> {
    pub(super) fn request(&self, traced: bool) -> ResolvedCombatRequest<'_> {
        ResolvedCombatRequest {
            character: CharacterRequest {
                build: &self.build,
                base_level: self.base_level,
                job_level: self.job_level,
                base_stats: self.base_stats,
                include_job_bonus: self.include_job_bonus,
                hp: self.hp,
                sp: self.sp,
                use_logout_values: self.use_logout_values,
                selected_buffs: &self.selected_buffs,
                notes: self.notes,
                attack_selections: self.attack_selections,
                dynamic_skills: &self.dynamic_skills,
                rune: self.rune,
                target: None,
                traced,
            },
            target: self.target.clone(),
            skills: &self.skills,
            modifiers: self.modifiers,
        }
    }
}

impl RuntimeCatalog {
    pub(super) fn prepare_project<'a>(
        &self,
        project: &'a NativeProject,
        resolved: Option<&Monster>,
        rules: &SkillRuleCatalog,
        selections: Option<&[ProjectSkillSelection]>,
    ) -> Result<PreparedProject<'a>> {
        let normalized = self.normalize_project(project)?;
        let build = normalized.build;
        let d = &project.details;
        let mut extras = CharacterExtras::try_from(d).map_err(ProjectCalculationError::Invalid)?;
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
        let movement: MovementState = c
            .get("movement")
            .map(|v| crate::io::combat_fields::read_movement(v).map_err(|_| invalid("movement")))
            .transpose()?
            .unwrap_or_default();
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
        let current_id = d
            .attack_skill
            .as_ref()
            .map(|id| stable_id(id, "attack_skill").map(SkillId))
            .transpose()?;
        let uses_current = current_id
            .as_ref()
            .is_some_and(|id| selections.is_none_or(|rows| rows.iter().any(|row| &row.id == id)));
        let current_element = if !uses_current
            || flag("attack_element_auto", false)?
            || c.get("attack_element").is_none_or(Value::is_null)
        {
            None
        } else {
            Some(u32::try_from(int("attack_element", 0)?).map_err(|_| invalid("attack_element"))?)
        };
        let current_formula = d
            .formula_override
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        if current_id.is_none() && (d.attack_level.is_some() || current_formula.is_some()) {
            return Err(invalid_scenario(
                "invalid_attack_selection",
                "selected_skills",
                "attack selection",
            ));
        }
        let skill_weights = if selections.map_or(current_id.is_some(), |rows| !rows.is_empty()) {
            SkillWeights {
                weapon: weight("weapon")?,
                cart: weight("cart")?,
                shield: weight("shield")?,
            }
        } else {
            SkillWeights::default()
        };
        let skill_use = |id: SkillId, level, override_element: Option<u32>| {
            let current = current_id.as_ref() == Some(&id);
            SkillUse {
                id,
                level,
                element_override: override_element.or(if current { current_element } else { None }),
                formula_override: if current { current_formula } else { None },
                weights: skill_weights,
            }
        };
        let mut skills = Vec::new();
        if let Some(selections) = selections {
            for selected in selections {
                skills.push(skill_use(
                    selected.id.clone(),
                    selected.level,
                    selected.element_override,
                ));
            }
        } else if let Some(id) = current_id.clone() {
            let rule = rules.get(&id).ok_or_else(|| {
                ProjectCalculationError::Combat(CombatError::missing_rule(&id, rules))
            })?;
            skills.push(skill_use(
                id,
                d.attack_level.unwrap_or(rule.spec().max_level),
                None,
            ));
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
        // Explicit placement policy; it never changes the effect engine.
        extras.placement_mode = if flag("editor_force_search", false)? {
            crate::legality::PlacementMode::Forced
        } else {
            crate::legality::PlacementMode::Strict
        };
        // Presentation/provenance controls are not extra formula operands.
        flag("hpsp_input_widget", false)?;
        int("betelgeuse_def", 0)?;
        int("betelgeuse_soul", 0)?;
        let incoming_element = u32::try_from(int("monster_attack_element", 0)?).ok();
        // Only explicit raw target evidence is eligible for probability.
        // Legacy scaled LUK/default values are never promoted into evidence.
        let snapshot = c.get("monster").and_then(|v| v.as_object());
        let observed = |key: &str| {
            snapshot
                .and_then(|m| m.get(key))
                .and_then(|v| v.as_u64())
                .filter(|n| *n <= 1_000_000)
                .map(|n| n as u32)
        };
        let optional = |key: &str| {
            c.get(key).and_then(|v| {
                if v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()) {
                    return None;
                }
                number(Some(v), 0.0, key)
                    .ok()
                    .filter(|n| (0.0..=1_000_000.0).contains(n))
            })
        };
        use crate::core::calculation::accuracy::{EnemyCriticalRequirement, EnemyFlee};
        let explicit_flee = optional("enemy_flee");
        let explicit_cri = optional("enemy_required_cri");
        let raw_luck = if c.contains_key("enemy_luck") {
            optional("enemy_luck")
        } else {
            resolved
                .and_then(|m| m.raw_luck)
                .or_else(|| observed("raw_luck"))
                .map(f64::from)
        };
        let enemy_flee = if c.contains_key("enemy_flee") {
            explicit_flee.map(|flee| EnemyFlee::Explicit { flee })
        } else {
            resolved
                .and_then(|m| m.flee)
                .or_else(|| observed("flee"))
                .map(|flee| EnemyFlee::Explicit {
                    flee: f64::from(flee),
                })
                .or_else(|| {
                    let level = resolved
                        .and_then(|m| u32::try_from(m.level).ok())
                        .or_else(|| observed("level"))?;
                    let agility = resolved
                        .and_then(|m| m.agility)
                        .or_else(|| observed("agility"))?;
                    Some(EnemyFlee::MonsterStats { level, agility })
                })
        };
        let scenario = CombatScenario {
            enemy_flee,
            enemy_critical_requirement: explicit_cri
                .map(|required_cri| EnemyCriticalRequirement::Explicit { required_cri })
                .or_else(|| raw_luck.map(|luck| EnemyCriticalRequirement::MonsterLuck { luck })),
            target_conditions: c
                .get("target_conditions")
                .filter(|v| !v.is_null())
                .map(|v| {
                    crate::io::combat_fields::read_target_conditions(v)
                        .map_err(|_| invalid("target_conditions"))
                })
                .transpose()?
                .unwrap_or_default(),
        };
        // An explicit Quagmire state removes temporary skill effects even
        // when an imported/saved project still records the old selection.
        // Do not change the stored draft or permanent equipment sources.
        let (selected_buffs, dynamic_skills) = if movement.debuff == Debuff::Quagmire {
            let cancelled: std::collections::HashSet<_> = self
                .buffs
                .displays()
                .filter(|buff| {
                    buff.skill_ids
                        .iter()
                        .any(|&id| movement.debuff.cancels_skill_buff(id))
                })
                .map(|buff| buff.id)
                .collect();
            (
                Cow::Owned(
                    d.selected_buffs
                        .iter()
                        .copied()
                        .filter(|id| !cancelled.contains(id))
                        .collect(),
                ),
                Cow::Owned(
                    d.dynamic_skills
                        .iter()
                        .copied()
                        .filter(|&id| !movement.debuff.cancels_skill_buff(id))
                        .collect(),
                ),
            )
        } else {
            (
                Cow::Borrowed(d.selected_buffs.as_slice()),
                Cow::Borrowed(d.dynamic_skills.as_slice()),
            )
        };
        // Preserve the original order of validation of character controls.
        Ok(PreparedProject {
            target: ResolvedBattleTarget {
                id: build.target.clone(),
                battle,
                mdefc,
            },
            build,
            evidence: normalized.evidence,
            extras,
            target_source,
            scenario,
            incoming_element,
            base_level: level("base_level")?,
            job_level: level("job_level")?,
            movement,
            region: &project.region,
            base_stats: StatVector(STAT_KEYS.map(|key| i128::from(stat(key)))),
            include_job_bonus: flag("include_job_bonus", true)?,
            hp: pool("mhp", "hp_percent")?,
            sp: pool("msp", "sp_percent")?,
            use_logout_values: flag("use_logout_hpsp", false)?,
            selected_buffs,
            notes: &d.slot_notes,
            attack_selections: &d.attack_selections,
            dynamic_skills,
            rune,
            skills,
            modifiers,
        })
    }
}
