//! TWRO movement-delay evidence model. SP_SPEED observations are the primary
//! basis for the delay formula (not an official server formula). The actual
//! relative movement speed is the reciprocal of the integer delay. A client
//! description alone need not establish that delay or an interaction rule.
use crate::{
    buffs::{BuffCatalog, BuffId},
    special::SpecialEffects,
    Equipment, Id,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap},
    sync::OnceLock,
};

pub mod selection;

// Skill identities shared by calculation and the editor-facing selection policy.
const INCREASE_AGILITY: u32 = 29;
const WIND_WALK: u32 = 383;
const WHITESMITH_CART_BOOST: u32 = 387;
const CLOAKING_EXCEED: u32 = 2033;
const MADO: u32 = 2255;
const WIND_ELEMENTAL: u32 = 2459;
const GENETIC_CART_BOOST: u32 = 2478;
const MOVEMENT_JELLY: u64 = 12710;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Posture {
    #[default]
    Normal,
    Hiding,
    Cloaking,
    CloakingWall,
    CloakingExceed,
    Camouflage,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CartBoost {
    #[default]
    None,
    Whitesmith,
    Genetic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Mount {
    #[default]
    None,
    Standard,
    Wolf,
    Mado,
    MadoAcceleration,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Debuff {
    #[default]
    None,
    DecreaseAgility,
    Quagmire,
}

impl Debuff {
    /// TWRO Quagmire dispels the temporary Increase Agility skill buff.
    /// Equipment movement bonuses are deliberately not skill buffs.
    pub fn cancels_skill_buff(self, skill_id: u32) -> bool {
        self.cancelled_skill_ids().contains(&skill_id)
    }

    fn cancelled_skill_ids(self) -> &'static [u32] {
        match self {
            Self::Quagmire => &[INCREASE_AGILITY],
            _ => &[],
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetRule {
    anchor: u64,
    partners: Vec<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShadowRule {
    armor: u64,
    shoes: Vec<u64>,
    minimum_combined_refine: u16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PetRule {
    item: u64,
    intimacy: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillPreset {
    skill_id: u32,
    level: u16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementRules {
    schema_version: u32,
    region: String,
    source: String,
    base_delay: u16,
    minimum_delay: u16,
    buff_delay_reductions: HashMap<u32, u16>,
    genetic_cart_delay_reductions: [u16; 5],
    selected_buff_presets: HashMap<BuffId, SkillPreset>,
    mount_delay_reductions: HashMap<String, u16>,
    mado_delay_reductions: HashMap<String, u16>,
    debuff_delay_increases: HashMap<String, u16>,
    cart_penalty_per_missing_level: u16,
    agility_effect_items: Vec<u64>,
    unknown_rate_equipment: Vec<u64>,
    refine_agility: HashMap<u64, u8>,
    refine_unknown: HashMap<u64, u8>,
    agility_sets: Vec<SetRule>,
    unknown_sets: Vec<SetRule>,
    shadow_agility: ShadowRule,
    agility_pet: PetRule,
    movement_trigger_items: HashMap<crate::trigger_rules::TriggerId, u64>,
    unknown_skill_effects: Vec<u32>,
    unverified_activation_items: Vec<u64>,
}
impl MovementRules {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let rules: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let r = &rules;
        // Required keys are indexed by the fixed movement algorithm. Reject
        // impossible dimensions/rates before any calculation can see them.
        if r.schema_version != 1
            || r.region.trim().is_empty()
            || r.source.trim().is_empty()
            || r.base_delay == 0
            || r.minimum_delay == 0
            || r.minimum_delay > r.base_delay
            || [INCREASE_AGILITY, WIND_WALK, WHITESMITH_CART_BOOST]
                .iter()
                .any(|id| !r.buff_delay_reductions.contains_key(id))
            || ["standard", "wolf"]
                .iter()
                .any(|id| !r.mount_delay_reductions.contains_key(*id))
            || ["mado", "mado_acceleration"]
                .iter()
                .any(|id| !r.mado_delay_reductions.contains_key(*id))
            || ["decrease_agility", "quagmire"]
                .iter()
                .any(|id| !r.debuff_delay_increases.contains_key(*id))
            || r.buff_delay_reductions
                .values()
                .chain(r.genetic_cart_delay_reductions.iter())
                .chain(r.mount_delay_reductions.values())
                .any(|&v| v > 100)
            || r.mado_delay_reductions
                .values()
                .any(|&v| v >= 100 || u32::from(r.base_delay) * (100 - u32::from(v)) / 100 == 0)
        {
            return Err("invalid movement rules schema, required key, or delay".into());
        }
        let max_debuff = u64::from(
            r.debuff_delay_increases
                .values()
                .copied()
                .max()
                .unwrap_or_default(),
        );
        let max_penalty = 10 * u64::from(r.cart_penalty_per_missing_level);
        let max_delay = u64::from(r.base_delay) * (100 + max_debuff);
        let final_delay = (max_delay / 100).max(u64::from(r.minimum_delay)) * (100 + max_penalty);
        if max_penalty > u64::from(u16::MAX)
            || max_delay > i32::MAX as u64
            || final_delay > i32::MAX as u64
            || final_delay / 100 > u64::from(u16::MAX)
        {
            return Err("movement rules exceed supported delay bounds".into());
        }
        Ok(rules)
    }

    /// Stable trigger identity; adapter also verifies the source item.
    pub fn trigger_item(&self, id: crate::trigger_rules::TriggerId) -> Option<u64> {
        self.movement_trigger_items.get(&id).copied()
    }
    pub fn calculate(&self, req: MovementRequest<'_>) -> MovementReport {
        self.calculate_with_buff_levels(req, &std::collections::BTreeMap::new())
    }

    /// Status/caster level overrides affect movement without altering learned
    /// skill availability or the existing movement rules.
    pub fn calculate_with_buff_levels(
        &self,
        req: MovementRequest<'_>,
        levels: &std::collections::BTreeMap<BuffId, u16>,
    ) -> MovementReport {
        calculate_with_rules(self, req, levels)
    }
}

// Legacy direct API uses the reviewed default; RuntimeCatalog uses its own
// validated ruleset instead and never reads this fallback during a request.
fn legacy_rules() -> &'static MovementRules {
    static RULES: OnceLock<MovementRules> = OnceLock::new();
    RULES.get_or_init(|| {
        MovementRules::read(include_bytes!("../../../data/json/movement_rules.json"))
            .expect("validated legacy movement rules")
    })
}
pub fn movement_trigger_item(id: crate::trigger_rules::TriggerId) -> Option<u64> {
    legacy_rules().trigger_item(id)
}

/// Typed movement effects carried by the same catalog entry as other Buffs.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConsumableEvidence {
    Rrf,
    PlayerReport,
    Estimated,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields(serialize = "camelCase"),
    deny_unknown_fields
)]
pub enum BuffMovement {
    Consumable {
        item_id: u64,
        aliases: Vec<u64>,
        seconds: u32,
        delay_reduction: u16,
        evidence: ConsumableEvidence,
        source: String,
        unverified_cart_penalty: bool,
    },
    FixedSkill {
        skill_id: u32,
        level: u16,
        seconds: u32,
        delay_reduction: u16,
        source: String,
    },
    LearnedSkill {
        skill_id: u32,
        maximum: u16,
        delay_reductions: Vec<(u16, u16)>,
        source: String,
    },
    CastingSkill {
        skill_id: u32,
        maximum: u16,
        documented_percentages: Vec<(u16, u16)>,
        verified_delay_ms: Vec<(u16, u16)>,
        source: String,
    },
}
impl BuffMovement {
    pub(crate) fn validate(&self, items: &mut BTreeSet<u64>, skills: &[u32]) -> bool {
        let rate = |n| (1..=100).contains(&n);
        let valid_levels = |levels: &[(u16, u16)], max: u16| {
            let mut seen = BTreeSet::new();
            levels.iter().all(|(level, value)| {
                (1..=max).contains(level) && rate(*value) && seen.insert(*level)
            })
        };
        match self {
            Self::Consumable {
                item_id,
                aliases,
                seconds,
                delay_reduction,
                source,
                ..
            } => {
                *seconds > 0
                    && rate(*delay_reduction)
                    && !source.trim().is_empty()
                    && std::iter::once(*item_id)
                        .chain(aliases.iter().copied())
                        .all(|id| id != 0 && items.insert(id))
            }
            Self::FixedSkill {
                skill_id,
                level,
                seconds,
                delay_reduction,
                source,
            } => {
                *skill_id != 0
                    && skills.contains(skill_id)
                    && *level > 0
                    && *seconds > 0
                    && rate(*delay_reduction)
                    && !source.trim().is_empty()
            }
            Self::LearnedSkill {
                skill_id,
                maximum,
                delay_reductions,
                source,
            } => {
                *skill_id != 0
                    && skills.contains(skill_id)
                    && *maximum > 0
                    && !delay_reductions.is_empty()
                    && valid_levels(delay_reductions, *maximum)
                    && !source.trim().is_empty()
            }
            Self::CastingSkill {
                skill_id,
                maximum,
                documented_percentages,
                verified_delay_ms,
                source,
            } => {
                *skill_id != 0
                    && skills.contains(skill_id)
                    && *maximum > 0
                    && !documented_percentages.is_empty()
                    && valid_levels(documented_percentages, *maximum)
                    && verified_delay_ms.iter().all(|(level, ms)| {
                        documented_percentages.iter().any(|(n, _)| n == level) && *ms > 0
                    })
                    && !source.trim().is_empty()
            }
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct JobMovement {
    pub job_id: u32,
    pub delay_reduction: u16,
    pub source: String,
}

/// Explicit activation state, independent of learned skill availability.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MovementState {
    pub posture: Posture,
    pub cart: bool,
    pub cart_boost: CartBoost,
    pub mount: Mount,
    pub debuff: Debuff,
    pub wind_walk: bool,
    pub wind_elemental: bool,
    /// Legacy movement jelly switch; retained for reading existing projects.
    pub jelly: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub consumable_ids: BTreeSet<u64>,
    /// Deprecated anonymous selection; accepted in old builds but has no defined effect.
    #[serde(skip_serializing)]
    pub other_speed_buff: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Skill,
    Equipment,
    ItemBuff,
    Mount,
    Job,
    Other,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceState {
    Active,
    Unknown,
    Inactive,
    MissingRequirement,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MovementSource {
    pub kind: SourceKind,
    pub id: Option<u64>,
    pub delay_reduction: Option<u16>,
    pub documented_percentage: Option<u16>,
    pub state: SourceState,
    pub level: Option<u16>,
    /// Stable reason / context identity; UI localizes it.
    pub reason: &'static str,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MovementReport {
    /// RO-style effective movement modifier (100% baseline, plus/minus
    /// applied movement delay modifiers before integer-ms truncation).
    /// This is not distance-per-time; speed_percent remains the reciprocal.
    pub modifier_percent: Option<f64>,
    /// Physical speed relative to the baseline, for the detailed tooltip/API.
    pub speed_percent: Option<f64>,
    pub delay_ms: Option<u16>,
    pub sources: Vec<MovementSource>,
    pub reason: Option<&'static str>,
}

pub struct MovementRequest<'a> {
    pub region: &'a str,
    pub state: MovementState,
    pub effective_equipment: &'a [Equipment],
    pub special: &'a SpecialEffects,
    /// Skill IDs associated with independently activated selected buffs.
    pub buff_skills: &'a BTreeSet<u32>,
    /// Actual selected catalog presets, separate from learned/granted levels.
    pub selected_buffs: &'a [BuffId],
    pub buff_catalog: &'a BuffCatalog,
    pub job_id: u32,
    pub active_trigger_items: &'a BTreeSet<u64>,
    /// Core-evaluated levels; learning a skill does NOT mean it is active.
    pub available_skills: &'a HashMap<u32, i128>,
    pub complete: bool,
}

fn skill_level(levels: &HashMap<u32, i128>, id: u32, max: u16) -> Option<u16> {
    let level = u16::try_from(*levels.get(&id)?).ok()?;
    (1..=max).contains(&level).then_some(level)
}

fn source(
    kind: SourceKind,
    id: Option<u64>,
    reduction: Option<u16>,
    reason: &'static str,
) -> MovementSource {
    MovementSource {
        kind,
        id,
        delay_reduction: reduction,
        documented_percentage: None,
        state: if reduction.is_some() {
            SourceState::Active
        } else {
            SourceState::Unknown
        },
        level: None,
        reason,
    }
}
fn skill(
    id: u32,
    level: Option<u16>,
    reduction: Option<u16>,
    reason: &'static str,
) -> MovementSource {
    let mut row = source(SourceKind::Skill, Some(u64::from(id)), reduction, reason);
    row.level = level;
    if level.is_none() {
        row.state = SourceState::MissingRequirement;
        row.reason = "skill_level_missing";
    }
    row
}
fn equipment_sources(
    r: &MovementRules,
    req: &MovementRequest<'_>,
    output: &mut Vec<MovementSource>,
) {
    let mut refs = HashMap::<u64, u8>::new();
    let mut items = BTreeSet::<u64>::new();
    for gear in req.effective_equipment {
        if let Id::Official(id) = &gear.item.0 {
            refs.insert(id.get(), gear.refine);
            items.insert(id.get());
        }
        for id in gear.cards.iter().chain(&gear.enchants).flatten() {
            if let Id::Official(id) = &id.0 {
                items.insert(id.get());
            }
        }
    }
    items.extend(req.special.slot_enchants.iter().map(|a| a.item.get()));
    items.extend(
        req.special
            .detached_attachments
            .iter()
            .map(|a| a.item.get()),
    );
    items.extend(req.special.legacy_attachments.iter().filter_map(|a| {
        (a.state == crate::special::LegacyAttachmentState::Applied)
            .then_some(a.selection.item.get())
    }));
    let has = |id| items.contains(&id);
    let refine = |id| refs.get(&id).copied().unwrap_or(0);
    let eq = |id, reduction, reason| source(SourceKind::Equipment, Some(id), reduction, reason);
    let agi = r.buff_delay_reductions[&INCREASE_AGILITY];
    for &id in &r.agility_effect_items {
        if has(id) {
            output.push(eq(id, Some(agi), "permanent_agi"));
        }
    }
    for &id in &r.unknown_rate_equipment {
        if has(id) {
            output.push(eq(id, None, "numeric_missing"));
        }
    }
    for (&id, &minimum) in &r.refine_agility {
        if has(id) && refine(id) >= minimum {
            output.push(eq(id, Some(agi), "permanent_agi"));
        }
    }
    for (&id, &minimum) in &r.refine_unknown {
        if has(id) && refine(id) >= minimum {
            output.push(eq(id, None, "numeric_missing"));
        }
    }
    for set in &r.agility_sets {
        if has(set.anchor) && set.partners.iter().copied().all(has) {
            output.push(eq(set.anchor, Some(agi), "permanent_agi"));
        }
    }
    for set in &r.unknown_sets {
        if has(set.anchor) && set.partners.iter().copied().all(has) {
            output.push(eq(set.anchor, None, "numeric_missing"));
        }
    }
    for &shoes in &r.shadow_agility.shoes {
        if has(shoes)
            && has(r.shadow_agility.armor)
            && u16::from(refine(shoes)) + u16::from(refine(r.shadow_agility.armor))
                >= r.shadow_agility.minimum_combined_refine
        {
            output.push(eq(shoes, Some(agi), "permanent_agi"));
        }
    }
    if req.special.pet.is_some_and(|pet| {
        pet.item.get() == r.agility_pet.item && pet.intimacy == r.agility_pet.intimacy
    }) {
        output.push(eq(r.agility_pet.item, Some(agi), "permanent_agi"));
    }
    for id in [4581, 19238, 19239, 24280, 24281, 31026] {
        if has(id) && req.active_trigger_items.contains(&id) {
            output.push(eq(id, None, "numeric_missing"));
        }
    }
    // Event-only descriptions cannot establish that the event is still active.
    // Armor conditions involve item stacks/map/ownership not in the current input.
    for &id in &r.unverified_activation_items {
        if has(id) {
            output.push(eq(id, None, "activation_unconfirmed"));
        }
    }
}

pub fn calculate_movement(req: MovementRequest<'_>) -> MovementReport {
    legacy_rules().calculate(req)
}

fn calculate_with_rules(
    r: &MovementRules,
    req: MovementRequest<'_>,
    levels: &std::collections::BTreeMap<BuffId, u16>,
) -> MovementReport {
    let mut out = MovementReport::default();
    if req.region != r.region {
        out.reason = Some("unsupported_region");
        return out;
    }
    let state = &req.state;
    let mut sources = Vec::new();
    equipment_sources(r, &req, &mut sources);
    for id in [INCREASE_AGILITY, WIND_WALK] {
        if !state.debuff.cancels_skill_buff(id)
            && (req.buff_skills.contains(&id) || (id == WIND_WALK && state.wind_walk))
        {
            sources.push(source(
                SourceKind::Skill,
                Some(u64::from(id)),
                Some(r.buff_delay_reductions[&id]),
                "rrf_buff",
            ));
        }
    }
    for &id in &r.unknown_skill_effects {
        if req.buff_skills.contains(&id) {
            sources.push(source(
                SourceKind::Skill,
                Some(id.into()),
                None,
                "numeric_missing",
            ));
        }
    }
    let mount = if state.mount == Mount::None && req.buff_skills.contains(&MADO) {
        Mount::Mado
    } else {
        state.mount
    };
    let mut mount_reduction = 0;
    let mut mado_reduction = None;
    match mount {
        Mount::None => (),
        Mount::Standard | Mount::Wolf => {
            let key = if mount == Mount::Wolf {
                "wolf"
            } else {
                "standard"
            };
            mount_reduction = r.mount_delay_reductions[key];
            sources.push(source(
                SourceKind::Mount,
                None,
                Some(mount_reduction),
                "rrf_mount",
            ));
        }
        Mount::Mado | Mount::MadoAcceleration => {
            let key = if mount == Mount::Mado {
                "mado"
            } else {
                "mado_acceleration"
            };
            let reduction = r.mado_delay_reductions[key];
            mado_reduction = Some(reduction);
            sources.push(source(SourceKind::Mount, None, Some(reduction), "rrf_mado"));
        }
    }
    if state.wind_elemental || req.buff_skills.contains(&WIND_ELEMENTAL) {
        let level = skill_level(req.available_skills, WIND_ELEMENTAL, 3);
        sources.push(skill(
            WIND_ELEMENTAL,
            level,
            None,
            "elemental_mode_unverified",
        ));
    }
    // Legacy consumable state and selected, shared Buff entries resolve
    // against the same definitions; a source is never applied twice.
    let mut selected_items = state.consumable_ids.clone();
    if state.jelly {
        selected_items.insert(MOVEMENT_JELLY);
    }
    let mut consumable_cart_unverified = false;
    let mut casting_delay = None;
    let mut casting_modifier = None;
    for job in req
        .buff_catalog
        .job_movement()
        .iter()
        .filter(|row| row.job_id == req.job_id)
    {
        sources.push(source(
            SourceKind::Job,
            Some(u64::from(job.job_id)),
            Some(job.delay_reduction),
            "rrf_job_passive",
        ));
    }
    for row in req.buff_catalog.displays() {
        let selected = req.selected_buffs.contains(&row.id);
        let Some(effect) = row.movement else { continue };
        match effect {
            BuffMovement::Consumable {
                item_id,
                aliases,
                delay_reduction,
                evidence,
                unverified_cart_penalty,
                ..
            } => {
                let legacy = selected_items.remove(item_id)
                    | aliases
                        .iter()
                        .fold(false, |found, id| selected_items.remove(id) | found);
                if !selected && !legacy {
                    continue;
                }
                consumable_cart_unverified |= *unverified_cart_penalty;
                let reason = match evidence {
                    ConsumableEvidence::Rrf => "consumable_rrf",
                    ConsumableEvidence::PlayerReport => "consumable_player_report",
                    ConsumableEvidence::Estimated => "consumable_estimated",
                };
                sources.push(source(
                    SourceKind::ItemBuff,
                    Some(*item_id),
                    Some(*delay_reduction),
                    reason,
                ));
            }
            BuffMovement::FixedSkill {
                skill_id,
                level,
                delay_reduction,
                ..
            } if selected => {
                sources.push(skill(
                    *skill_id,
                    Some(*level),
                    Some(*delay_reduction),
                    "rrf_buff",
                ));
            }
            BuffMovement::LearnedSkill {
                skill_id,
                maximum,
                delay_reductions,
                ..
            } if selected => {
                let level = skill_level(req.available_skills, *skill_id, *maximum);
                let rate = level.and_then(|n| {
                    delay_reductions
                        .iter()
                        .find(|(lv, _)| *lv == n)
                        .map(|(_, v)| *v)
                });
                sources.push(skill(
                    *skill_id,
                    level,
                    rate,
                    if rate.is_some() {
                        "rrf_buff"
                    } else {
                        "numeric_missing"
                    },
                ));
            }
            BuffMovement::CastingSkill {
                skill_id,
                maximum,
                documented_percentages,
                verified_delay_ms,
                ..
            } if selected => {
                let level = skill_level(req.available_skills, *skill_id, *maximum);
                casting_modifier = level.and_then(|n| {
                    documented_percentages
                        .iter()
                        .find(|(lv, _)| *lv == n)
                        .map(|(_, v)| *v)
                });
                casting_delay = level.and_then(|n| {
                    verified_delay_ms
                        .iter()
                        .find(|(lv, _)| *lv == n)
                        .map(|(_, v)| *v)
                });
                let mut row = skill(*skill_id, level, None, "casting_delay_unverified");
                row.documented_percentage = casting_modifier;
                if casting_delay.is_some() {
                    row.state = SourceState::Active;
                    row.reason = "rrf_fixed_cast";
                }
                sources.push(row);
            }
            _ => {}
        }
    }
    for id in selected_items {
        sources.push(source(
            SourceKind::ItemBuff,
            Some(id),
            None,
            "unknown_consumable",
        ));
    }
    // Selecting an actual Cart Boost buff establishes that the cart is in
    // use. A separate movement checkbox is not required to activate it.
    let cart = if req.buff_skills.contains(&GENETIC_CART_BOOST) {
        CartBoost::Genetic
    } else if req.buff_skills.contains(&WHITESMITH_CART_BOOST) {
        CartBoost::Whitesmith
    } else {
        state.cart_boost
    };
    let cart_active = state.cart
        || req.buff_skills.contains(&GENETIC_CART_BOOST)
        || req.buff_skills.contains(&WHITESMITH_CART_BOOST);
    if cart != CartBoost::None {
        let id = if cart == CartBoost::Whitesmith {
            WHITESMITH_CART_BOOST
        } else {
            GENETIC_CART_BOOST
        };
        let max = if id == WHITESMITH_CART_BOOST { 1 } else { 5 };
        let effective_level = skill_level(req.available_skills, id, max);
        // A selected Cart Boost without a learned/granted level uses its
        // declared preset (GN Lv.5, WS Lv.1), consistent with Buff execution.
        // Never grant a learned skill from a preset.
        let preset_level = req
            .selected_buffs
            .iter()
            .filter_map(|id| r.selected_buff_presets.get(id))
            .filter(|preset| preset.skill_id == id && (1..=max).contains(&preset.level))
            .map(|preset| preset.level)
            .max();
        let explicit_level = req
            .selected_buffs
            .iter()
            .filter(|buff| {
                r.selected_buff_presets
                    .get(buff)
                    .is_some_and(|p| p.skill_id == id)
            })
            .filter_map(|buff| levels.get(buff).copied())
            .filter(|level| (1..=max).contains(level))
            .max();
        let level = explicit_level.or(effective_level).or(preset_level);

        let reduction = level.map(|n| {
            if id == GENETIC_CART_BOOST {
                r.genetic_cart_delay_reductions[usize::from(n - 1)]
            } else {
                r.buff_delay_reductions[&id]
            }
        });
        let mut row = skill(
            id,
            level,
            reduction,
            if explicit_level.is_some() {
                "selected_buff_level"
            } else if effective_level.is_none() && preset_level.is_some() {
                "selected_buff_preset"
            } else {
                "rrf_buff"
            },
        );
        if !cart_active {
            row.delay_reduction = None;
            row.state = SourceState::MissingRequirement;
            row.reason = "cart_required";
        }
        sources.push(row);
    }
    let mut cart_penalty = 0;
    if cart_active {
        let level = skill_level(req.available_skills, 39, 10);
        let mut row = skill(39, level, None, "rrf_cart_penalty");
        if let Some(n) = level {
            cart_penalty = (10 - n) * r.cart_penalty_per_missing_level;
            row.state = SourceState::Active;
            row.documented_percentage = Some(cart_penalty);
        }
        sources.push(row);
    }
    let debuff = match state.debuff {
        Debuff::None => 0,
        Debuff::DecreaseAgility => r.debuff_delay_increases["decrease_agility"],
        Debuff::Quagmire => r.debuff_delay_increases["quagmire"],
    };
    if debuff != 0 {
        let mut row = source(SourceKind::Other, None, None, "rrf_debuff");
        row.documented_percentage = Some(debuff);
        row.state = SourceState::Active;
        sources.push(row);
    }
    let posture = if state.posture == Posture::Normal && req.buff_skills.contains(&CLOAKING_EXCEED)
    {
        Posture::CloakingExceed
    } else {
        state.posture
    };
    // Client rows describe movement percentages, but the RRF evidence shows
    // translations are not direct speed fractions. Record those percentages
    // without assigning a false delay. Explicit immobility is unambiguous.
    let (id, level, percentage, why) = match posture {
        Posture::Normal => (0, None, None, ""),
        Posture::Hiding => {
            let n = skill_level(req.available_skills, 51, 10);
            let drive = skill_level(req.available_skills, 213, 5);
            (
                51,
                n,
                n.map(|_| drive.map_or(0, |n| 20 + n * 6)),
                "hiding_tunnel_drive",
            )
        }
        Posture::Cloaking | Posture::CloakingWall => {
            let n = skill_level(req.available_skills, 135, 10);
            let p = n.and_then(|n| match posture {
                Posture::Cloaking if n >= 3 => Some(70 + 3 * n),
                Posture::CloakingWall => Some(if n == 10 { 125 } else { 97 + 3 * n }),
                _ => None,
            });
            (
                135,
                n,
                p,
                if posture == Posture::CloakingWall {
                    "wall"
                } else {
                    "open_cell"
                },
            )
        }
        Posture::CloakingExceed => {
            let n = skill_level(req.available_skills, CLOAKING_EXCEED, 5);
            (
                CLOAKING_EXCEED,
                n,
                n.map(|n| 90 + 10 * n),
                "client_ratio_unverified",
            )
        }
        Posture::Camouflage => {
            let n = skill_level(req.available_skills, 2247, 5);
            (
                2247,
                n,
                n.map(|n| [0, 0, 50, 75, 100][usize::from(n - 1)]),
                "client_ratio_unverified",
            )
        }
    };
    let immobilized = id != 0 && percentage == Some(0);
    if id != 0 {
        let mut row = skill(id, level, None, why);
        row.documented_percentage = percentage;
        if immobilized {
            row.state = SourceState::Active;
        }
        if id == 135 && level.is_some_and(|n| n < 3) && posture == Posture::Cloaking {
            row.state = SourceState::MissingRequirement;
            row.reason = "wall_required";
        }
        sources.push(row);
    }
    if state.posture != Posture::Normal
        && state.posture != Posture::CloakingExceed
        && req.buff_skills.contains(&CLOAKING_EXCEED)
    {
        sources.push(source(
            SourceKind::Skill,
            Some(u64::from(CLOAKING_EXCEED)),
            None,
            "conflicting_posture",
        ));
    }
    let missing = sources
        .iter()
        .any(|s| s.state == SourceState::MissingRequirement || s.reason == "conflicting_posture");
    let unknown = sources.iter().any(|s| s.state == SourceState::Unknown);
    let buff = sources
        .iter()
        .filter(|s| s.kind != SourceKind::Mount)
        .filter_map(|s| s.delay_reduction)
        .max()
        .unwrap_or(0);
    let delay = if missing {
        out.reason = Some("activation_unconfirmed");
        None
    } else if immobilized {
        out.modifier_percent = Some(0.0);
        out.speed_percent = Some(0.0);
        None
    } else if !req.complete {
        out.reason = Some("partial_build");
        None
    } else if let Some(casting_delay) = casting_delay {
        out.modifier_percent = casting_modifier.map(f64::from);
        Some(casting_delay)
    } else if unknown {
        out.reason = Some("numeric_missing");
        None
    } else if let Some(reduction) = mado_reduction {
        out.modifier_percent = Some(100.0 + f64::from(reduction));
        Some((u32::from(r.base_delay) * (100 - u32::from(reduction)) / 100) as u16)
    } else if cart_penalty != 0 && consumable_cart_unverified {
        // The article explicitly records a 1ms discrepancy for jelly with cart
        // penalties. Preserve uncertainty rather than fabricate exact result.
        out.reason = Some("stacking_unverified");
        None
    } else {
        let net = 100i32 - i32::from(mount_reduction) - i32::from(buff) + i32::from(debuff);
        let delay = (i32::from(r.base_delay) * net / 100).max(i32::from(r.minimum_delay));
        // Use the uncropped percentage-domain input, not the rounded
        // delay_ms reciprocal. Keep the observed minimum delay and the
        // special cart penalty in the same order as the delay calculation.
        let minimum_percent = 100.0 * f64::from(r.minimum_delay) / f64::from(r.base_delay);
        let effective_delay_percent =
            f64::from(net).max(minimum_percent) * (100.0 + f64::from(cart_penalty)) / 100.0;
        out.modifier_percent = Some(200.0 - effective_delay_percent);
        Some((delay * (100 + i32::from(cart_penalty)) / 100) as u16)
    };
    if let Some(delay) = delay {
        out.delay_ms = Some(delay);
        out.speed_percent = Some(f64::from(r.base_delay) * 100.0 / f64::from(delay));
    }
    sources.sort_by_key(|s| {
        (
            match s.kind {
                SourceKind::Equipment => 0,
                SourceKind::Skill => 1,
                SourceKind::ItemBuff => 2,
                SourceKind::Mount => 3,
                SourceKind::Job => 4,
                SourceKind::Other => 5,
            },
            s.id,
            s.reason,
        )
    });
    out.sources = sources;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn evaluate(state: MovementState, skills: &[(u32, i128)], buffs: &[u32]) -> MovementReport {
        evaluate_with_presets(state, skills, buffs, &[])
    }
    fn evaluate_with_presets(
        state: MovementState,
        skills: &[(u32, i128)],
        buffs: &[u32],
        selected_buffs: &[BuffId],
    ) -> MovementReport {
        evaluate_with_job(state, skills, buffs, selected_buffs, 0)
    }
    fn evaluate_with_job(
        state: MovementState,
        skills: &[(u32, i128)],
        buffs: &[u32],
        selected_buffs: &[BuffId],
        job_id: u32,
    ) -> MovementReport {
        let buff_catalog = BuffCatalog::read(
            include_bytes!("../../../fixtures/migrated_catalogs/buff_entries.json"),
            "",
        )
        .unwrap();
        calculate_movement(MovementRequest {
            region: "TWRO",
            state,
            effective_equipment: &[],
            special: &SpecialEffects::default(),
            buff_skills: &buffs.iter().copied().collect(),
            selected_buffs,
            buff_catalog: &buff_catalog,
            job_id,
            active_trigger_items: &BTreeSet::new(),
            available_skills: &skills.iter().copied().collect(),
            complete: true,
        })
    }
    #[test]
    fn quagmire_removes_temporary_increase_agility_but_preserves_equipment() {
        let state = MovementState {
            debuff: Debuff::Quagmire,
            ..Default::default()
        };
        let slowed = evaluate(state.clone(), &[], &[29]);
        assert_eq!(slowed.delay_ms, Some(225));
        assert!(!slowed.sources.iter().any(|s| s.id == Some(29)));
        let catalog = BuffCatalog::read(
            include_bytes!("../../../fixtures/migrated_catalogs/buff_entries.json"),
            "",
        )
        .unwrap();
        let equipment = [Equipment {
            slot: 6,
            item: crate::ItemId(Id::Official(std::num::NonZeroU64::new(2410).unwrap())),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        }];
        let result = calculate_movement(MovementRequest {
            region: "TWRO",
            state,
            effective_equipment: &equipment,
            special: &SpecialEffects::default(),
            buff_skills: &BTreeSet::from([29]),
            selected_buffs: &[],
            buff_catalog: &catalog,
            job_id: 0,
            active_trigger_items: &BTreeSet::new(),
            available_skills: &HashMap::new(),
            complete: true,
        });
        assert_eq!(result.delay_ms, Some(187));
        assert!(result.sources.iter().any(|s| {
            s.kind == SourceKind::Equipment && s.id == Some(2410) && s.delay_reduction == Some(25)
        }));
        assert!(!result.sources.iter().any(|s| s.id == Some(29)));
    }

    #[test]
    fn shared_movement_buff_rules_use_measured_levels_and_job() {
        let catalog = BuffCatalog::read(
            include_bytes!("../../../fixtures/migrated_catalogs/buff_entries.json"),
            "",
        )
        .unwrap();
        let lif = catalog
            .displays()
            .find(|r| {
                matches!(
                    r.movement,
                    Some(BuffMovement::FixedSkill {
                        skill_id: 8002,
                        level: 5,
                        ..
                    })
                )
            })
            .unwrap()
            .id;
        let running = catalog
            .displays()
            .find(|r| {
                matches!(
                    r.movement,
                    Some(BuffMovement::LearnedSkill { skill_id: 411, .. })
                )
            })
            .unwrap()
            .id;
        let casting = catalog
            .displays()
            .find(|r| {
                matches!(
                    r.movement,
                    Some(BuffMovement::CastingSkill { skill_id: 278, .. })
                )
            })
            .unwrap()
            .id;
        let n = MovementState::default();
        assert_eq!(
            evaluate_with_presets(n.clone(), &[], &[29], &[lif]).delay_ms,
            Some(75)
        );
        assert_eq!(
            evaluate_with_presets(n.clone(), &[(411, 9)], &[29], &[running]).delay_ms,
            Some(67)
        );
        assert_eq!(
            evaluate_with_presets(n.clone(), &[(411, 8)], &[], &[running]).delay_ms,
            None
        );
        assert_eq!(
            evaluate_with_job(n.clone(), &[], &[], &[], 4254).delay_ms,
            Some(135)
        );
        assert_eq!(
            evaluate_with_job(n.clone(), &[], &[29], &[], 4254).delay_ms,
            Some(112)
        );
        assert_eq!(
            evaluate_with_job(n.clone(), &[], &[], &[], 4065).delay_ms,
            Some(150)
        );
        let cast = evaluate_with_presets(n, &[(278, 8)], &[29], &[casting]);
        assert_eq!(cast.delay_ms, None);
        assert!(cast
            .sources
            .iter()
            .any(|r| r.id == Some(278) && r.documented_percentage == Some(65)));
    }

    #[test]
    fn selected_cart_boost_implies_cart_usage() {
        let report = evaluate(MovementState::default(), &[(2478, 3), (39, 10)], &[2478]);
        assert_eq!(report.delay_ms, Some(60));
        assert_eq!(report.speed_percent, Some(250.0));
    }

    #[test]
    fn explicit_cart_status_level_takes_precedence_over_available_level() {
        let gn = BuffId::parse("custom:dc92ed715faf55038eac1356345b816c").unwrap();
        let ws = BuffId::parse("custom:fcaaf51ed11257cdbc417e75d2a50695").unwrap();
        let catalog = BuffCatalog::read(
            include_bytes!("../../../fixtures/migrated_catalogs/buff_entries.json"),
            "",
        )
        .unwrap();
        for (buff, skill, available, explicit, expected) in [
            (gn, 2478, 5, Some(1), 1),
            (gn, 2478, 5, Some(3), 3),
            (ws, 387, 0, None, 1),
        ] {
            let levels = explicit.map(|lv| [(buff, lv)].into()).unwrap_or_default();
            let report = legacy_rules().calculate_with_buff_levels(
                MovementRequest {
                    region: "TWRO",
                    state: MovementState::default(),
                    effective_equipment: &[],
                    special: &SpecialEffects::default(),
                    buff_skills: &BTreeSet::from([skill]),
                    selected_buffs: &[buff],
                    buff_catalog: &catalog,
                    job_id: 0,
                    active_trigger_items: &BTreeSet::new(),
                    available_skills: &[(39, 10), (skill, available)].into(),
                    complete: true,
                },
                &levels,
            );
            assert_eq!(
                report
                    .sources
                    .iter()
                    .find(|r| r.id == Some(u64::from(skill)))
                    .unwrap()
                    .level,
                Some(expected)
            );
        }
    }

    #[test]
    fn selected_cart_preset_does_not_require_a_learned_level() {
        let preset = BuffId::parse("custom:dc92ed715faf55038eac1356345b816c").unwrap();
        let report =
            evaluate_with_presets(MovementState::default(), &[(39, 10)], &[2478], &[preset]);
        assert_eq!(report.delay_ms, Some(60));
        assert_eq!(
            report
                .sources
                .iter()
                .find(|s| s.id == Some(2478))
                .unwrap()
                .level,
            Some(5)
        );
        let report = evaluate_with_presets(
            MovementState::default(),
            &[(39, 10), (2478, 1)],
            &[2478],
            &[preset],
        );
        assert_eq!(report.delay_ms, Some(75));
        assert_eq!(
            report
                .sources
                .iter()
                .find(|s| s.id == Some(2478))
                .unwrap()
                .level,
            Some(1)
        );
        // Arbitrary/dynamic activation without a defined level remains unknown.
        assert_eq!(
            evaluate(MovementState::default(), &[(39, 10)], &[2478]).delay_ms,
            None
        );
    }

    #[test]
    fn deprecated_unknown_potion_does_not_poison_movement() {
        let state: MovementState = serde_json::from_str(r#"{"other_speed_buff":true}"#).unwrap();
        assert_eq!(evaluate(state.clone(), &[], &[]).delay_ms, Some(150));
        assert!(serde_json::to_value(state)
            .unwrap()
            .get("other_speed_buff")
            .is_none());
    }

    #[test]
    fn observed_rrf_delay_and_reciprocal_not_additive_speed() {
        let n = MovementState::default();
        assert_eq!(evaluate(n.clone(), &[(29, 10)], &[]).delay_ms, Some(150));
        assert_eq!(evaluate(n.clone(), &[], &[29]).delay_ms, Some(112));
        let jelly = MovementState {
            jelly: true,
            ..n.clone()
        };
        let result = evaluate(jelly, &[], &[29]);
        assert_eq!(result.delay_ms, Some(60));
        assert_eq!(result.speed_percent, Some(250.0));
        let mount = MovementState {
            mount: Mount::Standard,
            ..n.clone()
        };
        assert_eq!(evaluate(mount, &[], &[29]).delay_ms, Some(75));
        let wolf = MovementState {
            mount: Mount::Wolf,
            wind_walk: true,
            ..n.clone()
        };
        assert_eq!(evaluate(wolf.clone(), &[], &[29]).delay_ms, Some(67));
        assert_eq!(evaluate(wolf, &[], &[]).delay_ms, Some(75));
        let cart = MovementState {
            cart: true,
            cart_boost: CartBoost::Genetic,
            ..n.clone()
        };
        assert_eq!(
            evaluate(cart.clone(), &[(39, 10), (2478, 1)], &[29]).delay_ms,
            Some(75)
        );
        assert_eq!(
            evaluate(cart, &[(39, 10), (2478, 3)], &[29]).delay_ms,
            Some(60)
        );
        let cart = MovementState {
            cart: true,
            mount: Mount::Standard,
            ..n.clone()
        };
        assert_eq!(
            evaluate(cart.clone(), &[(39, 1)], &[29]).delay_ms,
            Some(108)
        );
        assert_eq!(
            evaluate(
                MovementState {
                    jelly: true,
                    ..cart
                },
                &[(39, 1)],
                &[29]
            )
            .delay_ms,
            None
        );
        let mado = MovementState {
            mount: Mount::Mado,
            jelly: true,
            ..n.clone()
        };
        assert_eq!(evaluate(mado, &[], &[29]).delay_ms, Some(112));
    }
    #[test]
    fn movement_modifier_is_not_reconstructed_from_the_rounded_delay() {
        let normal = MovementState::default();
        let agi = evaluate(normal.clone(), &[], &[29]);
        assert_eq!(agi.delay_ms, Some(112));
        assert_eq!(agi.modifier_percent, Some(125.0));
        assert!((agi.speed_percent.unwrap() - 133.9285714).abs() < 0.0001);
        assert_eq!(
            evaluate(normal.clone(), &[], &[]).modifier_percent,
            Some(100.0)
        );
        let riding = MovementState {
            mount: Mount::Standard,
            ..normal.clone()
        };
        assert_eq!(evaluate(riding, &[], &[29]).modifier_percent, Some(150.0));
        let capped = MovementState {
            jelly: true,
            mount: Mount::Standard,
            ..normal.clone()
        };
        assert_eq!(evaluate(capped, &[], &[]).modifier_percent, Some(160.0));
        let slow = MovementState {
            debuff: Debuff::DecreaseAgility,
            ..normal.clone()
        };
        assert_eq!(evaluate(slow, &[], &[]).modifier_percent, Some(75.0));
        let cart = MovementState {
            cart: true,
            ..normal.clone()
        };
        assert_eq!(
            evaluate(cart, &[(39, 9)], &[29]).modifier_percent,
            Some(121.25)
        );
        let mado = MovementState {
            mount: Mount::Mado,
            jelly: true,
            ..normal
        };
        let report = evaluate(mado, &[], &[29]);
        assert_eq!(report.modifier_percent, Some(125.0));
        assert_eq!(report.delay_ms, Some(112));
    }

    #[test]
    fn consumable_catalog_drives_each_item_without_stacking() {
        let state = |ids: &[u64]| MovementState {
            consumable_ids: ids.iter().copied().collect(),
            ..Default::default()
        };
        assert_eq!(evaluate(state(&[662]), &[], &[29]).delay_ms, Some(112));
        assert_eq!(evaluate(state(&[12262]), &[], &[29]).delay_ms, Some(112));
        assert_eq!(evaluate(state(&[12016]), &[], &[]).delay_ms, Some(60));
        assert_eq!(
            evaluate(state(&[12710, 12016, 662]), &[], &[29]).delay_ms,
            Some(60)
        );
        assert_eq!(evaluate(state(&[12017]), &[], &[]).delay_ms, None);
        assert_eq!(
            evaluate(state(&[662]), &[], &[]).sources[0].reason,
            "consumable_estimated"
        );
    }

    #[test]
    fn documented_posture_keeps_unmeasured_delay_unknown() {
        let hiding = MovementState {
            posture: Posture::Hiding,
            ..Default::default()
        };
        assert_eq!(
            evaluate(hiding.clone(), &[(51, 1)], &[]).speed_percent,
            Some(0.0)
        );
        let result = evaluate(hiding, &[(51, 1), (213, 3)], &[]);
        assert_eq!(result.delay_ms, None);
        assert_eq!(result.sources[0].documented_percentage, Some(38));
        let cloak = MovementState {
            posture: Posture::Cloaking,
            ..Default::default()
        };
        assert_eq!(
            evaluate(cloak.clone(), &[(135, 1)], &[]).reason,
            Some("activation_unconfirmed")
        );
        assert_eq!(
            evaluate(cloak, &[(135, 3)], &[]).sources[0].documented_percentage,
            Some(79)
        );
    }
}
