//! Shared typed outgoing combat facade. Character evaluation runs once,
//! then each skill uses the same attack, formula, damage and timing engines.
use crate::{
    attack::{calculate_attack_base, AttackBase, AttackInputs, BattleTarget},
    character::{CharacterCalculation, CharacterError, CharacterRequest},
    core::calculation::catalog::CalculationCatalog,
    core::calculation::diagnostics::InputFault,
    damage::{SpecialDamage, TargetDamage},
    item_metadata::{ItemField, ItemKind, ItemMetadata},
    skill_rules::{
        compile_skill_formula, FormulaValues, Projectile, SkillDamage, SkillDamageEnvironment,
        SkillPlan, SkillRuleCatalog,
    },
    special::CharacterExtras,
    stats::Stat,
    timing::{calculate_skill_timing, SkillTiming},
    Id, SkillId,
};

#[derive(Clone, Copy, Debug)]
pub struct CustomTarget {
    pub id: u128,
    pub battle: BattleTarget,
    pub mdefc: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SkillWeights {
    pub weapon: i128,
    pub cart: i128,
    pub shield: i128,
}

pub struct SkillUse<'a> {
    pub id: SkillId,
    pub level: u16,
    pub element_override: Option<u32>,
    pub formula_override: Option<&'a str>,
    pub weights: SkillWeights,
}

#[derive(Clone, Copy, Debug)]
pub struct DamageModifiers {
    pub multiplier_percent: f64,
    pub betelgeuse_reduction_percent: f64,
    pub special: SpecialDamage,
}
impl Default for DamageModifiers {
    fn default() -> Self {
        Self {
            multiplier_percent: 100.0,
            betelgeuse_reduction_percent: 0.0,
            special: SpecialDamage::default(),
        }
    }
}

pub struct CombatRequest<'a> {
    pub character: CharacterRequest<'a>,
    /// For a custom target, CharacterRequest.target must be absent and
    /// Build.target must carry this exact custom ID.
    pub custom_target: Option<CustomTarget>,
    pub skills: &'a [SkillUse<'a>],
    pub modifiers: DamageModifiers,
}

/// A typed, explicitly resolved scenario for server/desktop callers. The
/// adapter owns provenance; Core verifies the identity and numeric bounds.
/// Unlike CombatRequest, an empty selection is a valid status-only request.
pub struct ResolvedCombatRequest<'a> {
    pub character: CharacterRequest<'a>,
    pub target: ResolvedBattleTarget,
    pub skills: &'a [SkillUse<'a>],
    pub modifiers: DamageModifiers,
}
/// Request-local conditions; callers must explicitly supply enemy flee evidence.
#[derive(Clone, Debug, Default)]
pub struct CombatScenario {
    pub enemy_flee: Option<crate::core::calculation::accuracy::EnemyFlee>,
    pub enemy_critical_requirement:
        Option<crate::core::calculation::accuracy::EnemyCriticalRequirement>,
    pub target_conditions: Vec<crate::skill_rules::TargetCondition>,
}

#[derive(Clone, Debug)]
pub struct ResolvedBattleTarget {
    pub id: Option<crate::MonsterId>,
    pub battle: BattleTarget,
    pub mdefc: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkillFailure {
    UnknownRule,
    IncompleteRuleSource,
    InvalidLevel,
    InvalidElement,
    AttackBase,
    Formula,
    Plan,
    Damage,
}
impl SkillFailure {
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownRule => "unknown_damage_rule",
            Self::IncompleteRuleSource => "incomplete_skill_rule_source",
            Self::InvalidLevel => "invalid_selected_skill_level",
            Self::InvalidElement => "invalid_skill_attack_element",
            Self::AttackBase => "attack_base_failed",
            Self::Formula => "skill_formula_invalid",
            Self::Plan => "skill_plan_failed",
            Self::Damage => "skill_damage_failed",
        }
    }
}
#[derive(Debug)]
pub enum CombatError {
    Character(CharacterError),
    Input(InputFault),
    Skill {
        id: SkillId,
        kind: SkillFailure,
        reason: String,
    },
}
impl std::fmt::Display for CombatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Character(error) => error.fmt(f),
            Self::Input(reason) => reason.fmt(f),
            Self::Skill { id, reason, .. } => write!(f, "skill {id:?}: {reason}"),
        }
    }
}
impl std::error::Error for CombatError {}
impl CombatError {
    pub(crate) fn missing_rule(id: &SkillId, rules: &SkillRuleCatalog) -> Self {
        let (kind, reason) = rules
            .source_gap(id)
            .map_or((SkillFailure::UnknownRule, "unknown damage rule"), |gap| {
                (SkillFailure::IncompleteRuleSource, gap.description())
            });
        Self::Skill {
            id: id.clone(),
            kind,
            reason: rules
                .reviewed_coverage(id)
                .map_or_else(|| reason.into(), |coverage| coverage.detail.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", content = "reason", rename_all = "snake_case")]
pub enum TimingUnavailable {
    CustomSkill,
    MissingSkill,
    Source(String),
    Calculation(&'static str),
}

#[derive(Debug)]
pub struct SkillCalculation {
    pub id: SkillId,
    pub level: u16,
    pub inputs: AttackInputs,
    pub attack: AttackBase,
    pub plan: SkillPlan,
    pub damage: SkillDamage,
    pub timing: Result<SkillTiming, TimingUnavailable>,
    pub reviewed_coverage: Option<crate::skill_rules::ReviewedSkillCoverage>,
    pub sp_cost: Result<
        crate::core::calculation::resources::SkillSpCost,
        crate::core::calculation::resources::SpCostUnavailable,
    >,
    /// One result for each actual planned segment, including mixed attacks.
    pub segment_critical_probability: Vec<
        Result<
            crate::core::calculation::accuracy::SkillCriticalProbability,
            crate::core::calculation::accuracy::HitUnavailable,
        >,
    >,
    pub physical_hit: Result<
        crate::core::calculation::accuracy::PhysicalHitRate,
        crate::core::calculation::accuracy::HitUnavailable,
    >,
}

#[derive(Debug)]
pub struct CombatCalculation {
    pub character: CharacterCalculation,
    pub skills: Vec<SkillCalculation>,
    pub accuracy: crate::core::calculation::accuracy::AccuracyProfile,
    pub raw_cri: f64,
    pub cri_weapon_multiplier: f64,
    pub critical_probability: Result<
        crate::core::calculation::accuracy::CriticalProbability,
        crate::core::calculation::accuracy::HitUnavailable,
    >,
    pub normal_hit: Result<
        crate::core::calculation::accuracy::PhysicalHitRate,
        crate::core::calculation::accuracy::HitUnavailable,
    >,
    pub double_hit: Result<
        crate::core::calculation::accuracy::PhysicalHitRate,
        crate::core::calculation::accuracy::HitUnavailable,
    >,
}

impl CombatCalculation {
    /// Missing optional timing is not incomplete damage/character coverage.
    pub fn complete(&self) -> bool {
        self.character.complete()
    }
    /// Optional capability issues are separate from legacy damage/effect
    /// completeness, so adding an optional accuracy source does not alter
    /// the frozen oracle or old ROC/export admission.
    pub fn capability_issues(&self) -> Vec<crate::core::calculation::diagnostics::Issue> {
        use crate::core::calculation::diagnostics::{skill_id, Impact, Issue, Severity};
        use crate::core::calculation::{
            accuracy::HitUnavailable as H, resources::SpCostUnavailable as S,
        };
        let mut issues = Vec::new();
        let mut append = |code, field, skill: Option<&SkillId>, message: Option<String>| {
            let mut issue = Issue::new(code, Severity::Warning, Impact::Unavailable, field);
            issue.location.skill_id = skill.map(skill_id);
            issue.message = message;
            issues.push(issue);
        };
        if let Err(reason) = &self.normal_hit {
            append(reason.code(), "enemy_flee", None, None);
        }
        if let Err(reason) = &self.critical_probability {
            append(reason.code(), "enemy_critical_requirement", None, None);
        }
        for skill in &self.skills {
            if let Err(reason) = &skill.physical_hit {
                if !matches!(reason, H::NotPhysical | H::MissingEnemyFlee) {
                    append(reason.code(), "physical_hit", Some(&skill.id), None);
                }
            }
            // Multiple repeated hits must not duplicate the same warning.
            let mut critical_issues = Vec::new();
            for reason in skill
                .segment_critical_probability
                .iter()
                .filter_map(|r| r.as_ref().err())
            {
                if !matches!(reason, H::NotCritical | H::MissingEnemyCriticalRequirement)
                    && !critical_issues.contains(reason)
                {
                    critical_issues.push(*reason);
                    append(
                        reason.code(),
                        "skill_critical_probability",
                        Some(&skill.id),
                        None,
                    );
                }
            }
            if let Err(reason) = &skill.sp_cost {
                let code = match reason {
                    S::CustomSkill => "custom_skill_sp_cost_unavailable",
                    S::MissingLevel => "missing_skill_sp_cost_level",
                    S::Source(_) => "skill_sp_cost_source_unavailable",
                    S::DynamicConsumption => "dynamic_skill_sp_consumption",
                    S::InvalidNumeric => "invalid_skill_sp_cost",
                };
                append(
                    code,
                    "sp_cost",
                    Some(&skill.id),
                    if let S::Source(detail) = reason {
                        Some(detail.clone())
                    } else {
                        None
                    },
                );
            }
            if let Some(coverage) = &skill.reviewed_coverage {
                use crate::skill_rules::ReviewedSkillStatus::*;
                match coverage.status {
                    ReferenceSupported | ConfirmedCorrection => {}
                    PartialRule => append(
                        "partial_skill_rule",
                        "skill_rule",
                        Some(&skill.id),
                        Some(coverage.detail.clone()),
                    ),
                    SourceConflict => append(
                        "skill_rule_source_conflict",
                        "skill_rule",
                        Some(&skill.id),
                        Some(coverage.detail.clone()),
                    ),
                    FormulaUnconfirmed => append(
                        "unconfirmed_skill_formula",
                        "skill_rule",
                        Some(&skill.id),
                        Some(coverage.detail.clone()),
                    ),
                }
            }
        }
        issues
    }
    pub fn issues(&self) -> Vec<crate::core::calculation::diagnostics::Issue> {
        let mut issues = self.character.issues();
        issues.extend(self.skills.iter().filter_map(|skill| {
            skill
                .timing
                .as_ref()
                .err()
                .map(|reason| reason.issue(&skill.id))
        }));
        issues
    }
}

impl CalculationCatalog<'_> {
    pub fn calculate_combat(
        &self,
        request: CombatRequest<'_>,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculate_combat_with_rules(request, self.skill_rules)
    }

    /// A caller-owned immutable overlay supports adding, replacing and
    /// removing rules, including the custom skill editor. No global mutation.
    pub fn calculate_combat_with_rules(
        &self,
        request: CombatRequest<'_>,
        rules: &SkillRuleCatalog,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculate_combat_with_extras(request, &CharacterExtras::default(), rules)
    }

    /// The IO adapter can supply typed special occurrences and a compiled
    /// skill overlay together; both use the same character and damage path.
    pub fn calculate_combat_with_extras(
        &self,
        request: CombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
    ) -> Result<CombatCalculation, CombatError> {
        use CombatError as E;
        let build = request.character.build;
        let (target, mdefc) = match (
            build.target.as_ref(),
            request.character.target,
            request.custom_target,
        ) {
            (Some(id), Some(monster), None) if monster.id().as_ref() == Some(id) => (
                BattleTarget::try_from(monster)
                    .map_err(|msg| E::Input(InputFault::new("invalid_target", "target", msg)))?,
                monster.mdef_before as f64,
            ),
            (Some(id), None, Some(custom)) if id.0 == Id::Custom(custom.id) => {
                (custom.battle, custom.mdefc)
            }
            _ => {
                return Err(E::Input(InputFault::new(
                    "target_identity_mismatch",
                    "target",
                    "unresolved or mismatched combat target ID",
                )))
            }
        };
        if request.skills.is_empty() {
            return Err(E::Input(InputFault::new(
                "missing_selected_skill",
                "selected_skills",
                "select at least one damage skill",
            )));
        }
        self.calculate_combat_resolved(request, extras, rules, target, mdefc)
    }

    /// Typed request for a manual or already-resolved target. No project
    /// serialization is required. The caller cannot mix target identities.
    pub fn calculate_resolved_combat(
        &self,
        request: ResolvedCombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculate_resolved_combat_with_scenario(
            request,
            extras,
            rules,
            &CombatScenario::default(),
        )
    }

    pub fn calculate_resolved_combat_with_scenario(
        &self,
        request: ResolvedCombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
        scenario: &CombatScenario,
    ) -> Result<CombatCalculation, CombatError> {
        if request.character.target.is_some() || request.character.build.target != request.target.id
        {
            return Err(CombatError::Input(InputFault::new(
                "target_identity_mismatch",
                "target",
                "unresolved or mismatched combat target ID",
            )));
        }
        self.calculate_combat_scenario(
            CombatRequest {
                character: request.character,
                custom_target: None,
                skills: request.skills,
                modifiers: request.modifiers,
            },
            extras,
            rules,
            request.target.battle,
            request.target.mdefc,
            scenario,
        )
    }

    /// The project adapter resolves the persisted target's provenance before
    /// entering this shared pipeline. An empty skill list computes status only.
    pub(crate) fn calculate_combat_resolved(
        &self,
        request: CombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
        target: BattleTarget,
        mdefc: f64,
    ) -> Result<CombatCalculation, CombatError> {
        let scenario = request
            .character
            .target
            .map_or_else(CombatScenario::default, |monster| {
                use crate::core::calculation::accuracy::{EnemyCriticalRequirement, EnemyFlee};
                CombatScenario {
                    enemy_flee: monster
                        .flee
                        .map(|flee| EnemyFlee::Explicit {
                            flee: f64::from(flee),
                        })
                        .or_else(|| {
                            Some(EnemyFlee::MonsterStats {
                                level: u32::try_from(monster.level).ok()?,
                                agility: monster.agility?,
                            })
                        }),
                    enemy_critical_requirement: monster.raw_luck.map(|luck| {
                        EnemyCriticalRequirement::MonsterLuck {
                            luck: f64::from(luck),
                        }
                    }),
                    target_conditions: Vec::new(),
                }
            });
        self.calculate_combat_scenario(request, extras, rules, target, mdefc, &scenario)
    }

    fn calculate_combat_scenario(
        &self,
        request: CombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
        target: BattleTarget,
        mdefc: f64,
        scenario: &CombatScenario,
    ) -> Result<CombatCalculation, CombatError> {
        use crate::core::calculation::{accuracy, resources};
        use CombatError as E;
        let build = request.character.build;
        let modifiers = request.modifiers;
        if target.element >= 10
            || !(1..=4).contains(&target.element_level)
            || target.size > 2
            || target.class > 2
            || (target.race > 11 && target.race != 9999)
            || [
                target.def,
                target.defc,
                target.mdef,
                target.res,
                target.mres,
                target.luk,
                mdefc,
                modifiers.multiplier_percent,
                modifiers.betelgeuse_reduction_percent,
            ]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(E::Input(InputFault::new(
                "invalid_target_or_modifier",
                "target",
                "invalid combat target or modifier",
            )));
        }
        let base_level = request.character.base_level;
        let job_level = request.character.job_level;
        let character = self
            .calculate_character_for_target(request.character, i64::from(target.element), extras)
            .map_err(E::Character)?;
        let effects = &character.effects.effects;
        let stats = character.effects.character.final_stats;
        let accuracy = accuracy::AccuracyProfile::from_character(
            base_level,
            stats.total,
            effects,
            character.right_weapon.class,
            &character.enabled_skills,
        );

        let critical = crate::attack::critical_factors(
            base_level,
            stats.total,
            character.right_weapon.class,
            target,
            effects,
        );

        let metadata = |slot| -> Result<Option<&ItemMetadata>, E> {
            let Some(piece) = build.equipment.iter().find(|p| p.slot == slot) else {
                return Ok(None);
            };
            match piece.item.0 {
                Id::Official(id) => self
                    .programs
                    .item_metadata(id.get())
                    .map(Some)
                    .map_err(|_| {
                        E::Input(InputFault::new(
                            "unresolved_equipment_metadata",
                            "equipment",
                            "unresolved equipment metadata",
                        ))
                    }),
                Id::Custom(_) => Err(E::Input(InputFault::new(
                    "unresolved_custom_equipment_metadata",
                    "equipment",
                    "unresolved custom equipment metadata",
                ))),
            }
        };
        // Categorical item fields, not aggregated numeric effects.
        let element = |meta: &ItemMetadata, field| {
            meta.value(field)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|v| *v < 10)
        };
        let weapon = metadata(4)?
            .filter(|m| m.kind == ItemKind::MeleeWeapon)
            .and_then(|m| element(m, ItemField::WeaponElement));
        let projectile = metadata(110)?.and_then(|m| {
            let value = element(m, ItemField::ProjectileElement)?;
            match m.kind {
                ItemKind::Ammo => Some(Projectile::Ammo(value)),
                ItemKind::Cannonball => Some(Projectile::Cannonball(value)),
                _ => None,
            }
        });

        let mut skills = Vec::with_capacity(request.skills.len());
        for skill in request.skills {
            let error = |kind, reason: String| E::Skill {
                kind,
                id: skill.id.clone(),
                reason,
            };
            let rule = rules
                .get(&skill.id)
                .ok_or_else(|| E::missing_rule(&skill.id, rules))?;
            // A damage selection is not a learned occupation skill. The
            // original also permits max-level simulation independently.
            if skill.level == 0 || skill.level > rule.spec().max_level {
                return Err(error(
                    SkillFailure::InvalidLevel,
                    "invalid selected skill level".into(),
                ));
            }
            let attack_element =
                rule.spec()
                    .resolve_attack_element(weapon, projectile, skill.element_override);
            if attack_element >= 10 {
                return Err(error(
                    SkillFailure::InvalidElement,
                    "invalid attack element".into(),
                ));
            }
            let inputs = AttackInputs {
                base_level,
                stats: stats.total,
                right: character.right_weapon,
                left: character.left_weapon,
                target,
                attack_element,
                bypass: rule.spec().bypass(),
            };
            let attack =
                calculate_attack_base(self.combat_tables, inputs, effects, &character.used_skills)
                    .map_err(|e| error(SkillFailure::AttackBase, e.into()))?;
            let ctx = FormulaValues {
                stats,
                base_level,
                job_level,
                skill_level: skill.level,
                max_hp: character.status.hp.maximum,
                max_sp: character.status.sp.maximum,
                current_hp: character.status.hp.current,
                current_sp: character.status.sp.current,
                weapon_weight: skill.weights.weapon,
                cart_weight: skill.weights.cart,
                shield_weight: skill.weights.shield,
                weapon_level: character.right_weapon.level,
                left_refine: character.left_weapon.refine,
            }
            .context(
                &attack,
                &character.enabled_skills,
                &character.used_skills,
                character.right_weapon.class,
                target.size,
            );
            let formula = skill
                .formula_override
                .map(compile_skill_formula)
                .transpose()
                .map_err(|e| error(SkillFailure::Formula, e))?;
            let plan = rule
                .plan_with_target_conditions(
                    &skill.id,
                    &ctx,
                    target.race,
                    attack_element,
                    formula.as_ref(),
                    &scenario.target_conditions,
                )
                .map_err(|e| error(SkillFailure::Plan, e))?;
            let damage = plan
                .calculate(&SkillDamageEnvironment {
                    tables: self.combat_tables,
                    inputs,
                    base: &attack,
                    effects,
                    target_damage: TargetDamage {
                        mdefc,
                        damage_multiplier_percent: modifiers.multiplier_percent,
                        betelgeuse_reduction_percent: modifiers.betelgeuse_reduction_percent,
                    },
                    special: modifiers.special,
                    learned: &character.enabled_skills,
                    used: &character.used_skills,
                })
                .map_err(|e| error(SkillFailure::Damage, e))?;
            let timing = match skill.id.0 {
                Id::Custom(_) => Err(TimingUnavailable::CustomSkill),
                Id::Official(id) => self
                    .source
                    .skill_timing(id.get())
                    .map_err(|e| TimingUnavailable::Source(e.to_owned()))
                    .and_then(|base| base.ok_or(TimingUnavailable::MissingSkill))
                    .and_then(|base| {
                        calculate_skill_timing(
                            effects,
                            id.get(),
                            skill.level,
                            base,
                            stats.total.get(Stat::Dex) as f64,
                            stats.total.get(Stat::Int) as f64,
                        )
                        .map_err(TimingUnavailable::Calculation)
                    }),
            };
            let sp_cost = match skill.id.0 {
                Id::Custom(_) => Err(resources::SpCostUnavailable::CustomSkill),
                Id::Official(id) => self
                    .source
                    .skill_sp_cost(id.get(), skill.level)
                    .map_err(|e| resources::SpCostUnavailable::Source(e.to_owned()))
                    .and_then(|base| base.ok_or(resources::SpCostUnavailable::MissingLevel))
                    .and_then(|base| resources::calculate_skill_sp_cost(effects, id.get(), base)),
            };
            let physical_hit = if plan
                .segments
                .iter()
                .any(|segment| segment.input.kind != crate::damage::AttackKind::Magic)
            {
                match skill.id.0 {
                    Id::Official(id) => accuracy.resolve(
                        scenario.enemy_flee,
                        self.accuracy_rules.skill_adjustment_with_support(
                            id.get(),
                            skill.level,
                            &character.enabled_skills,
                        ),
                    ),
                    Id::Custom(_) => Err(accuracy::HitUnavailable::UnknownSkillCorrection),
                }
            } else {
                Err(accuracy::HitUnavailable::NotPhysical)
            };
            let segment_critical_probability = plan
                .segments
                .iter()
                .map(|segment| {
                    if segment.input.kind != crate::damage::AttackKind::Physical
                        || segment.input.critical_hit <= 0.0
                    {
                        return Err(accuracy::HitUnavailable::NotCritical);
                    }
                    let adjustment = match skill.id.0 {
                        Id::Official(id) => self.accuracy_rules.skill_critical_adjustment(id.get()),
                        Id::Custom(_) => None,
                    }
                    .ok_or(accuracy::HitUnavailable::UnknownSkillCriticalCorrection)?;
                    accuracy::skill_critical_probability(
                        critical.raw(),
                        critical.weapon_multiplier,
                        scenario.enemy_critical_requirement,
                        adjustment,
                    )
                })
                .collect();
            skills.push(SkillCalculation {
                id: skill.id.clone(),
                level: skill.level,
                inputs,
                attack,
                plan,
                damage,
                timing,
                reviewed_coverage: rules.reviewed_coverage(&skill.id).cloned(),
                sp_cost,
                segment_critical_probability,
                physical_hit,
            });
        }

        // Accuracy metadata is optional. The legacy attack trace retains
        // its original LUK behavior; never infer the new probability from
        // a possibly-placeholder LUK when the caller did not resolve it.
        let critical_probability = scenario
            .enemy_critical_requirement
            .ok_or(accuracy::HitUnavailable::MissingEnemyCriticalRequirement)
            .and_then(|enemy| {
                accuracy::critical_probability(critical.raw(), critical.weapon_multiplier, enemy)
            });
        Ok(CombatCalculation {
            character,
            skills,
            accuracy,
            raw_cri: critical.raw(),
            cri_weapon_multiplier: critical.weapon_multiplier,
            critical_probability,
            normal_hit: accuracy.normal(scenario.enemy_flee),
            double_hit: accuracy.double(scenario.enemy_flee),
        })
    }
}
