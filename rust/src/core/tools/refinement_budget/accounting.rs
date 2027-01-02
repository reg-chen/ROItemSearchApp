//! Keep the raw purchase, the requested checkpoint and actual consumed units
//! distinct. The solver optimizes both phases together. Only the reporting of
//! an already selected policy factors through the checkpoint.
use super::*;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExactQuantity {
    pub numerator: String,
    pub denominator: String,
}
impl From<&Amount> for ExactQuantity {
    fn from(n: &Amount) -> Self {
        Self {
            numerator: n.numer().to_string(),
            denominator: n.denom().to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageMaterial {
    /// None denotes the recipe's direct Zeny charge.
    pub item_id: Option<u64>,
    pub quantity: ExactQuantity,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageTotals {
    pub purchases: ExactQuantity,
    pub attempts: ExactQuantity,
    pub materials: Vec<StageMaterial>,
    /// Includes only purchases and materials in this bucket, in Zeny.
    pub cost: ExactQuantity,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcquisitionReport {
    /// Zero-based indices into the signed strategy. Only acquisition
    /// states reachable under the selected policy are shown to the user.
    pub strategy_indices: Vec<usize>,
    pub checkpoint: EnhancementState,
    pub purchase: EnhancementState,
    pub purchase_price: String,
    /// Destructions during final refinement. Internal losses during
    /// acquisition are already included in that stage's purchase count.
    pub rebuilds: ExactQuantity,
    pub first: StageTotals,
    pub replacements: StageTotals,
    pub refinement: StageTotals,
    /// Expected on a mathematical run, actual on a simulation.
    pub total_cost: ExpectedCost,
}

#[derive(Default)]
struct Totals {
    purchases: Amount,
    attempts: Amount,
    materials: BTreeMap<MaterialKey, Amount>,
}

impl Totals {
    fn scaled(&self, factor: &Amount) -> Self {
        Self {
            purchases: &self.purchases * factor,
            attempts: &self.attempts * factor,
            materials: self
                .materials
                .iter()
                .map(|(&k, v)| (k, v * factor))
                .collect(),
        }
    }

    fn project(&self, s: &optimizer::Solution) -> (StageTotals, Amount) {
        let mut cost = &s.purchase_price * &self.purchases;
        let materials = self
            .materials
            .iter()
            .filter(|(_, n)| !n.is_zero())
            .map(|(&id, n)| {
                match id {
                    None => cost += n,
                    Some(id) => {
                        if let Some(unit) = s.unit_prices.get(&id) {
                            cost += n * unit
                        }
                    }
                }
                StageMaterial {
                    item_id: id,
                    quantity: n.into(),
                }
            })
            .collect();
        (
            StageTotals {
                purchases: (&self.purchases).into(),
                attempts: (&self.attempts).into(),
                materials,
                cost: (&cost).into(),
            },
            cost,
        )
    }
}

#[derive(Default)]
pub(super) struct Accounting {
    first: Totals,
    replacements: Totals,
    refinement: Totals,
    rebuilds: Amount,
}

impl Accounting {
    pub(super) fn mathematical(
        &mut self,
        plan: &Plan,
        copies: &Amount,
        attempts: &Amount,
        materials: &BTreeMap<MaterialKey, Amount>,
    ) -> Result<(), &'static str> {
        // Every completed acquisition ends at exactly the checkpoint. Removing
        // those excursions from the selected chain leaves the same refinement
        // visits. Each destruction starts an independent copy of the first
        // acquisition, so E[replacement use] = E[destructions] * E[first use].
        // Drops never start such excursions, even below the checkpoint.
        let mut first = Totals {
            purchases: Amount::one(),
            ..Default::default()
        };
        for (step, n) in plan.steps.values().zip(expected_visits(plan)?) {
            first.attempts += &n;
            for &(id, qty) in &step.materials {
                *first.materials.entry(id).or_default() += &n * integer(qty);
            }
            for o in step.outcomes.iter().filter(|o| o.destroyed) {
                first.purchases += &n * probability(o.weight, step.range);
            }
        }
        self.rebuilds = copies - Amount::one();
        self.replacements = first.scaled(&self.rebuilds);
        self.first = first;
        self.refinement = Totals {
            attempts: attempts.clone(),
            materials: materials.clone(),
            ..Default::default()
        };
        Ok(())
    }

    pub(super) fn finish(
        self,
        mut result: RefinementResult,
        solution: optimizer::Solution,
        label: impl Fn(u64) -> String,
    ) -> Result<RefinementResult, &'static str> {
        let (first, initial_cost) = self.first.project(&solution);
        let (replacements, repeat_cost) = self.replacements.project(&solution);
        let (refinement, refine_cost) = self.refinement.project(&solution);
        let total_cost = ExpectedCost::from(&(initial_cost + repeat_cost + refine_cost));
        let math = solution.summary.expected_cost.is_some();
        if solution
            .summary
            .expected_cost
            .as_ref()
            .is_some_and(|expected| expected != &total_cost)
        {
            return Err("inconsistentRefinementCost");
        }
        let attempts = self.first.attempts + self.replacements.attempts + self.refinement.attempts;
        if solution
            .summary
            .expected_attempts
            .as_ref()
            .is_some_and(|n| n != &ExactQuantity::from(&attempts))
        {
            return Err("inconsistentRefinementAttempts");
        }
        let display = |q: &Amount| {
            if math {
                quantity(q)
            } else {
                q.to_integer().to_string()
            }
        };
        result.base_equipment_count =
            display(&(self.first.purchases + self.replacements.purchases));
        result.attempts = display(&attempts);
        let mut total = self.refinement.materials;
        for (id, n) in self
            .first
            .materials
            .into_iter()
            .chain(self.replacements.materials)
        {
            *total.entry(id).or_default() += n;
        }
        result.materials = total
            .into_iter()
            .filter(|(_, n)| !n.is_zero())
            .map(|(id, n)| line(id, display(&n), &label))
            .collect();
        let strategy_indices = solution
            .summary
            .strategy
            .iter()
            .enumerate()
            .filter_map(|(i, choice)| {
                (choice.phase == RefinementPhase::Acquisition
                    && (choice.method == "purchase"
                        || solution.acquisition.steps.contains_key(&choice.from)))
                .then_some(i)
            })
            .collect();
        result.acquisition = Some(AcquisitionReport {
            strategy_indices,
            checkpoint: solution.acquisition.goal,
            purchase: solution.acquisition.initial,
            purchase_price: solution.purchase_price.to_integer().to_string(),
            rebuilds: (&self.rebuilds).into(),
            first,
            replacements,
            refinement,
            total_cost,
        });
        result.optimization = Some(solution.summary);
        Ok(result)
    }
}

// A trial can rebuild the checkpoint millions of times. Accumulate integer
// quantities in place, without re-planning, re-resolving or formatting a run.
#[derive(Default)]
struct Consumed {
    purchases: u128,
    attempts: u128,
    materials: BTreeMap<MaterialKey, u128>,
}

impl From<Consumed> for Totals {
    fn from(c: Consumed) -> Self {
        Self {
            purchases: whole(c.purchases),
            attempts: whole(c.attempts),
            materials: c
                .materials
                .into_iter()
                .map(|(id, n)| (id, whole(n)))
                .collect(),
        }
    }
}
fn whole(n: u128) -> Amount {
    Amount::from_integer(n.into())
}

pub(super) struct Trial<'a> {
    pub plan: &'a Plan,
    first: Consumed,
    replacements: Consumed,
}
impl<'a> Trial<'a> {
    pub fn new(plan: &'a Plan) -> Self {
        Self {
            plan,
            first: Consumed::default(),
            replacements: Consumed::default(),
        }
    }
    pub fn acquire(
        &mut self,
        draw: &mut impl FnMut(u64) -> Result<u64, String>,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(), &'static str> {
        let bucket = if self.first.purchases == 0 {
            &mut self.first
        } else {
            &mut self.replacements
        };
        bucket.purchases = bucket.purchases.checked_add(1).ok_or("overflow")?;
        let mut state = self.plan.initial;
        while state != self.plan.goal {
            if cancelled() {
                return Err("simulationCancelled");
            }
            let step = &self.plan.steps[&state];
            bucket.attempts = bucket.attempts.checked_add(1).ok_or("overflow")?;
            for &(id, n) in &step.materials {
                let count = bucket.materials.entry(id).or_default();
                *count = count.checked_add(u128::from(n)).ok_or("overflow")?;
            }
            let outcome = step.roll(draw)?;
            if outcome.destroyed {
                bucket.purchases = bucket.purchases.checked_add(1).ok_or("overflow")?;
            }
            state = outcome.next;
        }
        Ok(())
    }

    pub fn finish(
        self,
        copies: u128,
        attempts: u128,
        materials: BTreeMap<MaterialKey, u128>,
    ) -> Accounting {
        Accounting {
            first: self.first.into(),
            replacements: self.replacements.into(),
            rebuilds: whole(copies - 1),
            refinement: Consumed {
                purchases: 0,
                attempts,
                materials,
            }
            .into(),
        }
    }
}
