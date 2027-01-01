//! Read-only identity and trigger catalog queries.
use super::*;
use crate::monster_api::{CachedMonsterName, MonsterLookup, Provider};
use ro_core::core::io::monster_navigation::{search_catalog_with_aliases, Hit};

type MonsterNameSources<'a> = BTreeMap<u32, Vec<(&'a str, u8)>>;

#[derive(Default)]
pub(super) struct MonsterNameCache {
    local: BTreeMap<u32, CachedMonsterName>,
    provider: Provider,
    remote: BTreeMap<u32, CachedMonsterName>,
}

impl Persistence {
    pub fn item_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many display lookup IDs".into());
        }
        let runtime = self
            .runtime()
            .ok_or("display names require runtime catalog")?;
        let mut found = BTreeMap::new();
        for id in ids {
            if let StoredId::Official(n) = parse_id(id)? {
                if let Some(name) = runtime
                    .runes
                    .display_names()
                    .get(&NonZeroU64::new(n).unwrap())
                    .cloned()
                    .or_else(|| runtime.items.get(n).map(|x| x.display_name()))
                {
                    found.insert(id.clone(), name);
                }
            }
        }
        Ok(found)
    }
    /// Refresh from validated disk sources, not on hover.
    pub fn refresh_monster_names(
        &mut self,
        local: BTreeMap<u32, CachedMonsterName>,
        provider: Provider,
        remote: BTreeMap<u32, CachedMonsterName>,
    ) {
        self.monster_name_cache = MonsterNameCache {
            local,
            provider,
            remote,
        };
    }

    pub fn refresh_provider_monster_names(
        &mut self,
        provider: Provider,
        remote: BTreeMap<u32, CachedMonsterName>,
    ) {
        self.monster_name_cache.provider = provider;
        self.monster_name_cache.remote = remote;
    }

    /// Keep results of bounded exact-name reads in the same window index.
    pub fn remember_offline_monster_name(&mut self, provider: Provider, lookup: MonsterLookup) {
        let Ok(id) = u32::try_from(lookup.monster.monster_id) else {
            return;
        };
        let cache = &mut self.monster_name_cache;
        if cache.provider != provider {
            cache.provider = provider;
            cache.remote.clear();
        }
        let entries = if lookup.source == "local" {
            &mut cache.local
        } else {
            &mut cache.remote
        };
        if entries.len() >= 1024 && !entries.contains_key(&id) {
            entries.pop_first();
        }
        entries.insert(id, CachedMonsterName::from_lookup(lookup));
    }

    // All verified names share the stable identity; source precedence remains
    // the tie-breaker within the requested display language.
    fn monster_name_sources(&self) -> Result<MonsterNameSources<'_>, String> {
        let runtime = self
            .runtime()
            .ok_or("monster display names require runtime catalog")?;
        let mut names = BTreeMap::<u32, Vec<(&str, u8)>>::new();
        for preset in &runtime.monsters {
            let rows = names.entry(preset.id.get()).or_default();
            rows.push((preset.name.as_str(), 3));
            if let Ok(snapshot) = runtime.monster_snapshot(preset.id.get()) {
                rows.push((snapshot.name.as_str(), 2));
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs());
        let cache = &self.monster_name_cache;
        let sources = if cache.provider == Provider::DivinePride {
            [&cache.remote, &cache.local]
        } else {
            [&cache.local, &cache.remote]
        };
        for source in sources {
            for (&id, cached) in source {
                if let Some(name) = cached.current_name(now) {
                    names.entry(id).or_default().push((name, 1));
                }
            }
        }
        for (&id, monster) in &self.verified_monsters {
            names
                .entry(id)
                .or_default()
                .push((monster.name.as_str(), 0));
        }
        Ok(names)
    }

    fn preferred_monster_name<'a>(
        rows: &[(&'a str, u8)],
        locale: Option<&str>,
    ) -> Option<(&'a str, u8)> {
        fn preference(name: &str, locale: Option<&str>) -> u8 {
            let han=name.chars().any(|c|matches!(c as u32,0x3400..=0x4dbf|0x4e00..=0x9fff|0xf900..=0xfaff|0x20000..=0x323af));
            let latin = name.chars().any(|c| c.is_ascii_alphabetic());
            match locale {
                Some("zh-TW") => {
                    if han {
                        0
                    } else if latin {
                        1
                    } else {
                        2
                    }
                }
                Some("en-US") => {
                    if !han && latin {
                        0
                    } else if han {
                        1
                    } else {
                        2
                    }
                }
                _ => 0,
            }
        }
        // Later source wins equal-rank cache ties; preset source order stays stable.
        rows.iter()
            .enumerate()
            .min_by_key(|(index, (name, rank))| {
                (
                    preference(name, locale),
                    *rank,
                    if *rank == 3 {
                        *index
                    } else {
                        usize::MAX - *index
                    },
                )
            })
            .map(|(_, row)| *row)
    }

    pub fn monster_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        self.monster_names_localized(ids, None)
    }

    pub fn monster_names_localized(
        &self,
        ids: &[String],
        locale: Option<&str>,
    ) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many monster lookup IDs".into());
        }
        let sources = self.monster_name_sources()?;
        let mut result = BTreeMap::new();
        for id in ids {
            let StoredId::Official(n) = parse_id(id)? else {
                continue;
            };
            if let Some((name, _)) = u32::try_from(n)
                .ok()
                .and_then(|n| sources.get(&n))
                .and_then(|rows| Self::preferred_monster_name(rows, locale))
            {
                result.insert(id.clone(), name.to_owned());
            }
        }
        Ok(result)
    }

    pub fn monster_presets(&self) -> Result<Vec<Hit>, String> {
        self.monster_presets_localized(None)
    }
    pub fn monster_presets_localized(&self, locale: Option<&str>) -> Result<Vec<Hit>, String> {
        let sources = self.monster_name_sources()?;
        let mut rows = sources
            .iter()
            .filter_map(|(&id, names)| {
                let (name, _) = Self::preferred_monster_name(names, locale)?;
                let rank = names.iter().map(|(_, rank)| *rank).min()?;
                Some((id, name, rank))
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|(id, _, rank)| (*rank, *id));
        Ok(rows
            .into_iter()
            .take(512)
            .map(|(id, name, _)| Hit {
                kind: "monster",
                id: id.to_string(),
                name: name.to_owned(),
            })
            .collect())
    }

    pub fn monster_search(&self, query: &str) -> Result<Vec<Hit>, String> {
        self.monster_search_localized(query, None)
    }
    pub fn monster_search_localized(
        &self,
        query: &str,
        locale: Option<&str>,
    ) -> Result<Vec<Hit>, String> {
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
        let sources = self.monster_name_sources()?;
        let primary = sources.iter().filter_map(|(&id, rows)| {
            Self::preferred_monster_name(rows, locale).map(|(name, _)| (id, name))
        });
        let aliases = sources
            .iter()
            .flat_map(|(&id, rows)| rows.iter().map(move |(name, _)| (id, *name)));
        Ok(search_catalog_with_aliases(
            query,
            runtime.monster_navigation.as_ref().ok(),
            primary,
            aliases,
        ))
    }
    pub fn rune_choices(&self) -> Result<Vec<serde_json::Value>, String> {
        let runtime = self
            .runtime()
            .ok_or("rune choices require runtime catalog")?;
        Ok(runtime.runes.limits().iter().filter_map(|(id,limit)|{
            let name=runtime.runes.display_names().get(id)?;
            runtime.programs.item_metadata(id.get()).ok()?;
            Some(serde_json::json!({"itemId":id.to_string(),"name":name,"maxGroups":limit.maximum(),"source":match limit{ro_core::rune_rules::RuneLimit::Official(_)=>"official",ro_core::rune_rules::RuneLimit::LegacyFallback=>"legacyFallback"}}))
        }).collect())
    }
    pub fn buff_choices(&self) -> Result<Vec<serde_json::Value>, String> {
        let runtime = self
            .runtime()
            .ok_or("buff choices require runtime catalog")?;
        runtime
            .buffs
            .displays()
            .map(|row| serde_json::to_value(row).map_err(|e| e.to_string()))
            .collect()
    }
    pub fn available_attack_triggers(
        &self,
        draft: &Draft,
    ) -> Result<Vec<serde_json::Value>, String> {
        validate_basic(draft)?;
        let runtime = self
            .runtime()
            .ok_or("attack triggers require runtime catalog")?;
        let mode = equipment::placement_mode(draft.force);
        let player = Player {
            job_id: draft.job_id,
            base_level: draft
                .base_level
                .try_into()
                .map_err(|_| "invalid base level")?,
        };
        let mut gear = Vec::new();
        let mut details = ro_core::core::io::project_json::BuildDetails::default();
        for (&slot, row) in &draft.equipment {
            let (piece, detached) = row.stored_parts(slot)?;
            details.detached_attachments.extend(detached);
            if let Some(piece) = piece {
                gear.push(
                    runtime
                        .placements
                        .catalog
                        .effective_piece_with_mode(player, &equipment_core(&piece)?, mode)
                        .map_err(|e| e.to_string())?,
                );
            }
        }
        details.slot_enchants = draft
            .slot_enchants
            .iter()
            .map(|e| {
                Ok(ro_core::core::io::project_json::StoredSlotEnchant {
                    slot: e.slot,
                    socket: e.socket,
                    item: parse_id(&e.item_id)?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut extras = ro_core::special::CharacterExtras::try_from(&details)?;
        extras.placement_mode = mode;
        runtime
            .calculation_catalog()
            .inspect_attack_triggers(player, &gear, &extras, &[])
            .map_err(|e| format!("{e:?}"))?
            .into_iter()
            .map(|selection| {
                let display = runtime
                    .attacks
                    .display(selection.rule)
                    .ok_or("missing trigger display metadata")?;
                Ok(serde_json::json!({"selection":selection,"display":display}))
            })
            .collect()
    }
}
