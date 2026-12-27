fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "host_status",
            "catalog_select",
            "catalog_targets",
            "catalog_routes",
            "catalog_detail",
            "project_open",
            "project_save",
            "project_duplicate",
            "project_close",
            "equipment_open",
            "equipment_save",
            "replay_open",
            "replay_query",
            "replay_packet",
            "replay_close",
        ]),
    ))
    .expect("build desktop ACL manifest");
}
