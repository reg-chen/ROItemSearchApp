use ro_host_core::persistence::{
    Draft, Persistence, WorkspaceCover, WorkspaceDraft, WorkspaceRequest,
};
use std::path::Path;
#[test]
fn complete_workspace_roundtrip_keeps_tabs_history_and_protects_changed_source() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = std::env::temp_dir().join(format!("ro-workspace-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let session_file = dir.join("workspace-session.json");
    let project_file = dir.join("project.json");
    let loaded =
        ro_host_core::startup::LoadedData::load(&root.join("data"), dir.join("overlay.json"))
            .unwrap();
    let mut p = Persistence::new(loaded.persistence_catalogs);
    p.replace_runtime(Some(loaded.runtime.clone()));
    let original = std::fs::read(root.join("rust/fixtures/real_builds/case-001.json")).unwrap();
    std::fs::write(&project_file, &original).unwrap();
    let first = p.open_project(&project_file, None).unwrap();
    let second = p.new_project().unwrap();
    let duplicate = p.duplicate(&first.id).unwrap();
    assert_eq!(duplicate.file_name, None);
    let mut edited = first.draft.clone();
    edited.stats.insert("STR".into(), 23);
    let cover = WorkspaceCover::Image {
        mime: "image/gif".into(),
        base64: "R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7".into(),
    };
    let request = WorkspaceRequest {
        active: 1,
        projects: vec![
            WorkspaceDraft {
                native_id: Some(first.id.clone()),
                name: "first".into(),
                draft: edited.clone(),
                past: vec![first.draft.clone()],
                future: vec![edited.clone()],
                cover: Some(cover.clone()),
            },
            WorkspaceDraft {
                native_id: Some(second.id),
                name: "second".into(),
                draft: Draft::default(),
                past: vec![],
                future: vec![],
                cover: Some(WorkspaceCover::Removed),
            },
            WorkspaceDraft {
                native_id: Some(duplicate.id),
                name: "first (copy)".into(),
                draft: duplicate.draft,
                past: vec![],
                future: vec![],
                cover: None,
            },
        ],
    };
    p.save_workspace(&session_file, request.clone()).unwrap();
    assert_eq!(std::fs::read(&project_file).unwrap(), original);
    let saved = std::fs::read(&session_file).unwrap();
    let mut invalid_image = request.clone();
    invalid_image.projects[0].cover = Some(WorkspaceCover::Image {
        mime: "image/svg+xml".into(),
        base64: "PHN2Zy8+".into(),
    });
    assert!(p.save_workspace(&session_file, invalid_image).is_err());
    assert_eq!(std::fs::read(&session_file).unwrap(), saved);
    let mut invalid = request;
    invalid.active = 20;
    assert!(p.save_workspace(&session_file, invalid).is_err());
    assert_eq!(std::fs::read(&session_file).unwrap(), saved);
    let mut restored = Persistence::new(None);
    restored.replace_runtime(Some(loaded.runtime));
    let valid = restored.restore_workspace(&session_file).unwrap().unwrap();
    assert_eq!(valid.active, 1);
    assert_eq!(valid.projects.len(), 3);
    assert_eq!(
        valid.projects[0].session.file_name.as_deref(),
        Some("project.json")
    );
    assert_eq!(valid.projects[1].session.file_name, None);
    assert_eq!(valid.projects[2].session.file_name, None);
    assert_eq!(valid.projects[0].draft, edited);
    assert_eq!(valid.projects[0].cover, Some(cover.clone()));
    assert_eq!(valid.projects[1].cover, Some(WorkspaceCover::Removed));
    // Older version-1 recovery files did not have the optional image field.
    let mut old: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    for row in old["projects"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("cover");
        if let Some(source) = row.get_mut("source").and_then(|v| v.as_object_mut()) {
            source.remove("borrowed_for_copy");
        }
    }
    std::fs::write(&session_file, serde_json::to_vec(&old).unwrap()).unwrap();
    let old_session = restored.restore_workspace(&session_file).unwrap().unwrap();
    assert!(old_session.projects.iter().all(|p| p.cover.is_none()));
    assert_eq!(
        old_session.projects[0].session.file_name.as_deref(),
        Some("project.json")
    );
    assert_eq!(old_session.projects[2].session.file_name, None);
    std::fs::write(&session_file, &saved).unwrap();
    assert_eq!(valid.projects[0].past, vec![first.draft.clone()]);
    assert_eq!(valid.projects[0].future, vec![edited.clone()]);
    assert_eq!(valid.projects[0].session.draft, first.draft);
    assert!(valid.projects[0].session.can_save);
    assert_eq!(
        restored
            .calculation_snapshot(&valid.projects[0].session.id)
            .unwrap(),
        p.calculation_snapshot(&first.id).unwrap()
    );
    // An externally changed source must not be overwritten after recovery.
    std::fs::write(&project_file, b"changed elsewhere").unwrap();
    let stale = restored.restore_workspace(&session_file).unwrap().unwrap();
    let row = &stale.projects[0];
    assert!(!row.session.can_save);
    assert_eq!(row.session.file_name.as_deref(), Some("project.json"));
    assert!(row.session.save_block_reason.is_some());
    assert_eq!(row.draft, edited);
    assert_eq!(row.cover, Some(cover));
    assert!(restored
        .save_current(&row.session.id, &row.draft, None)
        .is_err());
    assert_eq!(std::fs::read(&project_file).unwrap(), b"changed elsewhere");
    std::fs::write(&session_file, b"corrupt").unwrap();
    assert!(restored.restore_workspace(&session_file).is_err());
    assert_eq!(std::fs::read(&session_file).unwrap(), b"corrupt");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn startup_benchmark_recovery_has_exact_damage() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let dir = std::env::temp_dir().join(format!("ro-startup-fixture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let loaded =
        ro_host_core::startup::LoadedData::load(&root.join("data"), dir.join("overlay.json"))
            .unwrap();
    let mut persistence = Persistence::new(loaded.persistence_catalogs);
    persistence.replace_runtime(Some(loaded.runtime));
    let workspace = persistence
        .restore_workspace(&root.join("rust/fixtures/startup_workspace.json"))
        .unwrap()
        .unwrap();
    let project = &workspace.projects[workspace.active];
    let view = ro_host_core::status_projection::project_live(
        &persistence,
        Some(&project.session.id),
        &project.draft,
        loaded.skills.rules(),
    )
    .unwrap();
    assert!(view.complete);
    let damage = view.calculation.damage.unwrap();
    assert_eq!(damage.skill_id, "14");
    assert_eq!(damage.total_min, "13165940");
    assert_eq!(damage.total_max, "13165940");
    std::fs::remove_dir_all(&dir).unwrap();
}
