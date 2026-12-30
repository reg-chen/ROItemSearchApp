//! Known incompatible legacy projectile presets must remain inactive after enabling
//! legitimate cannonball placement for occupations with cannon skills.
use ro_core::core::io::{
    adapters::project_calculation::ProjectDiagnostic, runtime_catalog::RuntimeCatalog,
};
use ro_host_core::persistence::{Persistence, PersistenceCatalogs};
use std::{path::Path, sync::Arc};

#[test]
fn legacy_case_018_cannonball_stays_dormant() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime.clone()));
    let path = root.join("rust/fixtures/real_builds/case-018.json");
    let session = host.open_project(&path, None).unwrap();
    let project = host.calculation_snapshot(&session.id).unwrap();
    assert_eq!(project.job_id, 4260);
    assert!(!project.equipment.iter().any(|e| e.slot == 110));
    let calc = |p| {
        runtime
            .calculate_project(p, None, &runtime.skill_rules, true)
            .unwrap()
    };
    let with = calc(project);
    assert!(with.diagnostics.iter().any(|d| matches!(
        d,
        ProjectDiagnostic::InactiveLegacyProjectile {
            slot: 110,
            item: 18000,
            right_weapon: 510139
        }
    )));
    assert!(!with.effective_equipment.iter().any(|e| e.slot == 110));
    let mut removed = project.clone();
    removed
        .details
        .unverified_equipment
        .retain(|e| e.slot != 110);
    let without = calc(&removed);
    assert_eq!(
        serde_json::to_value(&with.calculation.skills[0].damage.raw_segments).unwrap(),
        serde_json::to_value(&without.calculation.skills[0].damage.raw_segments).unwrap()
    );
    assert_eq!(
        with.calculation.skills[0].damage.total_damage,
        without.calculation.skills[0].damage.total_damage
    );
    // A different positively identified cannonball must use the same general
    // profession rule without adding a new legacy tuple.
    let mut other = project.clone();
    let entry = other
        .details
        .unverified_equipment
        .iter_mut()
        .find(|e| e.slot == 110)
        .unwrap();
    let id = ro_core::io::project_json::StoredId::Official(18001);
    entry.item = Some(id.clone());
    entry.candidates = vec![id];
    let other = calc(&other);
    assert!(other.diagnostics.iter().any(|d| matches!(
        d,
        ProjectDiagnostic::InactiveLegacyProjectile {
            slot: 110,
            item: 18001,
            right_weapon: 510139
        }
    )));
    assert_eq!(
        other.calculation.skills[0].damage.total_damage,
        without.calculation.skills[0].damage.total_damage
    );
}
