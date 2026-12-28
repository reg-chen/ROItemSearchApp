#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod query_windows;
mod standalone_windows;
use tauri::{Emitter, Manager};

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::HostState::default())
        .manage(query_windows::QueryWindows::default())
        .manage(standalone_windows::StandaloneWindows::default())
        .on_window_event(|window, event| {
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
                } else if window.label().starts_with("tool-") {
                    standalone_windows::closed(window.app_handle(), window.label());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            standalone_windows::tool_window_open,
            standalone_windows::tool_window_log_update,
            standalone_windows::tool_window_trace_update,
            standalone_windows::tool_window_context,
            standalone_windows::tool_window_request_refresh,
            standalone_windows::tool_window_ready,
            standalone_windows::tool_window_close,
            commands::host_status,
            commands::job_tree,
            commands::monster_snapshot,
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
            commands::project_rotation,
            commands::workspace_restore,
            commands::workspace_close,
            commands::project_new,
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
