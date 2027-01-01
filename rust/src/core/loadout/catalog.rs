//! Compile equipment metadata, programs, overrides and set references.
use crate::effects::{lower_equipment, EquipmentInstruction, InstructionPool};
use crate::equipment::{equip_script, parse_blocks, parse_unique_blocks, Sets};
use crate::item_metadata::{ItemKind, ItemMetadata, MetadataError};
use crate::trigger_rules::AttackTriggerCatalog;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    num::NonZeroU64,
};

#[derive(Debug, PartialEq, Eq)]
struct ItemProgram {
    instructions: Vec<EquipmentInstruction>,
    metadata: Result<ItemMetadata, MetadataError>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverrideData {
    schema_version: u32,
    items: Vec<StaticOverride>,
    retain_lua_items: Vec<RetainedOverride>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StaticOverride {
    item_id: NonZeroU64,
    kind: String,
    stat: Option<Vec<Option<i128>>>,
    #[serde(default)]
    combo_ids: Vec<NonZeroU64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetainedOverride {
    item_id: NonZeroU64,
    reason: Retention,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Retention {
    ContainsEquipmentProgram,
    EmptyLegacyPlaceholder,
}

pub struct LoadoutCatalog {
    pub(super) sets: Sets,
    programs: HashMap<u64, ItemProgram>,
}

impl LoadoutCatalog {
    pub fn read(blocks: &HashMap<u64, String>) -> Result<Self, String> {
        Self::assemble(blocks, Sets::read(blocks)?, HashMap::new())
    }

    fn assemble(
        blocks: &HashMap<u64, String>,
        sets: Sets,
        mut programs: HashMap<u64, ItemProgram>,
    ) -> Result<Self, String> {
        let mut pool = InstructionPool::default();
        for (&id, block) in blocks {
            let item = NonZeroU64::new(id).ok_or("zero item ID")?;
            let mut instructions = lower_equipment(item, equip_script(block)?);
            pool.share(&mut instructions);
            programs.insert(
                id,
                ItemProgram {
                    instructions,
                    metadata: ItemMetadata::parse(block),
                },
            );
        }
        Ok(Self { sets, programs })
    }

    /// Format-v2 source: custom equipment follows the same Item/Combiitem
    /// declarations and OnStartEquip program syntax as official data.
    pub fn read_with_lua(official: &str, custom: &str) -> Result<Self, String> {
        let mut blocks = parse_blocks(official)?;
        blocks.extend(parse_unique_blocks(custom)?);
        Self::read(&blocks)
    }

    /// Legacy v1 ruleset boundary: official Lua and the versioned custom
    /// overrides split into declarative metadata and retained Lua. The legacy
    /// USER_EquipmentProperties table must not be passed to this loader.
    pub fn read_with_overrides(
        official_lua: &str,
        custom_json: &[u8],
        custom_lua: &str,
    ) -> Result<Self, String> {
        let data: OverrideData =
            serde_json::from_slice(custom_json).map_err(|err| err.to_string())?;
        if data.schema_version != 1 {
            return Err(format!(
                "unsupported equipment override schema {}",
                data.schema_version
            ));
        }
        let mut blocks = parse_blocks(official_lua)?;
        let mut retained = parse_unique_blocks(custom_lua)?;
        let mut seen = HashSet::new();
        for entry in data.retain_lua_items {
            let id = entry.item_id.get();
            if !seen.insert(id) {
                return Err(format!("duplicate equipment override {id}"));
            }
            let block = match entry.reason {
                Retention::ContainsEquipmentProgram => {
                    let block = retained
                        .remove(&id)
                        .ok_or_else(|| format!("missing retained Lua item {id}"))?;
                    if equip_script(&block)?.is_empty() {
                        return Err(format!("missing retained equipment program {id}"));
                    }
                    block
                }
                Retention::EmptyLegacyPlaceholder => {
                    if retained.contains_key(&id) {
                        return Err(format!("unexpected Lua for empty placeholder {id}"));
                    }
                    "{}".into()
                }
            };
            blocks.insert(id, block);
        }
        if !retained.is_empty() {
            return Err(format!(
                "unlisted retained Lua items: {:?}",
                retained.keys()
            ));
        }
        let mut programs = HashMap::new();
        let mut refs = HashMap::new();
        for entry in data.items {
            let id = entry.item_id.get();
            if !seen.insert(id) {
                return Err(format!("duplicate equipment override {id}"));
            }
            let kind = ItemKind::from_name(&entry.kind);
            if matches!(kind, ItemKind::Other(_) | ItemKind::Unspecified) {
                return Err(format!(
                    "unsupported static override kind for item {id}: {}",
                    entry.kind
                ));
            }
            blocks.remove(&id);
            refs.insert(
                id,
                entry.combo_ids.into_iter().map(NonZeroU64::get).collect(),
            );
            programs.insert(
                id,
                ItemProgram {
                    instructions: Vec::new(),
                    metadata: Ok(ItemMetadata::from_values(kind, entry.stat)),
                },
            );
        }
        let sets = Sets::read_with_static(&blocks, refs)?;
        Self::assemble(&blocks, sets, programs)
    }

    /// Frozen runtime registers trigger-only card/enchant metadata for
    /// iteminfo-confirmed IDs. No ordinary effects or implicit legality are
    /// invented; absent/unknown IDs still fail the normal catalog lookup.
    pub fn read_with_trigger_attachments(
        blocks: &HashMap<u64, String>,
        attacks: &AttackTriggerCatalog,
        is_known_item: impl Fn(u64) -> bool,
    ) -> Result<Self, String> {
        Ok(Self::read(blocks)?.with_trigger_attachments(attacks, is_known_item))
    }

    /// Also usable with the split structured/Lua override loader.
    pub fn with_trigger_attachments(
        mut self,
        attacks: &AttackTriggerCatalog,
        is_known_item: impl Fn(u64) -> bool,
    ) -> Self {
        for id in attacks.attachment_ids().filter(|id| is_known_item(*id)) {
            self.programs.entry(id).or_insert_with(|| ItemProgram {
                instructions: Vec::new(),
                metadata: ItemMetadata::parse(r#"Type = "card", Combiitem = {}"#),
            });
        }
        self
    }

    fn program(&self, id: u64) -> Result<&ItemProgram, String> {
        self.programs
            .get(&id)
            .ok_or_else(|| format!("missing item {id}"))
    }

    /// A known program (even malformed or empty) or set dependency needs
    /// review before a historical visual-only classification can be reused.
    pub(crate) fn has_item_effect_source(&self, id: u64) -> bool {
        self.programs.contains_key(&id) || self.sets.references_item(id)
    }

    /// A real Equip source, not an iteminfo-only entry or an empty visual row.
    /// Static fields and set membership are also effect definitions.
    pub fn has_equip_effect_definition(&self, id: u64) -> bool {
        self.programs.get(&id).is_some_and(|program| {
            program
                .metadata
                .as_ref()
                .is_ok_and(|metadata| metadata.stats.is_some())
                || !program.instructions.is_empty()
                || self.sets.references_item(id)
        })
    }

    /// Readonly metadata for all calculation stages; malformed item data is
    /// reported when the item is referenced, never silently replaced by zero.
    pub fn item_metadata(&self, id: u64) -> Result<&ItemMetadata, String> {
        self.program(id)?
            .metadata
            .as_ref()
            .map_err(|err| format!("item {id}: {err}"))
    }

    /// Read-only original statement sources, preserving conditions and order.
    /// No execution or numerical claim is made by this view.
    pub(crate) fn item_source(&self, id: u64) -> Result<&[EquipmentInstruction], String> {
        Ok(&self.program(id)?.instructions)
    }
    pub(crate) fn referenced_sets(
        &self,
        id: u64,
    ) -> impl Iterator<Item = (u64, Option<&[u64]>)> + '_ {
        self.sets.referenced(id)
    }

    /// Read-only set member identity for presentation; no activation or
    /// calculation is performed here.
    pub fn set_members(&self, id: u64) -> Option<&HashSet<u64>> {
        self.sets.required_members(id)
    }
}

#[cfg(test)]
mod override_tests {
    use super::*;
    use crate::{equipment::twro_blocks, item_metadata::ItemField, Equipment, Id, ItemId};

    #[test]
    fn split_overrides_match_every_frozen_program_and_metadata() {
        let official = include_str!("../../../../data/EquipmentProperties.lua");
        let old = LoadoutCatalog::read(
            &twro_blocks(
                official,
                include_str!("../../../../data/USER_EquipmentProperties.lua"),
            )
            .unwrap(),
        )
        .unwrap();
        let new = LoadoutCatalog::read_with_overrides(
            official,
            include_bytes!("../../../fixtures/migrated_catalogs/equipment_overrides.json"),
            include_str!("../../../fixtures/migrated_catalogs/equipment_overrides.lua"),
        )
        .unwrap();
        assert_eq!(old.sets, new.sets);
        assert_eq!(old.programs.len(), new.programs.len());
        let mut structured = 0;
        for (&id, previous) in &old.programs {
            let current = &new.programs[&id];
            if previous == current {
                continue;
            }
            assert_eq!(previous.instructions, current.instructions, "item {id}");
            let previous = previous.metadata.as_ref().unwrap();
            let current = current.metadata.as_ref().unwrap();
            assert_eq!(previous.kind, current.kind, "item {id}");
            let previous_stats = previous.stats.as_ref().unwrap();
            let current_stats = current.stats.as_ref().unwrap();
            assert_eq!(previous_stats.values, current_stats.values, "item {id}");
            assert_eq!(current_stats.line, 0, "item {id}");
            let id = NonZeroU64::new(id).unwrap();
            let mut raw = previous.static_effects(id);
            for event in &mut raw {
                event.source.line = 0;
            }
            assert_eq!(raw, current.static_effects(id), "item {id}");
            structured += 1;
        }
        assert_eq!(structured, 26);
        println!(
            "All {} item/combo programs equivalent; {structured} structured overrides",
            old.programs.len()
        );
    }

    #[test]
    #[ignore = "one-time Lua source migration equivalence audit"]
    fn canonical_equipment_lua_preserves_all_original_programs() {
        let official = include_str!("../../../../data/EquipmentProperties.lua");
        let old = LoadoutCatalog::read(
            &twro_blocks(
                official,
                include_str!("../../../../data/USER_EquipmentProperties.lua"),
            )
            .unwrap(),
        )
        .unwrap();
        let canonical = LoadoutCatalog::read_with_lua(
            official,
            include_str!("../../../../data/USER_EquipmentProperties.lua"),
        )
        .unwrap();
        assert_eq!(old.sets, canonical.sets);
        assert_eq!(old.programs, canonical.programs);
    }

    #[test]
    fn new_override_replaces_old_instructions_and_combo_references() {
        let official = r#"
        [1] = {
            Type = "armor", Stat = {1},
            Combiitem = {90},
            OnStartEquip = function()
                AddExtParam(1, 41, 999)
            end,
        },
        [90] = {Item = {1}},
        [91] = {Item = {1}},
        "#;
        let json = br#"{"schema_version":1,"items":[{"item_id":1,"kind":"ammo","stat":[null,25],"combo_ids":[91]}],"retain_lua_items":[]}"#;
        let catalog = LoadoutCatalog::read_with_overrides(official, json, "").unwrap();
        let gear = [Equipment {
            slot: 110,
            item: ItemId(Id::Official(NonZeroU64::MIN)),
            refine: 0,
            grade: 0,
            cards: vec![],
            enchants: vec![],
        }];
        let meta = catalog.item_metadata(1).unwrap();
        assert_eq!(meta.value(ItemField::ProjectileElement), None);
        assert_eq!(meta.value(ItemField::AmmoAtk), Some(25));
        assert!(catalog.program(1).unwrap().instructions.is_empty());
        let active = catalog.sets.active(&gear);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].combo, 91);
    }

    #[test]
    fn malformed_overrides_fail_closed() {
        let valid = br#"{"schema_version":1,"items":[],"retain_lua_items":[]}"#;
        assert!(LoadoutCatalog::read_with_overrides("", valid, "[2] = {}").is_err());
        for json in [
            r#"{"schema_version":2,"items":[],"retain_lua_items":[]}"#,
            r#"{"schema_version":1,"items":[{"item_id":0,"kind":"ammo"}],"retain_lua_items":[]}"#,
            r#"{"schema_version":1,"items":[{"item_id":1,"kind":"unknown"}],"retain_lua_items":[]}"#,
            r#"{"schema_version":1,"items":[{"item_id":1,"kind":"ammo","stat":[1,"2"]}],"retain_lua_items":[]}"#,
            r#"{"schema_version":1,"items":[{"item_id":1,"kind":"ammo"},{"item_id":1,"kind":"ammo"}],"retain_lua_items":[]}"#,
            r#"{"schema_version":1,"items":[{"item_id":1,"kind":"ammo"}],"retain_lua_items":[{"item_id":1,"reason":"empty_legacy_placeholder"}]}"#,
            r#"{"schema_version":1,"items":[],"retain_lua_items":[{"item_id":1,"reason":"contains_equipment_program"}]}"#,
        ] {
            assert!(
                LoadoutCatalog::read_with_overrides("", json.as_bytes(), "").is_err(),
                "{json}"
            );
        }
    }
}
