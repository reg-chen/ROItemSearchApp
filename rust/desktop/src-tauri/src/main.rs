#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_paths;
mod commands;
mod item_window;
mod monster_api;
mod monster_window;
mod native_http;
mod query_windows;
mod skill_icons;
mod skill_tree_window;
mod standalone_windows;
mod updater;
pub mod updater_shutdown;
mod window_geometry;
mod window_shell;
use tauri::{Emitter, Manager};

fn main() {
    if let Some(code) = updater::early_mode() {
        std::process::exit(code);
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::HostState::default())
        .manage(ro_host_core::budget_trial::BudgetTrials::default())
        .manage(updater::UpdaterState::default())
        .manage(ro_host_core::updater_shutdown::ShutdownCoordinator::default())
        .manage(window_geometry::WindowGeometry::default())
        .manage(monster_window::MonsterWindow::default())
        .manage(item_window::ItemReference::default())
        .manage(query_windows::QueryWindows::default())
        .manage(standalone_windows::StandaloneWindows::default())
        .manage(skill_tree_window::SkillTreeWindow::default())
        .setup(|app| {
            commands::startup::start_background(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            window_geometry::event(window, event);
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let updater =
                        window.state::<ro_host_core::updater_shutdown::ShutdownCoordinator>();
                    let update_id = updater.pending_id();
                    if window
                        .emit(
                            "ro-workspace-close",
                            serde_json::json!({"updateId": &update_id}),
                        )
                        .is_err()
                    {
                        if let Some(id) = update_id {
                            updater.cancel(&id);
                        }
                    }
                }
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if window.label() == "tool-refinement" {
                    commands::catalog::close_refinement_scope(window.app_handle());
                }
                if window.label().starts_with("query-") {
                    commands::catalog::close_scope(window.app_handle(), window.label());
                }
                window
                    .state::<ro_host_core::budget_trial::BudgetTrials>()
                    .cancel(window.label(), None);
                if window.label() == "main" {
                    // Workspace persistence and native destruction are both
                    // required before the private helper receives approval.
                    let _ = window
                        .state::<ro_host_core::updater_shutdown::ShutdownCoordinator>()
                        .complete_close();
                    for (label, child) in window.app_handle().webview_windows() {
                        if label.starts_with("query-") || label.starts_with("tool-") {
                            let _ = child.close();
                        }
                    }
                } else if window.label().starts_with("query-") {
                    query_windows::closed(window.app_handle(), window.label());
                } else if window.label() == "tool-monster" {
                    monster_window::closed(window.app_handle());
                } else if window.label() == "tool-skill-tree" {
                    skill_tree_window::closed(window.app_handle());
                } else if window.label().starts_with("tool-") {
                    if window.label() == "tool-updater" {
                        updater::closed(window.app_handle());
                    }
                    standalone_windows::closed(window.app_handle(), window.label());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            updater::updater_check,
            updater::updater_toggle,
            updater::updater_apply,
            updater::updater_cancel,
            commands::catalog::pet_catalog,
            item_window::item_reference_open,
            item_window::item_reference_context,
            item_window::item_reference_search,
            item_window::item_reference_detail,
            item_window::item_reference_link,
            item_window::item_reference_related_scope,
            item_window::item_reference_related,
            item_window::item_reference_related_open,
            item_window::item_reference_ready,
            standalone_windows::tool_window_open,
            standalone_windows::enchant_budget_open,
            monster_window::monster_window_open,
            monster_window::monster_window_context,
            monster_window::monster_window_mode,
            monster_window::monster_window_search,
            monster_window::monster_window_locations,
            monster_window::monster_window_presets,
            monster_window::monster_window_lookup,
            monster_window::monster_window_drops,
            monster_window::monster_window_save,
            monster_window::monster_window_link,
            monster_window::monster_window_submit,
            monster_window::monster_window_pending,
            monster_window::monster_window_finish,
            monster_window::monster_window_ready,
            monster_window::monster_window_close,
            skill_tree_window::skill_tree_window_open,
            skill_tree_window::skill_tree_window_context,
            skill_tree_window::skill_tree_window_icons,
            skill_tree_window::skill_tree_window_edit,
            skill_tree_window::skill_tree_window_export,
            skill_tree_window::skill_tree_window_finish_export,
            skill_tree_window::skill_tree_window_import,
            skill_tree_window::skill_tree_window_apply_import,
            skill_tree_window::skill_tree_window_pending,
            skill_tree_window::skill_tree_window_finish,
            skill_tree_window::skill_tree_window_ready,
            skill_tree_window::skill_tree_window_close,
            standalone_windows::tool_window_log_update,
            standalone_windows::tool_window_trace_update,
            standalone_windows::tool_window_context,
            standalone_windows::tool_window_request_refresh,
            standalone_windows::tool_window_ready,
            standalone_windows::tool_window_close,
            commands::startup::host_status,
            commands::skills::job_tree,
            commands::monsters::monster_snapshot,
            commands::monsters::divine_pride_open,
            commands::monsters::divine_pride_preferences,
            commands::monsters::divine_pride_config,
            commands::monsters::divine_pride_monster,
            commands::skills::skill_allocation_view,
            commands::skills::skill_rows,
            commands::skills::skill_labels,
            commands::skills::skill_official,
            commands::skills::skill_set,
            commands::skills::skill_remove,
            commands::skills::skill_restore,
            commands::startup::catalog_select,
            commands::catalog::catalog_search,
            commands::catalog::catalog_choices,
            commands::analysis::character_stats,
            commands::analysis::betelgeuse_reduction,
            commands::catalog::enchant_slots,
            commands::catalog::lapine_targets,
            query_windows::query_window_open,
            query_windows::query_window_context,
            query_windows::query_window_ready,
            query_windows::main_window_title,
            query_windows::desktop_about,
            query_windows::main_window_ready,
            query_windows::query_window_close,
            query_windows::query_window_submit,
            query_windows::query_window_apply,
            query_windows::query_window_finish,
            commands::catalog::item_sources,
            commands::catalog::catalog_targets,
            commands::catalog::catalog_routes,
            commands::catalog::catalog_detail,
            commands::catalog::catalog_enchant_budget,
            commands::catalog::budget_trial_begin,
            commands::catalog::budget_trial_cancel,
            commands::catalog::refinement_options,
            commands::catalog::refinement_rules,
            commands::catalog::refinement_candidates,
            commands::catalog::refinement_budget,
            commands::lapine::lapine_profile,
            commands::lapine::lapine_roll,
            commands::lapine::lapine_profile_save,
            commands::lapine::lapine_profile_reload,
            commands::lapine::lapine_profile_preview,
            commands::analysis::project_compare,
            commands::analysis::damage_baseline_restore,
            commands::analysis::damage_baseline_save,
            commands::analysis::damage_baseline_sync,
            commands::analysis::defense_baseline_restore,
            commands::analysis::defense_baseline_save,
            commands::analysis::defense_baseline_compare,
            commands::analysis::project_rotation,
            commands::analysis::rotation_catalog,
            commands::workspace::workspace_restore,
            commands::workspace::workspace_close,
            commands::workspace::workspace_close_cancel,
            commands::projects::project_new,
            commands::projects::project_import_rrf,
            commands::projects::project_review_rrf,
            commands::projects::project_save_current,
            commands::catalog::catalog_names,
            commands::catalog::buff_choices,
            commands::catalog::available_attack_triggers,
            commands::projects::project_export_roc,
            commands::projects::project_finish_png,
            commands::projects::project_custom_cover,
            commands::catalog::monster_names,
            commands::catalog::rune_choices,
            commands::projects::project_open,
            commands::batch::batch_scan,
            commands::batch::batch_execute,
            commands::batch::batch_cancel,
            commands::projects::project_diagnose,
            commands::projects::project_save,
            commands::projects::project_duplicate,
            commands::projects::project_close,
            commands::presets::equipment_open,
            commands::presets::preset_list,
            commands::presets::preset_delete,
            commands::presets::equipment_enhancement_preview,
            commands::presets::equipment_save,
            commands::presets::category_preset_open,
            commands::presets::category_preset_save,
            commands::functions::function_catalog,
            commands::functions::function_generate,
            commands::functions::function_preview,
            commands::replay::replay_open,
            commands::replay::replay_refresh,
            commands::replay::replay_query,
            commands::replay::replay_packet,
            commands::replay::replay_close,
        ])
        .run(tauri::generate_context!())
        .expect("desktop host failed");
}
