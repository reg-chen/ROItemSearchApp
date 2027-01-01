//! Read-only identity and trigger catalog queries.
use super::*;
use crate::monster_api::{CachedMonsterName, MonsterLookup, Provider};
use ro_core::core::io::monster_navigation::{search_catalog, Hit};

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

    // Shared precedence and availability for exact IDs, dropdown and search.
    // Tuple rank orders real snapshots before navigation-only candidates.
    fn monster_name_catalog(&self) -> Result<BTreeMap<u32, (&str, u8)>, String> {
        let runtime = self
            .runtime()
            .ok_or("monster display names require runtime catalog")?;
        let mut names = BTreeMap::new();
        for preset in &runtime.monsters {
            names
                .entry(preset.id.get())
                .or_insert((preset.name.as_str(), 3));
            if let Ok(snapshot) = runtime.monster_snapshot(preset.id.get()) {
                names.insert(preset.id.get(), (snapshot.name.as_str(), 2));
            }
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs());
        let cache = &self.monster_name_cache;
        let sources = if cache.provider == Provider::DivinePride {
            [&cache.remote, &cache.local] // saved local first in DP lookup
        } else {
            [&cache.local, &cache.remote]
        };
        for source in sources {
            for (&id, name) in source {
                if let Some(name) = name.current_name(now) {
                    names.insert(id, (name, 1));
                }
            }
        }
        for (&id, monster) in &self.verified_monsters {
            names.insert(id, (monster.name.as_str(), 0));
        }
        Ok(names)
    }

    pub fn monster_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many monster lookup IDs".into());
        }
        let names = self.monster_name_catalog()?;
        let mut result = BTreeMap::new();
        for id in ids {
            let StoredId::Official(n) = parse_id(id)? else {
                continue;
            };
            if let Some((name, _)) = u32::try_from(n).ok().and_then(|n| names.get(&n)) {
                result.insert(id.clone(), (*name).to_owned());
            }
        }
        Ok(result)
    }

    pub fn monster_presets(&self) -> Result<Vec<Hit>, String> {
        let mut rows: Vec<_> = self.monster_name_catalog()?.into_iter().collect();
        rows.sort_by_key(|(id, (_, rank))| (*rank, *id));
        Ok(rows
            .into_iter()
            .take(512)
            .map(|(id, (name, _))| Hit {
                kind: "monster",
                id: id.to_string(),
                name: name.to_owned(),
            })
            .collect())
    }

    pub fn monster_search(&self, query: &str) -> Result<Vec<Hit>, String> {
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
        Ok(search_catalog(
            query,
            runtime.monster_navigation.as_ref().ok(),
            self.monster_name_catalog()?
                .into_iter()
                .map(|(id, (name, _))| (id, name)),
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
