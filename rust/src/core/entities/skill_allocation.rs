//! Point allocation for a resolved occupation tree. The source adapter is
//! responsible for resolving official IDs and grouping the occupation pages;
//! no localized names, equipment grants or damage-selector levels enter here.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillAllocationNode {
    pub id: u32,
    pub region: usize,
    pub maximum: u16,
    pub quest: bool,
    pub requires: Vec<(u32, u16)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedSkill {
    pub id: u32,
    pub level: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillAllocationViolation {
    UnknownSkill {
        id: u32,
    },
    DuplicateSkill {
        id: u32,
    },
    AboveMaximum {
        id: u32,
        level: u16,
        maximum: u16,
    },
    Prerequisite {
        id: u32,
        required: u32,
        level: u16,
        actual: u16,
    },
    PointsExceeded {
        region: usize,
        used: u32,
        maximum: u32,
    },
    RegionLocked {
        region: usize,
        previous: usize,
        missing: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SkillPoints {
    pub maximum: u32,
    /// Charge to this occupation's point budget, including earlier skills.
    /// Only the final budget may retain excess unfunded demand.
    pub used: u32,
    /// Raw cost of skills belonging to this occupation's page.
    pub skill_cost: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkillAllocationReport {
    pub points: Vec<SkillPoints>,
    pub violations: Vec<SkillAllocationViolation>,
}

impl SkillAllocationReport {
    pub fn is_valid(&self) -> bool {
        self.violations.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillEditStatus {
    Applied,
    QuestSkill,
    RegionLocked { region: usize },
    PointsExceeded { region: usize },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SkillEditResult {
    pub levels: Vec<LearnedSkill>,
    pub status: SkillEditStatus,
    pub report: SkillAllocationReport,
}

/// Immutable, reusable graph for one occupation. The grouping and the point
/// ceilings follow the frozen desktop tree (full job ceilings, not the combat
/// JobLv control). Later occupation points can fund earlier skills, never
/// the reverse. A quest/soul skill never consumes allocation points.
#[derive(Debug)]
pub struct SkillAllocationTree {
    job_id: u32,
    ceilings: Vec<u32>,
    nodes: BTreeMap<u32, SkillAllocationNode>,
    // Source-proven non-point skills absent from editable regions.
    unallocated: BTreeMap<u32, u16>,
}

impl SkillAllocationTree {
    pub fn new(
        job_id: u32,
        ceilings: Vec<u32>,
        nodes: Vec<SkillAllocationNode>,
    ) -> Result<Self, String> {
        if ceilings.is_empty() || nodes.is_empty() {
            return Err(format!("job {job_id}: missing skill allocation source"));
        }
        let mut map = BTreeMap::new();
        for node in nodes {
            if node.id == 0 || node.maximum == 0 || node.region >= ceilings.len() {
                return Err(format!("job {job_id}: invalid skill node {}", node.id));
            }
            if map.insert(node.id, node).is_some() {
                return Err(format!("job {job_id}: duplicate skill ID"));
            }
        }
        for node in map.values() {
            for &(id, level) in &node.requires {
                let parent = map.get(&id).ok_or_else(|| {
                    format!("job {job_id}: skill {} missing prerequisite {id}", node.id)
                })?;
                if level == 0 || level > parent.maximum || parent.region > node.region {
                    return Err(format!(
                        "job {job_id}: skill {} invalid prerequisite {id}",
                        node.id
                    ));
                }
            }
        }
        fn visit(
            id: u32,
            nodes: &BTreeMap<u32, SkillAllocationNode>,
            active: &mut BTreeSet<u32>,
            done: &mut BTreeSet<u32>,
        ) -> Result<(), String> {
            if done.contains(&id) {
                return Ok(());
            }
            if !active.insert(id) {
                return Err(format!("skill prerequisite cycle at {id}"));
            }
            for &(parent, _) in &nodes[&id].requires {
                visit(parent, nodes, active, done)?;
            }
            active.remove(&id);
            done.insert(id);
            Ok(())
        }
        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        for &id in map.keys() {
            visit(id, &map, &mut active, &mut done)?;
        }
        Ok(Self {
            job_id,
            ceilings,
            nodes: map,
            unallocated: BTreeMap::new(),
        })
    }

    /// Register source-proven skills inherited from a hidden prior occupation.
    /// They are preserved in learned context, not counted in current point
    /// regions, and cannot be edited through this occupation's tree.
    pub fn with_inherited(self, skills: Vec<(u32, u16)>) -> Result<Self, String> {
        self.with_non_point_skills(skills)
    }

    /// Source-proven separately acquired skills (for example NPC training).
    /// This registers allowable input, not a grant to every character.
    pub fn with_independent(self, skills: Vec<(u32, u16)>) -> Result<Self, String> {
        self.with_non_point_skills(skills)
    }

    fn with_non_point_skills(mut self, skills: Vec<(u32, u16)>) -> Result<Self, String> {
        for (id, maximum) in skills {
            if id == 0
                || maximum == 0
                || self.nodes.contains_key(&id)
                || self.unallocated.insert(id, maximum).is_some()
            {
                return Err(format!("job {}: invalid non-point skill {id}", self.job_id));
            }
        }
        Ok(self)
    }

    pub fn job_id(&self) -> u32 {
        self.job_id
    }

    pub fn node(&self, id: u32) -> Option<&SkillAllocationNode> {
        self.nodes.get(&id)
    }

    /// Membership includes source-proven non-point skills, but never equipment
    /// grants. Use this to distinguish historical availability observations
    /// from actual allocated occupation skills.
    pub fn contains_skill(&self, id: u32) -> bool {
        self.nodes.contains_key(&id) || self.unallocated.contains_key(&id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &SkillAllocationNode> {
        self.nodes.values()
    }

    /// Preserve all diagnostics. In particular a missing prerequisite is
    /// not a reason to silently clamp or omit the imported learned skill.
    pub fn inspect(&self, levels: &[LearnedSkill]) -> SkillAllocationReport {
        let mut violations = Vec::new();
        let mut learned = BTreeMap::new();
        let mut points: Vec<_> = self
            .ceilings
            .iter()
            .map(|&maximum| SkillPoints {
                maximum,
                used: 0,
                skill_cost: 0,
            })
            .collect();
        for &LearnedSkill { id, level } in levels {
            if learned.contains_key(&id) {
                violations.push(SkillAllocationViolation::DuplicateSkill { id });
                continue;
            }
            learned.insert(id, level);
            let Some(node) = self.node(id) else {
                match self.unallocated.get(&id) {
                    Some(&maximum) if level > maximum => {
                        violations.push(SkillAllocationViolation::AboveMaximum {
                            id,
                            level,
                            maximum,
                        });
                    }
                    Some(_) => {}
                    None => violations.push(SkillAllocationViolation::UnknownSkill { id }),
                }
                continue;
            };
            if level > node.maximum {
                violations.push(SkillAllocationViolation::AboveMaximum {
                    id,
                    level,
                    maximum: node.maximum,
                });
            }
            if !node.quest {
                points[node.region].skill_cost += u32::from(level);
            }
        }
        let mut active_regions = BTreeSet::new();
        for (&id, &level) in &learned {
            let Some(node) = self.node(id) else { continue };
            if level == 0 {
                continue;
            }
            if !node.quest {
                active_regions.insert(node.region);
            }
            for &(required, level) in &node.requires {
                let actual = *learned.get(&required).unwrap_or(&0);
                if actual < level {
                    violations.push(SkillAllocationViolation::Prerequisite {
                        id,
                        required,
                        level,
                        actual,
                    });
                }
            }
        }
        // Fund the oldest costs first. A surplus demand can move to the
        // next occupation's budget, but an unused earlier budget never moves
        // forward. This greedy allocation is exact because every later
        // budget may pay every earlier cost. Preserve the last unpaid demand
        // so overflow remains an explicit validation error.
        let last = points.len() - 1;
        let mut carry = 0;
        for (region, point) in points.iter_mut().enumerate() {
            let demand = point.skill_cost + carry;
            if region == last {
                point.used = demand;
            } else {
                point.used = demand.min(point.maximum);
                carry = demand - point.used;
            }
        }
        for (region, point) in points.iter().enumerate() {
            if point.used > point.maximum {
                violations.push(SkillAllocationViolation::PointsExceeded {
                    region,
                    used: point.used,
                    maximum: point.maximum,
                });
            }
        }
        for region in active_regions {
            for (previous, point) in points.iter().enumerate().take(region) {
                if point.used < point.maximum {
                    violations.push(SkillAllocationViolation::RegionLocked {
                        region,
                        previous,
                        missing: point.maximum - point.used,
                    });
                }
            }
        }
        SkillAllocationReport { points, violations }
    }

    /// The calculation boundary consumes only positive learned levels, in the
    /// supplied order. The caller cannot promote equipment grants to learned.
    pub fn validate<'a>(
        &'a self,
        levels: &'a [LearnedSkill],
    ) -> Result<ValidatedSkills<'a>, SkillAllocationReport> {
        let report = self.inspect(levels);
        if report.is_valid() {
            Ok(ValidatedSkills { tree: self, levels })
        } else {
            Err(report)
        }
    }

    fn prerequisites(&self, id: u32) -> Vec<(u32, u16)> {
        fn collect(
            tree: &SkillAllocationTree,
            id: u32,
            seen: &mut BTreeSet<u32>,
            needs: &mut Vec<(u32, u16)>,
        ) {
            if !seen.insert(id) {
                return;
            }
            for &(parent, level) in &tree.nodes[&id].requires {
                if let Some(row) = needs.iter_mut().find(|row| row.0 == parent) {
                    row.1 = row.1.max(level);
                } else {
                    needs.push((parent, level));
                }
                collect(tree, parent, seen, needs);
            }
        }
        let mut needs = Vec::new();
        collect(self, id, &mut BTreeSet::new(), &mut needs);
        needs
    }

    /// The desktop operation: fill prerequisite levels up to the earliest
    /// unlocked region, retain those when the target is locked, and remove
    /// invalid dependent skills on reduction. Budget overflow is rejected
    /// transactionally instead of retaining an over-limit candidate.
    ///
    /// Edits never silently discard unknown/duplicate/out-of-range entries.
    /// A prior-region reduction can leave unrelated later skills present, as
    /// in the desktop; the resulting report explicitly marks the locked region.
    pub fn edit(
        &self,
        levels: &[LearnedSkill],
        id: u32,
        desired: u16,
    ) -> Result<SkillEditResult, SkillAllocationViolation> {
        self.edit_with_policy(levels, id, desired, false)
    }

    /// Planning only: allow incomplete region funding and point overflow,
    /// report both explicitly, and keep strict calculation validation intact.
    pub fn edit_draft(
        &self,
        levels: &[LearnedSkill],
        id: u32,
        desired: u16,
    ) -> Result<SkillEditResult, SkillAllocationViolation> {
        self.edit_with_policy(levels, id, desired, true)
    }

    fn edit_with_policy(
        &self,
        levels: &[LearnedSkill],
        id: u32,
        desired: u16,
        planning: bool,
    ) -> Result<SkillEditResult, SkillAllocationViolation> {
        let node = self
            .node(id)
            .ok_or(SkillAllocationViolation::UnknownSkill { id })?;
        if desired > node.maximum {
            return Err(SkillAllocationViolation::AboveMaximum {
                id,
                level: desired,
                maximum: node.maximum,
            });
        }
        let initial = self.inspect(levels);
        if let Some(error) = initial.violations.iter().find(|e| {
            matches!(
                e,
                SkillAllocationViolation::UnknownSkill { .. }
                    | SkillAllocationViolation::DuplicateSkill { .. }
                    | SkillAllocationViolation::AboveMaximum { .. }
            )
        }) {
            return Err(error.clone());
        }
        let mut levels = levels.to_vec();
        let mut status = SkillEditStatus::Applied;
        if node.quest {
            status = SkillEditStatus::QuestSkill;
        } else if desired < get(&levels, id) {
            set(&mut levels, id, desired);
            // Clear only actual dependents of the changed skill, recursively;
            // unrelated imported invalid entries remain inspectable.
            let mut changed = vec![id];
            while let Some(parent) = changed.pop() {
                for child in self.nodes.values() {
                    if get(&levels, child.id) > 0
                        && child
                            .requires
                            .iter()
                            .any(|(required, _)| *required == parent)
                        && child
                            .requires
                            .iter()
                            .any(|&(required, level)| get(&levels, required) < level)
                    {
                        set(&mut levels, child.id, 0);
                        changed.push(child.id);
                    }
                }
            }
        } else {
            let required = self.prerequisites(id);
            while get(&levels, id) < desired {
                let report = self.inspect(&levels);
                let active = report
                    .points
                    .iter()
                    .position(|p| p.used < p.maximum)
                    .unwrap_or(self.ceilings.len() - 1);
                let mut candidate = levels.clone();
                for &(parent, level) in &required {
                    if (planning || self.nodes[&parent].region <= node.region.min(active))
                        && get(&candidate, parent) < level
                    {
                        set(&mut candidate, parent, level);
                    }
                }
                let report = self.inspect(&candidate);
                if let Some(region) = exceeded(&report).filter(|_| !planning) {
                    status = SkillEditStatus::PointsExceeded { region };
                    break;
                }
                if let Some(region) = report
                    .points
                    .iter()
                    .take(node.region)
                    .position(|p| p.used < p.maximum)
                    .filter(|_| !planning)
                {
                    levels = candidate;
                    status = SkillEditStatus::RegionLocked { region };
                    break;
                }
                // If the edit itself filled the last previous region, complete
                // the transitive same-region chain before the requested point.
                for &(parent, level) in &required {
                    if get(&candidate, parent) < level {
                        set(&mut candidate, parent, level);
                    }
                }
                let next = get(&candidate, id) + 1;
                set(&mut candidate, id, next);
                if let Some(region) = exceeded(&self.inspect(&candidate)).filter(|_| !planning) {
                    status = SkillEditStatus::PointsExceeded { region };
                    break;
                }
                levels = candidate;
            }
        }
        let report = self.inspect(&levels);
        Ok(SkillEditResult {
            levels,
            status,
            report,
        })
    }
}

fn get(levels: &[LearnedSkill], id: u32) -> u16 {
    levels
        .iter()
        .find(|row| row.id == id)
        .map_or(0, |row| row.level)
}

fn set(levels: &mut Vec<LearnedSkill>, id: u32, level: u16) {
    if let Some(row) = levels.iter_mut().find(|row| row.id == id) {
        row.level = level;
    } else {
        levels.push(LearnedSkill { id, level });
    }
}

fn exceeded(report: &SkillAllocationReport) -> Option<usize> {
    report.points.iter().position(|p| p.used > p.maximum)
}

pub struct ValidatedSkills<'a> {
    tree: &'a SkillAllocationTree,
    levels: &'a [LearnedSkill],
}

impl ValidatedSkills<'_> {
    pub fn job_id(&self) -> u32 {
        self.tree.job_id
    }

    /// Positive IDs only, preserving the original request order for passive
    /// skill execution. Zero levels are editor state, never skill grants.
    pub fn context_levels(&self) -> (HashMap<u32, i128>, Vec<u32>) {
        let mut levels = HashMap::new();
        let mut order = Vec::new();
        for row in self.levels.iter().filter(|row| row.level > 0) {
            levels.insert(row.id, i128::from(row.level));
            order.push(row.id);
        }
        (levels, order)
    }
}
