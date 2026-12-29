//! Read-only identity and trigger catalog queries.
use super::*;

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
    pub fn monster_names(&self, ids: &[String]) -> Result<BTreeMap<String, String>, String> {
        if ids.len() > 512 {
            return Err("too many monster lookup IDs".into());
        }
        let runtime = self
            .runtime()
            .ok_or("monster display names require runtime catalog")?;
        let mut result = BTreeMap::new();
        for id in ids {
            let StoredId::Official(n) = parse_id(id)? else {
                continue;
            };
            if let Some(monster) = u32::try_from(n)
                .ok()
                .and_then(|n| self.verified_monsters.get(&n))
            {
                result.insert(id.clone(), monster.name.clone());
            } else if let Some(monster) =
                runtime.monsters.iter().find(|m| u64::from(m.id.get()) == n)
            {
                result.insert(id.clone(), monster.name.clone());
            }
        }
        Ok(result)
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
        let gear = draft
            .equipment
            .iter()
            .map(|(&slot, row)| row.stored(slot))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .map(|piece| equipment_core(&piece))
            .collect::<Result<Vec<_>, _>>()?;
        runtime
            .attacks
            .available(&gear)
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
