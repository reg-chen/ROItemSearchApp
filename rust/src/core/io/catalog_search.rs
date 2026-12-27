//! Bounded, read-only search of the existing runtime data and placement rules.
use super::runtime_catalog::RuntimeCatalog;
use crate::{
    legality::{Attachment, Player},
    official_placement::SourceKind,
    Id, ItemId,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU64,
};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Equipment,
    Card,
    Enchant,
    Skill,
    Monster,
    Rune,
    Pet,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPlayer {
    pub job_id: u32,
    pub base_level: u16,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRequest {
    pub kind: SearchKind,
    #[serde(default)]
    pub eligible_only: bool,
    #[serde(default)]
    pub query: String,
    pub slot: Option<u16>,
    pub socket: Option<u8>,
    pub host_id: Option<String>,
    pub player: Option<SearchPlayer>,
    pub offset: Option<u32>,
    pub limit: Option<u16>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchRow {
    pub id: String,
    pub name: String,
    pub description: Vec<String>,
    /// None: source exists, but requested eligibility is not proven.
    pub eligible: Option<bool>,
    pub reason: Option<String>,
    pub level: Option<u16>,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub rows: Vec<SearchRow>,
    pub total: usize,
    pub offset: usize,
    pub truncated: bool,
}
fn item(id: u64) -> Option<ItemId> {
    NonZeroU64::new(id).map(|id| ItemId(Id::Official(id)))
}
fn matches(q: &str, id: u64, name: &str, extra: &str) -> bool {
    q.is_empty()
        || id.to_string().contains(q)
        || name.to_lowercase().contains(q)
        || extra.to_lowercase().contains(q)
}
fn bounded(text: &str) -> String {
    text.chars().take(320).collect()
}
fn eligibility(result: Result<(), crate::legality::Violation>) -> (Option<bool>, Option<String>) {
    match result {
        Ok(()) => (Some(true), None),
        Err(e) => (Some(false), Some(format!("{e:?}"))),
    }
}
impl RuntimeCatalog {
    pub fn search(&self, request: &SearchRequest) -> Result<SearchPage, String> {
        if request.query.len() > 512 || request.offset.unwrap_or(0) > 100_000 {
            return Err("search input exceeds bounds".into());
        }
        let limit = usize::from(request.limit.unwrap_or(50));
        if !(1..=100).contains(&limit) || request.socket.is_some_and(|s| s >= 4) {
            return Err("search limit/socket out of bounds".into());
        }
        let offset = request.offset.unwrap_or(0) as usize;
        let q = request.query.trim().to_lowercase();
        let player = request.player.as_ref().map(|p| Player {
            job_id: p.job_id,
            base_level: p.base_level,
        });
        let host = match request.host_id.as_deref() {
            None => None,
            Some(s) if s.len() <= 20 => Some(
                s.parse::<u64>()
                    .ok()
                    .and_then(item)
                    .ok_or("invalid host ID")?,
            ),
            Some(_) => return Err("invalid host ID".into()),
        };
        let mut found: Vec<(u64, SearchRow)> = vec![];
        let mut push = |id: u64,
                        name: String,
                        description: Vec<String>,
                        eligible: Option<bool>,
                        reason: Option<String>,
                        level: Option<u16>| {
            found.push((
                id,
                SearchRow {
                    id: id.to_string(),
                    name: bounded(&name),
                    description: description
                        .into_iter()
                        .take(32)
                        .map(|s| bounded(&s))
                        .collect(),
                    eligible,
                    reason,
                    level,
                },
            ));
        };
        match request.kind {
            SearchKind::Skill => {
                let mut max = BTreeMap::new();
                let mut complete = false;
                if let Some(p) = player {
                    if let Ok(tree) = self.trees.for_job(p.job_id, &self.skills) {
                        complete = tree.gaps.is_empty();
                        for n in tree.nodes {
                            if let Some(Ok(id)) = n.id.as_deref().map(str::parse::<u64>) {
                                max.insert(id, n.maximum);
                            }
                        }
                    }
                }
                let mut seen = BTreeSet::new();
                for s in self.skills.labels() {
                    let id = u64::from(s.id.get());
                    if !matches(&q, id, &s.name, &s.code) || !seen.insert(id) {
                        continue;
                    }
                    let level = max.get(&id).copied();
                    let eligible = if level.is_some() {
                        Some(true)
                    } else if complete {
                        Some(false)
                    } else {
                        None
                    };
                    let reason = if level.is_some() {
                        None
                    } else {
                        Some("not in proven job skill tree".into())
                    };
                    push(
                        id,
                        if s.name.is_empty() {
                            s.code.clone()
                        } else {
                            s.name.clone()
                        },
                        vec![s.code.clone()],
                        eligible,
                        reason,
                        level,
                    );
                }
            }
            SearchKind::Monster => {
                for m in &self.monsters {
                    let id = u64::from(m.id.get());
                    if matches(&q, id, &m.name, "") {
                        push(
                            id,
                            m.name.clone(),
                            vec![],
                            None,
                            Some("preset identity only; current monster stats not proven".into()),
                            None,
                        );
                    }
                }
            }
            SearchKind::Rune => {
                for (id, name) in self.runes.display_names() {
                    if matches(&q, id.get(), name, "") {
                        push(
                            id.get(),
                            name.clone(),
                            vec![],
                            None,
                            Some("rune identity; full build limits require validation".into()),
                            None,
                        );
                    }
                }
            }
            kind => {
                let source = match kind {
                    SearchKind::Equipment => SourceKind::Equipment,
                    SearchKind::Card => SourceKind::Card,
                    SearchKind::Enchant => SourceKind::Enchant,
                    SearchKind::Pet => SourceKind::Pet,
                    _ => unreachable!(),
                };
                let evaluate = |id| {
                    let Some(id_t) = item(id) else {
                        return (None, Some("invalid item identity".into()));
                    };
                    let catalog = &self.placements.catalog;
                    let (mut eligible, mut reason) =
                        match (kind, player, request.slot, request.socket, host.as_ref()) {
                            (SearchKind::Equipment, Some(p), Some(slot), _, _) => {
                                eligibility(catalog.equipment_candidate(p, slot, &id_t))
                            }
                            (SearchKind::Card, Some(p), Some(slot), Some(socket), Some(host)) => {
                                eligibility(catalog.attachment_candidate(
                                    p,
                                    slot,
                                    host,
                                    socket,
                                    Attachment::Card,
                                    &id_t,
                                ))
                            }
                            (
                                SearchKind::Enchant,
                                Some(p),
                                Some(slot),
                                Some(socket),
                                Some(host),
                            ) => eligibility(catalog.attachment_candidate(
                                p,
                                slot,
                                host,
                                socket,
                                Attachment::Enchant,
                                &id_t,
                            )),
                            (SearchKind::Enchant, Some(p), Some(slot), Some(socket), None) => {
                                eligibility(catalog.slot_enchant_candidate(p, slot, socket, &id_t))
                            }
                            _ => (None, Some("no complete positive placement context".into())),
                        };
                    if eligible == Some(true) && self.programs.item_metadata(id).is_err() {
                        eligible = Some(false);
                        reason = Some("missing executable program metadata".into());
                    }
                    (eligible, reason)
                };
                let eligible_only = request.eligible_only
                    && matches!(
                        kind,
                        SearchKind::Equipment | SearchKind::Card | SearchKind::Enchant
                    );
                let mut candidates = self
                    .placements
                    .search_kinds
                    .iter()
                    .filter_map(|(id, kinds)| {
                        if !kinds.contains(&source) {
                            return None;
                        }
                        let info = self.items.get(*id)?;
                        if !matches(&q, *id, &info.base_name, &info.resource)
                            || (eligible_only && evaluate(*id).0 != Some(true))
                        {
                            return None;
                        }
                        Some((*id, info))
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|(id, info)| {
                    (
                        if id.to_string() == q || info.base_name.to_lowercase() == q {
                            0
                        } else {
                            1
                        },
                        *id,
                    )
                });
                let total = candidates.len();
                for (id, info) in candidates.into_iter().skip(offset).take(limit) {
                    let (eligible, reason) = if eligible_only {
                        (Some(true), None)
                    } else {
                        evaluate(id)
                    };
                    push(
                        id,
                        info.display_name(),
                        info.description.iter().take(32).cloned().collect(),
                        eligible,
                        reason,
                        None,
                    );
                }
                let rows = found.into_iter().map(|(_, row)| row).collect::<Vec<_>>();
                return Ok(SearchPage {
                    truncated: offset.saturating_add(rows.len()) < total,
                    rows,
                    total,
                    offset,
                });
            }
        }
        found.sort_by_key(|(id, row)| {
            (
                if id.to_string() == q || row.name.to_lowercase() == q {
                    0
                } else {
                    1
                },
                *id,
            )
        });
        let total = found.len();
        let rows = found
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(_, row)| row)
            .collect::<Vec<_>>();
        Ok(SearchPage {
            truncated: offset.saturating_add(rows.len()) < total,
            rows,
            total,
            offset,
        })
    }
}
