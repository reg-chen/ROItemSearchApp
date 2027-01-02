//! A shadow hammer rolls a new absolute refine value. Once the hammer
//! threshold is reached the shared graph switches to normal refine rules.
use serde::{Deserialize, Serialize};

pub const HAMMER_RANGE: u64 = 100_000;
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HammerRule {
    pub item_id: u64,
    pub profiles: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_target: Option<u8>,
    pub weights: Vec<u64>,
    pub source: String,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HammerRequest {
    pub item_id: u64,
    pub target_refine: u8,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HammerSummary {
    pub target_refine: u8,
    pub outcomes: Vec<String>,
    pub downgrades: String,
    pub other_failures: String,
    pub final_refine: Option<u8>,
}
pub(super) struct HammerPlan {
    pub(super) item_id: u64,
    pub(super) weights: Vec<u64>,
    pub(super) threshold: u8,
    pub(super) weight: u64,
}
pub fn valid_weights(weights: &[u64]) -> bool {
    weights.iter().try_fold(0u64, |sum, n| sum.checked_add(*n)) == Some(HAMMER_RANGE)
}
impl HammerPlan {
    pub(super) fn new(
        rule: &HammerRule,
        request: &HammerRequest,
        goal: u8,
    ) -> Result<Self, &'static str> {
        let threshold = request.target_refine;
        if !(1..=goal).contains(&threshold)
            || usize::from(goal) >= rule.weights.len()
            || !valid_weights(&rule.weights)
        {
            return Err("invalidHammer");
        }
        let weight = rule.weights[threshold as usize..].iter().sum();
        if weight == 0 {
            return Err("unreachableGoal");
        }
        Ok(Self {
            item_id: rule.item_id,
            weights: rule.weights.clone(),
            threshold,
            weight,
        })
    }
}
