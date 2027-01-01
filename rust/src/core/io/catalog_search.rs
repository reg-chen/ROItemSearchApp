//! Bounded, read-only search of the existing runtime data and placement rules.
use super::runtime_catalog::RuntimeCatalog;
use crate::{
    legality::{Attachment, CandidateEligibility, LegalityError, PlacementMode, Player, Violation},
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
/// Browse-only categories, separate from equipment legality.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceCategory {
    Equipment,
    Weapon,
    Armor,
    Costume,
    Shadow,
    Card,
    Enchant,
    Pet,
    Consumable,
    Unknown,
}
impl ReferenceCategory {
    fn source_kind(self) -> SearchKind {
        match self {
            Self::Equipment | Self::Weapon | Self::Armor | Self::Costume | Self::Shadow => {
                SearchKind::Equipment
            }
            Self::Card => SearchKind::Card,
            Self::Enchant => SearchKind::Enchant,
            Self::Pet => SearchKind::Pet,
            Self::Consumable | Self::Unknown => SearchKind::Unknown,
        }
    }
}
/// A reference-only filter. Numeric IDs remain real equipment slots; named
/// combinations describe the exact set of compatible/occupied parts, never a
/// new equipment slot or a change to character placement rules.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ReferencePart {
    Slot(u16),
    Group(ReferencePartGroup),
}
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReferencePartGroup {
    UpperMiddle,
    MiddleLower,
    UpperLower,
    UpperMiddleLower,
    AccessoryAll,
}
impl ReferencePart {
    fn allowed(self, category: Option<ReferenceCategory>) -> bool {
        use ReferenceCategory as C;
        use ReferencePartGroup as G;
        match self {
            Self::Slot(slot) => match category {
                Some(C::Armor) => [2, 3, 5, 6, 7, 8, 10, 11, 12].contains(&slot),
                Some(C::Weapon) => slot == 110,
                Some(C::Card) => [2, 3, 4, 5, 6, 7, 8, 10, 11, 12].contains(&slot),
                Some(C::Costume) => [41, 42, 43, 44].contains(&slot),
                Some(C::Shadow) => [30, 31, 32, 33, 34, 35].contains(&slot),
                _ => false,
            },
            Self::Group(G::AccessoryAll) => {
                matches!(category, Some(C::Armor | C::Card | C::Shadow))
            }
            Self::Group(_) => matches!(category, Some(C::Armor | C::Costume | C::Card)),
        }
    }

    fn matches(self, category: ReferenceCategory, slots: &BTreeSet<u16>) -> bool {
        use ReferenceCategory as C;
        use ReferencePartGroup as G;
        let head = if category == C::Costume {
            [41, 42, 43]
        } else {
            [10, 11, 12]
        };
        let accessory = if category == C::Shadow {
            [34, 35]
        } else {
            [7, 8]
        };
        let exact = |family: &[u16], wanted: &[u16]| {
            family
                .iter()
                .all(|slot| slots.contains(slot) == wanted.contains(slot))
        };
        match self {
            Self::Slot(slot) if head.contains(&slot) => exact(&head, &[slot]),
            Self::Slot(slot) if accessory.contains(&slot) => exact(&accessory, &[slot]),
            Self::Slot(slot) => slots.contains(&slot),
            Self::Group(G::UpperMiddle) => exact(&head, &head[..2]),
            Self::Group(G::MiddleLower) => exact(&head, &head[1..]),
            Self::Group(G::UpperLower) => exact(&head, &[head[0], head[2]]),
            Self::Group(G::UpperMiddleLower) => exact(&head, &head),
            Self::Group(G::AccessoryAll) => exact(&accessory, &accessory),
        }
    }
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
    /// Manual hole picker: only cards in actual card sockets, otherwise enchants.
    /// Browse references may span the matching equipment part.
    /// Does not alter candidate eligibility or calculation validation.
    #[serde(default)]
    pub attachment_part_browse: bool,
    #[serde(default)]
    pub placement_mode: PlacementMode,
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
    /// An allowed candidate that is not a native legal placement.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub forced: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub placement_issues: Vec<crate::core::calculation::diagnostics::Issue>,
    pub level: Option<u16>,
    /// Core-proven offhand occupancy when choosing a right-hand weapon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occupies_offhand: Option<bool>,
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
impl RuntimeCatalog {
    pub fn search(&self, request: &SearchRequest) -> Result<SearchPage, String> {
        self.search_impl(request, false, None, false, None, None)
    }
    /// Compact complete match list for the original equipment dropdown.
    /// Uses the same native eligibility predicates as paged search; omits large descriptions.
    pub fn search_choices(&self, request: &SearchRequest) -> Result<SearchPage, String> {
        self.search_impl(request, true, None, false, None, None)
    }
    /// Read-only item reference: categories originate from typed item placement
    /// sources, and filter the complete match set before paging. Unknown means
    /// no known equipment/card/enchant/pet source, not a name-based heuristic.
    pub fn item_reference_search(
        &self,
        query: String,
        offset: u32,
        category: Option<ReferenceCategory>,
        slot: Option<u16>,
        weapon_class: Option<u32>,
    ) -> Result<SearchPage, String> {
        self.item_reference_search_part(
            query,
            offset,
            category,
            slot.map(ReferencePart::Slot),
            weapon_class,
        )
    }

    pub fn item_reference_search_part(
        &self,
        query: String,
        offset: u32,
        category: Option<ReferenceCategory>,
        part: Option<ReferencePart>,
        weapon_class: Option<u32>,
    ) -> Result<SearchPage, String> {
        if part.is_some_and(|p| !p.allowed(category))
            || weapon_class.is_some_and(|c| {
                category != Some(ReferenceCategory::Weapon)
                    || part.is_some()
                    || !(1..=23).contains(&c)
            })
        {
            return Err("invalid item reference subtype".into());
        }
        self.search_impl(
            &SearchRequest {
                kind: category
                    .map(ReferenceCategory::source_kind)
                    .unwrap_or(SearchKind::Equipment),
                all_items: true,
                eligible_only: false,
                attachment_part_browse: false,
                placement_mode: PlacementMode::Strict,
                query,
                slot: None,
                socket: None,
                host_id: None,
                player: None,
                offset: Some(offset),
                limit: Some(100),
            },
            false,
            category,
            true,
            weapon_class,
            part,
        )
    }

    fn reference_category(&self, id: u64, source: SearchKind) -> ReferenceCategory {
        use ReferenceCategory as C;
        let slots = self.placements.reference_slots.get(&id);
        let has =
            |predicate: fn(u16) -> bool| slots.is_some_and(|ss| ss.iter().copied().any(predicate));
        if self.is_reference_pet(id) {
            return C::Pet;
        }
        match source {
            SearchKind::Pet => C::Unknown,
            SearchKind::Card => C::Card,
            SearchKind::Enchant => C::Enchant,
            SearchKind::Equipment if has(|s| (41..=44).contains(&s)) => C::Costume,
            SearchKind::Equipment if has(|s| (30..=35).contains(&s)) => C::Shadow,
            SearchKind::Equipment if has(|s| matches!(s, 4 | 110)) => C::Weapon,
            SearchKind::Equipment if slots.is_some() => C::Armor,
            SearchKind::Equipment => C::Equipment,
            _ if self.placements.consumable_references.contains(&id)
                || self
                    .buffs
                    .selection_presets()
                    .iter()
                    .any(|p| p.item_id == id) =>
            {
                C::Consumable
            }
            _ => C::Unknown,
        }
    }
    fn search_impl(
        &self,
        request: &SearchRequest,
        compact: bool,
        category: Option<ReferenceCategory>,
        reference_mode: bool,
        weapon_class: Option<u32>,
        reference_part: Option<ReferencePart>,
    ) -> Result<SearchPage, String> {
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
        let mut push =
            |kind: SearchKind,
             id: u64,
             name: String,
             description: Vec<String>,
             eligible: Option<bool>,
             reason: Option<String>,
             level: Option<u16>,
             placement_issues: Vec<crate::core::calculation::diagnostics::Issue>| {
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
                        forced: eligible == Some(true) && !placement_issues.is_empty(),
                        placement_issues,
                        level,
                        occupies_offhand: if kind == SearchKind::Equipment
                            && request.slot == Some(4)
                        {
                            player
                                .zip(item(id))
                                .map(|(p, item)| self.equipment_occupies_offhand(p, &item))
                        } else {
                            None
                        },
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
                        vec![],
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
                            vec![],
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
                            vec![],
                        );
                    }
                }
            }
            kind => {
                let manual_attachment = kind == SearchKind::Attachment
                    && request.attachment_part_browse
                    && !(request.placement_mode == PlacementMode::Forced && host.is_none());
                let sources: &[(SearchKind, SourceKind)] = match kind {
                    SearchKind::Equipment => &[(SearchKind::Equipment, SourceKind::Equipment)],
                    SearchKind::Card => &[(SearchKind::Card, SourceKind::Card)],
                    SearchKind::Enchant => &[(SearchKind::Enchant, SourceKind::Enchant)],
                    SearchKind::Attachment if manual_attachment => {
                        match host
                            .as_ref()
                            .and_then(|host| self.placements.catalog.card_sockets(host))
                            .zip(request.socket)
                        {
                            Some((count, socket)) if socket < count => {
                                &[(SearchKind::Card, SourceKind::Card)]
                            }
                            Some(_) => &[(SearchKind::Enchant, SourceKind::Enchant)],
                            None => &[],
                        }
                    }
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
                        return (Some(false), Some("different item category".into()), vec![]);
                    }
                    let Some(id_t) = item(id) else {
                        return (None, Some("invalid item identity".into()), vec![]);
                    };
                    let catalog = &self.placements.catalog;
                    let mode = request.placement_mode;
                    let result: Result<CandidateEligibility, Violation> = match (
                        candidate_kind,
                        player,
                        request.slot,
                        request.socket,
                        host.as_ref(),
                    ) {
                        (SearchKind::Equipment, Some(p), Some(slot), _, _) => {
                            catalog.equipment_candidate_with_mode(p, slot, &id_t, mode)
                        }
                        (SearchKind::Card, Some(p), Some(slot), Some(socket), Some(host)) => {
                            catalog.attachment_candidate_with_mode(
                                p,
                                slot,
                                host,
                                socket,
                                Attachment::Card,
                                &id_t,
                                mode,
                            )
                        }
                        (SearchKind::Enchant, Some(p), Some(slot), Some(socket), Some(host)) => {
                            catalog.attachment_candidate_with_mode(
                                p,
                                slot,
                                host,
                                socket,
                                Attachment::Enchant,
                                &id_t,
                                mode,
                            )
                        }
                        (SearchKind::Card, Some(p), Some(slot), Some(socket), None) => catalog
                            .detached_attachment_candidate(
                                p,
                                slot,
                                socket,
                                Attachment::Card,
                                &id_t,
                                mode,
                            ),
                        (SearchKind::Enchant, Some(p), Some(slot), Some(socket), None) => {
                            let independent = catalog.slot_enchant_candidate_with_mode(
                                p,
                                slot,
                                socket,
                                &id_t,
                                PlacementMode::Strict,
                            );
                            if mode == PlacementMode::Forced && independent.is_err() {
                                catalog.detached_attachment_candidate(
                                    p,
                                    slot,
                                    socket,
                                    Attachment::Enchant,
                                    &id_t,
                                    mode,
                                )
                            } else {
                                independent
                            }
                        }
                        _ => {
                            return (
                                None,
                                Some("no complete positive placement context".into()),
                                vec![],
                            )
                        }
                    };
                    // Candidate access needs an actual executable item and host.
                    let result = result.and_then(|eligibility| {
                        self.programs
                            .item_metadata(id)
                            .map_err(Violation::MissingProgram)?;
                        if matches!(candidate_kind, SearchKind::Card | SearchKind::Enchant) {
                            if let Some(crate::ItemId(Id::Official(host))) = host.as_ref() {
                                self.programs
                                    .item_metadata(host.get())
                                    .map_err(Violation::MissingProgram)?;
                            }
                        }
                        Ok(eligibility)
                    });
                    let error = |violation| LegalityError {
                        slot: request.slot.unwrap_or_default(),
                        item: Some(id_t.clone()),
                        socket: if candidate_kind == SearchKind::Equipment {
                            None
                        } else {
                            request.socket
                        },
                        violation,
                    };
                    match result {
                        Ok(eligibility) => {
                            let issues = eligibility
                                .violations
                                .into_iter()
                                .map(|v| error(v).forced_issue())
                                .collect();
                            (Some(true), None, issues)
                        }
                        Err(v) => {
                            let reason = format!("{v:?}");
                            (Some(false), Some(reason), vec![error(v).issue()])
                        }
                    }
                };
                // General all-items browse remains a separate source-only view.
                // The compact equipment selector never enumerates raw iteminfo.
                let all_items = request.all_items
                    && !manual_attachment
                    && !compact
                    && request.placement_mode == PlacementMode::Strict;
                let eligible_only = request.eligible_only
                    && !all_items
                    && matches!(
                        kind,
                        SearchKind::Equipment
                            | SearchKind::Card
                            | SearchKind::Enchant
                            | SearchKind::Attachment
                    );
                let mut candidates = Vec::new();
                if all_items {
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
                        let candidate = if reference_mode {
                            if self.is_reference_pet(id) {
                                SearchKind::Pet
                            } else {
                                // Reference facets must never change the primary
                                // category of the same raw item.
                                self.placements
                                    .reference_kinds
                                    .get(&id)
                                    .and_then(|source| {
                                        all_kinds.iter().find(|(_, kind)| kind == source)
                                    })
                                    .map(|(kind, _)| *kind)
                                    .unwrap_or(SearchKind::Unknown)
                            }
                        } else {
                            let kinds = self.placements.search_kinds.get(&id);
                            let known = |source| kinds.is_some_and(|k| k.contains(&source));
                            sources
                                .iter()
                                .find(|(k, source)| {
                                    known(*source) && evaluate(id, *k).0 == Some(true)
                                })
                                .or_else(|| sources.iter().find(|(_, source)| known(*source)))
                                .or_else(|| all_kinds.iter().find(|(_, source)| known(*source)))
                                .map(|(k, _)| *k)
                                .unwrap_or(SearchKind::Unknown)
                        };
                        if reference_mode {
                            use ReferenceCategory as C;
                            let actual = self.reference_category(id, candidate);
                            let category_matches = category.is_none_or(|wanted| {
                                wanted == actual
                                    || wanted == C::Equipment
                                        && matches!(actual, C::Weapon | C::Armor)
                            });
                            let slot_matches = reference_part.is_none_or(|part| {
                                self.placements
                                    .reference_slots
                                    .get(&id)
                                    .is_some_and(|slots| part.matches(actual, slots))
                            });
                            let weapon_matches = weapon_class.is_none_or(|class| self.programs.item_metadata(id)
                                .ok().and_then(|m| m.value(crate::core::entities::item_metadata::ItemField::WeaponClass))
                                == Some(i128::from(class)));
                            if category_matches && slot_matches && weapon_matches {
                                candidates.push((id, info, candidate));
                            }
                        } else {
                            candidates.push((id, info, candidate));
                        }
                    }
                } else {
                    for (id, kinds) in &self.placements.search_kinds {
                        let Some(info) = self.items.get(*id) else {
                            continue;
                        };
                        if !self.programs.has_equip_effect_definition(*id)
                            && !(self.programs.item_metadata(*id).is_ok()
                                && (self.attacks.references_item(*id)
                                    || self.skill_triggers.references_item(*id)))
                        {
                            continue;
                        }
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
                                && (!eligible_only
                                    || evaluate(*id, candidate_kind).0 == Some(true)
                                    || (manual_attachment
                                        && request.slot.zip(item(*id)).is_some_and(
                                            |(slot, item)| match candidate_kind {
                                                SearchKind::Enchant => self
                                                    .placements
                                                    .catalog
                                                    .enchant_part_reference(slot, &item),
                                                SearchKind::Card => {
                                                    self.placements.catalog.card_part_reference(
                                                        slot,
                                                        host.as_ref(),
                                                        &item,
                                                    )
                                                }
                                                _ => false,
                                            },
                                        )))
                            {
                                candidates.push((*id, info, candidate_kind));
                            }
                        }
                    }
                }
                // The raw item catalog is hash-indexed, so sorting may compare
                // the same row many times. Normalize ranking keys once.
                candidates.sort_by_cached_key(|(id, info, candidate_kind)| {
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
                    let (eligible, reason, placement_issues) = evaluate(id, candidate_kind);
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
                        placement_issues,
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
        found.sort_by_cached_key(|(id, row)| {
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
