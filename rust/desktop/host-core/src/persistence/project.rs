//! Opaque project lifecycle and independent selected-file open/save/export workflows.
use super::*;

impl Persistence {
    pub fn new(catalogs: Option<PersistenceCatalogs>) -> Self {
        Self {
            catalogs,
            runtime: None,
            sessions: BTreeMap::new(),
            verified_monsters: BTreeMap::new(),
            monster_name_cache: Default::default(),
            diagnostics: BTreeMap::new(),
            next_id: 1,
        }
    }
    pub fn replace_runtime(&mut self, runtime: Option<Arc<RuntimeCatalog>>) {
        if let (Some(catalog), Some(runtime)) = (self.catalogs.as_mut(), runtime.as_ref()) {
            for (id, name) in runtime.runes.display_names() {
                // The runtime source parser already guarantees positive ID and nonempty name.
                if !name.trim().is_empty() {
                    let _ = catalog.items.add_alias(id.get(), name);
                }
            }
        }
        self.monster_name_cache = Default::default();
        self.runtime = runtime;
    }
    /// Only native source readers can call this; never expose an IPC command that
    /// inserts renderer-supplied monster records.
    pub fn register_verified_monster(
        &mut self,
        monster: ro_core::monster::Monster,
    ) -> Result<(), String> {
        let id = u32::try_from(monster.monster_id)
            .ok()
            .filter(|v| *v > 0)
            .ok_or("Invalid native monster identity")?;
        if self.verified_monsters.len() >= 1024 && !self.verified_monsters.contains_key(&id) {
            return Err("Native monster registry exhausted".into());
        }
        self.verified_monsters.insert(id, monster);
        Ok(())
    }
    pub fn runtime(&self) -> Option<&RuntimeCatalog> {
        self.runtime.as_deref()
    }
    /// Retain the same immutable runtime across a calculation after unlocking persistence.
    pub fn runtime_snapshot(&self) -> Option<Arc<RuntimeCatalog>> {
        self.runtime.clone()
    }
    /// Immutable, already imported native project for trusted host-side
    /// calculation. This is not an IPC command or a renderer-editable DTO.
    pub fn calculation_snapshot(&self, id: &str) -> Result<&NativeProject, String> {
        self.sessions
            .get(id)
            .map(|s| &s.original)
            .ok_or_else(|| "unknown project session".into())
    }
    pub(super) fn reserve_session(&self) -> Result<(), String> {
        if self.sessions.len() + self.diagnostics.len() >= MAX_SESSIONS || self.next_id == u64::MAX
        {
            Err("too many retained project sessions; close unused projects first".into())
        } else {
            Ok(())
        }
    }
    pub(super) fn insert(&mut self, snapshot: Snapshot) -> ProjectSession {
        let id = self.next_id.to_string();
        self.next_id += 1;
        let response = ProjectSession {
            id: id.clone(),
            name: snapshot.name.clone(),
            file_name: snapshot
                .source
                .as_ref()
                .filter(|source| !source.borrowed_for_copy)
                .and_then(|source| source.path.file_name())
                .and_then(|name| name.to_str())
                .map(str::to_owned),
            can_save: snapshot
                .source
                .as_ref()
                .is_some_and(|source| source.writable),
            replaced_source: false,
            save_block_reason: snapshot
                .source
                .as_ref()
                .and_then(|source| source.save_block_reason.clone()),
            draft: snapshot.draft.clone(),
            preserved_slot_enchants: snapshot
                .original
                .details
                .slot_enchants
                .iter()
                .map(|e| SlotEnchantView {
                    slot: e.slot,
                    socket: e.socket,
                    item_id: id_string(&e.item),
                })
                .collect(),
            confirmed_legacy_attachments: snapshot
                .original
                .details
                .confirmed_legacy_attachments
                .iter()
                .map(|e| ConfirmedAttachmentView {
                    slot: e.slot,
                    socket: e.socket,
                    host_id: id_string(&e.host),
                    item_id: id_string(&e.item),
                    ledger_id: e.ledger_id.clone(),
                    program_status: e.program_status.clone(),
                    source: e.source.clone(),
                    requires_review: true,
                })
                .collect(),
            dormant_attachments: snapshot
                .original
                .details
                .dormant_attachments
                .iter()
                .map(Into::into)
                .collect(),
            unverified_equipment: snapshot
                .original
                .details
                .unverified_equipment
                .iter()
                .map(Into::into)
                .collect(),
            migration_corrections: snapshot.original.details.migration_corrections.clone(),
            occupied_slots: self
                .runtime
                .as_deref()
                .zip(player_from_project(&snapshot.original).ok())
                .map(|(runtime, player)| {
                    let mut occupied = vec![];
                    for piece in &snapshot.original.equipment {
                        let Ok(actual) = equipment_core(piece) else {
                            continue;
                        };
                        for slot in (10..=12).chain(41..=43) {
                            if !runtime.placements.catalog.shared_head_occupancy(
                                player,
                                piece.slot,
                                slot,
                                &actual.item,
                            ) {
                                continue;
                            }
                            let source =
                                snapshot.original.details.shared_occupancy.iter().find(|e| {
                                    e.anchor_slot == piece.slot
                                        && e.occupied_slot == slot
                                        && e.item == piece.item
                                });
                            let name = source
                                .map(|e| e.source_name.clone())
                                .or_else(|| match piece.item {
                                    StoredId::Official(id) => {
                                        runtime.items.get(id).map(|i| i.display_name())
                                    }
                                    _ => None,
                                })
                                .unwrap_or_default();
                            let pref = snapshot
                                .original
                                .details
                                .enhancement_preferences
                                .iter()
                                .find(|e| e.slot == piece.slot);
                            occupied.push(SharedOccupancyView {
                                host_slot: piece.slot,
                                slot,
                                host_id: id_string(&piece.item),
                                source_name: name,
                                requested_refine: pref.map_or(piece.refine, |p| p.refine),
                                requested_grade: pref.map_or(piece.grade, |p| p.grade),
                            });
                        }
                    }
                    occupied
                })
                .unwrap_or_default(),
            effective_enhancements: self
                .runtime
                .as_deref()
                .zip(player_from_project(&snapshot.original).ok())
                .map(|(runtime, player)| {
                    snapshot
                        .original
                        .equipment
                        .iter()
                        .filter_map(|piece| {
                            let actual = equipment_core(piece).ok()?;
                            runtime
                                .placements
                                .catalog
                                .validate_piece_with_mode(
                                    &runtime.programs,
                                    player,
                                    &actual,
                                    equipment::project_placement_mode(&snapshot.original),
                                )
                                .ok()?;
                            let (requested_refine, requested_grade) = snapshot
                                .original
                                .details
                                .enhancement_preferences
                                .iter()
                                .find(|p| p.slot == piece.slot)
                                .map(|p| (p.refine, p.grade))
                                .unwrap_or((piece.refine, piece.grade));
                            Some(EffectiveEnhancementView {
                                slot: piece.slot,
                                item_id: id_string(&piece.item),
                                requested_refine,
                                requested_grade,
                                effective_refine: piece.refine,
                                effective_grade: piece.grade,
                                occupies_offhand: piece.slot == 4
                                    && runtime.equipment_occupies_offhand(player, &actual.item),
                                occupied_slots: (10..=12)
                                    .chain(41..=43)
                                    .filter(|slot| {
                                        runtime.placements.catalog.shared_head_occupancy(
                                            player,
                                            piece.slot,
                                            *slot,
                                            &actual.item,
                                        )
                                    })
                                    .collect(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            player_configured: player_from_project(&snapshot.original).is_ok()
                && snapshot.original.job_id != 0,
            rrf_review_pending: rrf_review_pending(&snapshot.original),
            rrf_warnings: rrf_warnings(&snapshot.original),
            requires_review: rrf_review_pending(&snapshot.original)
                || !snapshot
                    .original
                    .details
                    .confirmed_legacy_attachments
                    .is_empty()
                || !snapshot.original.details.unverified_equipment.is_empty()
                || snapshot
                    .original
                    .details
                    .dormant_attachments
                    .iter()
                    .any(|e| e.requires_review),
            preserved_empty_slot_metadata: snapshot.original.details.empty_slot_metadata.clone(),
        };
        self.sessions.insert(id, snapshot);
        response
    }
    pub fn has_catalogs(&self) -> bool {
        self.catalogs.is_some()
    }
    pub fn replace_catalogs(&mut self, catalogs: Option<PersistenceCatalogs>) {
        self.catalogs = catalogs;
    }
    pub fn release(&mut self, id: &str) {
        self.sessions.remove(id);
        self.diagnostics.remove(id);
    }
    pub fn duplicate(&mut self, id: &str) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let mut copy = self
            .sessions
            .get(id)
            .cloned()
            .ok_or("unknown project session")?;
        if let Some(source) = &mut copy.source {
            source.writable = false;
            source.borrowed_for_copy = true;
            source.bytes = None;
            source.save_block_reason = None;
        }
        Ok(self.insert(copy))
    }
    pub fn open_project(
        &mut self,
        path: &Path,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let selected = check_selected(path, &["json", "png"], true)?;
        let bytes = read_selected(&selected, &["json", "png"], PROJECT_LIMIT)?;
        let read = read_project(&bytes)?;
        let mut save_block_reason = None;
        let writable =
            bytes.starts_with(b"\x89PNG\r\n\x1a\n") == super::png_report::is_png(&selected);
        let protect_save_as_destination = !matches!(&read, ReadProject::Native(_))
            || !writable
            || super::png_report::is_png(&selected);
        let original = match read {
            ReadProject::Native(project) => {
                let mut project = *project;
                if let Some(runtime) = self.runtime.as_deref().filter(|_| project.region == "TWRO")
                {
                    // Older V3 may have raw requested controls without the new preference field.
                    // Preserve unknown out-of-catalog snapshots unchanged instead of guessing.
                    // Earlier V3 writers retained legacy checkbox fields in combat.
                    if project.combat.contains_key("skill_trigger_codes")
                        || project.combat.contains_key("unnumbered_buffs")
                    {
                        runtime.restore_legacy_selections(&mut project, false)?;
                    }
                    let mut candidate = project.clone();
                    let mode = equipment::project_placement_mode(&candidate);
                    if normalize_requested(runtime, &mut candidate, mode).is_ok() {
                        project = candidate;
                    }
                }
                project
            }
            ReadProject::Legacy(input) => {
                save_block_reason = validate_legacy_source(&input).err().map(|error| format!("Cannot replace the legacy source: {error}. Use Save As to retain the original."));
                let catalog = self
                    .catalogs
                    .as_ref()
                    .ok_or("legacy project migration requires the source catalog")?;
                let player = input
                    .fields
                    .get("JOB")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|name| {
                        if let ro_core::core::io::adapters::names::NameResult::Unique(id) =
                            catalog.jobs.resolve(name, |_| true)
                        {
                            let level = input.fields.get("BaseLv")?;
                            let base_level = level
                                .as_u64()
                                .or_else(|| level.as_str()?.parse().ok())?
                                .try_into()
                                .ok()?;
                            Some(Player {
                                job_id: id.try_into().ok()?,
                                base_level,
                            })
                        } else {
                            None
                        }
                    });
                let actual = |scope: &Scope, id| match scope {
                    Scope::Job => catalog.jobs.display_name(id).is_some(),
                    Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
                    _ => self.runtime.as_deref().zip(player).map_or_else(
                        || eligibility.is_some_and(|gate| gate(scope, id)),
                        |(runtime, player)| placement_candidate(runtime, player, scope, id),
                    ),
                };
                let prepared = self
                    .runtime
                    .as_deref()
                    .zip(player)
                    .map(|(runtime, p)| prepare_legacy(&input, catalog, runtime, p))
                    .transpose()?;
                let normalized = prepared.as_ref().map_or(&input, |p| &p.input);
                let no_choices = BTreeMap::new();
                let choices = prepared.as_ref().map_or(&no_choices, |p| &p.choices);
                let mut migrated =
                    migrate_representable(normalized, catalog.refs(), actual, choices).map_err(
                        |errors| {
                            format!(
                                "legacy project migration blocked{}: {}",
                                if eligibility.is_none() && self.runtime.is_none() {
                                    format!(" ({PENDING})")
                                } else {
                                    String::new()
                                },
                                errors.join("; ")
                            )
                        },
                    )?;
                // Exact original monster lookup numeric identity, not a guessed name.
                // Keep the original monster snapshot in combat for historical raw values.
                if let Some(id) = migrated
                    .combat
                    .get("monster")
                    .and_then(|m| m.get("monster_id"))
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse::<u64>().ok()))
                    .filter(|&id| id > 0 && id <= u32::MAX as u64)
                {
                    migrated.target = Some(StoredId::Official(id));
                }
                if let Some(prepared) = prepared {
                    migrated.details.dormant_attachments = prepared.dormant;
                    migrated.details.confirmed_legacy_attachments = prepared.confirmed;
                    migrated.details.shared_occupancy = prepared.shared_occupancy;
                    migrated.details.unverified_equipment = prepared.unverified;
                    migrated.details.migration_corrections = prepared.corrections;
                    migrated.validate()?;
                }
                if let Some(runtime) = self.runtime.as_deref() {
                    runtime.restore_legacy_selections(&mut migrated, true)?;
                    normalize_requested(runtime, &mut migrated, PlacementMode::Strict)?;
                    validate_project_gear(runtime, &migrated, PlacementMode::Strict)?;
                }
                migrated
            }
        };
        let draft = projection(&original)?;
        let writable = writable && save_block_reason.is_none();
        Ok(self.insert(Snapshot {
            source: Some(SourceFile {
                path: selected,
                borrowed_for_copy: false,
                writable,
                protect_save_as_destination,
                save_block_reason,
                bytes: writable.then(|| Arc::from(bytes)),
            }),
            name: display_name(path)?,
            original,
            draft,
        }))
    }

    pub fn new_project(&mut self) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        let original = NativeProject {
            metadata: Metadata::default(),
            region: default_region(),
            job_id: 0,
            stats: BTreeMap::new(),
            equipment: vec![],
            skills: vec![],
            target: None,
            details: Default::default(),
            // Match the original editor default (small); leave the Core
            // fallback for older documents with an absent field unchanged.
            combat: serde_json::Map::from_iter([("size".into(), serde_json::json!(0))]),
        };
        let draft = projection(&original)?;
        Ok(self.insert(Snapshot {
            source: None,
            name: "未命名".into(),
            original,
            draft,
        }))
    }
    pub fn save_current(
        &mut self,
        id: &str,
        draft: &Draft,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        let source = self
            .sessions
            .get(id)
            .and_then(|s| s.source.as_ref())
            .ok_or("Save As required")?;
        if !source.writable {
            return Err(source
                .save_block_reason
                .clone()
                .unwrap_or_else(|| "Save As required".into()));
        }
        let path = source.path.clone();
        if super::png_report::is_png(&path) {
            return Err("PNG Save Current requires a complete calculation report".into());
        }
        let expected = source
            .bytes
            .clone()
            .ok_or("missing selected source snapshot")?;
        self.save_project_inner(&path, Some(id), draft, eligibility, Some(expected.as_ref()))
    }
    pub fn save_project(
        &mut self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        eligibility: Eligibility<'_>,
    ) -> Result<ProjectSession, String> {
        self.save_project_inner(path, id, draft, eligibility, None)
    }
    fn save_project_inner(
        &mut self,
        path: &Path,
        id: Option<&str>,
        draft: &Draft,
        eligibility: Eligibility<'_>,
        expected_source: Option<&[u8]>,
    ) -> Result<ProjectSession, String> {
        self.reserve_session()?;
        validate_basic(draft)?;
        let (selected, existed) = check_selected_with_presence(path, &["json"], false)?;
        let expected_absent = expected_source.is_none() && !existed;
        let previous = id
            .map(|id| {
                self.sessions
                    .get(id)
                    .ok_or("unknown project session; reopen the source before saving")
            })
            .transpose()?;
        if expected_source.is_none() {
            if let Some(source) = previous
                .and_then(|snapshot| snapshot.source.as_ref())
                .filter(|source| source.protect_save_as_destination)
            {
                // Save As cannot replace a legacy or PNG source, even from a duplicate.
                // Existing native JSON Save As retains explicit dialog overwrite semantics.
                let same_path = selected == source.path
                    || match (selected.canonicalize(), source.path.canonicalize()) {
                        (Ok(a), Ok(b)) => a == b,
                        _ => false,
                    };
                if same_path {
                    return Err(
                        "Save As requires a different destination from the opened source".into(),
                    );
                }
            }
        }
        let project = self.project_from_draft(previous, draft, eligibility)?;
        let bytes = project.encode()?;
        let canonical = projection(&project)?;
        let name = display_name(path)?;
        write_selected_guarded(
            &selected,
            &["json"],
            &bytes,
            PROJECT_LIMIT,
            expected_source,
            expected_absent,
        )?;
        Ok(self.insert(Snapshot {
            source: Some(SourceFile {
                path: selected,
                borrowed_for_copy: false,
                writable: true,
                protect_save_as_destination: false,
                save_block_reason: None,
                bytes: Some(Arc::from(bytes)),
            }),
            name,
            original: project,
            draft: canonical,
        }))
    }
}
