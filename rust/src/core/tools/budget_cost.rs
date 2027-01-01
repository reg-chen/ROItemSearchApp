//! Shared stable material identity and decimal-string projection for cost tools.
use super::enchant::Cost;
use serde::Serialize;

pub(crate) type MaterialKey = Option<u64>;
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetMaterial {
    pub item_id: Option<String>,
    pub name: String,
    // Integer totals are kept exact, and estimates formatted only at projection.
    pub quantity: String,
}
pub(crate) fn material_lines(
    cost: &Cost,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Vec<(MaterialKey, u64)>, &'static str> {
    let mut rows = Vec::new();
    if cost.zeny > 0 {
        rows.push((None, cost.zeny));
    }
    for m in &cost.materials {
        rows.push((Some(resolve(&m.code).ok_or("unknownMaterial")?), m.quantity));
    }
    Ok(rows)
}
