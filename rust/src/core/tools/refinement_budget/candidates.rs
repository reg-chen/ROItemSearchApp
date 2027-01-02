//! Price-independent projections of the optimizer's own action graph.
use super::*;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlessingRange {
    pub min: u8,
    pub max: u8,
    pub default_from: u8,
}

impl RefineProfile {
    // min_initial limits purchase, not the recovery path after a real drop.
    pub(super) fn all_stages(&self) -> impl DoubleEndedIterator<Item = &RefineStage> {
        self.early_stages.iter().chain(&self.stages)
    }

    /// With no mandatory stage the upper endpoint means "never by default".
    pub fn blessing_range(&self) -> Option<BlessingRange> {
        let mut available = self.all_stages().filter(|s| s.blessing > 0);
        let min = available.next()?.from;
        let never = available.next_back().map_or(min, |s| s.from) + 1;
        let mandatory = self
            .all_stages()
            .find(|s| s.require_blessing)
            .map(|s| s.from);
        Some(BlessingRange {
            min,
            max: mandatory.unwrap_or(never),
            default_from: mandatory.unwrap_or(min),
        })
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MinimumRules {
    pub base_mode: BaseMode,
    /// State actually paid for with basePrice.
    pub purchase: EnhancementState,
    pub min_initial: u8,
    pub max_initial: u8,
    pub max_refine: u8,
    pub required_initial: Option<EnhancementState>,
    pub blessing_from: Option<BlessingRange>,
    pub forbid_break: bool,
    /// Active only while the hard constraint is requested.
    pub protection_floor: Option<u8>,
    pub forbid_break_waived: bool,
    pub box_only: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementCandidates {
    pub rules: MinimumRules,
    pub acquisition_material_ids: BTreeSet<u64>,
    pub refinement_material_ids: BTreeSet<u64>,
    /// Checkpoint before final refinement. See rules.purchase for pricing.
    pub base: Option<EnhancementState>,
    pub material_ids: BTreeSet<u64>,
    pub actions: Vec<RefinementAction>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementAction {
    pub phase: RefinementPhase,
    pub from: EnhancementState,
    pub method: String,
    pub item_id: u64,
    pub materials: Vec<RefinementMaterial>,
    pub range: u64,
    pub outcomes: Vec<RefinementOutcome>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementMaterial {
    /// None denotes Zeny, just as in the material report.
    pub item_id: Option<u64>,
    pub quantity: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefinementOutcome {
    pub next_phase: RefinementPhase,
    pub next: EnhancementState,
    pub weight: u64,
    pub success: bool,
    pub destroyed: bool,
    pub hammer_refine: Option<u8>,
}

impl RefinementCatalog {
    /// Preflight the goal before the client adjusts the initial sliders.
    pub fn minimum_rules(&self, request: &RefineRequest) -> Result<MinimumRules, &'static str> {
        let profile = self
            .profiles
            .iter()
            .find(|p| p.id == request.profile_id)
            .ok_or("unknownProfile")?;
        let equipment = equipment_id(request)?;
        let box_only = self.box_only(equipment);
        let grade = request.goal_grade;
        let goal = request.goal_refine;
        if goal > profile.max_refine
            || usize::from(grade) > GRADE_TRANSITIONS
            || request.initial_grade > grade
            || ((!profile.grade || box_only) && grade != 0)
        {
            return Err("invalidRefinementRange");
        }
        let high = profile
            .minimum_high
            .filter(|r| !box_only && goal >= r.minimum_goal);
        let required_initial = if let Some(selection) = &request.hammer {
            self.selected_hammer(request, selection)?;
            Some(EnhancementState {
                grade: 0,
                refine: 0,
            })
        } else {
            high.map(|r| r.base_refine)
                .or_else(|| {
                    profile
                        .replacement_from
                        .filter(|&base| !box_only && goal > base)
                })
                .map(|refine| EnhancementState { grade, refine })
        };
        let forbid = request
            .optimization
            .as_ref()
            .is_some_and(|p| p.forbid_break);
        let special_min = self
            .special_rules
            .iter()
            .filter(|s| s.applies(&profile.id, equipment, box_only))
            .filter(|s| {
                s.outcome(s.min_refine)
                    .is_some_and(|n| n <= goal || request.initial_grade < grade)
            })
            .map(|s| s.min_refine)
            .min();
        let min_initial = match special_min {
            Some(n) if box_only => n,
            Some(n) => profile.min_initial.min(n),
            None => profile.min_initial,
        };
        let max_initial = if request.initial_grade < grade {
            self.grade_steps
                .iter()
                .filter(|s| s.grade == request.initial_grade && s.refine <= profile.max_refine)
                .map(|s| s.refine)
                .max()
                .ok_or("invalidGradeThreshold")?
        } else {
            goal
        };
        let base_mode = request
            .optimization
            .as_ref()
            .map(|p| p.base_mode)
            .unwrap_or_default();
        let purchase = match base_mode {
            BaseMode::Automatic => EnhancementState {
                grade: 0,
                refine: 0,
            },
            BaseMode::Manual => required_initial.unwrap_or(EnhancementState {
                grade: request.initial_grade,
                refine: request.initial_refine,
            }),
        };
        Ok(MinimumRules {
            base_mode,
            purchase,
            min_initial: required_initial.map_or(min_initial, |s| s.refine),
            max_initial: required_initial.map_or(max_initial, |s| s.refine),
            max_refine: profile.max_refine,
            required_initial,
            blessing_from: if box_only {
                None
            } else {
                profile.blessing_range()
            },
            forbid_break: forbid,
            protection_floor: profile.legacy_protection_floor.filter(|_| forbid),
            forbid_break_waived: forbid && high.is_some_and(|r| r.break_unavoidable),
            box_only,
        })
    }

    pub(super) fn box_only(&self, equipment: Option<u64>) -> bool {
        equipment.is_some_and(|id| {
            self.special_rules
                .iter()
                .any(|s| s.box_only && s.target_ids.contains(&id))
        })
    }

    /// No price lookup or optimization. Call with empty exclusions to get
    /// the full price-editor inventory, or with exclusions for viable choices.
    /// Includes all alternatives before state locks, so a client can replace
    /// a lock without editing a signed policy. The solver validates locks.
    pub fn minimum_candidates(
        &self,
        request: &RefineRequest,
    ) -> Result<RefinementCandidates, &'static str> {
        let hammer = self.hammer_plan(request)?;
        optimizer::candidates(self, request, hammer.as_ref())
    }
}

pub(super) fn equipment_id(r: &RefineRequest) -> Result<Option<u64>, &'static str> {
    r.equipment_id
        .as_deref()
        .map(str::parse::<u64>)
        .transpose()
        .map_err(|_| "invalidRefinementSelection")
}

impl crate::core::io::runtime_catalog::RuntimeCatalog {
    pub fn refinement_rules(&self, request: &RefineRequest) -> Result<MinimumRules, &'static str> {
        self.validate_refinement_equipment(request)?;
        self.refinement.minimum_rules(request)
    }

    pub fn refinement_candidates(
        &self,
        request: &RefineRequest,
    ) -> Result<RefinementCandidates, &'static str> {
        self.validate_refinement_equipment(request)?;
        self.refinement.minimum_candidates(request)
    }
}
