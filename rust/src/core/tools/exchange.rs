//! Deterministic material exchanges, independent of refinement or UI prices.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeMaterial {
    pub item_id: u64,
    pub quantity: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRecipe {
    pub item_id: u64,
    pub quantity: u64,
    pub zeny: u64,
    pub materials: Vec<ExchangeMaterial>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExchangeSource {
    schema_version: u32,
    source: String,
    recipes: Vec<ExchangeRecipe>,
}
/// One-unit material requirements, recursively expanded. Decimal strings cross IPC.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeUnitCost {
    pub materials: BTreeMap<u64, String>,
    pub zeny: String,
}
#[derive(Debug)]
pub struct ExchangeCatalog {
    recipes: BTreeMap<u64, ExchangeRecipe>,
    unit_costs: BTreeMap<u64, ExchangeUnitCost>,
}
impl ExchangeCatalog {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let source: ExchangeSource = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if source.schema_version != 1 || source.source.trim().is_empty() {
            return Err("invalid exchange catalog".into());
        }
        let mut recipes = BTreeMap::new();
        for recipe in source.recipes {
            let mut ids = BTreeSet::new();
            if recipe.item_id == 0
                || recipe.quantity == 0
                || (recipe.materials.is_empty() && recipe.zeny == 0)
                || recipe
                    .materials
                    .iter()
                    .any(|m| m.item_id == 0 || m.quantity == 0 || !ids.insert(m.item_id))
                || recipes.insert(recipe.item_id, recipe).is_some()
            {
                return Err("invalid exchange recipe".into());
            }
        }
        fn visit(
            id: u64,
            recipes: &BTreeMap<u64, ExchangeRecipe>,
            active: &mut BTreeSet<u64>,
            done: &mut BTreeSet<u64>,
        ) -> Result<(), String> {
            let Some(r) = recipes.get(&id) else {
                return Ok(());
            };
            if done.contains(&id) {
                return Ok(());
            }
            if !active.insert(id) {
                return Err("cyclic exchange recipe".into());
            }
            for m in &r.materials {
                visit(m.item_id, recipes, active, done)?;
            }
            active.remove(&id);
            done.insert(id);
            Ok(())
        }
        let mut done = BTreeSet::new();
        for &id in recipes.keys() {
            visit(id, &recipes, &mut BTreeSet::new(), &mut done)?;
        }
        let mut unit_costs = BTreeMap::new();
        for &id in recipes.keys() {
            if let Some((materials, zeny)) = expand(id, &recipes)? {
                unit_costs.insert(
                    id,
                    ExchangeUnitCost {
                        materials: materials
                            .into_iter()
                            .map(|(id, n)| (id, n.to_string()))
                            .collect(),
                        zeny: zeny.to_string(),
                    },
                );
            }
        }
        Ok(Self {
            recipes,
            unit_costs,
        })
    }
    pub fn recipes(&self) -> &BTreeMap<u64, ExchangeRecipe> {
        &self.recipes
    }
    pub fn unit_costs(&self) -> &BTreeMap<u64, ExchangeUnitCost> {
        &self.unit_costs
    }
    pub fn material_ids(&self) -> BTreeSet<u64> {
        self.recipes
            .values()
            .flat_map(|r| std::iter::once(r.item_id).chain(r.materials.iter().map(|m| m.item_id)))
            .collect()
    }
}
type ExpandedCost = (BTreeMap<u64, u128>, u128);
fn expand(
    id: u64,
    recipes: &BTreeMap<u64, ExchangeRecipe>,
) -> Result<Option<ExpandedCost>, String> {
    let Some(r) = recipes.get(&id) else {
        return Ok(Some((BTreeMap::from([(id, 1)]), 0)));
    };
    if r.quantity != 1 {
        return Ok(None);
    }
    let overflow = || "exchange quantity overflow".to_string();
    let mut materials = BTreeMap::<u64, u128>::new();
    let mut zeny = u128::from(r.zeny);
    for m in &r.materials {
        let Some((children, fee)) = expand(m.item_id, recipes)? else {
            return Ok(None);
        };
        let count = u128::from(m.quantity);
        zeny = zeny
            .checked_add(fee.checked_mul(count).ok_or_else(overflow)?)
            .ok_or_else(overflow)?;
        for (child, qty) in children {
            let n = materials.entry(child).or_default();
            *n = n
                .checked_add(qty.checked_mul(count).ok_or_else(overflow)?)
                .ok_or_else(overflow)?;
        }
    }
    Ok(Some((materials, zeny)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_ether_recipes_expand_to_leaf_materials_and_fees() {
        let c = ExchangeCatalog::read(include_bytes!("../../../data/json/exchange_recipes.json"))
            .unwrap();
        assert_eq!(c.recipes().len(), 15);
        let costs = c.unit_costs();
        assert_eq!(
            costs[&1000325].materials,
            BTreeMap::from([(720, "1".into()), (1000322, "15".into())])
        );
        assert_eq!(costs[&1000325].zeny, "400000");
        assert_eq!(costs[&1000326].materials[&728], "1");
        assert_eq!(costs[&1000328].materials[&1000322], "75");
        assert_eq!(costs[&1000328].zeny, "2000000");
        assert_eq!(costs[&1000336].materials[&6240], "1");
        assert_eq!(costs[&1000336].zeny, "50000");
        assert!(!costs[&1000328].materials.contains_key(&1000323));
    }
    #[test]
    fn invalid_and_cyclic_recipes_fail_closed() {
        let src =
            |recipes| format!(r#"{{"schema_version":1,"source":"test","recipes":{recipes}}}"#);
        for recipes in [
            r#"[{"item_id":1,"quantity":1,"zeny":0,"materials":[{"item_id":1,"quantity":1}]}]"#,
            r#"[{"item_id":1,"quantity":1,"zeny":0,"materials":[{"item_id":2,"quantity":1}]},{"item_id":2,"quantity":1,"zeny":0,"materials":[{"item_id":1,"quantity":1}]}]"#,
            r#"[{"item_id":1,"quantity":1,"zeny":1,"materials":[]},{"item_id":1,"quantity":1,"zeny":1,"materials":[]}]"#,
        ] {
            assert!(ExchangeCatalog::read(src(recipes).as_bytes()).is_err());
        }
        let c = ExchangeCatalog::read(
            src(r#"[{"item_id":1,"quantity":2,"zeny":1,"materials":[]}]"#).as_bytes(),
        )
        .unwrap();
        assert!(c.unit_costs().is_empty());
    }
}
