//! Scoped enchant application and Lapine/ordinary random enchant operations.
use super::*;

impl Persistence {
    fn validate_enchant_origin<'a>(
        &self,
        draft: &'a Draft,
        context: &EnchantApplyContext,
    ) -> Result<(Option<&'a String>, Option<&'a SlotEnchantView>), String> {
        if !self.sessions.contains_key(&context.session_id) {
            return Err("enchant origin project session is closed or unknown".into());
        }
        validate_basic(draft)?;
        if context.socket >= 4 || !known_slot(context.slot) {
            return Err("invalid enchant origin slot/socket".into());
        }
        let slot = context.slot;
        let socket = context.socket;
        let index = usize::from(socket);
        let old = draft.equipment.get(&slot);
        if old.and_then(|r| r.item_id.as_ref()) != context.host_id.as_ref() {
            return Err("enchant origin equipment has changed".into());
        }
        if old
            .and_then(|r| r.cards.get(index))
            .and_then(Option::as_ref)
            .is_some()
        {
            return Err("enchant selection cannot overwrite a card".into());
        }
        let existing_enchant = old
            .and_then(|r| r.enchants.get(index))
            .and_then(Option::as_ref);
        let independent = draft
            .slot_enchants
            .iter()
            .find(|r| r.slot == slot && r.socket == socket);
        let existing = existing_enchant.or_else(|| independent.map(|r| &r.item_id));
        if existing != context.expected_item_id.as_ref() {
            return Err("enchant origin attachment has changed".into());
        }
        // Legacy review data occupies a separate representational boundary and
        // cannot be silently replaced by a new regular enchant.
        let snapshot = &self.sessions[&context.session_id].original;
        if snapshot
            .details
            .dormant_attachments
            .iter()
            .any(|r| r.slot == slot && r.socket == socket)
            || snapshot
                .details
                .confirmed_legacy_attachments
                .iter()
                .any(|r| r.slot == slot && r.socket == socket)
            || snapshot
                .details
                .unverified_equipment
                .iter()
                .any(|r| r.slot == slot)
        {
            return Err("enchant origin contains unresolved legacy data; review required".into());
        }
        Ok((existing_enchant, independent))
    }
    pub fn random_enchant_with(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        target_id: &str,
        route_id: &str,
        draw: impl FnOnce(u64) -> Result<u64, String>,
    ) -> Result<RandomEnchantResult, String> {
        let (_, independent) = self.validate_enchant_origin(draft, context)?;
        if context.host_id.as_deref() != Some(target_id)
            || independent.is_some()
            || route_id
                .split_once(':')
                .and_then(|(_, s)| s.parse::<u8>().ok())
                != Some(context.socket)
        {
            return Err("random enchant route differs from originating slot".into());
        }
        let runtime = self
            .runtime()
            .ok_or("random enchant requires runtime catalog")?;
        let outcome = catalog.roll_enchant_with(
            runtime,
            target_id,
            route_id,
            context.expected_item_id.as_deref(),
            draw,
        )?;
        let patch = match (&outcome.item_id, &outcome.row_id) {
            (Some(item_id), Some(row_id)) => Some(self.apply_enchant(
                catalog,
                draft,
                context,
                &EnchantSelection::Route {
                    target_id: target_id.into(),
                    route_id: route_id.into(),
                    row_id: row_id.clone(),
                    item_id: item_id.clone(),
                },
            )?),
            (None, None) => None,
            _ => return Err("inconsistent random enchant result".into()),
        };
        Ok(RandomEnchantResult { outcome, patch })
    }
    pub fn random_enchant(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        target_id: &str,
        route_id: &str,
    ) -> Result<RandomEnchantResult, String> {
        self.random_enchant_with(
            catalog,
            draft,
            context,
            target_id,
            route_id,
            crate::catalog::os_bounded,
        )
    }
    /// Apply only actual generated option commands to the scoped existing note.
    /// Frozen UI replaces its last generated tail only if still an exact match.
    fn apply_lapine_result(
        &self,
        draft: &Draft,
        context: &LapineApplyContext,
        target_id: &str,
        outcome: crate::catalog::LapineOutcome,
    ) -> Result<LapineResult, String> {
        if !self.sessions.contains_key(&context.session_id) {
            return Err("Lapine origin session closed".into());
        }
        validate_basic(draft)?;
        if target_id != context.host_id {
            return Err("Lapine target changed".into());
        }
        let row = draft
            .equipment
            .get(&context.slot)
            .ok_or("Lapine origin equipment missing")?;
        if row.item_id.as_deref() != Some(target_id) || row.note != context.expected_note {
            return Err("Lapine origin equipment or note changed".into());
        }
        if self.sessions[&context.session_id]
            .original
            .details
            .unverified_equipment
            .iter()
            .any(|r| r.slot == context.slot)
        {
            return Err("Lapine origin requires legacy review".into());
        }
        let runtime = self
            .runtime()
            .ok_or("Lapine application requires runtime catalog")?;
        let player = Player {
            job_id: draft.job_id,
            base_level: draft
                .base_level
                .try_into()
                .map_err(|_| "invalid player level")?,
        };
        let mode = equipment::placement_mode(draft.force);
        let effective = runtime
            .placements
            .catalog
            .effective_piece_with_mode(
                player,
                &equipment_core(
                    &row.stored(context.slot)?
                        .ok_or("Lapine origin equipment missing")?,
                )?,
                mode,
            )
            .map_err(|e| e.to_string())?;
        runtime
            .placements
            .catalog
            .validate_piece_with_mode(&runtime.programs, player, &effective, mode)
            .map_err(|e| e.to_string())?;
        let lines: Vec<String> = outcome
            .attempts
            .iter()
            .filter_map(|r| r.selected.as_ref())
            .flat_map(|r| {
                r.lua_effect
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            })
            .collect();
        if lines.is_empty() {
            return Ok(LapineResult {
                outcome,
                patch: None,
            });
        }
        let mut note: Vec<String> = row.note.lines().map(str::to_owned).collect();
        while note.last().is_some_and(|s| s.trim().is_empty()) {
            note.pop();
        }
        let previous: Vec<&str> = context
            .previous_lines
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if !previous.is_empty()
            && note.len() >= previous.len()
            && note[note.len() - previous.len()..]
                .iter()
                .map(|s| s.trim())
                .eq(previous.iter().copied())
        {
            note.truncate(note.len() - previous.len());
            while note.last().is_some_and(|s| s.trim().is_empty()) {
                note.pop();
            }
        }
        if !note.is_empty() {
            note.push(String::new())
        }
        note.extend(lines.iter().cloned());
        let mut patch = draft.clone();
        patch
            .equipment
            .get_mut(&context.slot)
            .ok_or("Lapine origin missing")?
            .note = note.join("\n");
        validate_basic(&patch)?;
        Ok(LapineResult {
            outcome,
            patch: Some(LapinePatch {
                session_id: context.session_id.clone(),
                slot: context.slot,
                host_id: context.host_id.clone(),
                expected_note: context.expected_note.clone(),
                generated_lines: lines,
                draft: patch,
            }),
        })
    }
    pub fn random_lapine_with(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &LapineApplyContext,
        route_id: &str,
        key: &str,
        rng: impl FnMut() -> f64,
    ) -> Result<LapineResult, String> {
        let target_id = context.host_id.as_str();
        let outcome = catalog.roll_lapine_with(target_id, route_id, key, rng)?;
        self.apply_lapine_result(draft, context, target_id, outcome)
    }
    pub fn random_lapine(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &LapineApplyContext,
        target_id: &str,
        route_id: &str,
        key: &str,
    ) -> Result<LapineResult, String> {
        if context.host_id != target_id {
            return Err("Lapine target changed".into());
        }
        let outcome = catalog.roll_lapine(target_id, route_id, key)?;
        self.apply_lapine_result(draft, context, target_id, outcome)
    }
    /// Validate an exact scoped tool selection against the latest editor draft.
    /// No file or retained snapshot is mutated; main commits only matching revision.
    pub fn apply_enchant(
        &self,
        catalog: &crate::catalog::CatalogService,
        draft: &Draft,
        context: &EnchantApplyContext,
        selection: &EnchantSelection,
    ) -> Result<EnchantPatch, String> {
        let (existing_enchant, independent) = self.validate_enchant_origin(draft, context)?;
        let runtime = self
            .runtime()
            .ok_or("enchant application requires runtime catalog")?;
        let player = Player {
            job_id: draft.job_id,
            base_level: draft
                .base_level
                .try_into()
                .map_err(|_| "invalid player level")?,
        };
        let slot = context.slot;
        let socket = context.socket;
        let index = usize::from(socket);
        let mode = equipment::placement_mode(draft.force);
        let mut patch = draft.clone();
        let (item_id, storage) = match selection {
            EnchantSelection::Route {
                target_id,
                route_id,
                row_id,
                item_id,
            } => {
                if context.host_id.as_deref() != Some(target_id.as_str()) || independent.is_some() {
                    return Err(
                        "route does not belong to the originating equipment/socket kind".into(),
                    );
                }
                let (id, actual_socket) =
                    catalog.resolve_enchant_selection(runtime, target_id, route_id, row_id)?;
                if actual_socket != socket {
                    return Err("enchant route belongs to another socket".into());
                }
                if id.to_string() != *item_id {
                    return Err("displayed enchant row changed; reopen selection".into());
                }
                let row = patch
                    .equipment
                    .get_mut(&slot)
                    .ok_or("enchant route requires equipment")?;
                let host = stored_item(&parse_id(target_id)?)?;
                let item = stored_item(&StoredId::Official(id))?;
                let placement = &runtime.placements.catalog;
                placement
                    .attachment_candidate_with_mode(
                        player,
                        slot,
                        &host,
                        socket,
                        Attachment::Enchant,
                        &item,
                        mode,
                    )
                    .map_err(|v| format!("ineligible enchant: {v:?}"))?;
                // Preserve requested enhancements; validate only effective caps.
                row.enchants.resize(4, None);
                row.enchants[index] = Some(id.to_string());
                let requested = equipment_core(&row.stored(slot)?.ok_or("missing enchant host")?)?;
                let effective = placement
                    .effective_piece_with_mode(player, &requested, mode)
                    .map_err(|e| e.to_string())?;
                placement
                    .validate_piece_with_mode(&runtime.programs, player, &effective, mode)
                    .map_err(|e| e.to_string())?;
                (id.to_string(), EnchantStorage::EquipmentEnchant)
            }
            EnchantSelection::SlotOnly { item_id } => {
                if existing_enchant.is_some() {
                    return Err(
                        "independent slot enchant cannot overwrite equipment attachment".into(),
                    );
                }
                let item = stored_item(&parse_id(item_id)?)?;
                runtime
                    .placements
                    .catalog
                    .validate_slot_enchant_with_mode(
                        &runtime.programs,
                        player,
                        slot,
                        socket,
                        &item,
                        mode,
                    )
                    .map_err(|e| e.to_string())?;
                patch
                    .slot_enchants
                    .retain(|r| r.slot != slot || r.socket != socket);
                patch.slot_enchants.push(SlotEnchantView {
                    slot,
                    socket,
                    item_id: item_id.clone(),
                });
                (item_id.clone(), EnchantStorage::SlotEnchant)
            }
        };
        validate_basic(&patch)?;
        Ok(EnchantPatch {
            session_id: context.session_id.clone(),
            slot,
            socket,
            host_id: context.host_id.clone(),
            expected_item_id: context.expected_item_id.clone(),
            item_id,
            storage,
            draft: patch,
        })
    }
}
