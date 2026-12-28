//! Runtime data composition. Existing domain readers are the only rule interpreters.
use crate::{
    buffs::BuffCatalog,
    combat_tables::CombatTables,
    enchant_source::{item_db, parse_occurrences},
    io::skill_timing_source::SkillTimingCatalog,
    item_info::ItemInfoCatalog,
    loadout::LoadoutCatalog,
    official_placement::{OfficialPlacements, SourceRules, UnresolvedReason},
    rune_rules::{RuneCatalog, RuneLimit},
    skill_allocation::{SkillAllocationNode, SkillAllocationTree},
    skill_rules::SkillRuleCatalog,
    skill_tree::Sources,
    skills::SkillIndex,
    stats::JobCatalog,
    status::JobStatusCatalog,
    trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog},
    Id,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GapState {
    Incomplete,
    Ambiguous,
    Invalid,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Gap {
    pub domain: String,
    pub reason: String,
    pub state: GapState,
    pub ids: Vec<String>,
}
#[derive(Deserialize)]
struct JobTree {
    chain: Vec<String>,
    points: Vec<u16>,
    groups: Vec<Vec<String>>,
    #[serde(default)]
    inherited_hidden: Vec<String>,
}
#[derive(Deserialize)]
struct IndependentSkill {
    id: u32,
    code: String,
    maximum: u16,
    source_item_id: u64,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExternalSkillKind {
    ExternalAction,
    PartyEffect,
    TargetEffect,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExternalObservationSkill {
    id: u32,
    code: String,
    maximum: u16,
    kind: ExternalSkillKind,
}
#[derive(Deserialize)]
struct TreeProfile {
    schema_version: u32,
    source_sha256: BTreeMap<String, String>,
    sources: Sources,
    // Exact client positions are display-only; allocation keeps original membership.
    #[serde(default)]
    display_positions: BTreeMap<String, BTreeMap<String, usize>>,
    jobs: BTreeMap<u32, JobTree>,
    #[serde(default)]
    independent_skills: Vec<IndependentSkill>,
    #[serde(default)]
    external_observation_skills: Vec<ExternalObservationSkill>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillNeed {
    pub code: String,
    pub id: Option<String>,
    pub level: u16,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillNode {
    pub code: String,
    pub name: Option<String>,
    pub id: Option<String>,
    pub maximum: u16,
    pub quest: bool,
    pub requires: Vec<SkillNeed>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SkillPosition {
    pub code: String,
    pub group: usize,
    pub index: usize,
}
#[derive(Clone, Debug, Serialize)]
pub struct JobTreeView {
    pub job_id: u32,
    pub chain: Vec<String>,
    pub points: Vec<u16>,
    pub groups: Vec<Vec<String>>,
    pub nodes: Vec<SkillNode>,
    pub layout: Vec<SkillPosition>,
    pub gaps: Vec<Gap>,
}
pub struct SkillTreeCatalog {
    profile: TreeProfile,
    ambiguous: BTreeMap<String, BTreeSet<u32>>,
}
impl SkillTreeCatalog {
    pub fn read(profile: &[u8], skill_csv: &[u8]) -> Result<Self, String> {
        let profile: TreeProfile = serde_json::from_slice(profile).map_err(|e| e.to_string())?;
        if profile.schema_version != 1 || profile.source_sha256.is_empty() {
            return Err("unsupported or unproven skill tree profile".into());
        }
        #[derive(Deserialize)]
        struct Row {
            #[serde(rename = "ID")]
            id: String,
            #[serde(rename = "Code")]
            code: String,
        }
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(skill_csv);
        let mut ids: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
        for row in reader.deserialize::<Row>() {
            let row = row.map_err(|e| e.to_string())?;
            if let Ok(id) = row.id.trim().parse::<u32>() {
                if id > 0 && !row.code.trim().is_empty() {
                    ids.entry(row.code.trim().to_owned())
                        .or_default()
                        .insert(id);
                }
            }
        }
        let mut external_ids = BTreeSet::new();
        for source in &profile.external_observation_skills {
            if source.maximum == 0
                || !external_ids.insert(source.id)
                || !ids
                    .get(&source.code)
                    .is_some_and(|ids| ids.len() == 1 && ids.contains(&source.id))
            {
                return Err(format!(
                    "invalid external skill observation source {}",
                    source.id
                ));
            }
        }
        ids.retain(|_, v| v.len() > 1);
        Ok(Self {
            profile,
            ambiguous: ids,
        })
    }
    /// Observations can be reported by a legacy project, but never count
    /// as points, learned skill levels or the player's own granted skills.
    pub(crate) fn external_observation_kind(
        &self,
        id: u32,
        level: u16,
    ) -> Option<ExternalSkillKind> {
        self.profile
            .external_observation_skills
            .iter()
            .find(|s| s.id == id && (1..=s.maximum).contains(&level))
            .map(|s| s.kind)
    }
    /// Validate an observed level from a uniquely identified source skill.
    /// This does not confer learned points or equipment grants.
    pub(crate) fn valid_historical_skill_level(
        &self,
        index: &SkillIndex,
        id: u32,
        level: u16,
    ) -> bool {
        let codes: BTreeSet<_> = index
            .labels()
            .iter()
            .filter(|label| label.id.get() == id)
            .map(|label| label.code.as_str())
            .collect();
        if codes.len() != 1 {
            return false;
        }
        let code = *codes.first().expect("one code");
        !self.ambiguous.contains_key(code)
            && self
                .profile
                .sources
                .definitions
                .get(code)
                .is_some_and(|source| (1..=source.maximum).contains(&level))
    }
    pub fn job_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.profile.jobs.keys().copied()
    }
    fn resolve(&self, code: &str, index: &SkillIndex, gaps: &mut Vec<Gap>) -> Option<String> {
        if let Some(ids) = self.ambiguous.get(code) {
            gaps.push(Gap {
                domain: "skill_tree".into(),
                reason: format!("ambiguous skill code {code}"),
                state: GapState::Ambiguous,
                ids: ids.iter().map(ToString::to_string).collect(),
            });
            return None;
        }
        match index.resolve(code) {
            Ok(id) => match id.0 {
                Id::Official(value) => Some(value.to_string()),
                Id::Custom(value) => Some(format!("custom:{value:032x}")),
            },
            Err(_) => {
                gaps.push(Gap {
                    domain: "skill_tree".into(),
                    reason: "unknown skill code".into(),
                    state: GapState::Incomplete,
                    ids: vec![code.into()],
                });
                None
            }
        }
    }
    pub fn for_job(&self, job_id: u32, index: &SkillIndex) -> Result<JobTreeView, String> {
        let j = self
            .profile
            .jobs
            .get(&job_id)
            .ok_or("unknown job tree ID")?;
        let mut gaps = vec![];
        for stage in &j.chain {
            if !self.profile.sources.positions.contains_key(stage) {
                gaps.push(Gap {
                    domain: "skill_tree".into(),
                    reason: "missing official occupation page".into(),
                    state: GapState::Incomplete,
                    ids: vec![stage.clone()],
                });
            }
        }
        if job_id != 0 && j.points.len() != j.chain.len() {
            gaps.push(Gap {
                domain: "skill_tree".into(),
                reason: "job point/stage count mismatch".into(),
                state: GapState::Invalid,
                ids: vec![job_id.to_string()],
            });
        }
        let nodes: Vec<SkillNode> = self
            .profile
            .sources
            .tree(&j.chain)?
            .into_iter()
            .map(|n| {
                let id = self.resolve(&n.code, index, &mut gaps);
                let requires = n
                    .requires
                    .into_iter()
                    .map(|r| SkillNeed {
                        id: self.resolve(&r.code, index, &mut gaps),
                        code: r.code,
                        level: r.level,
                    })
                    .collect();
                let name = id
                    .as_deref()
                    .and_then(|v| v.parse::<u32>().ok())
                    .and_then(|id| {
                        let mut names = index
                            .labels()
                            .iter()
                            .filter(|s| s.id.get() == id && s.code == n.code && !s.name.is_empty())
                            .map(|s| s.name.as_str())
                            .collect::<BTreeSet<_>>();
                        if names.len() == 1 {
                            names.pop_first().map(str::to_owned)
                        } else {
                            None
                        }
                    });
                SkillNode {
                    name,
                    code: n.code,
                    id,
                    maximum: n.maximum,
                    quest: n.quest,
                    requires,
                }
            })
            .collect();
        let mut layout = Vec::new();
        let mut placed = BTreeSet::new();
        let known = nodes
            .iter()
            .map(|node| node.code.as_str())
            .collect::<BTreeSet<_>>();
        for (group, stages) in j.groups.iter().enumerate() {
            let mut positions = BTreeMap::new();
            for stage in stages {
                if let Some(codes) = self.profile.sources.positions.get(stage) {
                    for (index, code) in codes.iter().enumerate() {
                        if known.contains(code.as_str()) {
                            let display_index = self
                                .profile
                                .display_positions
                                .get(stage)
                                .and_then(|page| page.get(code))
                                .copied()
                                .unwrap_or(index);
                            positions.insert(code.clone(), display_index);
                        }
                    }
                }
            }
            let mut positions = positions.into_iter().collect::<Vec<_>>();
            positions.sort_by_key(|(_, index)| *index);
            let mut used = BTreeSet::new();
            for (code, index) in positions {
                if placed.insert(code.clone()) {
                    let mut actual = index;
                    // Source arrays preserve order, but merged job pages may share
                    // an index. Present both rather than overlap/hide a real skill.
                    while !used.insert(actual) {
                        actual += 1;
                    }
                    layout.push(SkillPosition {
                        code,
                        group,
                        index: actual,
                    });
                }
            }
        }
        let mut extra = 0;
        for node in &nodes {
            if placed.insert(node.code.clone()) {
                layout.push(SkillPosition {
                    code: node.code.clone(),
                    group: j.groups.len(),
                    index: extra,
                });
                extra += 1;
            }
        }
        Ok(JobTreeView {
            job_id,
            chain: j.chain.clone(),
            points: j.points.clone(),
            groups: j.groups.clone(),
            nodes,
            layout,
            gaps,
        })
    }
}
impl SkillTreeCatalog {
    /// Compile the existing resolved tree into the allocation domain. Use
    /// the original source page membership, never the display layout. Skills
    /// missing from all pages belong to the last occupation region.
    pub fn allocation(
        &self,
        job_id: u32,
        index: &SkillIndex,
    ) -> Result<SkillAllocationTree, String> {
        self.allocation_from_view(&self.for_job(job_id, index)?, index)
    }

    fn allocation_from_view(
        &self,
        view: &JobTreeView,
        index: &SkillIndex,
    ) -> Result<SkillAllocationTree, String> {
        let job_id = view.job_id;
        if !view.gaps.is_empty() {
            return Err(format!("job {job_id}: skill tree source gaps"));
        }
        // A declared region must partition the actual occupation chain.
        // Repeating or omitting a stage must not create/delete points.
        if view.groups.iter().any(Vec::is_empty)
            || !view.groups.iter().flatten().eq(view.chain.iter())
            || view.chain.iter().collect::<BTreeSet<_>>().len() != view.chain.len()
        {
            return Err(format!("job {job_id}: invalid occupation group partition"));
        }
        let ceilings = view
            .groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|stage| {
                        view.chain
                            .iter()
                            .position(|s| s == stage)
                            .and_then(|i| view.points.get(i))
                            .copied()
                            .map(u32::from)
                            .ok_or_else(|| {
                                format!("job {job_id}: missing point source for {stage}")
                            })
                    })
                    .sum::<Result<u32, String>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut regions = BTreeMap::new();
        for (region, group) in view.groups.iter().enumerate() {
            for stage in group {
                for code in self
                    .profile
                    .sources
                    .positions
                    .get(stage)
                    .into_iter()
                    .flatten()
                {
                    regions.entry(code.as_str()).or_insert(region);
                }
            }
        }
        let official_id = |id: Option<&str>| -> Result<u32, String> {
            id.and_then(|s| s.parse::<u32>().ok())
                .filter(|id| *id > 0)
                .ok_or_else(|| format!("job {job_id}: missing or invalid official skill ID"))
        };
        let nodes = view
            .nodes
            .iter()
            .map(|node| {
                Ok(SkillAllocationNode {
                    id: official_id(node.id.as_deref())?,
                    region: regions
                        .get(node.code.as_str())
                        .copied()
                        .unwrap_or_else(|| ceilings.len().saturating_sub(1)),
                    maximum: node.maximum,
                    quest: node.quest,
                    requires: node
                        .requires
                        .iter()
                        .map(|need| Ok((official_id(need.id.as_deref())?, need.level)))
                        .collect::<Result<Vec<_>, String>>()?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut inherited = Vec::new();
        for code in &self.profile.jobs[&job_id].inherited_hidden {
            let source = self.profile.sources.definitions.get(code).ok_or_else(|| {
                format!("job {job_id}: missing inherited skill definition {code}")
            })?;
            // A hidden prior skill must have a known, unconditional source
            // definition; never use an unknown skill or a guessed maximum.
            if !source.defaults.is_empty() || !source.overrides.is_empty() {
                return Err(format!(
                    "job {job_id}: unsupported inherited skill prerequisites {code}"
                ));
            }
            let mut gaps = Vec::new();
            let id = self.resolve(code, index, &mut gaps);
            inherited.push((official_id(id.as_deref())?, source.maximum));
        }
        let mut independent = Vec::new();
        for source in &self.profile.independent_skills {
            let mut gaps = Vec::new();
            let resolved = self.resolve(&source.code, index, &mut gaps);
            let id = official_id(resolved.as_deref())?;
            if id != source.id || source.source_item_id == 0 || source.maximum == 0 {
                return Err(format!(
                    "job {job_id}: invalid independent skill source {id}"
                ));
            }
            independent.push((id, source.maximum));
        }
        SkillAllocationTree::new(job_id, ceilings, nodes)?
            .with_inherited(inherited)?
            .with_independent(independent)
    }
}

pub struct RuntimeCatalog {
    pub items: ItemInfoCatalog,
    pub programs: LoadoutCatalog,
    pub placements: OfficialPlacements,
    pub jobs: JobCatalog,
    pub job_status: JobStatusCatalog,
    pub runes: RuneCatalog,
    pub buffs: BuffCatalog,
    pub attacks: AttackTriggerCatalog,
    pub skill_triggers: SkillTriggerCatalog,
    pub skills: SkillIndex,
    pub skill_rules: SkillRuleCatalog,
    /// ROC external-code mapping for the same selected skill source.
    pub roc_codes: Result<crate::io::roc::RocCodes, String>,
    pub(crate) legacy_attachments:
        crate::io::adapters::legacy_attachment_evidence::LegacyAttachmentEvidence,
    pub combat_tables: CombatTables,
    pub skill_timing: Result<SkillTimingCatalog, String>,
    pub monsters: Vec<crate::monster::Preset>,
    pub monster_navigation: Result<super::monster_navigation::Navigation, String>,
    monster_snapshots: BTreeMap<u32, Result<crate::monster::Monster, String>>,
    pub trees: SkillTreeCatalog,
    /// Official display-only descriptions keyed by exact client Skill code.
    pub skill_descriptions: Result<BTreeMap<String, Vec<String>>, String>,
    skill_allocations: BTreeMap<u32, Result<SkillAllocationTree, String>>,
    pub gaps: Vec<Gap>,
    pub item_codes: BTreeMap<String, BTreeSet<u64>>,
    pub enchant_occurrences: Vec<crate::enchant_source::EnchantTable>,
}
fn read(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    const LIMIT: u64 = 64 * 1024 * 1024;
    let meta = std::fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.file_type().is_file() || meta.len() > LIMIT {
        return Err(format!(
            "{}: regular file within 64 MiB required",
            path.display()
        ));
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > LIMIT {
        return Err("opened data file exceeds bounds".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("data file exceeds bounds".into());
    }
    Ok(bytes)
}
fn text(path: &Path) -> Result<String, String> {
    String::from_utf8(read(path)?).map_err(|e| format!("{}: {e}", path.display()))
}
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
impl RuntimeCatalog {
    /// Explicit offline source snapshot; never represents a live API query.
    pub fn monster_snapshot(&self, id: u32) -> Result<&crate::monster::Monster, &str> {
        self.monster_snapshots
            .get(&id)
            .ok_or("no local monster snapshot")?
            .as_ref()
            .map_err(String::as_str)
    }

    /// Shared immutable allocation graph. Unknown/incomplete job data is an
    /// explicit failure, not a permissive empty tree.
    pub fn skill_allocation(&self, job_id: u32) -> Result<&SkillAllocationTree, &str> {
        self.skill_allocations
            .get(&job_id)
            .ok_or("unknown job tree ID")?
            .as_ref()
            .map_err(String::as_str)
    }

    pub fn load(raw_dir: &Path, profile_dir: &Path) -> Result<Self, String> {
        let assets = super::rulesets::RulesetAssets::load(profile_dir)?;
        Self::load_from_assets(raw_dir, &assets)
    }
    pub fn load_from_assets(
        raw_dir: &Path,
        assets: &super::rulesets::RulesetAssets,
    ) -> Result<Self, String> {
        Self::load_with(
            raw_dir,
            |name| assets.catalog(name).map(<[u8]>::to_vec),
            assets.custom_lua(),
        )
    }
    /// Packaged default TWRO profile; the native host supplies only the
    /// explicitly selected official source directory. No parent probing.
    pub fn load_with_embedded_profiles(raw_dir: &Path) -> Result<Self, String> {
        Self::load_with(
            raw_dir,
            |name| {
                let bytes: &[u8] = match name {
                    "attack_triggers.json" => {
                        include_bytes!("../../../data/json/attack_triggers.json")
                    }
                    "equipment_overrides.json" => {
                        include_bytes!("../../../data/json/equipment_overrides.json")
                    }
                    "legacy_confirmed_attachments.json" => {
                        include_bytes!("../../../data/json/legacy_confirmed_attachments.json")
                    }
                    "combat_tables.json" => include_bytes!("../../../data/json/combat_tables.json"),
                    "roc_job_codes.json" => include_bytes!("../../../data/json/roc_job_codes.json"),
                    "jobs.json" => include_bytes!("../../../data/json/jobs.json"),
                    "job_status.json" => include_bytes!("../../../data/json/job_status.json"),
                    "placement_profiles.json" => {
                        include_bytes!("../../../data/json/placement_profiles.json")
                    }
                    "legacy_job_names.json" => {
                        include_bytes!("../../../data/json/legacy_job_names.json")
                    }
                    "buff_entries.json" => include_bytes!("../../../data/json/buff_entries.json"),
                    "npc_buffs.json" => include_bytes!("../../../data/json/npc_buffs.json"),
                    "skill_triggers.json" => {
                        include_bytes!("../../../data/json/skill_triggers.json")
                    }
                    "skill_tree_profile.json" => {
                        include_bytes!("../../../data/json/skill_tree_profile.json")
                    }
                    _ => return Err("unknown embedded runtime catalog asset".into()),
                };
                Ok(bytes.to_vec())
            },
            include_str!("../../../data/lua/custom/equipment_overrides.lua"),
        )
    }
    fn load_with(
        raw_dir: &Path,
        json: impl Fn(&str) -> Result<Vec<u8>, String>,
        custom_lua: &str,
    ) -> Result<Self, String> {
        if !std::fs::symlink_metadata(raw_dir)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_dir()
        {
            return Err("selected regular data directory required".into());
        }
        let raw = |name: &str| text(&raw_dir.join(name));
        let items =
            ItemInfoCatalog::read(&raw("iteminfo_new.lua")?, &raw("USER_iteminfo_new.lua")?)?;
        let attacks = AttackTriggerCatalog::read(&json("attack_triggers.json")?)?;
        let programs = LoadoutCatalog::read_with_overrides(
            &raw("EquipmentProperties.lua")?,
            &json("equipment_overrides.json")?,
            custom_lua,
        )?
        .with_trigger_attachments(&attacks, |id| items.get(id).is_some());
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
        let codes = item_db(&raw("ItemDBNameTbl.lua")?)?;
        let tables = parse_occurrences(&raw("EnchantList.lua")?)?;
        let placements = OfficialPlacements::register(&items, &programs, &rules, &codes, &tables)?;
        let rune_ids = raw("runesystemid.lua")?;
        let rune_info_path = raw_dir.join("runeset_info.lua");
        let rune_info = match std::fs::symlink_metadata(&rune_info_path) {
            Ok(_) => Some(text(&rune_info_path)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let rune_desc_path = raw_dir.join("runeset_desc.lua");
        let rune_desc = match std::fs::symlink_metadata(&rune_desc_path) {
            Ok(_) => Some(text(&rune_desc_path)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let runes = RuneCatalog::read(&rune_ids, rune_info.as_deref())?
            .with_display_names(&rune_ids, rune_desc.as_deref());
        let buffs = BuffCatalog::read_with_npc(
            &json("buff_entries.json")?,
            &json("npc_buffs.json")?,
            &raw("skillbuff.lua")?,
        )?;
        let skill_triggers = SkillTriggerCatalog::read(&json("skill_triggers.json")?)?;
        skill_triggers.validate_bindings(buffs.selected_ids())?;
        let skill_csv = read(&raw_dir.join("skillneme.csv"))?;
        let skills = SkillIndex::read(&skill_csv)?;
        let skill_descriptions =
            raw("SkillDescript.lub").and_then(|source| read_skill_descriptions(&source));
        let skill_rules = SkillRuleCatalog::read_csv(&skill_csv)?;
        let roc_codes = json("roc_job_codes.json").and_then(|bytes| {
            let source = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            crate::io::roc::RocCodes::read(&source, &skill_csv)
        });
        let combat_tables = CombatTables::read(
            &String::from_utf8(json("combat_tables.json")?).map_err(|e| e.to_string())?,
        )?;
        combat_tables.validate_equipment_skill_damage_targets(|id| {
            skills.labels().iter().any(|skill| skill.id.get() == id)
        })?;
        let skill_timing =
            raw("skilldelaylist.lua").and_then(|source| SkillTimingCatalog::read(&source, &skills));
        let monsters_path = raw_dir.join("monsters.json");
        let mut monsters = match std::fs::symlink_metadata(&monsters_path) {
            Ok(_) => crate::monster::presets(&read(&monsters_path)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.to_string()),
        };
        let monster_dir = raw_dir.join("monster");
        let mut monster_snapshots = BTreeMap::new();
        if std::fs::symlink_metadata(&monster_dir).is_ok_and(|m| m.file_type().is_dir()) {
            // Include other committed snapshots as searchable local identities.
            // Read only bounded canonical numeric filenames in this directory.
            let mut paths = BTreeSet::new();
            for entry in std::fs::read_dir(&monster_dir)
                .map_err(|e| e.to_string())?
                .take(1025)
            {
                let entry = entry.map_err(|e| e.to_string())?;
                if paths.len() >= 1024 {
                    return Err("monster snapshot directory exceeds bounds".into());
                }
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let Ok(id) = stem.parse::<std::num::NonZeroU32>() else {
                    continue;
                };
                if id.to_string() == stem {
                    paths.insert(id);
                }
            }
            for id in paths {
                let path = monster_dir.join(format!("{id}.json"));
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if !meta.file_type().is_file() || meta.len() > 1024 * 1024 {
                    monster_snapshots.insert(id.get(), Err("invalid monster snapshot file".into()));
                    continue;
                }
                let value: serde_json::Value = match read(&path)
                    .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|e| e.to_string()))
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
        }
        // Navigation names identify candidates; they provide NO combat stats.
        // The actual snapshot must be parsed locally or fetched explicitly.
        if let Ok(source) = read(&raw_dir.join("navi_mob_tw.lub")) {
            if let Ok(text) = std::str::from_utf8(&source) {
                if let Ok(rows) = crate::monster::navigation_presets(text) {
                    let mut seen = monsters.iter().map(|m| m.id).collect::<BTreeSet<_>>();
                    for mut m in rows {
                        if seen.insert(m.id) {
                            m.source_index = monsters.len();
                            monsters.push(m);
                        }
                    }
                }
            }
        }
        let monster_navigation = raw("navi_map_tw.lub").and_then(|maps| {
            raw("navi_mob_tw.lub")
                .and_then(|mobs| super::monster_navigation::Navigation::read(&maps, &mobs))
        });
        let trees = SkillTreeCatalog::read(&json("skill_tree_profile.json")?, &skill_csv)?;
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
        let mut skill_allocations = BTreeMap::new();
        for id in trees.job_ids() {
            let allocation = match trees.for_job(id, &skills) {
                Ok(tree) => {
                    let result = trees.allocation_from_view(&tree, &skills);
                    if let Err(error) = &result {
                        if tree.gaps.is_empty() && id != 0 {
                            gaps.push(Gap {
                                domain: "skill_allocation".into(),
                                reason: error.clone(),
                                state: GapState::Invalid,
                                ids: vec![id.to_string()],
                            });
                        }
                    }
                    gaps.extend(tree.gaps);
                    result
                }
                Err(error) => {
                    gaps.push(Gap {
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
        Ok(Self {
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
            legacy_attachments,
            combat_tables,
            skill_timing,
            monsters,
            monster_navigation,
            monster_snapshots,
            trees,
            skill_descriptions,
            skill_allocations,
            gaps,
            item_codes: codes,
            enchant_occurrences: tables,
        })
    }
}
