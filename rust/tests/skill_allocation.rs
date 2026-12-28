use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_core::skill_allocation::{
    LearnedSkill, SkillAllocationNode, SkillAllocationTree, SkillAllocationViolation,
    SkillEditStatus,
};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

fn node(
    id: u32,
    region: usize,
    maximum: u16,
    quest: bool,
    requires: &[(u32, u16)],
) -> SkillAllocationNode {
    SkillAllocationNode {
        id,
        region,
        maximum,
        quest,
        requires: requires.to_vec(),
    }
}
fn level(id: u32, level: u16) -> LearnedSkill {
    LearnedSkill { id, level }
}
fn positive(rows: &[LearnedSkill]) -> Vec<(u32, u16)> {
    let mut rows: Vec<_> = rows
        .iter()
        .filter(|s| s.level > 0)
        .map(|s| (s.id, s.level))
        .collect();
    rows.sort_unstable();
    rows
}
fn tree() -> SkillAllocationTree {
    SkillAllocationTree::new(
        1,
        vec![4, 3, 2],
        vec![
            node(1, 0, 4, false, &[]),
            node(2, 0, 1, false, &[]),
            node(3, 1, 2, false, &[(1, 2)]),
            node(4, 1, 1, false, &[(3, 2), (6, 1)]),
            node(5, 2, 2, false, &[(4, 1)]),
            node(6, 1, 1, true, &[]),
            node(7, 1, 1, false, &[]),
        ],
    )
    .unwrap()
}
#[test]
fn unlock_fill_quest_and_cascade() {
    let tree = tree();
    let locked = tree.edit(&[], 5, 1).unwrap();
    assert_eq!(positive(&locked.levels), vec![(1, 2)]);
    assert_eq!(locked.status, SkillEditStatus::RegionLocked { region: 0 });
    assert!(locked.report.is_valid());
    let first = tree.edit(&locked.levels, 1, 4).unwrap();
    let second = tree.edit(&first.levels, 5, 1).unwrap();
    assert_eq!(
        positive(&second.levels),
        vec![(1, 4), (3, 2), (4, 1), (5, 1), (6, 1)]
    );
    assert_eq!(second.status, SkillEditStatus::Applied);
    assert_eq!(
        second
            .report
            .points
            .iter()
            .map(|p| p.used)
            .collect::<Vec<_>>(),
        vec![4, 3, 1]
    );
    let direct = tree.edit(&second.levels, 6, 0).unwrap();
    assert_eq!(direct.status, SkillEditStatus::QuestSkill);
    assert_eq!(direct.levels, second.levels);
    let third = tree.edit(&second.levels, 3, 1).unwrap();
    assert_eq!(positive(&third.levels), vec![(1, 4), (3, 1), (6, 1)]);
    assert!(third.report.is_valid());
}

#[test]
fn overflow_and_wrong_job_do_not_silently_change_input() {
    let tree = tree();
    let input = vec![level(1, 3), level(2, 1)];
    let blocked = tree.edit(&input, 1, 4).unwrap();
    assert_eq!(
        blocked.status,
        SkillEditStatus::PointsExceeded { region: 0 }
    );
    assert_eq!(blocked.levels, input);
    assert!(blocked.report.is_valid());
    let invalid = vec![level(3, 2), level(3, 1), level(999, 1), level(1, 5)];
    let report = tree.inspect(&invalid);
    assert!(report
        .violations
        .contains(&SkillAllocationViolation::DuplicateSkill { id: 3 }));
    assert!(report
        .violations
        .contains(&SkillAllocationViolation::UnknownSkill { id: 999 }));
    assert!(report
        .violations
        .contains(&SkillAllocationViolation::AboveMaximum {
            id: 1,
            level: 5,
            maximum: 4
        }));
    assert!(tree.validate(&invalid).is_err());
    assert!(tree.edit(&invalid, 1, 0).is_err());
    let earlier_unfilled = vec![level(3, 1), level(1, 2)];
    assert!(tree.inspect(&earlier_unfilled).violations.contains(
        &SkillAllocationViolation::RegionLocked {
            region: 1,
            previous: 0,
            missing: 2,
        }
    ));
    let valid = vec![level(6, 0), level(1, 4), level(3, 2), level(6, 1)];
    assert!(tree.validate(&valid).is_err());
    let valid = [level(6, 1), level(1, 4), level(3, 2), level(7, 0)];
    let verified = tree.validate(&valid).unwrap();
    assert_eq!(verified.job_id(), 1);
    let (map, order) = verified.context_levels();
    assert_eq!(order, vec![6, 1, 3]);
    assert_eq!(map.len(), 3);
    assert!(!map.contains_key(&7));
    // Region completeness is not inferred from the attack selector or grants.
    let other_job =
        SkillAllocationTree::new(2, vec![10], vec![node(99, 0, 10, false, &[])]).unwrap();
    assert!(other_job.validate(&valid).is_err());
}

#[test]
fn malformed_graph_is_not_a_permissive_tree() {
    assert!(SkillAllocationTree::new(1, vec![2], vec![node(1, 0, 1, false, &[(2, 1)])]).is_err());
    assert!(SkillAllocationTree::new(
        1,
        vec![3],
        vec![
            node(1, 0, 1, false, &[(2, 1)]),
            node(2, 0, 1, false, &[(1, 1)])
        ]
    )
    .is_err());
    assert!(SkillAllocationTree::new(
        1,
        vec![1],
        vec![node(1, 0, 1, false, &[]), node(1, 0, 1, false, &[])]
    )
    .is_err());
}

#[derive(Deserialize)]
struct Fixture {
    schema_version: u32,
    frozen_sha: String,
    jobs: BTreeMap<u32, Job>,
}
#[derive(Deserialize)]
struct Job {
    ceilings: Vec<u32>,
    regions: Vec<(u32, usize)>,
    edits: Vec<Edit>,
}
#[derive(Deserialize)]
struct Edit {
    id: u32,
    increase: Vec<(u32, u16)>,
    decrease: Vec<(u32, u16)>,
}
static RUNTIME: LazyLock<RuntimeCatalog> = LazyLock::new(|| {
    RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap()
});

#[test]
fn frozen_desktop_allocation() {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../fixtures/skill_allocation.json")).unwrap();
    assert_eq!(fixture.schema_version, 1);
    assert_eq!(
        fixture.frozen_sha,
        "699d06cb35eac5f1b1651f56493b8877d01a3273"
    );
    assert_eq!(fixture.jobs.len(), 20);
    assert!(
        RUNTIME.skill_allocation(4355).is_err(),
        "missing occupation source"
    );
    assert!(RUNTIME.skill_allocation(0).is_err(), "blank occupation");
    let mut count = 0;
    let mut mismatches = Vec::new();
    for (job_id, expected) in fixture.jobs {
        let tree = RUNTIME
            .skill_allocation(job_id)
            .unwrap_or_else(|e| panic!("{job_id}: {e}"));
        assert_eq!(tree.job_id(), job_id);
        let actual = tree.inspect(&[]);
        assert_eq!(
            actual.points.iter().map(|p| p.maximum).collect::<Vec<_>>(),
            expected.ceilings,
            "{job_id}"
        );
        assert_eq!(
            tree.nodes().map(|n| (n.id, n.region)).collect::<Vec<_>>(),
            expected.regions,
            "{job_id}"
        );
        for edit in expected.edits {
            let inc = tree.edit(&[], edit.id, 1).unwrap();
            if positive(&inc.levels) != edit.increase {
                mismatches.push((
                    job_id,
                    edit.id,
                    "increase",
                    positive(&inc.levels),
                    edit.increase.clone(),
                ));
            }
            let old = inc
                .levels
                .iter()
                .find(|s| s.id == edit.id)
                .map_or(0, |s| s.level);
            let dec = tree
                .edit(&inc.levels, edit.id, old.saturating_sub(1))
                .unwrap();
            if positive(&dec.levels) != edit.decrease {
                mismatches.push((
                    job_id,
                    edit.id,
                    "decrease",
                    positive(&dec.levels),
                    edit.decrease.clone(),
                ));
            }
            count += 1;
        }
    }
    assert_eq!(count, 1471);
    assert!(
        mismatches.is_empty(),
        "{} mismatches, first: {:?}",
        mismatches.len(),
        mismatches.first()
    );
}

#[test]
fn allocation_loader_rejects_duplicate_or_missing_occupation_group() {
    use ro_core::{core::io::runtime_catalog::SkillTreeCatalog, skills::SkillIndex};
    let csv = b"ID,Code\n1,A\n2,B\n";
    let index = SkillIndex::read(csv).unwrap();
    let profile = serde_json::json!({
        "schema_version": 1, "source_sha256": {"test": "fixture"},
        "sources": {"positions": {"First": ["A"], "Second": ["B"]}, "extras": {},
            "definitions": {
                "A": {"maximum": 3, "quest": false, "defaults": [], "overrides": {}},
                "B": {"maximum": 3, "quest": false, "defaults": [], "overrides": {}}
            }},
        "jobs": {
            "1": {"chain": ["First","Second"], "points": [3,3], "groups": [["First"],["First","Second"]]},
            "2": {"chain": ["First","Second"], "points": [3,3], "groups": [["Second"]]},
            "3": {"chain": ["First","Second"], "points": [3,3], "groups": [["First"],["Second"]]}
        }
    });
    let catalog = SkillTreeCatalog::read(&serde_json::to_vec(&profile).unwrap(), csv).unwrap();
    assert!(catalog.allocation(1, &index).is_err());
    assert!(catalog.allocation(2, &index).is_err());
    assert!(catalog.allocation(3, &index).is_ok());
}

#[test]
fn hidden_inherited_novice_skills_preserve_context_without_spending_current_points() {
    // Frozen skill_tree.yml expressly hides the Novice page. Dragon Knight
    // inherits that page; Spirit Handler has no such inheritance.
    let tree = RUNTIME.skill_allocation(4252).unwrap();
    let learned = [level(1, 9), level(142, 1)];
    assert_eq!(tree.inspect(&learned).points, tree.inspect(&[]).points);
    let (context, order) = tree.validate(&learned).unwrap().context_levels();
    assert_eq!(order, vec![1, 142]);
    assert_eq!(context[&1], 9);
    assert_eq!(context[&142], 1);
    assert!(tree.node(1).is_none());
    assert!(tree.edit(&learned, 1, 8).is_err());
    assert!(tree.validate(&[level(1, 10)]).is_err());
    assert!(tree.validate(&[level(142, 2)]).is_err());
    assert!(tree.validate(&[level(1, 9), level(1, 9)]).is_err());
    // Explicitly excluded skill, not inherited or granted by the adapter.
    assert!(tree.validate(&[level(143, 1)]).is_err());
    let other = RUNTIME.skill_allocation(4308).unwrap();
    assert!(other.validate(&learned).is_err());
}
