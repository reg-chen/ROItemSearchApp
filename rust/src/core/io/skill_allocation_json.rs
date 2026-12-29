//! Standalone skill allocation wire format. No build, equipment or external
//! observations are included. The current occupation graph validates levels.
use crate::skill_allocation::{
    LearnedSkill, SkillAllocationReport, SkillAllocationTree, SkillAllocationViolation,
};
use serde::{Deserialize, Serialize};

const SCHEMA: &str = "ROItemSearchApp.SkillAllocation";
const VERSION: u32 = 1;
pub const MAX_BYTES: usize = 64 * 1024;
const MAX_SKILLS: usize = 512;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillAllocationFile {
    schema: String,
    version: u32,
    job_id: u32,
    pub skills: Vec<LearnedSkill>,
}

impl SkillAllocationFile {
    pub fn new(job_id: u32, skills: Vec<LearnedSkill>) -> Self {
        Self {
            schema: SCHEMA.into(),
            version: VERSION,
            job_id,
            skills,
        }
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES {
            return Err("skill allocation file exceeds size limit".into());
        }
        serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
            .map_err(|e| e.to_string())
    }

    pub fn inspect(&self, tree: &SkillAllocationTree) -> Result<SkillAllocationReport, String> {
        if self.schema != SCHEMA || self.version != VERSION {
            return Err("unsupported skill allocation schema or version".into());
        }
        if self.job_id != tree.job_id() {
            return Err("skill allocation occupation does not match current occupation".into());
        }
        if self.skills.len() > MAX_SKILLS {
            return Err("too many learned skill entries".into());
        }
        Ok(tree.inspect(&self.skills))
    }

    /// Planning allows overspent points and incomplete prerequisites, but
    /// does not authorize unknown, repeated, or above-maximum skill IDs.
    pub fn can_apply(report: &SkillAllocationReport) -> bool {
        report.violations.iter().all(|v| {
            matches!(
                v,
                SkillAllocationViolation::Prerequisite { .. }
                    | SkillAllocationViolation::PointsExceeded { .. }
                    | SkillAllocationViolation::RegionLocked { .. }
            )
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec_pretty(self).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_allocation::SkillAllocationNode;

    #[test]
    fn independent_file_preserves_invalid_planning_points_and_prerequisites() {
        let tree = SkillAllocationTree::new(
            42,
            vec![1],
            vec![
                SkillAllocationNode {
                    id: 1,
                    region: 0,
                    maximum: 3,
                    quest: false,
                    requires: vec![],
                },
                SkillAllocationNode {
                    id: 2,
                    region: 0,
                    maximum: 3,
                    quest: false,
                    requires: vec![(1, 1)],
                },
            ],
        )
        .unwrap();
        let levels = vec![LearnedSkill { id: 2, level: 2 }];
        let file = SkillAllocationFile::new(42, levels.clone());
        let bytes = file.encode().unwrap();
        let parsed = SkillAllocationFile::decode(&bytes).unwrap();
        assert_eq!(parsed.skills, levels);
        let report = parsed.inspect(&tree).unwrap();
        assert!(report
            .violations
            .iter()
            .any(|v| matches!(v, SkillAllocationViolation::Prerequisite { .. })));
        assert!(report
            .violations
            .iter()
            .any(|v| matches!(v, SkillAllocationViolation::PointsExceeded { .. })));
        assert!(SkillAllocationFile::can_apply(&report));
        assert!(SkillAllocationFile::new(43, levels).inspect(&tree).is_err());
        let unknown = SkillAllocationFile::new(42, vec![LearnedSkill { id: 3, level: 1 }]);
        assert!(!SkillAllocationFile::can_apply(
            &unknown.inspect(&tree).unwrap()
        ));
        assert!(SkillAllocationFile::decode(
            br#"{"schema":"ROItemSearchApp.SkillAllocation","version":1,"job_id":42,"skills":[],"equipment":[]}"#
        )
        .is_err());
    }
}
