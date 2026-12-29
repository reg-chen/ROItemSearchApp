//! Read-only migration diagnostics, legacy preservation and guarded batch migration.
use super::*;

/// Protect source values which the legacy adapter otherwise treats as defaults.
/// The frozen writer uses strings for names, notes, buffs and grades, while
/// rune aliases can also be numeric. Unsupported non-default special-slot
/// controls must not disappear during an in-place format conversion.
pub(super) fn validate_legacy_source(
    input: &ro_core::core::io::legacy_json::LegacyInput,
) -> Result<(), String> {
    use serde_json::Value;
    let fields = &input.fields;
    for (key, value) in fields {
        let text_field = key == "buff"
            || key.ends_with("_note")
            || (key.ends_with("_階級") && key != "符文石碑_階級");
        if text_field && !value.is_null() && !value.is_string() {
            return Err(format!(
                "legacy field {key}: expected text; migration would discard source data"
            ));
        }
    }
    let number = |key: &str| -> Result<i64, String> {
        match fields.get(key) {
            None | Some(Value::Null) => Ok(0),
            Some(Value::String(s)) if s.trim().is_empty() => Ok(0),
            Some(Value::String(s)) => s
                .trim()
                .parse()
                .map_err(|_| format!("invalid legacy field {key}")),
            Some(value) => value
                .as_i64()
                .ok_or_else(|| format!("invalid legacy field {key}")),
        }
    };
    let has_item = |key: &str| {
        fields
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
    };
    let no_grade = |key: &str, defaults: &[&str]| {
        fields
            .get(key)
            .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| defaults.contains(&s.trim())))
    };
    if number("寵物蛋")? != 0
        || number("技能")? != 0
        || !no_grade("技能_階級", &["", "N"])
        || (!has_item("寵物蛋_equip") && !no_grade("寵物蛋_階級", &["", "非常陌生"]))
    {
        return Err(
            "legacy special-slot controls cannot be represented without losing source data".into(),
        );
    }
    let old_refine = number("符文石碑")?;
    let explicit_refine = number("石碑精煉")?;
    let groups = number("符文石碑_階級")?;
    let explicit_groups = number("石碑開啟格數")?;
    if (!has_item("符文石碑_equip")
        && [old_refine, explicit_refine, groups, explicit_groups]
            .into_iter()
            .any(|v| v != 0))
        || (old_refine != 0
            && fields
                .get("石碑精煉")
                .is_some_and(|v| !v.is_null() && v.as_str().is_none_or(|s| !s.trim().is_empty()))
            && old_refine != explicit_refine)
    {
        return Err("legacy rune controls cannot be represented without losing source data".into());
    }
    Ok(())
}

pub(super) fn placement_candidate(
    runtime: &RuntimeCatalog,
    player: Player,
    scope: &Scope,
    id: u64,
) -> bool {
    let Some(id) = NonZeroU64::new(id) else {
        return false;
    };
    let item = ItemId(Id::Official(id));
    let p = &runtime.placements.catalog;
    match scope {
        Scope::Equipment { slot: 101 } => {
            runtime
                .placements
                .audit
                .unresolved
                .get(&ro_core::official_placement::UnresolvedReason::SpecialPet)
                .is_some_and(|ids| ids.contains(&id.get()))
                && runtime.programs.item_metadata(id.get()).is_ok()
        }
        Scope::Equipment { slot: 100 } => {
            runtime.runes.limits().contains_key(&id)
                && runtime.programs.item_metadata(id.get()).is_ok()
        }
        Scope::Equipment { slot } => p.equipment_candidate(player, *slot, &item).is_ok(),
        Scope::SlotAttachment { slot, socket } => p
            .validate_slot_enchant(&runtime.programs, player, *slot, *socket, &item)
            .is_ok(),
        Scope::Attachment {
            slot,
            socket,
            host: Some(host),
        } => {
            let Some(host) = NonZeroU64::new(*host).map(|h| ItemId(Id::Official(h))) else {
                return false;
            };
            let Some(count) = p.card_sockets(&host) else {
                return false;
            };
            p.attachment_candidate(
                player,
                *slot,
                &host,
                *socket,
                if *socket < count {
                    Attachment::Card
                } else {
                    Attachment::Enchant
                },
                &item,
            )
            .is_ok()
        }
        _ => false,
    }
}
pub(super) fn prepare_legacy(
    input: &ro_core::core::io::legacy_json::LegacyInput,
    catalog: &PersistenceCatalogs,
    runtime: &RuntimeCatalog,
    player: Player,
) -> Result<PreparedLegacy, String> {
    let job_skills: BTreeSet<u64> = runtime
        .trees
        .for_job(player.job_id, &runtime.skills)
        .map(|tree| {
            tree.nodes
                .into_iter()
                .filter_map(|n| n.id?.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    let actual = |scope: &Scope, id| match scope {
        Scope::Job => catalog.jobs.display_name(id).is_some(),
        Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
        _ => placement_candidate(runtime, player, scope, id),
    };
    let profile = LegacyAttachmentEvidence::embedded()?;
    let mut prepared = prepare_with_confirmations(
        input,
        catalog.refs(),
        actual,
        &job_skills,
        Some(&profile),
        |first, second, id| {
            NonZeroU64::new(id).is_some_and(|id| {
                runtime.placements.catalog.shared_costume_occupancy(
                    player,
                    first,
                    second,
                    &ItemId(Id::Official(id)),
                )
            })
        },
    )?;
    for entry in &mut prepared.confirmed {
        let StoredId::Official(id) = entry.item else {
            continue;
        };
        if runtime.programs.item_metadata(id).is_err() {
            entry.program_status = "missing".into();
        }
    }
    Ok(prepared)
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationBlocker {
    pub field: String,
    pub category: String,
    pub candidates: Vec<String>,
    pub detail: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDiagnostic {
    pub id: String,
    pub source_version: u8,
    pub read_only: bool,
    pub resolved_fields: usize,
    pub blockers: Vec<MigrationBlocker>,
    pub migration_corrections: Vec<MigrationCorrection>,
}
fn blocker(
    field: impl Into<String>,
    category: &str,
    candidates: Vec<String>,
    detail: impl Into<String>,
) -> MigrationBlocker {
    MigrationBlocker {
        field: field.into(),
        category: category.into(),
        candidates,
        detail: detail.into(),
    }
}
fn classify_violation(v: &Violation) -> &'static str {
    match v {
        Violation::UnknownJob(_)
        | Violation::UnknownEquipment
        | Violation::UnknownCard
        | Violation::UnverifiedEnchant
        | Violation::MissingProgram(_) => "source_gap",
        _ => "known_restriction",
    }
}
fn candidate_violation(
    runtime: &RuntimeCatalog,
    player: Player,
    scope: &Scope,
    id: u64,
) -> Option<Violation> {
    let item = ItemId(Id::Official(NonZeroU64::new(id)?));
    let p = &runtime.placements.catalog;
    match scope {
        Scope::Equipment { slot: 100 | 101 } => None,
        Scope::Equipment { slot } => p.equipment_candidate(player, *slot, &item).err(),
        Scope::SlotAttachment { slot, socket } => p
            .validate_slot_enchant(&runtime.programs, player, *slot, *socket, &item)
            .err()
            .map(|e| e.violation),
        Scope::Attachment {
            slot,
            socket,
            host: Some(host),
        } => {
            let host = ItemId(Id::Official(NonZeroU64::new(*host)?));
            let count = p.card_sockets(&host)?;
            p.attachment_candidate(
                player,
                *slot,
                &host,
                *socket,
                if *socket < count {
                    Attachment::Card
                } else {
                    Attachment::Enchant
                },
                &item,
            )
            .err()
        }
        _ => None,
    }
}

impl Persistence {
    /// Read-only diagnostic for a blocked legacy file. Retains the original
    /// parsed legacy fields in a separate opaque session; never creates an
    /// editable/valid project or overwrites the source. Release closes it.
    pub fn diagnose_legacy(&mut self, path: &Path) -> Result<LegacyDiagnostic, String> {
        self.reserve_session()?;
        let bytes = read_selected(path, &["json", "png"], PROJECT_LIMIT)?;
        let ReadProject::Legacy(input) = read_project(&bytes)? else {
            return Err("not a legacy project".into());
        };
        let mut blockers = Vec::new();
        let mut corrections = Vec::new();
        let mut resolved_fields = 0;
        if let (Some(catalog), Some(runtime)) = (self.catalogs.as_ref(), self.runtime.as_deref()) {
            let player = input
                .fields
                .get("JOB")
                .and_then(serde_json::Value::as_str)
                .and_then(|name| {
                    if let NameResult::Unique(id) = catalog.jobs.resolve(name, |_| true) {
                        let level = input.fields.get("BaseLv")?;
                        Some(Player {
                            job_id: id.try_into().ok()?,
                            base_level: level
                                .as_u64()
                                .or_else(|| level.as_str()?.parse().ok())?
                                .try_into()
                                .ok()?,
                        })
                    } else {
                        None
                    }
                });
            let eligible = |scope: &Scope, id| match scope {
                Scope::Job => catalog.jobs.display_name(id).is_some(),
                Scope::AttackSkill => catalog.skills.display_name(id).is_some(),
                _ => player.is_some_and(|p| placement_candidate(runtime, p, scope, id)),
            };
            let prepared = player.and_then(|p| prepare_legacy(&input, catalog, runtime, p).ok());
            let analyzed = prepared.as_ref().map_or(&input, |p| &p.input);
            let mut choices = prepared
                .as_ref()
                .map_or_else(BTreeMap::new, |p| p.choices.clone());
            if let Some(p) = &prepared {
                corrections = p.corrections.clone();
            }
            if analyzed
                .fields
                .get("skill_name")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
            {
                if let Some(id) = input
                    .combat
                    .get("skill_id")
                    .and_then(serde_json::Value::as_u64)
                    .filter(|id| *id > 0)
                {
                    choices.insert("skill_name".into(), id);
                }
            }
            match inspect_names_with_choices(analyzed, catalog.refs(), eligible, &choices) {
                Ok(decisions) => {
                    for d in decisions {
                        if matches!(d.result, NameResult::Unique(_)) {
                            resolved_fields += 1;
                            continue;
                        }
                        let ids = match &d.original_candidates {
                            NameResult::Unique(id) => vec![*id],
                            NameResult::Ambiguous(ids) => ids.clone(),
                            _ => vec![],
                        };
                        let candidates = ids.iter().map(ToString::to_string).collect::<Vec<_>>();
                        let category = if matches!(d.result, NameResult::Ambiguous(_)) {
                            "ambiguous_identity"
                        } else if matches!(d.original_candidates, NameResult::Missing) {
                            "missing_identity"
                        } else if matches!(d.original_candidates, NameResult::ExplicitIdMismatch(_))
                        {
                            "explicit_id_mismatch"
                        } else if matches!(d.scope, Scope::Attachment { host: None, .. }) {
                            "dependent_host_unresolved"
                        } else {
                            "source_gap"
                        };
                        if let Some(player) = player {
                            let violations = ids
                                .iter()
                                .filter_map(|id| {
                                    candidate_violation(runtime, player, &d.scope, *id)
                                })
                                .collect::<Vec<_>>();
                            if !violations.is_empty() {
                                for v in violations {
                                    blockers.push(blocker(
                                        d.path.clone(),
                                        classify_violation(&v),
                                        candidates.clone(),
                                        format!("{v:?}"),
                                    ));
                                }
                                continue;
                            }
                        }
                        blockers.push(blocker(
                            d.path,
                            category,
                            candidates,
                            format!("{:?}", d.result),
                        ));
                    }
                }
                Err(_) => blockers.push(blocker(
                    "identity_resolution",
                    "mapping_blocker",
                    vec![],
                    "explicit selection or source field is not representable",
                )),
            }
            match migrate_representable(analyzed, catalog.refs(), eligible, &choices) {
                Err(errors) => {
                    for error in errors {
                        let field = error.split(':').next().unwrap_or("mapping");
                        if blockers.iter().any(|b| b.field == field) {
                            continue;
                        }
                        let detail = if error.contains("without resolved host") {
                            "dependent_host_unresolved"
                        } else if error.contains("not defined")
                            || error.contains("requires explicit migration")
                        {
                            "unsupported_mapping"
                        } else {
                            "mapping_blocker"
                        };
                        blockers.push(blocker(
                            field,
                            detail,
                            vec![],
                            "legacy field requires review",
                        ));
                    }
                }
                Ok(mut project) => {
                    if let Err(error) = runtime.restore_legacy_selections(&mut project, true) {
                        blockers.push(blocker("combat", "unsupported_mapping", vec![], error));
                    }
                    if let Err(error) = normalize_requested(runtime, &mut project) {
                        blockers.push(blocker(
                            "enhancement_projection",
                            "source_gap",
                            vec![],
                            error,
                        ));
                    }
                    if let Ok(player) = player_from_project(&project) {
                        if let Ok(gear) = project
                            .equipment
                            .iter()
                            .map(equipment_core)
                            .collect::<Result<Vec<_>, _>>()
                        {
                            let mut violations = gear
                                .iter()
                                .filter_map(|piece| {
                                    runtime
                                        .placements
                                        .catalog
                                        .validate_piece(&runtime.programs, player, piece)
                                        .err()
                                })
                                .collect::<Vec<_>>();
                            if violations.is_empty() {
                                if let Err(e) = runtime.placements.catalog.validate_loadout(
                                    &runtime.programs,
                                    player,
                                    &gear,
                                ) {
                                    violations.push(e);
                                }
                            }
                            for e in violations {
                                let candidates = e
                                    .item
                                    .map(|item| match item.0 {
                                        Id::Official(id) => id.to_string(),
                                        Id::Custom(id) => format!("custom:{id:032x}"),
                                    })
                                    .into_iter()
                                    .collect();
                                blockers.push(blocker(
                                    match e.socket {
                                        Some(socket) => format!("slot:{}:socket:{socket}", e.slot),
                                        None => format!("slot:{}", e.slot),
                                    },
                                    classify_violation(&e.violation),
                                    candidates,
                                    format!("{:?}", e.violation),
                                ));
                            }
                        }
                    }
                    if blockers.is_empty() && validate_project_gear(runtime, &project).is_err() {
                        blockers.push(blocker(
                            "build_validation",
                            "source_gap",
                            vec![],
                            "special domain input could not be validated",
                        ));
                    }
                }
            }
        } else {
            blockers.push(blocker(
                "catalog",
                "source_gap",
                vec![],
                "runtime/source catalog unavailable",
            ))
        }
        let id = self.next_id.to_string();
        self.next_id += 1;
        let source_version = input.source_version;
        self.diagnostics.insert(id.clone(), input);
        Ok(LegacyDiagnostic {
            id,
            source_version,
            read_only: true,
            resolved_fields,
            blockers,
            migration_corrections: corrections,
        })
    }
    /// A batch operation must not modify a source currently associated with
    /// an editor session (including a duplicate of an opened source).
    pub fn batch_source_is_open(&self, path: &Path) -> Result<bool, String> {
        let path = check_selected(path, &["json"], true)?;
        let canonical = path.canonicalize().map_err(|e| e.to_string())?;
        Ok(self.sessions.values().any(|snapshot| {
            snapshot.source.as_ref().is_some_and(|source| {
                source.path == path || source.path.canonicalize().is_ok_and(|p| p == canonical)
            })
        }))
    }

    /// Read-only validation of exactly the source bytes held by a native
    /// batch preview plan. A temporary editor snapshot never escapes.
    pub fn batch_check_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
    ) -> Result<(), String> {
        self.batch_legacy_project(path, expected, eligibility, false)
    }

    /// Replace a verified legacy JSON project with native V3, using the exact
    /// source guard again at the existing atomic Save Current boundary.
    pub fn batch_convert_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
    ) -> Result<(), String> {
        self.batch_legacy_project(path, expected, eligibility, true)
    }

    fn batch_legacy_project(
        &mut self,
        path: &Path,
        expected: &[u8],
        eligibility: Eligibility<'_>,
        convert: bool,
    ) -> Result<(), String> {
        if self.batch_source_is_open(path)? {
            return Err("source is open in an editor; close it before batch conversion".into());
        }
        if expected.len() > PROJECT_LIMIT {
            return Err("batch project exceeds file size limit".into());
        }
        // The project dispatcher accepts embedded PNG regardless of extension;
        // batch JSON conversion must never overwrite the image container.
        if expected.starts_with(b"\x89PNG\r\n\x1a\n")
            || !matches!(read_project(expected)?, ReadProject::Legacy(_))
        {
            return Err(
                "batch project conversion requires legacy JSON, not native V3 or PNG".into(),
            );
        }
        if read_selected(path, &["json"], PROJECT_LIMIT)? != expected {
            return Err("batch source changed after preview".into());
        }
        let opened = self.open_project(path, eligibility)?;
        let result = (|| {
            if !opened.can_save {
                return Err(opened
                    .save_block_reason
                    .clone()
                    .unwrap_or_else(|| "legacy source cannot be safely replaced".into()));
            }
            let source = self
                .sessions
                .get(&opened.id)
                .and_then(|snapshot| snapshot.source.as_ref())
                .ok_or("missing batch source snapshot")?;
            if source.bytes.as_deref() != Some(expected) {
                return Err("batch source changed during validation".into());
            }
            if convert {
                let saved = self.save_current(&opened.id, &opened.draft, eligibility)?;
                self.release(&saved.id);
            }
            Ok(())
        })();
        self.release(&opened.id);
        result
    }
}
