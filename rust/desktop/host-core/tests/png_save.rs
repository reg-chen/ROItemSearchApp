use base64::{engine::general_purpose::STANDARD, Engine};
use ro_host_core::{persistence::Persistence, startup::LoadedData};
use std::{fs, path::Path};

// Independently encoded bounded 1320x220 RGB PNG; known valid raster.
// Browser harness separately verifies the actual canvas-rendered report.
const RASTER: &str = "iVBORw0KGgoAAAANSUhEUgAABSgAAADcCAIAAAD8yNh3AAAElklEQVR42u3XMQ0AAAzDsPIn3YKY9tkQ8iUFAAAA3kQCAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAGC8AQAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAYLwBAAAA4w0AAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAGC8AQAAAOMNAAAAxhsAAACMNwAAAGC8AQAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAAAA4w0AAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAAGC8AQAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAYLwBAACAmwH5bpuDHKiB5gAAAABJRU5ErkJggg==";

// The new wide report must survive Native validation and real save/reopen.
const WIDE_RASTER: &str = "iVBORw0KGgoAAAANSUhEUgAAB6gAAADcCAIAAABCoWi3AAAGUElEQVR42u3YMQ0AAAzDsALYubv8YY7HZMkIciazBQAAAACANyIBAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAACA8Q0AAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAABjfAAAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAxrcKAAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAAAAxjcAAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAIDxDQAAAACA8Q0AAAAAAMY3AAAAAAAY3wAAAAAAYHwDAAAAAGB8qwAAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAAGB8AwAAAABgfAMAAAAAgPENAAAAAADGNwAAAAAAGN8AAAAAALA9NvcHKS6dLBcAAAAASUVORK5CYII=";

#[test]
fn png_save_uses_exact_calculated_snapshot_and_source_guards() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let temp = std::env::temp_dir().join(format!("ro-png-test-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(temp.clone());
    let loaded = LoadedData::load(&root.join("data"), temp.join("skills.json")).unwrap();
    let rules = loaded.skills.rules();
    let mut p = Persistence::new(loaded.persistence_catalogs);
    p.replace_runtime(Some(loaded.runtime));
    use ro_host_core::persistence::project_save_path;
    let bare = temp.join("selected");
    let explicit = temp.join("selected.PNG");
    assert_eq!(
        project_save_path(&bare, "png").unwrap(),
        bare.with_extension("png")
    );
    assert_eq!(project_save_path(&explicit, "png").unwrap(), explicit);
    assert!(project_save_path(&bare.with_extension("json"), "png").is_err());
    fs::write(bare.with_extension("png"), b"existing").unwrap();
    assert!(project_save_path(&bare, "png").is_err());
    assert_eq!(fs::read(bare.with_extension("png")).unwrap(), b"existing");
    let source = temp.join("legacy.json");
    fs::copy(
        root.join("rust/fixtures/real_builds/case-001.json"),
        &source,
    )
    .unwrap();
    let old = fs::read(&source).unwrap();
    let session = p.open_project(&source, None).unwrap();
    let mut draft = session.draft.clone();
    draft.attack_level = Some(1);
    let expected = p
        .calculate_draft(Some(&session.id), &draft, None, rules, false)
        .unwrap();
    let path = temp.join("report.png");
    let runtime = p.runtime_snapshot().unwrap();
    let preview = p
        .stage_image_preview(Some(&session.id), &draft, "Read-only preview".into())
        .unwrap()
        .calculate(&runtime, rules)
        .unwrap();
    assert_eq!(preview.title, "Read-only preview");
    assert_eq!(
        preview.view.calculation.damage.unwrap().total_max,
        expected.calculation.skills[0]
            .damage
            .total_damage
            .to_string()
    );
    assert!(!path.exists());
    assert_eq!(fs::read(&source).unwrap(), old);
    let (prepared, report) = p
        .prepare_png_save(&path, Some(&session.id), &draft, false, rules)
        .unwrap();
    assert_eq!(
        report.view.calculation.damage.unwrap().total_max,
        expected.calculation.skills[0]
            .damage
            .total_damage
            .to_string()
    );
    let image = STANDARD.decode(WIDE_RASTER).unwrap();
    let saved = p.commit_png_save(prepared, &image).unwrap();
    assert!(saved.can_save);
    assert!(!saved.replaced_source);
    // Windows can return a canonical extended-length path even when the
    // temporary directory was supplied using an 8.3 short-name alias.
    assert_eq!(
        fs::canonicalize(p.current_png_path(&saved.id).unwrap().unwrap()).unwrap(),
        fs::canonicalize(&path).unwrap()
    );
    assert_eq!(fs::read(&source).unwrap(), old);
    let bytes = fs::read(&path).unwrap();
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 1960);
    let canonical = p.resolve_draft(Some(&session.id), &draft).unwrap();
    let embedded = ro_core::core::io::png::read_project_png(&bytes).unwrap();
    assert_eq!(
        embedded,
        serde_json::from_slice::<serde_json::Value>(&canonical.encode().unwrap()).unwrap()
    );
    let reopened = p.open_project(&path, None).unwrap();
    assert_eq!(reopened.draft, saved.draft);
    assert!(reopened.can_save);
    // Explicitly selecting the same PNG in the native Save As dialog must
    // behave as Save Current, including the external-change guard.
    let (prepared, _) = p
        .prepare_png_save(&path, Some(&reopened.id), &reopened.draft, false, rules)
        .unwrap();
    let overwritten = p.commit_png_save(prepared, &image).unwrap();
    assert!(overwritten.replaced_source);
    assert_eq!(overwritten.draft, reopened.draft);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let duplicate = p.duplicate(&overwritten.id).unwrap();
    assert!(p
        .stage_png_save(&path, Some(&duplicate.id), &duplicate.draft, false)
        .is_err());
    let (prepared, _) = p
        .prepare_png_save(&path, Some(&overwritten.id), &draft, false, rules)
        .unwrap();
    let mut changed = bytes.clone();
    changed.push(0);
    fs::write(&path, &changed).unwrap();
    assert!(p
        .commit_png_save(prepared, &image)
        .unwrap_err()
        .contains("changed outside"));
    assert_eq!(fs::read(&path).unwrap(), changed);
    fs::write(&path, &bytes).unwrap();
    p.release(&overwritten.id);
    p.release(&duplicate.id);
    // Reproduce a restored workspace whose previously saved PNG is missing.
    // Save As to that remembered path must create the file rather than fail.
    let missing_path = temp.join("missing.png");
    let (prepared, _) = p
        .prepare_png_save(&missing_path, Some(&reopened.id), &draft, false, rules)
        .unwrap();
    let missing = p.commit_png_save(prepared, &image).unwrap();
    let workspace_path = temp.join("workspace.json");
    use ro_host_core::persistence::{WorkspaceDraft, WorkspaceRequest};
    p.save_workspace(
        &workspace_path,
        WorkspaceRequest {
            active: 0,
            projects: vec![WorkspaceDraft {
                native_id: Some(missing.id.clone()),
                name: missing.name.clone(),
                draft: missing.draft.clone(),
                past: vec![],
                future: vec![],
                cover: None,
            }],
        },
    )
    .unwrap();
    fs::remove_file(&missing_path).unwrap();
    let restored = p.restore_workspace(&workspace_path).unwrap().unwrap();
    let restored = &restored.projects[0].session;
    assert!(!restored.can_save);
    let (prepared, _) = p
        .prepare_png_save(&missing_path, Some(&restored.id), &draft, false, rules)
        .unwrap();
    fs::write(&missing_path, b"external file").unwrap();
    assert!(p.commit_png_save(prepared, &image).is_err());
    assert_eq!(fs::read(&missing_path).unwrap(), b"external file");
    fs::remove_file(&missing_path).unwrap();
    let (prepared, _) = p
        .prepare_png_save(&missing_path, Some(&restored.id), &draft, false, rules)
        .unwrap();
    let recovered = p.commit_png_save(prepared, &image).unwrap();
    assert!(recovered.can_save);
    assert!(recovered.replaced_source);
    assert_eq!(recovered.draft, missing.draft);
    assert!(missing_path.is_file());
    let mut invalid = draft.clone();
    invalid.attack_skill = None;
    invalid.attack_level = None;
    invalid.formula_override = None;
    let summary_path = temp.join("without-skill.png");
    let (prepared, summary) = p
        .prepare_png_save(&summary_path, Some(&saved.id), &invalid, false, rules)
        .unwrap();
    assert!(summary.view.calculation.damage.is_none());
    let classic = STANDARD.decode(RASTER).unwrap();
    let summary_session = p.commit_png_save(prepared, &classic).unwrap();
    let summary_reopened = p.open_project(&summary_path, None).unwrap();
    assert_eq!(summary_reopened.draft, summary_session.draft);
    assert_eq!(summary_reopened.draft.attack_skill, None);
    assert_eq!(fs::read(&path).unwrap(), bytes);
    // Custom cover saves the valid V3 draft even without a selected damage
    // skill. The image marker lives in the original version-1 envelope.
    assert_eq!(p.custom_cover_base64(&saved.id).unwrap(), None);
    let custom_path = temp.join("custom.png");
    let selected = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGP4z8DA8J8BAAf/Af8Bf4mnAAAAAElFTkSuQmCC";
    let custom_image = STANDARD.decode(selected).unwrap();
    let prepared = p
        .stage_png_save(&custom_path, Some(&saved.id), &invalid, false)
        .unwrap()
        .use_custom_cover();
    let custom_session = p.commit_png_save(prepared, &custom_image).unwrap();
    assert_eq!(
        p.custom_cover_base64(&custom_session.id)
            .unwrap()
            .as_deref(),
        Some(selected)
    );
    let reopened = p.open_project(&custom_path, None).unwrap();
    assert_eq!(
        p.custom_cover_base64(&reopened.id).unwrap().as_deref(),
        Some(selected)
    );
    assert_eq!(reopened.draft.attack_skill, invalid.attack_skill);
    let prepared = p
        .stage_png_save(&custom_path, Some(&reopened.id), &reopened.draft, true)
        .unwrap()
        .use_custom_cover();
    let resaved = p.commit_png_save(prepared, &custom_image).unwrap();
    assert_eq!(
        p.custom_cover_base64(&resaved.id).unwrap().as_deref(),
        Some(selected)
    );
    let combined_path = temp.join("combined.png");
    let (prepared, _) = p
        .prepare_png_save(&combined_path, Some(&saved.id), &draft, false, rules)
        .unwrap();
    let combined_session = p
        .commit_png_base64_mode(prepared, WIDE_RASTER, None, Some(selected))
        .unwrap();
    let combined = fs::read(&combined_path).unwrap();
    assert_eq!(
        ro_core::core::io::png::read_project_png(&combined).unwrap(),
        embedded
    );
    let combined_reopened = p.open_project(&combined_path, None).unwrap();
    assert_eq!(combined_reopened.draft, combined_session.draft);
    assert_eq!(
        p.custom_cover_base64(&combined_reopened.id)
            .unwrap()
            .as_deref(),
        Some(selected)
    );
    let (prepared, _) = p
        .prepare_png_save(
            &combined_path,
            Some(&combined_reopened.id),
            &draft,
            true,
            rules,
        )
        .unwrap();
    p.commit_png_base64_mode(prepared, WIDE_RASTER, None, Some(selected))
        .unwrap();
    assert_eq!(fs::read(&combined_path).unwrap(), combined);
    // Saving JSON is independent of calculation completeness.
    p.save_project(
        &temp.join("without-skill.json"),
        Some(&saved.id),
        &invalid,
        None,
    )
    .unwrap();
    let (prepared, _) = p
        .prepare_png_save(&path, Some(&saved.id), &draft, true, rules)
        .unwrap();
    let mut corrupt = image.clone();
    corrupt[0] = 0;
    assert!(p.commit_png_save(prepared, &corrupt).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let (prepared, _) = p
        .prepare_png_save(&path, Some(&saved.id), &draft, true, rules)
        .unwrap();
    let mut modified = bytes.clone();
    modified.push(0);
    fs::write(&path, &modified).unwrap();
    let err = p.commit_png_save(prepared, &image).unwrap_err();
    assert!(err.contains("changed outside"), "{err}");
    assert_eq!(fs::read(&path).unwrap(), modified);
}
