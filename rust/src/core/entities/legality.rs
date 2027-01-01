//! ID-based positive placement evidence. Adapters resolve source data once;
//! calculation requests never guess legality from a localized display name.
use crate::loadout::LoadoutCatalog;
use crate::{Equipment, Id, ItemId};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

/// Both socket vectors index the same four physical positions (not compact
/// arrays of cards and enchants). This agrees with the v3/preset IO contract.
pub const PHYSICAL_SOCKETS: usize = 4;

/// Explicit request policy. Forced mode permits known occurrences at hypothetical
/// locations, never unknown identities, invalid request structure or missing rules.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlacementMode {
    #[default]
    Strict,
    Forced,
}

pub(crate) fn editor_slot(slot: u16) -> bool {
    matches!(slot, 2..=8 | 10..=12 | 30..=35 | 41..=44 | 110)
}

/// The result of an allowed candidate; empty violations means natively legal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidateEligibility {
    pub violations: Vec<Violation>,
}

impl CandidateEligibility {
    fn permit(&mut self, violation: Violation, mode: PlacementMode) -> Result<(), Violation> {
        if mode == PlacementMode::Strict {
            Err(violation)
        } else {
            if !self.violations.contains(&violation) {
                self.violations.push(violation);
            }
            Ok(())
        }
    }
    pub fn is_forced(&self) -> bool {
        !self.violations.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    pub job_id: u32,
    pub base_level: u16,
}

/// Explicit positive job evidence. An empty job set is not unrestricted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Jobs {
    Any,
    Only(JobSet),
}

/// Sorted immutable job IDs. Clones share the allocation; identical sets are
/// interned within each catalog (never in a process-global cache).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobSet(Arc<[u32]>);

impl From<HashSet<u32>> for JobSet {
    fn from(ids: HashSet<u32>) -> Self {
        ids.into_iter().collect()
    }
}

impl<const N: usize> From<[u32; N]> for JobSet {
    fn from(ids: [u32; N]) -> Self {
        ids.into_iter().collect()
    }
}

impl FromIterator<u32> for JobSet {
    fn from_iter<T: IntoIterator<Item = u32>>(ids: T) -> Self {
        let mut ids: Vec<_> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        Self(ids.into())
    }
}

impl JobSet {
    pub fn contains(&self, id: &u32) -> bool {
        self.0.binary_search(id).is_ok()
    }

    pub fn iter(&self) -> impl Iterator<Item = &u32> {
        self.0.iter()
    }

    pub fn is_subset(&self, jobs: &HashSet<u32>) -> bool {
        self.iter().all(|id| jobs.contains(id))
    }
}

#[derive(Default)]
struct JobSetPool(HashSet<Arc<[u32]>>);

impl JobSetPool {
    fn intern(&mut self, requirements: &mut Requirements) {
        if let Jobs::Only(ids) = &mut requirements.jobs {
            if let Some(shared) = self.0.get(&ids.0) {
                ids.0 = shared.clone();
            } else {
                self.0.insert(ids.0.clone());
            }
        }
    }
}

fn add_requirement(rows: &mut Vec<Requirements>, requirement: &Requirements) {
    if !rows.contains(requirement) {
        rows.push(requirement.clone());
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirements {
    pub jobs: Jobs,
    pub minimum_base_level: u16,
}

impl Requirements {
    pub(crate) fn check(&self, player: Player) -> Result<(), Violation> {
        if matches!(&self.jobs, Jobs::Only(ids) if !ids.contains(&player.job_id)) {
            return Err(Violation::WrongJob(player.job_id));
        }
        if player.base_level < self.minimum_base_level {
            return Err(Violation::BaseLevel {
                actual: player.base_level,
                minimum: self.minimum_base_level,
            });
        }
        Ok(())
    }
}

/// One allowed occurrence. In particular a left-hand weapon has a different
/// card target from a shield; the source loader must supply that evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub slot: u16,
    pub requirements: Requirements,
    pub card_target: u16,
    pub exclusive_slots: HashSet<u16>,
    pub required_slots: HashSet<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipmentRule {
    pub item: ItemId,
    pub placements: Vec<Placement>,
    pub card_sockets: u8,
    pub max_refine: u8,
    pub max_grade: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRule {
    pub item: ItemId,
    pub targets: HashSet<u16>,
    pub requirements: Requirements,
}

/// Positive, exact host/socket evidence for an enchant or costume stone.
/// The iteminfo kind/description alone cannot prove this relationship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnchantRule {
    pub host: ItemId,
    pub socket: u8,
    pub item: ItemId,
    pub requirements: Requirements,
}

/// Some frozen costume slots have slot-scoped enchant policies, independent
/// of a particular costume host. They must not be confused with physical
/// card holes or with ordinary host-bound enchant routes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotEnchantRule {
    pub slot: u16,
    pub item: ItemId,
    pub requirements: Requirements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attachment {
    Card,
    Enchant,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    UnknownJob(u32),
    InvalidBaseLevel,
    UnknownEquipment,
    UnknownCard,
    AttachmentWithoutHost,
    UnverifiedEnchant,
    MissingProgram(String),
    WrongSlot(u16),
    WrongJob(u32),
    BaseLevel { actual: u16, minimum: u16 },
    Refine { actual: u8, maximum: u8 },
    Grade { actual: u8, maximum: u8 },
    TooManySockets,
    WrongSocket(u8),
    WrongCardTarget(u16),
    OverlappingSocket(u8),
    DuplicateSlot,
    ExclusiveSlot(u16),
    RequiredSlot(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegalityError {
    pub slot: u16,
    pub item: Option<ItemId>,
    pub socket: Option<u8>,
    pub violation: Violation,
}

impl fmt::Display for LegalityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "slot {} item {:?} socket {:?}: {:?}",
            self.slot, self.item, self.socket, self.violation
        )
    }
}

impl std::error::Error for LegalityError {}

/// Immutable after construction. Evidence can come from an official ruleset
/// reader or a registered custom item (when Core also has its program).
pub struct PlacementCatalog {
    jobs: HashSet<u32>,
    equipment: HashMap<ItemId, EquipmentRule>,
    cards: HashMap<ItemId, CardRule>,
    enchants: HashMap<(ItemId, u8, ItemId), Requirements>,
    slot_enchants: HashMap<(u16, ItemId), Requirements>,
    // Explicit host tables suppress fallback even if no usable rows survive.
    enchant_table_hosts: HashSet<ItemId>,
    // Positive routes indexed by legal host part and physical socket.
    fallback_enchants: HashMap<(u16, u8, ItemId), Vec<Requirements>>,
    known_enchants: HashMap<ItemId, Vec<Requirements>>,
    known_slot_enchants: HashMap<ItemId, Vec<Requirements>>,
}

/// Only a successful full-loadout check can create this borrow. The later
/// Build facade can accept it without trusting UI or legacy import flags.
pub struct ValidatedLoadout<'a> {
    gear: &'a [Equipment],
    player: Player,
    programs: &'a LoadoutCatalog,
    rules: &'a PlacementCatalog,
    pub mode: PlacementMode,
    pub forced_violations: Vec<LegalityError>,
}

impl<'a> ValidatedLoadout<'a> {
    pub fn gear(&self) -> &'a [Equipment] {
        self.gear
    }
    pub fn player(&self) -> Player {
        self.player
    }
    pub fn programs(&self) -> &LoadoutCatalog {
        self.programs
    }
    pub fn rules(&self) -> &PlacementCatalog {
        self.rules
    }
}

impl PlacementCatalog {
    pub fn new(
        jobs: HashSet<u32>,
        equipment: Vec<EquipmentRule>,
        cards: Vec<CardRule>,
        enchants: Vec<EnchantRule>,
    ) -> Result<Self, String> {
        let check_requirements = |requirements: &Requirements| {
            if matches!(&requirements.jobs, Jobs::Only(ids) if !ids.is_subset(&jobs)) {
                Err("placement rule references unknown job")
            } else {
                Ok(())
            }
        };
        let mut pool = JobSetPool::default();
        let mut hosts = HashMap::new();
        for mut rule in equipment {
            let mut slots = HashSet::new();
            if rule.placements.is_empty()
                || usize::from(rule.card_sockets) > PHYSICAL_SOCKETS
                || rule.max_refine > 20
                || rule.max_grade > 4
            {
                return Err(format!("invalid equipment rule {:?}", rule.item));
            }
            for placement in &mut rule.placements {
                if placement.slot == 0
                    || placement.card_target == 0
                    || placement.exclusive_slots.contains(&0)
                    || placement.exclusive_slots.contains(&placement.slot)
                    || placement.required_slots.contains(&0)
                    || placement.required_slots.contains(&placement.slot)
                    || !placement
                        .exclusive_slots
                        .is_disjoint(&placement.required_slots)
                    || !slots.insert(placement.slot)
                {
                    return Err(format!("invalid/duplicate placement {:?}", rule.item));
                }
                check_requirements(&placement.requirements)?;
                pool.intern(&mut placement.requirements);
            }
            if hosts.insert(rule.item.clone(), rule).is_some() {
                return Err("duplicate equipment rule".into());
            }
        }
        let mut card_index = HashMap::new();
        for mut rule in cards {
            if rule.targets.is_empty() || rule.targets.contains(&0) {
                return Err(format!("invalid card targets {:?}", rule.item));
            }
            check_requirements(&rule.requirements)?;
            pool.intern(&mut rule.requirements);
            if hosts.contains_key(&rule.item)
                || card_index.insert(rule.item.clone(), rule).is_some()
            {
                return Err("conflicting or duplicate card rule".into());
            }
        }
        let mut routes = HashMap::new();
        for mut rule in enchants {
            let host = hosts
                .get(&rule.host)
                .ok_or("enchant references unknown host")?;
            if usize::from(rule.socket) >= PHYSICAL_SOCKETS
                || rule.socket < host.card_sockets
                || hosts.contains_key(&rule.item)
            {
                return Err(format!(
                    "invalid enchant route {:?} socket {}",
                    rule.host, rule.socket
                ));
            }
            check_requirements(&rule.requirements)?;
            pool.intern(&mut rule.requirements);
            if routes
                .insert((rule.host, rule.socket, rule.item), rule.requirements)
                .is_some()
            {
                return Err("duplicate enchant route".into());
            }
        }
        let mut enchant_table_hosts = HashSet::new();
        let mut fallback_enchants = HashMap::<(_, _, _), Vec<_>>::new();
        let mut known_enchants = HashMap::<_, Vec<_>>::new();
        for ((host, socket, item), requirements) in &routes {
            enchant_table_hosts.insert(host.clone());
            add_requirement(
                known_enchants.entry(item.clone()).or_default(),
                requirements,
            );
            for placement in &hosts[host].placements {
                let row = fallback_enchants
                    .entry((placement.slot, *socket, item.clone()))
                    .or_default();
                add_requirement(row, requirements);
            }
        }
        Ok(Self {
            jobs,
            equipment: hosts,
            cards: card_index,
            enchants: routes,
            slot_enchants: HashMap::new(),
            enchant_table_hosts,
            fallback_enchants,
            known_enchants,
            known_slot_enchants: HashMap::new(),
        })
    }

    /// Register source-authorized slot-scoped enchant rules. This deliberately
    /// requires a distinct source, never a missing host as a fallback.
    pub fn with_slot_enchants(mut self, rules: Vec<SlotEnchantRule>) -> Result<Self, String> {
        let mut pool = JobSetPool::default();
        for mut rule in rules {
            if rule.slot == 0
                || self.equipment.contains_key(&rule.item)
                || matches!(&rule.requirements.jobs, Jobs::Only(ids) if !ids.is_subset(&self.jobs))
            {
                return Err("invalid slot-scoped enchant rule".into());
            }
            pool.intern(&mut rule.requirements);
            add_requirement(
                self.known_slot_enchants
                    .entry(rule.item.clone())
                    .or_default(),
                &rule.requirements,
            );
            add_requirement(
                self.known_enchants.entry(rule.item.clone()).or_default(),
                &rule.requirements,
            );
            if self
                .slot_enchants
                .insert((rule.slot, rule.item), rule.requirements)
                .is_some()
            {
                return Err("duplicate slot-scoped enchant rule".into());
            }
        }
        Ok(self)
    }

    /// Set authoritative table coverage, even if no individual row was
    /// accepted. Partial supplemental routes remain registered as positive
    /// evidence but do not imply complete coverage. With no source coverage
    /// supplied, `new` conservatively treats exact routes as complete tables.
    pub fn with_enchant_table_hosts(mut self, hosts: impl IntoIterator<Item = ItemId>) -> Self {
        self.enchant_table_hosts = hosts.into_iter().collect();
        self
    }

    fn check_player(&self, player: Player) -> Result<(), Violation> {
        if !self.jobs.contains(&player.job_id) {
            return Err(Violation::UnknownJob(player.job_id));
        }
        if player.base_level == 0 {
            return Err(Violation::InvalidBaseLevel);
        }
        Ok(())
    }

    fn any_requirement(requirements: &[Requirements], player: Player) -> Result<(), Violation> {
        // Deterministic diagnostic even when multiple source hosts differ.
        if requirements.iter().any(|req| req.check(player).is_ok()) {
            return Ok(());
        }
        let min = requirements
            .iter()
            .filter(|req| {
                matches!(&req.jobs, Jobs::Any)
                    || matches!(&req.jobs, Jobs::Only(ids) if ids.contains(&player.job_id))
            })
            .map(|req| req.minimum_base_level)
            .min();
        match min {
            Some(minimum) => Err(Violation::BaseLevel {
                actual: player.base_level,
                minimum,
            }),
            None => Err(Violation::WrongJob(player.job_id)),
        }
    }

    /// The same verified equipment capability used by placement validation.
    pub(crate) fn refinement_limits(&self, item: &ItemId) -> Option<(u8, u8)> {
        self.equipment
            .get(item)
            .map(|rule| (rule.max_refine, rule.max_grade))
    }
    pub fn equipment_count(&self) -> usize {
        self.equipment.len()
    }
    pub fn card_count(&self) -> usize {
        self.cards.len()
    }
    pub fn enchant_count(&self) -> usize {
        self.enchants.len()
    }
    pub fn slot_enchant_count(&self) -> usize {
        self.slot_enchants.len()
    }
    pub fn card_sockets(&self, item: &ItemId) -> Option<u8> {
        self.equipment.get(item).map(|rule| rule.card_sockets)
    }

    /// Browse-only attachment scope. Unlike a legal placement this ignores the
    /// selected host and physical hole, but not the equipment part. Normal head
    /// equipment shares a reference group; costume/shadow remain separate.
    pub(crate) fn enchant_part_reference(&self, slot: u16, item: &ItemId) -> bool {
        let slots: &[u16] = if (10..=12).contains(&slot) {
            &[10, 11, 12]
        } else {
            std::slice::from_ref(&slot)
        };
        slots.iter().any(|&slot| {
            self.slot_enchants.contains_key(&(slot, item.clone()))
                || (0..PHYSICAL_SOCKETS as u8).any(|socket| {
                    self.fallback_enchants
                        .contains_key(&(slot, socket, item.clone()))
                })
        })
    }

    pub(crate) fn card_part_reference(
        &self,
        slot: u16,
        host: Option<&ItemId>,
        item: &ItemId,
    ) -> bool {
        let target = host
            .and_then(|id| self.equipment.get(id))
            .and_then(|rule| rule.placements.iter().find(|p| p.slot == slot))
            .map_or(slot, |p| p.card_target);
        self.cards
            .get(item)
            .is_some_and(|rule| rule.targets.contains(&target))
    }

    /// Candidate in a source-authorized special slot, also usable without a
    /// costume host. Only the explicit slot rule can establish eligibility.
    pub fn slot_enchant_candidate(
        &self,
        player: Player,
        slot: u16,
        socket: u8,
        item: &ItemId,
    ) -> Result<(), Violation> {
        self.slot_enchant_candidate_with_mode(player, slot, socket, item, PlacementMode::Strict)
            .map(|_| ())
    }

    pub fn slot_enchant_candidate_with_mode(
        &self,
        player: Player,
        slot: u16,
        socket: u8,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<CandidateEligibility, Violation> {
        self.check_player(player)?;
        if usize::from(socket) >= PHYSICAL_SOCKETS {
            return Err(Violation::WrongSocket(socket));
        }
        let mut result = CandidateEligibility::default();
        if let Some(req) = self.slot_enchants.get(&(slot, item.clone())) {
            req.check(player)?;
        } else if mode == PlacementMode::Forced && editor_slot(slot) {
            let reqs = self
                .known_slot_enchants
                .get(item)
                .ok_or(Violation::UnverifiedEnchant)?;
            Self::any_requirement(reqs, player)?;
            result.permit(Violation::UnverifiedEnchant, mode)?;
        } else {
            return Err(Violation::UnverifiedEnchant);
        }
        Ok(result)
    }

    pub fn validate_slot_enchant(
        &self,
        catalog: &LoadoutCatalog,
        player: Player,
        slot: u16,
        socket: u8,
        item: &ItemId,
    ) -> Result<(), LegalityError> {
        self.validate_slot_enchant_with_mode(
            catalog,
            player,
            slot,
            socket,
            item,
            PlacementMode::Strict,
        )
        .map(|_| ())
    }

    pub fn validate_slot_enchant_with_mode(
        &self,
        catalog: &LoadoutCatalog,
        player: Player,
        slot: u16,
        socket: u8,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<Vec<LegalityError>, LegalityError> {
        let error = |violation| LegalityError {
            slot,
            item: Some(item.clone()),
            socket: Some(socket),
            violation,
        };
        let eligibility = self
            .slot_enchant_candidate_with_mode(player, slot, socket, item, mode)
            .map_err(error)?;
        Self::program(catalog, item).map_err(error)?;
        Ok(eligibility.violations.into_iter().map(error).collect())
    }

    fn placement(
        &self,
        player: Player,
        slot: u16,
        item: &ItemId,
    ) -> Result<(&EquipmentRule, &Placement), Violation> {
        self.placement_with_mode(player, slot, item, PlacementMode::Strict)
            .map(|(r, p, _)| (r, p))
    }

    fn placement_with_mode(
        &self,
        player: Player,
        slot: u16,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<(&EquipmentRule, &Placement, CandidateEligibility), Violation> {
        self.check_player(player)?;
        let rule = self
            .equipment
            .get(item)
            .ok_or(Violation::UnknownEquipment)?;
        let mut result = CandidateEligibility::default();
        let placement = if let Some(p) = rule.placements.iter().find(|p| p.slot == slot) {
            p.requirements.check(player)?;
            p
        } else {
            if mode == PlacementMode::Strict || !editor_slot(slot) {
                return Err(Violation::WrongSlot(slot));
            }
            // A wrong part does not authorize an otherwise unusable job/level.
            if let Some(p) = rule
                .placements
                .iter()
                .filter(|p| p.requirements.check(player).is_ok())
                .min_by_key(|p| p.slot)
            {
                result.permit(Violation::WrongSlot(slot), mode)?;
                p
            } else {
                let reqs: Vec<_> = rule
                    .placements
                    .iter()
                    .map(|p| p.requirements.clone())
                    .collect();
                Self::any_requirement(&reqs, player)?;
                unreachable!("requirement match must select a placement")
            }
        };
        Ok((rule, placement, result))
    }

    /// Same candidate check for legacy name disambiguation, item search and
    /// final Build validation. No string or fuzzy-name comparison.
    pub fn equipment_candidate(
        &self,
        player: Player,
        slot: u16,
        item: &ItemId,
    ) -> Result<(), Violation> {
        self.equipment_candidate_with_mode(player, slot, item, PlacementMode::Strict)
            .map(|_| ())
    }

    pub fn equipment_candidate_with_mode(
        &self,
        player: Player,
        slot: u16,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<CandidateEligibility, Violation> {
        self.placement_with_mode(player, slot, item, mode)
            .map(|(_, _, result)| result)
    }

    pub fn attachment_candidate(
        &self,
        player: Player,
        slot: u16,
        host: &ItemId,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
    ) -> Result<(), Violation> {
        self.attachment_candidate_with_mode(
            player,
            slot,
            host,
            socket,
            kind,
            item,
            PlacementMode::Strict,
        )
        .map(|_| ())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn attachment_candidate_with_mode(
        &self,
        player: Player,
        slot: u16,
        host: &ItemId,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<CandidateEligibility, Violation> {
        self.attachment_candidate_with_policy(player, slot, host, socket, kind, item, mode, true)
    }

    /// Evidence-only import query: an exact host route or explicit slot rule,
    /// not an inferred route from another item without a dedicated table.
    /// Uses the same placement and qualification checks as standard selection.
    pub(crate) fn attachment_candidate_without_fallback(
        &self,
        player: Player,
        slot: u16,
        host: &ItemId,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
    ) -> Result<(), Violation> {
        self.attachment_candidate_with_policy(
            player,
            slot,
            host,
            socket,
            kind,
            item,
            PlacementMode::Strict,
            false,
        )
        .map(|_| ())
    }

    #[allow(clippy::too_many_arguments)]
    fn attachment_candidate_with_policy(
        &self,
        player: Player,
        slot: u16,
        host: &ItemId,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
        mode: PlacementMode,
        allow_generic_fallback: bool,
    ) -> Result<CandidateEligibility, Violation> {
        let (rule, placement, mut result) = self.placement_with_mode(player, slot, host, mode)?;
        if usize::from(socket) >= PHYSICAL_SOCKETS {
            return Err(Violation::WrongSocket(socket));
        }
        match kind {
            Attachment::Card => {
                if socket >= rule.card_sockets {
                    result.permit(Violation::WrongSocket(socket), mode)?;
                }
                let card = self.cards.get(item).ok_or(Violation::UnknownCard)?;
                if !card.targets.contains(&placement.card_target) {
                    result.permit(Violation::WrongCardTarget(placement.card_target), mode)?;
                }
                card.requirements.check(player)?;
            }
            Attachment::Enchant => {
                if socket < rule.card_sockets {
                    result.permit(Violation::WrongSocket(socket), mode)?;
                }
                if let Some(req) = self.enchants.get(&(host.clone(), socket, item.clone())) {
                    req.check(player)?;
                } else if let Some(req) = self.slot_enchants.get(&(slot, item.clone())) {
                    req.check(player)?;
                } else if allow_generic_fallback
                    && socket >= 1
                    && !self.enchant_table_hosts.contains(host)
                    && self
                        .fallback_enchants
                        .contains_key(&(slot, socket, item.clone()))
                {
                    Self::any_requirement(
                        &self.fallback_enchants[&(slot, socket, item.clone())],
                        player,
                    )?;
                } else if mode == PlacementMode::Forced {
                    let reqs = self
                        .known_enchants
                        .get(item)
                        .ok_or(Violation::UnverifiedEnchant)?;
                    Self::any_requirement(reqs, player)?;
                    result.permit(Violation::UnverifiedEnchant, mode)?;
                } else {
                    return Err(Violation::UnverifiedEnchant);
                }
            }
        }
        Ok(result)
    }

    /// A detached occurrence is distinct from an independently legal slot
    /// enchant. It requires forced placement, a proven attachment category,
    /// applicable job/level requirements, and a real physical socket.
    pub fn detached_attachment_candidate(
        &self,
        player: Player,
        slot: u16,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<CandidateEligibility, Violation> {
        self.check_player(player)?;
        if !editor_slot(slot) {
            return Err(Violation::WrongSlot(slot));
        }
        if usize::from(socket) >= PHYSICAL_SOCKETS {
            return Err(Violation::WrongSocket(socket));
        }
        let mut result = CandidateEligibility::default();
        result.permit(Violation::AttachmentWithoutHost, mode)?;
        match kind {
            Attachment::Card => {
                let card = self.cards.get(item).ok_or(Violation::UnknownCard)?;
                card.requirements.check(player)?;
            }
            Attachment::Enchant => {
                if let Some(req) = self.slot_enchants.get(&(slot, item.clone())) {
                    req.check(player)?;
                } else {
                    let reqs = self
                        .known_enchants
                        .get(item)
                        .ok_or(Violation::UnverifiedEnchant)?;
                    Self::any_requirement(reqs, player)?;
                }
            }
        }
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn validate_detached_attachment(
        &self,
        catalog: &LoadoutCatalog,
        player: Player,
        slot: u16,
        socket: u8,
        kind: Attachment,
        item: &ItemId,
        mode: PlacementMode,
    ) -> Result<Vec<LegalityError>, LegalityError> {
        let error = |violation| LegalityError {
            slot,
            item: Some(item.clone()),
            socket: Some(socket),
            violation,
        };
        let eligible = self
            .detached_attachment_candidate(player, slot, socket, kind, item, mode)
            .map_err(error)?;
        Self::program(catalog, item).map_err(error)?;
        Ok(eligible.violations.into_iter().map(error).collect())
    }

    fn program(catalog: &LoadoutCatalog, item: &ItemId) -> Result<(), Violation> {
        match item.0 {
            Id::Official(id) => catalog
                .item_metadata(id.get())
                .map(|_| ())
                .map_err(Violation::MissingProgram),
            Id::Custom(_) => Err(Violation::MissingProgram(
                "custom item program not registered".into(),
            )),
        }
    }

    /// Formal check for single-equipment import. A catalog membership check
    /// alone is not legality, and successful placement does not invent effects
    /// for a rule with no corresponding executable program.
    /// Translate editor-requested enhancements into the actual supported
    /// values of the exact equipment occurrence. This never changes identity,
    /// slot, attachments, job legality or the strict validation contract.
    /// Positive proof that two legacy costume rows describe one physically
    /// occupying item. Both exact placements must be known and exclusive in
    /// both directions. No accessory or weapon duplicate inference.
    pub fn shared_costume_occupancy(
        &self,
        player: Player,
        first: u16,
        second: u16,
        item: &ItemId,
    ) -> bool {
        matches!(first, 41..=43)
            && matches!(second, 41..=43)
            && self.shared_head_occupancy(player, first, second, item)
    }

    /// Read-only projection of an exact multi-part headgear placement. The
    /// ordinary and costume families are disjoint; this does not change the
    /// validation or calculation of a physical equipment occurrence.
    pub fn shared_head_occupancy(
        &self,
        player: Player,
        first: u16,
        second: u16,
        item: &ItemId,
    ) -> bool {
        if first == second
            || !((matches!(first, 10..=12) && matches!(second, 10..=12))
                || (matches!(first, 41..=43) && matches!(second, 41..=43)))
        {
            return false;
        }
        let Ok((_, a)) = self.placement(player, first, item) else {
            return false;
        };
        let Ok((_, b)) = self.placement(player, second, item) else {
            return false;
        };
        a.exclusive_slots.contains(&second) && b.exclusive_slots.contains(&first)
    }

    /// The canonical right-hand placement explicitly occupies the offhand,
    /// and the same item cannot independently occupy that offhand. This
    /// evidence allows a replay adapter to collapse identical wire rows,
    /// never two independently legal one-handed weapons.
    pub fn occupies_offhand(&self, player: Player, item: &ItemId) -> bool {
        self.placement(player, 4, item)
            .is_ok_and(|(_, p)| p.exclusive_slots.contains(&3))
            && matches!(
                self.placement(player, 3, item),
                Err(Violation::WrongSlot(3))
            )
    }

    pub fn effective_piece(
        &self,
        player: Player,
        requested: &Equipment,
    ) -> Result<Equipment, LegalityError> {
        self.effective_piece_with_mode(player, requested, PlacementMode::Strict)
    }

    pub fn effective_piece_with_mode(
        &self,
        player: Player,
        requested: &Equipment,
        mode: PlacementMode,
    ) -> Result<Equipment, LegalityError> {
        let error = |violation| LegalityError {
            slot: requested.slot,
            item: Some(requested.item.clone()),
            socket: None,
            violation,
        };
        if requested.refine > 20 {
            return Err(error(Violation::Refine {
                actual: requested.refine,
                maximum: 20,
            }));
        }
        if requested.grade > 4 {
            return Err(error(Violation::Grade {
                actual: requested.grade,
                maximum: 4,
            }));
        }
        let (rule, _, _) = self
            .placement_with_mode(player, requested.slot, &requested.item, mode)
            .map_err(error)?;
        let mut effective = requested.clone();
        effective.refine = effective.refine.min(rule.max_refine);
        effective.grade = effective.grade.min(rule.max_grade);
        Ok(effective)
    }

    pub fn validate_piece(
        &self,
        catalog: &LoadoutCatalog,
        player: Player,
        piece: &Equipment,
    ) -> Result<(), LegalityError> {
        self.validate_piece_with_mode(catalog, player, piece, PlacementMode::Strict)
            .map(|_| ())
    }

    pub fn validate_piece_with_mode(
        &self,
        catalog: &LoadoutCatalog,
        player: Player,
        piece: &Equipment,
        mode: PlacementMode,
    ) -> Result<Vec<LegalityError>, LegalityError> {
        let error = |item: &ItemId, socket, violation| LegalityError {
            slot: piece.slot,
            item: Some(item.clone()),
            socket,
            violation,
        };
        let (rule, _, eligibility) = self
            .placement_with_mode(player, piece.slot, &piece.item, mode)
            .map_err(|v| error(&piece.item, None, v))?;
        let mut violations: Vec<_> = eligibility
            .violations
            .into_iter()
            .map(|v| error(&piece.item, None, v))
            .collect();
        Self::program(catalog, &piece.item).map_err(|v| error(&piece.item, None, v))?;
        if piece.refine > rule.max_refine {
            return Err(error(
                &piece.item,
                None,
                Violation::Refine {
                    actual: piece.refine,
                    maximum: rule.max_refine,
                },
            ));
        }
        if piece.grade > rule.max_grade {
            return Err(error(
                &piece.item,
                None,
                Violation::Grade {
                    actual: piece.grade,
                    maximum: rule.max_grade,
                },
            ));
        }
        if piece.cards.len() > PHYSICAL_SOCKETS || piece.enchants.len() > PHYSICAL_SOCKETS {
            return Err(error(&piece.item, None, Violation::TooManySockets));
        }
        for socket in 0..PHYSICAL_SOCKETS {
            let card = piece.cards.get(socket).and_then(Option::as_ref);
            let enchant = piece.enchants.get(socket).and_then(Option::as_ref);
            let socket = socket as u8;
            let (kind, item) = match (card, enchant) {
                (Some(item), None) => (Attachment::Card, item),
                (None, Some(item)) => (Attachment::Enchant, item),
                (Some(item), Some(_)) => {
                    return Err(error(
                        item,
                        Some(socket),
                        Violation::OverlappingSocket(socket),
                    ));
                }
                (None, None) => continue,
            };
            let eligibility = self
                .attachment_candidate_with_mode(
                    player,
                    piece.slot,
                    &piece.item,
                    socket,
                    kind,
                    item,
                    mode,
                )
                .map_err(|v| error(item, Some(socket), v))?;
            Self::program(catalog, item).map_err(|v| error(item, Some(socket), v))?;
            violations.extend(
                eligibility
                    .violations
                    .into_iter()
                    .filter(|v| !matches!(v, Violation::WrongSlot(_)))
                    .map(|v| error(item, Some(socket), v)),
            );
        }
        Ok(violations)
    }

    /// A request must have validated equipment, including conflicts between
    /// occurrences such as a two-handed weapon and a second hand item.
    pub fn validate_loadout<'a>(
        &'a self,
        catalog: &'a LoadoutCatalog,
        player: Player,
        gear: &'a [Equipment],
    ) -> Result<ValidatedLoadout<'a>, LegalityError> {
        self.validate_loadout_with_mode(catalog, player, gear, PlacementMode::Strict)
    }

    pub fn validate_loadout_with_mode<'a>(
        &'a self,
        catalog: &'a LoadoutCatalog,
        player: Player,
        gear: &'a [Equipment],
        mode: PlacementMode,
    ) -> Result<ValidatedLoadout<'a>, LegalityError> {
        if !self.jobs.contains(&player.job_id) {
            return Err(LegalityError {
                slot: 0,
                item: None,
                socket: None,
                violation: Violation::UnknownJob(player.job_id),
            });
        }
        if player.base_level == 0 {
            return Err(LegalityError {
                slot: 0,
                item: None,
                socket: None,
                violation: Violation::InvalidBaseLevel,
            });
        }
        let mut slots = HashSet::new();
        let mut forced_violations = Vec::new();
        for piece in gear {
            forced_violations.extend(self.validate_piece_with_mode(catalog, player, piece, mode)?);
            if !slots.insert(piece.slot) {
                return Err(LegalityError {
                    slot: piece.slot,
                    item: Some(piece.item.clone()),
                    socket: None,
                    violation: Violation::DuplicateSlot,
                });
            }
        }
        for piece in gear {
            let (_, placement, eligibility) = self
                .placement_with_mode(player, piece.slot, &piece.item, mode)
                .map_err(|violation| LegalityError {
                    slot: piece.slot,
                    item: Some(piece.item.clone()),
                    socket: None,
                    violation,
                })?;
            // A hypothetical location has no proven occupancy relations; do
            // not transplant the native part's exclusive/required slots.
            if eligibility.is_forced() {
                continue;
            }
            let mut conflicts: Vec<_> = placement
                .exclusive_slots
                .iter()
                .filter(|s| slots.contains(s))
                .copied()
                .collect();
            conflicts.sort_unstable();
            let mut missing: Vec<_> = placement
                .required_slots
                .iter()
                .filter(|s| !slots.contains(s))
                .copied()
                .collect();
            missing.sort_unstable();
            for violation in conflicts
                .into_iter()
                .map(Violation::ExclusiveSlot)
                .chain(missing.into_iter().map(Violation::RequiredSlot))
            {
                let error = LegalityError {
                    slot: piece.slot,
                    item: Some(piece.item.clone()),
                    socket: None,
                    violation,
                };
                if mode == PlacementMode::Strict {
                    return Err(error);
                }
                forced_violations.push(error);
            }
        }
        Ok(ValidatedLoadout {
            gear,
            player,
            programs: catalog,
            rules: self,
            mode,
            forced_violations,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::io::runtime_catalog::RuntimeCatalog;
    use std::{num::NonZeroU64, path::Path};

    #[test]
    fn all_equipment_distinguishes_complete_tables_from_partial_routes() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
        let runtime = RuntimeCatalog::load_with_embedded_profiles(&data).unwrap();
        let catalog = &runtime.placements.catalog;
        let official = |id| ItemId(Id::Official(NonZeroU64::new(id).unwrap()));
        let mut expected_tables = HashSet::new();
        // A source target can be ambiguous but still proves a dedicated table
        // may exist; such hosts must not silently receive generic fallback.
        for code in runtime.enchant_occurrences.iter().flat_map(|t| &t.targets) {
            let ids: Vec<_> = if let Some(id) = crate::enchant_source::resolve_item_code(
                &runtime.item_codes,
                runtime.items.legacy_name_index(),
                code,
            ) {
                vec![id]
            } else {
                runtime.item_codes.get(code).map_or_else(
                    || {
                        runtime
                            .items
                            .legacy_name_index()
                            .resource_ids(code)
                            .collect()
                    },
                    |ids| ids.iter().copied().collect(),
                )
            };
            expected_tables.extend(
                ids.into_iter()
                    .map(official)
                    .filter(|id| catalog.equipment.contains_key(id)),
            );
        }
        assert_eq!(catalog.enchant_table_hosts, expected_tables);
        let partial: HashSet<_> = catalog
            .enchants
            .keys()
            .map(|(host, _, _)| host)
            .filter(|host| !expected_tables.contains(*host))
            .collect();
        assert!(!partial.is_empty());

        let mut by_slot = HashMap::<u16, Vec<_>>::new();
        for ((slot, socket, item), requirements) in &catalog.fallback_enchants {
            by_slot
                .entry(*slot)
                .or_default()
                .push((*socket, item, requirements));
        }
        let mut checks = 0;
        let mut covered_hosts = HashSet::new();
        let mut checked_partial = HashSet::new();
        for (host, rule) in &catalog.equipment {
            for placement in &rule.placements {
                let Some(job_id) = catalog.jobs.iter().copied().filter(|job|
                    matches!(placement.requirements.jobs, Jobs::Any)
                        || matches!(&placement.requirements.jobs, Jobs::Only(jobs) if jobs.contains(job))
                ).min() else { continue };
                let player = Player {
                    job_id,
                    base_level: 260.max(placement.requirements.minimum_base_level),
                };
                for &(socket, item, requirements) in
                    by_slot.get(&placement.slot).into_iter().flatten()
                {
                    if socket < rule.card_sockets.max(1)
                        || catalog
                            .enchants
                            .contains_key(&(host.clone(), socket, item.clone()))
                        || catalog
                            .slot_enchants
                            .contains_key(&(placement.slot, item.clone()))
                        || PlacementCatalog::any_requirement(requirements, player).is_err()
                    {
                        continue;
                    }
                    let result = catalog.attachment_candidate(
                        player,
                        placement.slot,
                        host,
                        socket,
                        Attachment::Enchant,
                        item,
                    );
                    if expected_tables.contains(host) {
                        assert_eq!(
                            result,
                            Err(Violation::UnverifiedEnchant),
                            "{host:?} {socket} {item:?}"
                        );
                    } else {
                        assert!(result.is_ok(), "{host:?} {socket} {item:?}: {result:?}");
                        if partial.contains(host) {
                            checked_partial.insert(host);
                        }
                    }
                    covered_hosts.insert(host);
                    checks += 1;
                }
            }
        }
        assert_eq!(
            checked_partial, partial,
            "every supplemental-only host must be checked"
        );
        println!(
            "equipment={} authoritative={} partial={} candidate hosts={} cross-route checks={}",
            catalog.equipment.len(),
            expected_tables.len(),
            partial.len(),
            covered_hosts.len(),
            checks
        );
        assert!(checks > 100_000);
    }
}

#[cfg(test)]
mod job_set_sharing_tests {
    use super::*;

    #[test]
    fn equivalent_job_sets_share_but_empty_does_not_mean_any() {
        let mut pool = JobSetPool::default();
        let mut a = Requirements {
            jobs: Jobs::Only([7, 1, 7].into()),
            minimum_base_level: 10,
        };
        let mut b = Requirements {
            jobs: Jobs::Only([1, 7].into()),
            minimum_base_level: 20,
        };
        pool.intern(&mut a);
        pool.intern(&mut b);
        let (Jobs::Only(a_ids), Jobs::Only(b_ids)) = (&a.jobs, &b.jobs) else {
            unreachable!()
        };
        assert!(Arc::ptr_eq(&a_ids.0, &b_ids.0));
        assert!(a_ids.contains(&7));
        assert!(!a_ids.contains(&2));
        let player = Player {
            job_id: 1,
            base_level: 15,
        };
        assert!(a.check(player).is_ok());
        assert_eq!(
            b.check(player),
            Err(Violation::BaseLevel {
                actual: 15,
                minimum: 20
            })
        );
        let empty = Requirements {
            jobs: Jobs::Only([].into()),
            minimum_base_level: 1,
        };
        assert_eq!(empty.check(player), Err(Violation::WrongJob(1)));
        let mut rows = vec![a.clone()];
        add_requirement(&mut rows, &a);
        add_requirement(&mut rows, &b);
        assert_eq!(rows.len(), 2);
    }
}
