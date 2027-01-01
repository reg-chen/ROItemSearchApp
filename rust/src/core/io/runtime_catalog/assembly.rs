//! Compose domain catalogs from captured source bytes; no filesystem access.
use super::{Gap, GapState, RuntimeCatalog, SkillTreeCatalog};
use crate::{
    buffs::BuffCatalog,
    combat_tables::CombatTables,
    enchant_source::{item_db, parse_occurrences},
    io::{
        monster_navigation, skill_timing_source::SkillTimingCatalog,
        source_snapshot::SourceSnapshot,
    },
    item_info::ItemInfoCatalog,
    loadout::LoadoutCatalog,
    official_placement::{OfficialPlacements, SourceRules, UnresolvedReason},
    rune_rules::{RuneCatalog, RuneLimit},
    skill_rules::SkillRuleCatalog,
    skills::SkillIndex,
    stats::JobCatalog,
    status::JobStatusCatalog,
    trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog},
};
use std::collections::{BTreeMap, BTreeSet};

/// Resolve only symbolic SKID references, never execute the original Lua.
pub fn read_skill_descriptions(source: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    use crate::core::io::query_tables::{read_assignments, Lua};
    let matcher = regex::Regex::new(r"\[SKID\.([A-Za-z0-9_]+)\]").map_err(|e| e.to_string())?;
    let codes: BTreeSet<_> = matcher
        .captures_iter(source)
        .map(|m| m[1].to_owned())
        .collect();
    let skid = Lua::Table(
        codes
            .into_iter()
            .map(|code| (Lua::Text(code.clone()), Lua::Text(code)))
            .collect(),
    );
    let mut namespace = Lua::Table(vec![(Lua::Text("SKID".into()), skid)]);
    read_assignments(source, &mut namespace)?;
    let mut descriptions = BTreeMap::new();
    for (key, value) in namespace.field("SKILL_DESCRIPT")?.rows()? {
        let code = key.text()?.to_owned();
        let lines = value
            .rows()?
            .iter()
            .map(|(_, line)| line.text().map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()?;
        descriptions.insert(code, lines);
    }
    Ok(descriptions)
}
// A failed OS thread spawn falls back to the same parser synchronously;
// a parser panic must not masquerade as an empty or successful catalog.
fn finish_parse<T>(
    worker: Option<std::thread::ScopedJoinHandle<'_, Result<T, String>>>,
    parse: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    match worker {
        Some(worker) => worker
            .join()
            .map_err(|_| "Catalog parser worker failed".to_owned())?,
        None => parse(),
    }
}

impl RuntimeCatalog {
    pub(super) fn assemble(
        source: &SourceSnapshot,
        json: impl Fn(&str) -> Result<Vec<u8>, String> + Sync,
        custom_lua: &str,
        skills: SkillIndex,
    ) -> Result<Self, String> {
        let raw = |name: &str| source.text(name);
        let rrf_random_options = raw("enumvar.lua").and_then(|enums| {
            raw("EnchantName.lua").and_then(|names| {
                crate::io::rrf::random_options::RandomOptionTemplates::read(enums, names)
            })
        });
        // These parsers consume only the same immutable source snapshot.
        // Wait at most for two helper threads; keep the existing order of
        // Result propagation and compose placement only after dependencies exist.
        let read_items =
            || ItemInfoCatalog::read(raw("iteminfo_new.lua")?, raw("USER_iteminfo_new.lua")?);
        let read_programs =
            || LoadoutCatalog::read_with_lua(raw("EquipmentProperties.lua")?, custom_lua);
        let read_enchants = || parse_occurrences(raw("EnchantList.lua")?);
        let budget = std::thread::available_parallelism().map_or(1, |n| n.get().min(3));
        let (items, programs, tables) = std::thread::scope(|scope| {
            let programs = (budget >= 2)
                .then(|| {
                    std::thread::Builder::new()
                        .spawn_scoped(scope, read_programs)
                        .ok()
                })
                .flatten();
            let tables = (budget >= 3)
                .then(|| {
                    std::thread::Builder::new()
                        .spawn_scoped(scope, read_enchants)
                        .ok()
                })
                .flatten();
            let items = read_items();
            let programs = finish_parse(programs, read_programs);
            let tables = finish_parse(tables, read_enchants);
            (items, programs, tables)
        });
        let items = items?;
        let attacks = AttackTriggerCatalog::read(&json("attack_triggers.json")?)?;
        let programs = programs?.with_trigger_attachments(&attacks, |id| items.get(id).is_some());
        let jobs =
            JobCatalog::read(&String::from_utf8(json("jobs.json")?).map_err(|e| e.to_string())?)?;
        let job_status = JobStatusCatalog::read(
            &String::from_utf8(json("job_status.json")?).map_err(|e| e.to_string())?,
        )?;
        let rules = SourceRules::read(
            &json("placement_profiles.json")?,
            raw("equipment_slot_rules.json")?.as_bytes(),
            &json("legacy_job_names.json")?,
            &jobs,
        )?;
        let codes = item_db(raw("ItemDBNameTbl.lua")?)?;
        let mut tables = tables?;
        crate::enchant_source::append_npc_tables(
            &mut tables,
            &json("npc_enchants.json")?,
            &codes,
            items.legacy_name_index(),
        )?;
        let rune_ids = raw("runesystemid.lua")?;
        let rune_info = source.optional_text("runeset_info.lua")?;
        let rune_desc = source.optional_text("runeset_desc.lua")?;
        let runes = RuneCatalog::read(rune_ids, rune_info)?.with_display_names(rune_ids, rune_desc);
        let buffs = BuffCatalog::read(&json("buff_entries.json")?, raw("skillbuff.lua")?)?;
        let skill_triggers = SkillTriggerCatalog::read(&json("skill_triggers.json")?)?;
        skill_triggers.validate_bindings(buffs.selected_ids())?;
        let skill_csv = source.bytes("skillneme.csv")?;
        let skill_descriptions = raw("SkillDescript.lub").and_then(read_skill_descriptions);
        let skill_rules = SkillRuleCatalog::read_csv(skill_csv)?
            .with_reviewed_supplements_from(&skills, &json("skill_rule_supplements.json")?)?
            .with_reviewed_corrections_from(&skills, &json("skill_rule_corrections.json")?)?;
        let accuracy_rules = crate::core::calculation::accuracy::AccuracyRules::read(
            &json("physical_hit_rules.json")?,
            &json("skill_critical_rules.json")?,
        )?;
        let movement_rules =
            crate::core::calculation::movement::MovementRules::read(&json("movement_rules.json")?)?;
        let roc_codes = json("roc_job_codes.json").and_then(|bytes| {
            let source = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            crate::io::roc::RocCodes::read(&source, skill_csv)
        });
        let roc_template = source
            .bytes("default.txt")
            .and_then(crate::io::roc::read_native_template);
        let combat_tables = CombatTables::read(
            &String::from_utf8(json("combat_tables.json")?).map_err(|e| e.to_string())?,
        )?;
        combat_tables.validate_equipment_skill_damage_targets(|id| {
            skills.labels().iter().any(|skill| skill.id.get() == id)
        })?;
        let skill_timing =
            raw("skilldelaylist.lua").and_then(|source| SkillTimingCatalog::read(source, &skills));
        let skill_costs = raw("SkillInfoList.lub").and_then(|source| {
            crate::io::skill_cost_source::SkillCostCatalog::read(source, &skills)
        });
        let mut monsters = source
            .optional_bytes("monsters.json")?
            .map(crate::monster::presets)
            .unwrap_or_default();
        let mut monster_snapshots = BTreeMap::new();
        for (id, bytes) in source.monster_files() {
            let id = std::num::NonZeroU32::new(id).expect("snapshot stores positive IDs");
            let value: serde_json::Value = match bytes
                .and_then(|bytes| serde_json::from_slice(bytes).map_err(|e| e.to_string()))
            {
                Ok(value) => value,
                Err(error) => {
                    monster_snapshots.insert(id.get(), Err(error));
                    continue;
                }
            };
            if value["id"].as_u64() == Some(u64::from(id.get()))
                && value["region"].as_str() == Some("twRO")
                && !monsters.iter().any(|preset| preset.id == id)
            {
                if let Some(name) = value["name"]
                    .as_str()
                    .filter(|name| !name.trim().is_empty())
                {
                    monsters.push(crate::monster::Preset {
                        source_index: monsters.len(),
                        name: name.to_owned(),
                        id,
                    });
                }
            }
            monster_snapshots.insert(
                id.get(),
                crate::monster::Monster::parse_complete_snapshot(&value, id.get())
                    .map_err(str::to_owned),
            );
        }
        // Navigation names identify candidates; they provide NO combat stats.
        // The actual snapshot must be parsed locally or fetched explicitly.
        let mob_navigation =
            raw("navi_mob_tw.lub").and_then(monster_navigation::Navigation::read_mobs);
        if let Ok(nav) = &mob_navigation {
            let mut seen = monsters.iter().map(|m| m.id).collect::<BTreeSet<_>>();
            for mut preset in nav.presets() {
                if seen.insert(preset.id) {
                    preset.source_index = monsters.len();
                    monsters.push(preset);
                }
            }
        }
        let monster_navigation = mob_navigation
            .and_then(|nav| raw("navi_map_tw.lub").and_then(|maps| nav.with_maps(maps)));
        let trees = SkillTreeCatalog::read(&json("skill_tree_profile.json")?, skill_csv)?;
        let mut allocation_gaps = Vec::new();
        let mut skill_allocations = BTreeMap::new();
        for id in trees.job_ids() {
            let allocation = match trees.for_job(id, &skills) {
                Ok(tree) => {
                    let result = trees.allocation_from_view(&tree, &skills);
                    if let Err(error) = &result {
                        if tree.gaps.is_empty() && id != 0 {
                            allocation_gaps.push(Gap {
                                domain: "skill_allocation".into(),
                                reason: error.clone(),
                                state: GapState::Invalid,
                                ids: vec![id.to_string()],
                            });
                        }
                    }
                    allocation_gaps.extend(tree.gaps);
                    result
                }
                Err(error) => {
                    allocation_gaps.push(Gap {
                        domain: "skill_tree".into(),
                        reason: error.clone(),
                        state: GapState::Invalid,
                        ids: vec![id.to_string()],
                    });
                    Err(error)
                }
            };
            skill_allocations.insert(id, allocation);
        }
        let placements = OfficialPlacements::register(
            &items,
            &programs,
            &rules,
            &codes,
            &tables,
            &skill_allocations,
            &skill_rules,
        )?;
        let legacy_attachments =
            crate::io::adapters::legacy_attachment_evidence::LegacyAttachmentEvidence::read(
                &json("legacy_confirmed_attachments.json")?,
            )?;
        let mut gaps = vec![];
        let mut add = |domain: &str, reason: String, state: GapState, ids: Vec<String>| {
            if !ids.is_empty() {
                gaps.push(Gap {
                    domain: domain.into(),
                    reason,
                    state,
                    ids,
                })
            }
        };
        add(
            "item_info",
            "incomplete item rows".into(),
            GapState::Incomplete,
            items
                .incomplete_ids()
                .iter()
                .map(ToString::to_string)
                .collect(),
        );
        // The CSV may contain display-only placeholders or a formula without
        // a supported level. Retain the source diagnostic, never a fake rule.
        let mut incomplete_skills: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (id, reason) in skill_rules.incomplete_source_ids() {
            incomplete_skills
                .entry(reason.description())
                .or_default()
                .push(id.to_string());
        }
        for (reason, ids) in incomplete_skills {
            add(
                "skill_rule_source",
                reason.into(),
                GapState::Incomplete,
                ids,
            );
        }
        for (reason, ids) in &placements.audit.unresolved {
            add(
                "placement",
                format!("{reason:?}"),
                if *reason == UnresolvedReason::SocketCount {
                    GapState::Invalid
                } else {
                    GapState::Incomplete
                },
                ids.iter().map(ToString::to_string).collect(),
            );
        }
        for code in &placements.audit.unresolved_enchant_codes {
            let state = if codes.get(code).is_some_and(|ids| ids.len() > 1) {
                GapState::Ambiguous
            } else {
                GapState::Incomplete
            };
            add(
                "enchant",
                "unresolved official code".into(),
                state,
                vec![code.clone()],
            );
        }
        add(
            "rune",
            "legacy fallback, not official rule".into(),
            GapState::Incomplete,
            runes
                .limits()
                .iter()
                .filter(|(_, v)| matches!(v, RuneLimit::LegacyFallback))
                .map(|(id, _)| id.to_string())
                .collect(),
        );
        for (id, problem) in runes.problems() {
            add(
                "rune",
                problem.clone(),
                GapState::Incomplete,
                vec![id.to_string()],
            );
        }
        add(
            "rune",
            "display name source problems".into(),
            GapState::Incomplete,
            runes.display_name_problems().to_vec(),
        );
        let mut unknown: Vec<_> = runes.unknown_codes().iter().cloned().collect();
        unknown.sort();
        add(
            "rune",
            "unknown source code".into(),
            GapState::Incomplete,
            unknown,
        );
        match &skill_timing {
            Ok(timing) => add(
                "skill_timing",
                "unresolved or ambiguous official skill code".into(),
                GapState::Incomplete,
                timing.unresolved_codes().to_vec(),
            ),
            Err(error) => add(
                "skill_timing",
                error.clone(),
                GapState::Incomplete,
                vec!["skilldelaylist.lua".into()],
            ),
        }
        gaps.extend(allocation_gaps);
        let lapine_refine_only =
            crate::core::tools::lapine::refine_only_ids(&json("lapine_refine_tools.json")?)?;
        let lapine_target_hints = raw("lapineupgradebox.lub")
            .and_then(|src| crate::core::tools::lapine::affix_target_ids(src, &lapine_refine_only));
        let enchant_slot_hints =
            crate::core::tools::enchant::slot_hints(&tables, &codes, items.legacy_name_index());
        Ok(Self {
            pet_relations: json("pet_relations.json")
                .and_then(|bytes| crate::core::tools::pet::PetRelations::read(&bytes)),
            source_fingerprint: source.fingerprint().to_owned(),
            items,
            programs,
            placements,
            jobs,
            job_status,
            runes,
            buffs,
            attacks,
            skill_triggers,
            skills,
            skill_rules,
            roc_codes,
            roc_template,
            rrf_noncombat_statuses:
                crate::io::adapters::rrf_project::noncombat::NoncombatStatuses::read(&json(
                    "replay_noncombat_statuses.json",
                )?)?,
            rrf_random_options,
            legacy_attachments,
            combat_tables,
            accuracy_rules,
            movement_rules,
            skill_timing,
            skill_costs,
            monsters,
            monster_navigation,
            monster_snapshots,
            trees,
            skill_descriptions,
            skill_allocations,
            gaps,
            item_codes: codes,
            lapine_refine_only,
            lapine_target_hints,
            enchant_slot_hints,
            enchant_occurrences: tables,
            exchange: crate::core::tools::exchange::ExchangeCatalog::read(&json(
                "exchange_recipes.json",
            )?)?,
            refinement: crate::core::tools::refinement_budget::RefinementCatalog::read(&json(
                "refinement_budget.json",
            )?)?,
        })
    }
}
