//! Existing armor refinement calculation.
/// Returns (DEF, RES) in the same operation order as ro_core.py.
pub fn armor_bonus(refine: i32, level: i32) -> Result<(f64, i32), &'static str> {
    if !(0..=20).contains(&refine) {
        return Err("refine outside 0..=20");
    }
    let units: i32 = (0..refine).map(|step| 1 + step / 4).sum();
    Ok(match level {
        1 => (f64::from(units), 0),
        2 => {
            let defense = (f64::from(units) * 1.2 * 10.0).round_ties_even() / 10.0;
            (defense, refine * 2)
        }
        _ => (0.0, 0),
    })
}

/// Per real equipped armor occurrence; attachment-only and empty rows do not
/// contribute refinement defense. The caller supplies canonical slot order.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct ArmorRefineEntry {
    pub slot: u16,
    pub item: u64,
    pub level: i32,
    pub refine: i32,
    pub defense: f64,
    pub resistance: i32,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct ArmorRefinement {
    pub defense: f64,
    pub resistance: i32,
    pub entries: Vec<ArmorRefineEntry>,
}

impl ArmorRefinement {
    pub(crate) fn from_context(
        context: &crate::eval::Context,
        slot_order: &[u16],
    ) -> Result<Self, &'static str> {
        let mut result = Self::default();
        for &slot in slot_order {
            let key = u32::from(slot);
            let Some(&item) = context.slot_items.get(&key).filter(|&&item| item != 0) else {
                continue;
            };
            let level = context.armor_levels.get(&key).copied().unwrap_or(0);
            if !matches!(level, 1 | 2) {
                continue;
            }
            let level = level as i32;
            let refine = i32::try_from(context.refine.get(&key).copied().unwrap_or(0))
                .map_err(|_| "invalid armor refinement")?;
            let (defense, resistance) = armor_bonus(refine, level)?;
            result.defense += defense;
            result.resistance += resistance;
            result.entries.push(ArmorRefineEntry {
                slot,
                item,
                level,
                refine,
                defense,
                resistance,
            });
        }
        // Frozen armor aggregation rounds the total once to one decimal.
        result.defense = (result.defense * 10.0).round_ties_even() / 10.0;
        Ok(result)
    }
}
