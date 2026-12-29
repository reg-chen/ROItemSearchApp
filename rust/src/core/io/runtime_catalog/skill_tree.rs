//! Read the source profile and resolve display and allocation graphs.
use super::{Gap, GapState};
use crate::{
    skill_allocation::{SkillAllocationNode, SkillAllocationTree},
    skill_tree::Sources,
    skills::SkillIndex,
    Id,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    /// Display-only common novice skills outside the actual allocation graph.
    pub common_nodes: Vec<SkillNode>,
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
        // Preserve the official occupation layout and allocation region budgets.
        // Common novice skills are displayed on the first page, even when the
        // selected advanced occupation cannot learn or allocate them.
        let common_nodes = if j.groups.is_empty() {
            Vec::new()
        } else {
            self.profile
                .sources
                .positions
                .get("Novice")
                .into_iter()
                .flatten()
                .filter(|code| matches!(code.as_str(), "NV_BASIC" | "NV_FIRSTAID" | "NV_TRICKDEAD"))
                .filter(|code| !known.contains(code.as_str()))
                .filter_map(|code| {
                    let source = self.profile.sources.definitions.get(code)?;
                    let mut ignored = Vec::new();
                    let id = self.resolve(code, index, &mut ignored)?;
                    let name = id
                        .parse::<u32>()
                        .ok()
                        .and_then(|id| index.name_by_id(id))
                        .map(str::to_owned);
                    Some(SkillNode {
                        code: code.clone(),
                        name,
                        id: Some(id),
                        maximum: source.maximum,
                        quest: source.quest,
                        requires: Vec::new(),
                    })
                })
                .collect()
        };
        let common_positions = common_nodes
            .iter()
            .map(|node| SkillPosition {
                code: node.code.clone(),
                group: 0,
                index: match node.code.as_str() {
                    "NV_BASIC" => 0,
                    "NV_FIRSTAID" => 7,
                    "NV_TRICKDEAD" => 14,
                    _ => unreachable!("common novice source filtered above"),
                },
            })
            .collect::<Vec<_>>();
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
            let mut used = if group == 0 {
                common_positions
                    .iter()
                    .map(|p| p.index)
                    .collect::<BTreeSet<_>>()
            } else {
                BTreeSet::new()
            };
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
        layout.extend(common_positions);
        Ok(JobTreeView {
            job_id,
            chain: j.chain.clone(),
            points: j.points.clone(),
            groups: j.groups.clone(),
            nodes,
            common_nodes,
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

    pub(super) fn allocation_from_view(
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
