//! Display-only pet relationships. Effects remain the official iteminfo text
//! and the existing Core equipment effect programs.
use crate::core::io::{official_placement::SourceKind, runtime_catalog::RuntimeCatalog};
use crate::core::tools::related::{RelatedKind, RelatedReference, RelatedRole};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Normal,
    Evolved,
    Mvp,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemReference {
    item_id: Option<u64>,
    unresolved_name: Option<String>,
    quantity: u64,
    #[serde(default)]
    candidates: Vec<u64>,
}
impl ItemReference {
    fn valid(&self) -> bool {
        self.quantity > 0
            && self.quantity <= 1_000_000_000
            && match (self.item_id, &self.unresolved_name) {
                (Some(id), None) => id > 0 && self.candidates.is_empty(),
                (None, Some(name)) => {
                    !name.trim().is_empty()
                        && name.len() <= 256
                        && self.candidates.iter().all(|id| *id > 0)
                        && self.candidates.len() <= 32
                }
                _ => false,
            }
    }
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Relation {
    category: Category,
    tame: Option<ItemReference>,
    food: Option<ItemReference>,
    accessory: Option<ItemReference>,
    evolve_from: Option<ItemReference>,
    #[serde(default)]
    auto_feed: bool,
    #[serde(default)]
    exchange_materials: Vec<ItemReference>,
    #[serde(default)]
    evolution_materials: Vec<ItemReference>,
}
impl Relation {
    fn references(&self) -> impl Iterator<Item = &ItemReference> {
        [&self.tame, &self.food, &self.accessory, &self.evolve_from]
            .into_iter()
            .filter_map(Option::as_ref)
            .chain(&self.exchange_materials)
            .chain(&self.evolution_materials)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PetRelations {
    schema_version: u32,
    source: String,
    source_date: String,
    pets: BTreeMap<u64, Relation>,
    #[serde(skip)]
    reverse: BTreeMap<u64, BTreeMap<u64, Vec<RelatedRole>>>,
}
impl PetRelations {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 1_000_000 {
            return Err("pet relation catalog exceeds size limit".into());
        }
        let mut value: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if value.schema_version != 1
            || value.source != "https://ro.ntome.com/pet"
            || value.source_date.len() != 10
            || value.pets.len() > 2000
            || value
                .pets
                .iter()
                .any(|(id, relation)| *id == 0 || relation.references().any(|r| !r.valid()))
        {
            return Err("invalid pet relation catalog".into());
        }
        for (&egg, relation) in &value.pets {
            let mut add = |id: u64, role: RelatedRole| {
                let roles = value.reverse.entry(id).or_default().entry(egg).or_default();
                if !roles.contains(&role) {
                    roles.push(role);
                }
            };
            add(egg, RelatedRole::PetEgg);
            if relation.evolve_from.is_some() {
                add(egg, RelatedRole::PetEvolutionOutput);
            }
            for (reference, role) in [
                (&relation.tame, RelatedRole::PetTaming),
                (&relation.food, RelatedRole::PetFood),
                (&relation.accessory, RelatedRole::PetAccessory),
                (&relation.evolve_from, RelatedRole::PetEvolutionInput),
            ] {
                if let Some(id) = reference.as_ref().and_then(|r| r.item_id) {
                    add(id, role);
                }
            }
            for m in &relation.exchange_materials {
                if let Some(id) = m.item_id {
                    add(id, RelatedRole::PetExchangeMaterial);
                }
            }
            for m in &relation.evolution_materials {
                if let Some(id) = m.item_id {
                    add(id, RelatedRole::PetEvolutionMaterial);
                }
            }
        }
        Ok(value)
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceView {
    id: Option<String>,
    name: String,
    quantity: u64,
    candidates: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetView {
    id: String,
    name: String,
    description: Vec<String>,
    category: Option<Category>,
    tame: Option<ReferenceView>,
    food: Option<ReferenceView>,
    accessory: Option<ReferenceView>,
    evolve_from: Option<ReferenceView>,
    auto_feed: bool,
    exchange_materials: Vec<ReferenceView>,
    evolution_materials: Vec<ReferenceView>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PetCatalogView {
    pets: Vec<PetView>,
    source: Option<String>,
    source_date: Option<String>,
    relation_warning: Option<String>,
}
impl RuntimeCatalog {
    /// Official descriptions explicitly identify a few eggs named "寵物箱".
    /// This lookup classification does not grant equipment or pet legality.
    pub fn is_reference_pet(&self, id: u64) -> bool {
        // Explicit voucher identities in official iteminfo; these redeem eggs
        // but are not eggs themselves. Never add them to pet display/links.
        if matches!(id, 6116 | 6117 | 6118 | 6758 | 6759 | 6760 | 6761) {
            return false;
        }
        if self
            .placements
            .search_kinds
            .get(&id)
            .is_some_and(|k| k.contains(&SourceKind::Pet))
        {
            return true;
        }
        self.pet_relations
            .as_ref()
            .is_ok_and(|r| r.pets.contains_key(&id))
            && self.items.get(id).is_some_and(|item| {
                item.description.iter().any(|line| {
                    let text = line.trim();
                    text.starts_with("種類")
                        && (text.contains("寵物蛋") && !text.contains("寵物蛋模樣"))
                })
            })
    }
    pub fn pet_related_items(&self, id: u64) -> Vec<RelatedReference> {
        let Some(source) = self.items.get(id) else {
            return Vec::new();
        };
        let target_key = id.to_string();
        let mut rows: Vec<_> = self
            .pet_relations
            .as_ref()
            .ok()
            .and_then(|r| r.reverse.get(&id))
            .into_iter()
            .flatten()
            .filter_map(|(target, roles)| {
                if !self.is_reference_pet(*target) {
                    return None;
                }
                let item = self.items.get(*target)?;
                Some(RelatedReference {
                    kind: RelatedKind::Pet,
                    target_id: target.to_string(),
                    route_id: String::new(),
                    target_label: item.display_name(),
                    route_label: String::new(),
                    roles: roles.clone(),
                })
            })
            .collect();
        // A pet egg with no supplementary recipe still opens its official
        // description in the pet browser. Do not imply a known recipe.
        if self.is_reference_pet(id) && !rows.iter().any(|r| r.target_id == target_key) {
            rows.push(RelatedReference {
                kind: RelatedKind::Pet,
                target_id: target_key,
                route_id: String::new(),
                target_label: source.display_name(),
                route_label: String::new(),
                roles: vec![RelatedRole::PetEgg],
            });
        }
        rows
    }
    pub fn pet_catalog(&self) -> PetCatalogView {
        let relations = self.pet_relations.as_ref().ok();
        let reference = |r: &ItemReference| {
            let item = r.item_id.and_then(|id| self.items.get(id));
            ReferenceView {
                id: item.map(|i| i.id.to_string()),
                name: item
                    .map(|i| i.display_name())
                    .or_else(|| r.unresolved_name.clone())
                    .or_else(|| r.item_id.map(|i| format!("#{i}")))
                    .unwrap_or_default(),
                quantity: r.quantity,
                candidates: r.candidates.iter().map(u64::to_string).collect(),
            }
        };
        let mut ids: Vec<_> = self
            .items
            .iter()
            .filter(|item| self.is_reference_pet(item.id))
            .map(|item| item.id)
            .collect();
        ids.sort_unstable();
        let pets = ids
            .iter()
            .filter_map(|id| {
                let item = self.items.get(*id)?;
                let r = relations.and_then(|r| r.pets.get(id));
                Some(PetView {
                    id: id.to_string(),
                    name: item.display_name(),
                    description: item
                        .description
                        .iter()
                        .take(96)
                        .map(|line| line.chars().take(320).collect())
                        .collect(),
                    category: r.map(|r| r.category),
                    tame: r.and_then(|r| r.tame.as_ref()).map(reference),
                    food: r.and_then(|r| r.food.as_ref()).map(reference),
                    accessory: r.and_then(|r| r.accessory.as_ref()).map(reference),
                    evolve_from: r.and_then(|r| r.evolve_from.as_ref()).map(reference),
                    auto_feed: r.is_some_and(|r| r.auto_feed),
                    exchange_materials: r
                        .map(|r| r.exchange_materials.iter().map(reference).collect())
                        .unwrap_or_default(),
                    evolution_materials: r
                        .map(|r| r.evolution_materials.iter().map(reference).collect())
                        .unwrap_or_default(),
                })
            })
            .collect();
        PetCatalogView {
            pets,
            source: relations.map(|r| r.source.clone()),
            source_date: relations.map(|r| r.source_date.clone()),
            relation_warning: self.pet_relations.as_ref().err().cloned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pet_relationships_use_ids_and_keep_ambiguous_items_unresolved() {
        let catalog =
            PetRelations::read(include_bytes!("../../../data/json/pet_relations.json")).unwrap();
        assert_eq!(catalog.pets.len(), 129);
        let knight = &catalog.pets[&9134];
        assert_eq!(knight.evolve_from.as_ref().unwrap().item_id, Some(9133));
        assert_eq!(knight.evolution_materials[0].item_id, Some(1000263));
        assert_eq!(knight.evolution_materials[0].quantity, 200);
        assert!(catalog
            .pets
            .values()
            .flat_map(Relation::references)
            .any(|r| r.item_id.is_none() && r.candidates.len() > 1));
        assert!(catalog
            .pets
            .values()
            .flat_map(Relation::references)
            .all(ItemReference::valid));
    }
}
