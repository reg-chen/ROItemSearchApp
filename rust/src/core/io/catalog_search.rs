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

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Equipment,
    Card,
    Enchant,
    Attachment,
    Skill,
    Monster,
    Rune,
    Pet,
    Unknown,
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
    pub all_items: bool,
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
    pub kind: SearchKind,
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
    q.is_empty() || {
        let id = id.to_string();
        let name = name.to_lowercase();
        let extra = extra.to_lowercase();
        q.split_whitespace()
            .all(|word| id.contains(word) || name.contains(word) || extra.contains(word))
    }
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
        self.search_impl(request, false)
    }
    /// Compact complete match list for the original equipment dropdown.
    /// Uses the same native eligibility predicates as paged search; omits large descriptions.
    pub fn search_choices(&self, request: &SearchRequest) -> Result<SearchPage, String> {
        self.search_impl(request, true)
    }
    fn search_impl(&self, request: &SearchRequest, compact: bool) -> Result<SearchPage, String> {
        if request.query.len() > 512 || request.offset.unwrap_or(0) > 100_000 {
            return Err("search input exceeds bounds".into());
        }
        let limit = if compact {
            100_001
        } else {
            usize::from(request.limit.unwrap_or(50))
        };
        if (!compact && !(1..=100).contains(&limit)) || request.socket.is_some_and(|s| s >= 4) {
            return Err("search limit/socket out of bounds".into());
        }
        let offset = if compact {
            0
        } else {
            request.offset.unwrap_or(0) as usize
        };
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
        let mut push = |kind: SearchKind,
                        id: u64,
                        name: String,
                        description: Vec<String>,
                        eligible: Option<bool>,
                        reason: Option<String>,
                        level: Option<u16>| {
            found.push((
                id,
                SearchRow {
                    kind,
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
                        request.kind,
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
                            request.kind,
                            id,
                            m.name.clone(),
                            vec![],
                            Some(self.monster_snapshot(m.id.get()).is_ok()),
                            Some(match self.monster_snapshot(m.id.get()) {
                                Ok(_) => "local source snapshot; not a live API query".into(),
                                Err(reason) => reason.into(),
                            }),
                            None,
                        );
                    }
                }
            }
            SearchKind::Rune => {
                for (id, name) in self.runes.display_names() {
                    if matches(&q, id.get(), name, "") {
                        let mut description = Vec::new();
                        if let Some(groups) = self.runes.description_groups(*id) {
                            for (&threshold, lines) in groups {
                                if !description.is_empty() {
                                    description.push(String::new());
                                }
                                description.push(format!("{threshold}組套裝效果。"));
                                description.extend(lines.iter().cloned());
                            }
                        }
                        push(
                            request.kind,
                            id.get(),
                            name.clone(),
                            description,
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
            kind => {
                let sources: &[(SearchKind, SourceKind)] = match kind {
                    SearchKind::Equipment => &[(SearchKind::Equipment, SourceKind::Equipment)],
                    SearchKind::Card => &[(SearchKind::Card, SourceKind::Card)],
                    SearchKind::Enchant => &[(SearchKind::Enchant, SourceKind::Enchant)],
                    SearchKind::Attachment => &[
                        (SearchKind::Card, SourceKind::Card),
                        (SearchKind::Enchant, SourceKind::Enchant),
                    ],
                    SearchKind::Pet => &[(SearchKind::Pet, SourceKind::Pet)],
                    SearchKind::Unknown => &[],
                    _ => unreachable!(),
                };
                let evaluate = |id, candidate_kind| {
                    if !sources.iter().any(|(k, _)| *k == candidate_kind) {
                        return (Some(false), Some("different item category".into()));
                    }
                    let Some(id_t) = item(id) else {
                        return (None, Some("invalid item identity".into()));
                    };
                    let catalog = &self.placements.catalog;
                    let (mut eligible, mut reason) = match (
                        candidate_kind,
                        player,
                        request.slot,
                        request.socket,
                        host.as_ref(),
                    ) {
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
                        (SearchKind::Enchant, Some(p), Some(slot), Some(socket), Some(host)) => {
                            eligibility(catalog.attachment_candidate(
                                p,
                                slot,
                                host,
                                socket,
                                Attachment::Enchant,
                                &id_t,
                            ))
                        }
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
                    && !request.all_items
                    && matches!(
                        kind,
                        SearchKind::Equipment
                            | SearchKind::Card
                            | SearchKind::Enchant
                            | SearchKind::Attachment
                    );
                let mut candidates = Vec::new();
                if request.all_items {
                    // Full raw iteminfo browse, not a placement grant. Preserve one
                    // row per identity and prefer an actually eligible typed category.
                    let all_kinds = [
                        (SearchKind::Equipment, SourceKind::Equipment),
                        (SearchKind::Card, SourceKind::Card),
                        (SearchKind::Enchant, SourceKind::Enchant),
                        (SearchKind::Pet, SourceKind::Pet),
                    ];
                    for info in self.items.iter() {
                        let id = info.id;
                        if !q.split_whitespace().all(|word| {
                            matches(word, id, &info.base_name, &info.resource)
                                || info
                                    .description
                                    .iter()
                                    .any(|line| line.to_lowercase().contains(word))
                        }) {
                            continue;
                        }
                        let kinds = self.placements.search_kinds.get(&id);
                        let known = |source| kinds.is_some_and(|k| k.contains(&source));
                        let candidate = sources
                            .iter()
                            .find(|(k, source)| known(*source) && evaluate(id, *k).0 == Some(true))
                            .or_else(|| sources.iter().find(|(_, source)| known(*source)))
                            .or_else(|| all_kinds.iter().find(|(_, source)| known(*source)))
                            .map(|(k, _)| *k)
                            .unwrap_or(SearchKind::Unknown);
                        candidates.push((id, info, candidate));
                    }
                } else {
                    for (id, kinds) in &self.placements.search_kinds {
                        let Some(info) = self.items.get(*id) else {
                            continue;
                        };
                        if !q.split_whitespace().all(|word| {
                            matches(word, *id, &info.base_name, &info.resource)
                                || info
                                    .description
                                    .iter()
                                    .any(|line| line.to_lowercase().contains(word))
                        }) {
                            continue;
                        }
                        for &(candidate_kind, source) in sources {
                            if kinds.contains(&source)
                                && (!eligible_only || evaluate(*id, candidate_kind).0 == Some(true))
                            {
                                candidates.push((*id, info, candidate_kind));
                            }
                        }
                    }
                }
                candidates.sort_by_key(|(id, info, candidate_kind)| {
                    (
                        if id.to_string() == q || info.base_name.to_lowercase() == q {
                            0
                        } else {
                            1
                        },
                        *id,
                        *candidate_kind,
                    )
                });
                let total = candidates.len();
                if compact && total > 100_000 {
                    return Err(
                        "matching catalog exceeds complete selector bound; refine query".into(),
                    );
                }
                for (id, info, candidate_kind) in candidates.into_iter().skip(offset).take(limit) {
                    let (eligible, reason) = if eligible_only {
                        (Some(true), None)
                    } else {
                        evaluate(id, candidate_kind)
                    };
                    push(
                        candidate_kind,
                        id,
                        info.display_name(),
                        if compact {
                            vec![]
                        } else {
                            info.description.iter().take(32).cloned().collect()
                        },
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
        if compact && total > 100_000 {
            return Err("matching catalog exceeds complete selector bound; refine query".into());
        }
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
