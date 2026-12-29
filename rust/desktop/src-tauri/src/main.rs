#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod divine_pride;
mod monster_window;
mod query_windows;
mod skill_icons;
mod skill_tree_window;
mod standalone_windows;
mod window_geometry;
use tauri::{Emitter, Manager};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::HostState::default())
        .manage(window_geometry::WindowGeometry::default())
        .manage(monster_window::MonsterWindow::default())
        .manage(query_windows::QueryWindows::default())
        .manage(standalone_windows::StandaloneWindows::default())
        .manage(skill_tree_window::SkillTreeWindow::default())
        .on_window_event(|window, event| {
            window_geometry::event(window, event);
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.emit("ro-workspace-close", ());
                }
            }
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if window.label() == "main" {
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
                    standalone_windows::closed(window.app_handle(), window.label());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            standalone_windows::tool_window_open,
            monster_window::monster_window_open,
            monster_window::monster_window_context,
            monster_window::monster_window_search,
            monster_window::monster_window_locations,
            monster_window::monster_window_presets,
            monster_window::monster_window_lookup,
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
            commands::host_status,
            commands::job_tree,
            commands::monster_snapshot,
            commands::divine_pride_open,
            commands::divine_pride_preferences,
            commands::divine_pride_config,
            commands::divine_pride_monster,
            commands::skill_allocation_view,
            commands::skill_rows,
            commands::skill_official,
            commands::skill_set,
            commands::skill_remove,
            commands::skill_restore,
            commands::catalog_select,
            commands::catalog_search,
            commands::catalog_choices,
            commands::character_stats,
            commands::betelgeuse_reduction,
            commands::enchant_slots,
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
            commands::item_sources,
            commands::catalog_targets,
            commands::catalog_routes,
            commands::catalog_detail,
            commands::lapine_profile,
            commands::lapine_roll,
            commands::lapine_profile_save,
            commands::lapine_profile_reload,
            commands::lapine_profile_preview,
            commands::project_compare,
            commands::damage_baseline_restore,
            commands::damage_baseline_save,
            commands::damage_baseline_sync,
            commands::project_rotation,
            commands::rotation_catalog,
            commands::workspace_restore,
            commands::workspace_close,
            commands::workspace_prompt,
            commands::project_new,
            commands::project_import_rrf,
            commands::project_review_rrf,
            commands::project_save_current,
            commands::catalog_names,
            commands::buff_choices,
            commands::available_attack_triggers,
            commands::project_export_roc,
            commands::project_export_png,
            commands::monster_names,
            commands::rune_choices,
            commands::project_open,
            commands::batch_scan,
            commands::batch_execute,
            commands::batch_cancel,
            commands::project_diagnose,
            commands::project_save,
            commands::project_duplicate,
            commands::project_close,
            commands::equipment_open,
            commands::preset_list,
            commands::preset_delete,
            commands::equipment_enhancement_preview,
            commands::equipment_save,
            commands::category_preset_open,
            commands::category_preset_save,
            commands::function_catalog,
            commands::function_generate,
            commands::function_preview,
            commands::replay_open,
            commands::replay_refresh,
            commands::replay_query,
            commands::replay_packet,
            commands::replay_close,
        ])
        .run(tauri::generate_context!())
        .expect("desktop host failed");
}
