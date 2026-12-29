use base64::{engine::general_purpose::STANDARD, Engine};
use ro_host_core::{persistence::Persistence, startup::LoadedData};
use std::{fs, path::Path};

// Independently encoded bounded 1320x220 RGB PNG; known valid raster.
// Browser harness separately verifies the actual canvas-rendered report.
const RASTER: &str = "iVBORw0KGgoAAAANSUhEUgAABSgAAADcCAIAAAD8yNh3AAAElklEQVR42u3XMQ0AAAzDsPIn3YKY9tkQ8iUFAAAA3kQCAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAGC8AQAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAYLwBAAAA4w0AAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAGC8AQAAAOMNAAAAxhsAAACMNwAAAGC8AQAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAjDcAAABgvAEAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAAAA4w0AAADGGwAAAIw3AAAAYLwBAADAeAMAAIDxBgAAAIw3AAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAAGC8AQAAwHgDAACA8QYAAACMNwAAABhvAAAAMN4AAACA8QYAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAAjDcAAAAYbwAAADDeAAAAgPEGAAAA4w0AAADGGwAAADDeAAAAYLwBAADAeAMAAADGGwAAAIw3AAAAGG8AAADAeAMAAIDxBgAAAOMNAAAAGG8AAAAw3gAAAIDxBgAAAOMNAAAAxhsAAAAw3gAAAGC8AQAAwHgDAAAAxhsAAACMNwAAABhvAAAAwHgDAACA8QYAAADjDQAAABhvAAAAMN4AAABgvAEAAADjDQAAAMYbAAAAMN4AAABgvAEAAMB4AwAAAMYbAAAAjDcAAAAYbwAAAMB4AwAAgPEGAAAA4w0AAAAYbwAAADDeAAAAYLwBAACAmwH5bpuDHKiB5gAAAABJRU5ErkJggg==";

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
    let image = STANDARD.decode(RASTER).unwrap();
    let saved = p.commit_png_save(prepared, &image).unwrap();
    assert!(saved.can_save);
    // Windows can return a canonical extended-length path even when the
    // temporary directory was supplied using an 8.3 short-name alias.
    assert_eq!(
        fs::canonicalize(p.current_png_path(&saved.id).unwrap().unwrap()).unwrap(),
        fs::canonicalize(&path).unwrap()
    );
    assert_eq!(fs::read(&source).unwrap(), old);
    let bytes = fs::read(&path).unwrap();
    let canonical = p.resolve_draft(Some(&session.id), &draft).unwrap();
    let embedded = ro_core::core::io::png::read_project_png(&bytes).unwrap();
    assert_eq!(
        embedded,
        serde_json::from_slice::<serde_json::Value>(&canonical.encode().unwrap()).unwrap()
    );
    let reopened = p.open_project(&path, None).unwrap();
    assert_eq!(reopened.draft, saved.draft);
    assert!(reopened.can_save);
    let mut invalid = draft.clone();
    invalid.attack_skill = None;
    invalid.attack_level = None;
    invalid.formula_override = None;
    assert!(p
        .prepare_png_save(&path, Some(&saved.id), &invalid, true, rules)
        .is_err());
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
