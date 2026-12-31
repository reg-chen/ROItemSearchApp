//! Reverse lookup over the existing official query graphs. The shared route
//! groups keep a common material/output tied to many equipment targets without
//! storing the cross product in memory. Numeric IDs only; unresolved/ambiguous
//! resource codes never become guessed relations.
use super::{Catalog, QueryKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelatedKind {
    Enchant,
    Lapine,
    Reform,
    Rune,
    Pet,
}
impl RelatedKind {
    pub fn query(self) -> Option<QueryKind> {
        Some(match self {
            Self::Enchant => QueryKind::Enchant,
            Self::Lapine => QueryKind::Lapine,
            Self::Reform => QueryKind::Reform,
            Self::Rune => QueryKind::Rune,
            Self::Pet => return None,
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RelatedRole {
    Target,
    Output,
    UpgradeInput,
    Material,
    ResetMaterial,
    Tool,
    ActivationMaterial,
    RuneMaterial,
    UpgradeMaterial,
    PetEgg,
    PetFood,
    PetTaming,
    PetAccessory,
    PetEvolutionMaterial,
    PetEvolutionOutput,
    PetEvolutionInput,
    PetExchangeMaterial,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelatedReference {
    pub kind: RelatedKind,
    pub target_id: String,
    pub route_id: String,
    pub target_label: String,
    pub route_label: String,
    pub roles: Vec<RelatedRole>,
}

struct RouteGroup {
    kind: RelatedKind,
    route_id: String,
    route_label: String,
    targets: Vec<u64>,
}
#[derive(Default)]
pub(super) struct RelatedIndex {
    routes: Vec<RouteGroup>,
    by_item: BTreeMap<u64, BTreeSet<(usize, RelatedRole)>>,
    edges: usize,
}
const MAX_GROUPS: usize = 100_000;
const MAX_EDGES: usize = 1_000_000;
const MAX_RESULTS: usize = 50_000;
type Links = BTreeSet<(u64, RelatedRole)>;

impl RelatedIndex {
    fn add(&mut self, group: RouteGroup, mut links: Links) -> Result<(), String> {
        if group.targets.is_empty() {
            return Ok(());
        }
        links.extend(group.targets.iter().map(|id| (*id, RelatedRole::Target)));
        self.edges = self
            .edges
            .checked_add(links.len())
            .ok_or("related index overflow")?;
        if self.routes.len() >= MAX_GROUPS || self.edges > MAX_EDGES {
            return Err("related index exceeds source bounds".into());
        }
        let index = self.routes.len();
        self.routes.push(group);
        for (id, role) in links {
            if id > 0 {
                self.by_item.entry(id).or_default().insert((index, role));
            }
        }
        Ok(())
    }

    pub(super) fn build(c: &Catalog) -> Result<Self, String> {
        use RelatedRole::*;
        let mut index = Self::default();
        let group = |kind, route_id, route_label, targets: Vec<u64>| RouteGroup {
            kind,
            route_id,
            route_label,
            targets,
        };
        let mut add = |group, links| index.add(group, links);
        for table in &c.enchant {
            let targets = table
                .targets
                .iter()
                .filter_map(|code| c.item_id(code))
                .filter(|id| *id > 0)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            for sid in &table.slot_order {
                let Some(slot) = table.slots.get(sid).filter(|slot| !slot.rows.is_empty()) else {
                    continue;
                };
                let mut links = Links::new();
                let mut code = |code: &str, role| {
                    if let Some(id) = c.item_id(code) {
                        links.insert((id, role));
                    }
                };
                for m in &slot.require.materials {
                    code(&m.code, Material);
                }
                for row in &slot.rows {
                    code(&row.output, Output);
                    if let Some(from) = &row.from {
                        code(from, UpgradeInput);
                    }
                    for m in &row.cost.materials {
                        code(&m.code, Material);
                    }
                }
                if let Some(reset) = table.reset.as_ref().filter(|r| r.enabled) {
                    for m in &reset.cost.materials {
                        code(&m.code, ResetMaterial);
                    }
                }
                let route_id = format!("{}:{sid}", table.id);
                let label = format!("{} / #{}", table.label, u16::from(*sid) + 1);
                add(
                    group(RelatedKind::Enchant, route_id, label, targets.clone()),
                    links,
                )?;
            }
        }
        for b in c.lapine.iter().filter(|b| c.lapine_affix_eligible(b)) {
            let targets = b
                .targets
                .iter()
                .map(|t| t.item_id)
                .filter(|id| *id > 0)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            add(
                group(
                    RelatedKind::Lapine,
                    format!("lapine:{}", b.key),
                    c.name(b.item_id),
                    targets,
                ),
                [(b.item_id, Tool)].into_iter().collect(),
            )?;
        }
        for r in &c.reform {
            let Some(base) = c.item_id(&r.base).filter(|id| *id > 0) else {
                continue;
            };
            let mut links = Links::new();
            if let Some(output) = c.item_id(&r.result) {
                links.insert((output, Output));
            }
            if let Some(tool) = r.group.as_deref().and_then(|code| c.item_id(code)) {
                links.insert((tool, Tool));
            }
            for m in &r.materials {
                if let Some(id) = c.item_id(&m.code) {
                    links.insert((id, Material));
                }
            }
            let label = r
                .group
                .as_deref()
                .map(|g| c.name_code(g))
                .unwrap_or_else(|| format!("ID {}", r.id));
            add(
                group(
                    RelatedKind::Reform,
                    r.id.to_string(),
                    label.clone(),
                    vec![base],
                ),
                links.clone(),
            )?;
            if c.reform_eligible(r) {
                add(
                    group(
                        RelatedKind::Lapine,
                        format!("reform:{}", r.id),
                        format!("{} → {}", label, c.name_code(&r.result)),
                        vec![base],
                    ),
                    links,
                )?;
            }
        }
        for stone in &c.rune {
            let mut links = Links::new();
            links.extend(
                stone
                    .activation
                    .iter()
                    .map(|m| (m.item_id, ActivationMaterial)),
            );
            links.extend(
                stone
                    .runes
                    .iter()
                    .flat_map(|r| r.materials.iter().map(|m| (m.item_id, RuneMaterial))),
            );
            links.extend(
                stone
                    .upgrades
                    .iter()
                    .flat_map(|u| u.materials.iter().map(|m| (m.item_id, UpgradeMaterial))),
            );
            add(
                group(
                    RelatedKind::Rune,
                    stone.item_id.to_string(),
                    stone.name.clone(),
                    vec![stone.item_id],
                ),
                links,
            )?;
        }
        Ok(index)
    }

    fn matches(&self, id: u64, kind: RelatedKind, target: u64, route: &str) -> bool {
        self.by_item
            .get(&id)
            .into_iter()
            .flatten()
            .any(|(index, role)| {
                let group = &self.routes[*index];
                group.kind == kind
                    && group.route_id == route
                    && group.targets.contains(&target)
                    && (*role != RelatedRole::Target || id == target)
            })
    }
    fn rows(&self, c: &Catalog, id: u64) -> Result<Vec<RelatedReference>, String> {
        let mut found: BTreeMap<(RelatedKind, u64, &str), (&str, BTreeSet<RelatedRole>)> =
            BTreeMap::new();
        for (index, role) in self.by_item.get(&id).into_iter().flatten() {
            let group = &self.routes[*index];
            for target in &group.targets {
                if *role == RelatedRole::Target && *target != id {
                    continue;
                }
                found
                    .entry((group.kind, *target, &group.route_id))
                    .or_insert_with(|| (&group.route_label, BTreeSet::new()))
                    .1
                    .insert(*role);
                if found.len() > MAX_RESULTS {
                    return Err("related items exceed query bound".into());
                }
            }
        }
        Ok(found
            .into_iter()
            .map(|((kind, target, route), (label, roles))| RelatedReference {
                kind,
                target_id: target.to_string(),
                route_id: route.to_owned(),
                target_label: c.name(target),
                route_label: label.to_owned(),
                roles: roles.into_iter().collect(),
            })
            .collect())
    }
}
impl Catalog {
    pub fn related_items(&self, id: u64) -> Result<Vec<RelatedReference>, String> {
        self.related.as_ref().map_err(Clone::clone)?.rows(self, id)
    }
    pub fn has_related_item(&self, id: u64, kind: RelatedKind, target: u64, route: &str) -> bool {
        self.related
            .as_ref()
            .is_ok_and(|index| index.matches(id, kind, target, route))
    }
}
