//! Bounded, read-only source view of actual item and set data. No evaluation.
use super::runtime_catalog::RuntimeCatalog;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_IDS: usize = 64;
const MAX_LINES: usize = 96;
const MAX_LINE_CHARS: usize = 320;
const MAX_SETS: usize = 128;
const MAX_MEMBERS: usize = 64;
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSource {
    pub id: String,
    pub name: Option<String>,
    pub description: Vec<String>,
    pub raw_program: Vec<String>,
    pub program_state: &'static str,
    pub item_type: Option<String>,
    pub static_values: Option<Vec<Option<String>>>,
    pub truncated: bool,
}
/// Item lookup includes the already-validated unit exchange projection.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPriceReference {
    #[serde(flatten)]
    pub item: ItemSource,
    pub equipment: bool,
    pub exchange_cost: Option<crate::core::tools::exchange::ExchangeUnitCost>,
    pub exchange_material_names: BTreeMap<u64, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetMember {
    pub id: String,
    pub name: Option<String>,
    pub present: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSource {
    pub id: String,
    pub name: Option<String>,
    pub members: Vec<SetMember>,
    pub raw_program: Vec<String>,
    pub source_complete: bool,
    pub all_members_present: bool,
    pub truncated: bool,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSources {
    pub items: Vec<ItemSource>,
    pub sets: Vec<SetSource>,
    pub evaluation_status: &'static str,
    pub truncated: bool,
}
/// An actually executed set occurrence, with its original program and the
/// exact index of its report in CharacterEffectResult. Read-only projection.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveSetSource {
    pub invocation_index: usize,
    pub slot: u16,
    pub source: SetSource,
}

fn bounded(value: &str) -> String {
    value.chars().take(MAX_LINE_CHARS).collect()
}
fn lines<'a>(values: impl Iterator<Item = &'a str>) -> (Vec<String>, bool) {
    let mut truncated = false;
    let mut rows = Vec::new();
    for value in values {
        if rows.len() >= MAX_LINES {
            truncated = true;
            break;
        }
        let mut chars = value.chars();
        rows.push(chars.by_ref().take(MAX_LINE_CHARS).collect());
        truncated |= chars.next().is_some();
    }
    (rows, truncated)
}
impl RuntimeCatalog {
    pub fn item_price_reference(&self, id: &str) -> Result<ItemPriceReference, String> {
        let item_id = crate::core::entities::build::parse_official_id(id)
            .map(std::num::NonZeroU64::get)
            .ok_or("invalid item identity")?;
        let item = self
            .item_sources(&[id.to_owned()])?
            .items
            .into_iter()
            .next()
            .filter(|item| item.name.is_some())
            .ok_or("Item not present in the selected catalog")?;
        let exchange_cost = self.exchange.unit_costs().get(&item_id).cloned();
        let exchange_material_names = exchange_cost
            .iter()
            .flat_map(|cost| cost.materials.keys())
            .filter_map(|id| self.items.get(*id).map(|item| (*id, item.display_name())))
            .collect();
        let equipment = self.placements.reference_kinds.get(&item_id)
            == Some(&crate::official_placement::SourceKind::Equipment);
        Ok(ItemPriceReference {
            item,
            equipment,
            exchange_cost,
            exchange_material_names,
        })
    }

    /// No name-based weapon inference: delegate to the canonical placement rule.
    pub fn equipment_occupies_offhand(
        &self,
        player: crate::legality::Player,
        item: &crate::ItemId,
    ) -> bool {
        self.placements.catalog.occupies_offhand(player, item)
    }

    /// Source label if one exists, otherwise stable member names for display;
    /// these labels never become an identity or a calculation key.
    pub fn set_display_name(&self, id: u64) -> Option<String> {
        let members = self.programs.set_members(id)?;
        if let Some(info) = self.items.get(id) {
            return Some(bounded(&info.display_name()));
        }
        let ids: BTreeSet<_> = members.iter().copied().collect();
        Some(bounded(
            &ids.into_iter()
                .map(|member| {
                    self.items
                        .get(member)
                        .map(|info| info.display_name())
                        .unwrap_or_else(|| format!("ID:{member}"))
                })
                .collect::<Vec<_>>()
                .join(" / "),
        ))
    }

    /// Enumerate only executed combo reports, not merely a matching set of
    /// displayed names or IDs. Report events remain in the original calculation.
    pub fn active_set_sources(
        &self,
        character: &crate::character::CharacterCalculation,
    ) -> Vec<ActiveSetSource> {
        let pass = &character.effects.character.loadout.effects;
        pass.invocations
            .iter()
            .enumerate()
            .filter(|(_, inv)| inv.combo)
            .map(|(index, inv)| {
                let program = self.programs.item_source(inv.item);
                let (raw_program, program_truncated) = program
                    .as_ref()
                    .map(|p| lines(p.iter().map(|l| l.source.as_str())))
                    .unwrap_or_default();
                let required = self.programs.set_members(inv.item);
                let members: BTreeSet<_> = required.into_iter().flatten().copied().collect();
                let truncated = program_truncated || members.len() > MAX_MEMBERS;
                ActiveSetSource {
                    invocation_index: index,
                    slot: inv.slot,
                    source: SetSource {
                        id: inv.item.to_string(),
                        name: self.set_display_name(inv.item),
                        members: members
                            .into_iter()
                            .take(MAX_MEMBERS)
                            .map(|id| SetMember {
                                id: id.to_string(),
                                name: self.items.get(id).map(|info| bounded(&info.display_name())),
                                present: true,
                            })
                            .collect(),
                        raw_program,
                        source_complete: required.is_some() && program.is_ok(),
                        all_members_present: required.is_some(),
                        truncated,
                    },
                }
            })
            .collect()
    }

    /// Request is a set of displayed item IDs, not a validated Build. Set
    /// membership presence here never means an evaluated active effect.
    pub fn item_sources(&self, ids: &[String]) -> Result<ItemSources, String> {
        if ids.len() > MAX_IDS {
            return Err("too many item source IDs".into());
        }
        let mut selected = BTreeSet::new();
        for id in ids {
            let n = id
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0 && n.to_string() == *id)
                .ok_or("invalid official item source ID")?;
            selected.insert(n);
        }
        let name = |id| self.items.get(id).map(|item| bounded(&item.display_name()));
        let mut items = Vec::new();
        let mut groups = BTreeMap::new();
        for &id in &selected {
            let (description, desc_truncated) = self
                .items
                .get(id)
                .map(|i| lines(i.description.iter().map(String::as_str)))
                .unwrap_or_default();
            let program = self.programs.item_source(id);
            let (raw_program, program_truncated) = program
                .as_ref()
                .map(|p| lines(p.iter().map(|l| l.source.as_str())))
                .unwrap_or_default();
            let metadata = self.programs.item_metadata(id).ok();
            let program_state = if program.is_err() {
                "missing"
            } else if metadata.is_none() {
                "metadata_error"
            } else {
                "available"
            };
            for (set, members) in self.programs.referenced_sets(id) {
                groups.entry(set).or_insert(members);
            }
            items.push(ItemSource {
                id: id.to_string(),
                name: name(id),
                description,
                raw_program,
                program_state,
                item_type: metadata.map(|m| format!("{:?}", m.kind)),
                static_values: metadata.and_then(|m| {
                    m.stats.as_ref().map(|s| {
                        s.values
                            .iter()
                            .take(64)
                            .map(|v| v.map(|v| v.to_string()))
                            .collect()
                    })
                }),
                truncated: desc_truncated
                    || program_truncated
                    || metadata
                        .and_then(|m| m.stats.as_ref())
                        .is_some_and(|s| s.values.len() > 64),
            });
        }
        let mut truncated = groups.len() > MAX_SETS;
        let mut sets = Vec::new();
        for (id, required) in groups.into_iter().take(MAX_SETS) {
            let prog = self.programs.item_source(id);
            let (raw_program, prog_truncated) = prog
                .as_ref()
                .map(|p| lines(p.iter().map(|l| l.source.as_str())))
                .unwrap_or_default();
            let source_complete = required.is_some() && prog.is_ok();
            let all_members_present = required
                .as_ref()
                .is_some_and(|r| !r.is_empty() && r.iter().all(|id| selected.contains(id)));
            let member_truncated = required.as_ref().is_some_and(|r| r.len() > MAX_MEMBERS);
            let members = required
                .into_iter()
                .flatten()
                .take(MAX_MEMBERS)
                .map(|n| SetMember {
                    id: n.to_string(),
                    name: name(*n),
                    present: selected.contains(n),
                })
                .collect();
            sets.push(SetSource {
                id: id.to_string(),
                name: self.set_display_name(id).or_else(|| name(id)),
                members,
                raw_program,
                source_complete,
                all_members_present,
                truncated: prog_truncated || member_truncated,
            });
        }
        truncated |= items.iter().any(|i| i.truncated) || sets.iter().any(|s| s.truncated);
        Ok(ItemSources {
            items,
            sets,
            evaluation_status: "source_only",
            truncated,
        })
    }
}
