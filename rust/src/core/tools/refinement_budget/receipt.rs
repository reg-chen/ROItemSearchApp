//! A receipt is valid for one immutable catalog instance. A new snapshot
//! gets a new signing key. No user state or list of past runs is retained.
use super::{OptimizationChoice, OptimizationPrices, RefineRequest};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::sync::OnceLock;

type Authenticator = Hmac<Sha256>;

#[derive(Default)]
pub(super) struct Signer(OnceLock<Result<Authenticator, &'static str>>);

impl std::fmt::Debug for Signer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Signer")
    }
}

impl Signer {
    pub(super) fn authenticate(
        &self,
        request: &RefineRequest,
        prices: &OptimizationPrices,
        choices: &mut [OptimizationChoice],
        replay: bool,
    ) -> Result<(), &'static str> {
        if choices.is_empty() {
            return Err("invalidOptimizationStrategy");
        }
        let mut mac = self
            .0
            .get_or_init(|| {
                let mut key = [0u8; 32];
                getrandom::fill(&mut key).map_err(|_| "randomSource")?;
                Authenticator::new_from_slice(&key).map_err(|_| "randomSource")
            })
            .clone()?;
        // Bind the effective inputs, not the UI's ignored manual selections.
        // Prices and incomplete IDs are already ordered maps/sets.
        // State locks are a set. Reordering the editor rows is immaterial,
        // adding even a redundant lock changes the signed problem.
        let mut overrides: Vec<_> = prices.overrides.iter().collect();
        overrides.sort_unstable();
        let body = serde_json::to_vec(&(
            "refinement-strategy-v6",
            prices.objective,
            overrides,
            &request.profile_id,
            &request.equipment_id,
            (request.initial_grade, request.initial_refine),
            (request.goal_grade, request.goal_refine),
            request
                .hammer
                .as_ref()
                .map(|h| (h.item_id, h.target_refine)),
            &prices.unit_prices,
            &prices.incomplete_items,
            &prices.excluded_items,
            prices.forbid_break,
            prices.base_mode,
            &prices.base_price,
            choices
                .iter()
                .map(|c| (c.phase, c.from, &c.method, c.item_id))
                .collect::<Vec<_>>(),
        ))
        .map_err(|_| "invalidOptimizationStrategy")?;
        mac.update(&body);
        if replay {
            if choices[1..].iter().any(|c| c.receipt.is_some()) {
                return Err("invalidOptimizationStrategy");
            }
            let tag = choices[0]
                .receipt
                .as_ref()
                .ok_or("invalidOptimizationStrategy")?;
            mac.verify_slice(tag)
                .map_err(|_| "invalidOptimizationStrategy")
        } else {
            // The existing client round-trips the whole strategy array unchanged.
            choices[0].receipt = Some(mac.finalize().into_bytes().into());
            Ok(())
        }
    }
}
