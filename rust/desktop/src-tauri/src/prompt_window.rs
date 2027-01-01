//! Fixed, themed confirmation/information window owned by the main editor.
//! No renderer-supplied text, arbitrary action, project data or paths.
use crate::commands::{lock, worker};
use serde::Serialize;
use std::{
    sync::{
        mpsc::{self, RecvTimeoutError, Sender},
        Mutex,
    },
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "workspace-prompt";

#[derive(Clone, Serialize)]
pub struct PromptView {
    token: u32,
    locale: String,
    title: &'static str,
    message: &'static str,
    inform: bool,
    confirm_label: Option<&'static str>,
    cancel_label: Option<&'static str>,
}
fn prompt(kind: &str, locale: &str) -> Result<PromptView, String> {
    let english = match locale {
        "en-US" => true,
        "zh-TW" => false,
        _ => return Err("unsupported desktop locale".into()),
    };
    let (title, message, inform) = match (kind, english) {
        ("workspace_close_dirty", false) => ("關閉應用程式", "仍有未儲存的專案。確定要關閉嗎？目前工作空間及未儲存修改會暫存，下次啟動時還原，不會覆寫原始專案。", false),
        ("workspace_close_dirty", true) => ("Close application", "There are unsaved projects. Close now? Workspace and unsaved edits will be recovered next time; original files will not be overwritten.", false),
        ("workspace_close", false) => ("關閉應用程式", "確定要關閉應用程式嗎？工作空間將暫存，下次啟動還原。", false),
        ("workspace_close", true) => ("Close application", "Close now? The workspace will be recovered next time.", false),
        ("workspace_close_unrecovered", false) => ("關閉應用程式", "工作空間尚未完成還原。確定要關閉且保留原有暫存紀錄嗎？本次未儲存修改不會寫入。", false),
        ("workspace_close_unrecovered", true) => ("Close application", "Recovery is unavailable. Close without overwriting the prior recovery record? Unsaved changes in this session will not be retained.", false),
        ("close_tab", false) => ("關閉專案", "關閉此工作空間分頁？此分頁的未儲存修改將不再保留於下次啟動的工作階段。", false),
        ("close_tab", true) => ("Close project", "Close this workspace tab? Unsaved changes in this tab will not be recovered next time.", false),
        ("save_baseline", false) => ("儲存比對基準", "儲存比對基準將啟用魔法省悟及武器值最大化，並重新計算。確定繼續？", false),
        ("save_baseline", true) => ("Save comparison baseline", "Saving the comparison baseline will enable Magic Comprehension and Weapon Perfection and recalculate. Continue?", false),
        ("baseline_saved", false) => ("儲存成功", "已儲存目前數據作為比對基準，並自動啟用魔法省悟、武器值最大化。", true),
        ("baseline_saved", true) => ("Saved", "Comparison baseline saved; Magic Comprehension and Weapon Perfection enabled.", true),
        ("rrf_review", false) => ("RRF 匯入檢閱", "部分配裝資料未完整辨識，原始觀測及詳細警告保留於 Log。可先稍後檢閱、補齊資料；是否接受目前已知缺漏？其他計算錯誤仍須排除。", false),
        ("rrf_review", true) => ("Review RRF import", "Some build observations are unresolved. Details are retained in Log. Review or correct them later, or explicitly accept these omissions. Other calculation errors still require resolution.", false),
        _ => return Err("unsupported workspace prompt".into()),
    };
    Ok(PromptView {
        token: 0,
        locale: locale.to_owned(),
        title,
        message,
        inform,
        confirm_label: (kind == "rrf_review").then_some(if english {
            "Accept omissions"
        } else {
            "接受缺漏"
        }),
        cancel_label: (kind == "rrf_review").then_some(if english {
            "Review later"
        } else {
            "稍後檢閱"
        }),
    })
}

/// Compact logical content dimensions based on the localized warning length.
fn prompt_dimensions(view: &PromptView) -> (f64, f64) {
    let columns: usize = view
        .message
        .chars()
        .map(|ch| if ch.is_ascii() { 1 } else { 2 })
        .sum();
    if columns > 150 {
        (420.0, 196.0)
    } else if columns > 90 {
        (420.0, 178.0)
    } else {
        (370.0, 148.0)
    }
}

struct Session {
    view: PromptView,
    sender: Sender<Result<bool, String>>,
    ready: bool,
    response: Option<bool>,
    restore_owner: bool,
}
#[derive(Default)]
struct Pending {
    next: u32,
    session: Option<Session>,
    finishing: bool,
}
#[derive(Default)]
pub struct PromptWindow(Mutex<Pending>);

fn require_child(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != LABEL {
        return Err("workspace prompt window only".into());
    }
    Ok(())
}

/// Resolve exactly one request, only after its child closes or initialization
/// fails. Keep the reservation during owner restoration to prevent overlapping
/// prompts from accidentally enabling a disabled main window.
fn finish(app: &AppHandle, token: Option<u32>, fallback: bool) {
    let state = app.state::<PromptWindow>();
    let session = {
        let Ok(mut pending) = lock(&state.0) else {
            return;
        };
        if !pending
            .session
            .as_ref()
            .is_some_and(|s| token.is_none_or(|t| t == s.view.token))
        {
            return;
        }
        pending.finishing = true;
        pending.session.take()
    };
    let Some(session) = session else {
        return;
    };
    let restored = if session.restore_owner {
        if let Some(owner) = app.get_webview_window("main") {
            owner.set_enabled(true).map_err(|e| e.to_string()).map(|_| {
                let _ = owner.set_focus();
            })
        } else {
            Ok(())
        }
    } else {
        Ok(())
    };
    if let Ok(mut pending) = lock(&state.0) {
        pending.finishing = false;
    }
    let result = restored.map(|_| session.response.unwrap_or(fallback));
    let _ = session.sender.send(result);
}
/// Re-enable the native owner before the owned child disappears. Otherwise
/// Windows must activate an unrelated window while the owner is still disabled,
/// then the Destroyed callback activates the editor again (visible focus flash).
/// Do not explicitly steal focus: the OS restores the enabled native owner.
pub fn closing(app: &AppHandle) {
    let state = app.state::<PromptWindow>();
    let token = lock(&state.0).ok().and_then(|pending| {
        pending
            .session
            .as_ref()
            .filter(|s| s.restore_owner)
            .map(|s| s.view.token)
    });
    let Some(token) = token else { return };
    if let Some(owner) = app.get_webview_window("main") {
        if owner.set_enabled(true).is_ok() {
            if let Ok(mut pending) = lock(&state.0) {
                if let Some(session) = pending.session.as_mut().filter(|s| s.view.token == token) {
                    session.restore_owner = false;
                }
            }
        }
    }
}

pub fn closed(app: &AppHandle) {
    // Also covers abnormal destruction and initialization failures, where no
    // CloseRequested may have been emitted.
    finish(app, None, false);
}

pub async fn open(
    app: AppHandle,
    owner: WebviewWindow,
    kind: &str,
    locale: &str,
) -> Result<bool, String> {
    if owner.label() != "main" {
        return Err("main editor only".into());
    }
    let mut view = prompt(kind, locale)?;
    let (sender, receiver) = mpsc::channel();
    let token = {
        let state = app.state::<PromptWindow>();
        let mut pending = lock(&state.0)?;
        if pending.finishing || pending.session.is_some() || app.get_webview_window(LABEL).is_some()
        {
            return Err("workspace prompt already pending".into());
        }
        pending.next = pending
            .next
            .checked_add(1)
            .ok_or("workspace prompt token exhausted")?;
        view.token = pending.next;
        pending.session = Some(Session {
            view: view.clone(),
            sender,
            ready: false,
            response: None,
            restore_owner: false,
        });
        view.token
    };

    // Windows owner disable is a native modal boundary: the main WebView
    // cannot accept input while the child awaits a decision. Preserve the
    // owner's previous state; never enable an owner we did not disable.
    #[cfg(windows)]
    {
        let state = app.state::<PromptWindow>();
        let enable_result = (|| {
            if !owner.is_enabled().map_err(|e| e.to_string())? {
                return Err("main window already disabled".into());
            }
            owner.set_enabled(false).map_err(|e| e.to_string())?;
            let restore = lock(&state.0).and_then(|mut pending| {
                let session = pending
                    .session
                    .as_mut()
                    .filter(|s| s.view.token == token)
                    .ok_or("workspace prompt cancelled")?;
                session.restore_owner = true;
                Ok(())
            });
            if let Err(error) = restore {
                let _ = owner.set_enabled(true);
                return Err(error);
            }

            Ok(())
        })();
        if let Err(error) = enable_result {
            finish(&app, Some(token), false);
            return Err(error);
        }
    }

    // Parent is a native owner, not an arbitrary renderer-selected window.
    // Build hidden, so a WebView2 white backing surface never flashes.
    let (width, height) = prompt_dimensions(&view);
    let built =
        WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("prompt-window.html".into()))
            .title(view.title)
            .inner_size(width, height)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .skip_taskbar(true)
            .visible(false)
            .disable_drag_drop_handler()
            .center()
            .parent(&owner)
            .and_then(|builder| builder.build());
    if let Err(error) = built {
        finish(&app, Some(token), false);
        return Err(error.to_string());
    }
    // Like the old blocking message dialog, wait off the UI thread. The
    // timeout applies only to initialization, never to a user's decision.
    worker(move || {
        match receiver.recv_timeout(Duration::from_secs(15)) {
            Ok(result) => result,
            Err(RecvTimeoutError::Disconnected) => Ok(false),
            Err(RecvTimeoutError::Timeout) => {
                let (ready, child) = {
                    let state = app.state::<PromptWindow>();
                    let mut pending = lock(&state.0)?;
                    match pending.session.as_mut().filter(|s| s.view.token == token) {
                        Some(session) if session.ready => (true, None),
                        Some(session) => {
                            session.response = Some(false);
                            (false, app.get_webview_window(LABEL))
                        }
                        None => (false, None),
                    }
                };
                if ready {
                    return receiver.recv().unwrap_or(Ok(false));
                }
                // Close only this matching hidden child; a previous answer
                // cannot accidentally close a subsequently opened prompt.
                if let Some(window) = child {
                    let _ = window.close();
                }
                match receiver.recv_timeout(Duration::from_secs(2)) {
                    Ok(result) => result,
                    Err(_) => {
                        finish(&app, Some(token), false);
                        Ok(false)
                    }
                }
            }
        }
    })
    .await
}
#[tauri::command]
pub fn prompt_window_context(window: WebviewWindow) -> Result<PromptView, String> {
    require_child(&window)?;
    let state = window.app_handle().state::<PromptWindow>();
    let pending = lock(&state.0)?;
    pending
        .session
        .as_ref()
        .map(|s| s.view.clone())
        .ok_or("workspace prompt closed".into())
}
#[tauri::command]
pub fn prompt_window_ready(
    window: WebviewWindow,
    token: u32,
    background: [u8; 3],
    dark: bool,
) -> Result<(), String> {
    require_child(&window)?;
    let state = window.app_handle().state::<PromptWindow>();
    {
        let pending = lock(&state.0)?;
        if !pending
            .session
            .as_ref()
            .is_some_and(|s| s.view.token == token && s.response.is_none())
        {
            return Err("stale workspace prompt".into());
        }
    }
    // Windows supports a per-window native titlebar theme; leave the
    // other platforms' app-wide native theme unchanged.
    #[cfg(windows)]
    if let Err(error) = window.set_theme(Some(if dark {
        tauri::Theme::Dark
    } else {
        tauri::Theme::Light
    })) {
        eprintln!("Unable to set prompt native theme: {error}");
    }
    #[cfg(not(windows))]
    let _ = dark;
    let [r, g, b] = background;
    // Same pre-reveal backing color policy as the other native tools.
    if let Err(error) = window.set_background_color(Some(tauri::window::Color(r, g, b, 255))) {
        eprintln!("Unable to set initial prompt background: {error}");
    }
    if let Some(owner) = window.app_handle().get_webview_window("main") {
        // Center over the owner's actual monitor/rectangle rather than relying
        // on saved tool placement (this short-lived dialog has no geometry file).
        if let (Ok(position), Ok(parent_size), Ok(child_size)) = (
            owner.outer_position(),
            owner.outer_size(),
            window.outer_size(),
        ) {
            let x = i64::from(position.x)
                + (i64::from(parent_size.width) - i64::from(child_size.width)) / 2;
            let y = i64::from(position.y)
                + (i64::from(parent_size.height) - i64::from(child_size.height)) / 2;
            let _ = window.set_position(tauri::PhysicalPosition::new(
                x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            ));
        }
    }
    if let Err(error) = window.show().and_then(|_| window.set_focus()) {
        let _ = window.close();
        return Err(error.to_string());
    }
    let mut pending = lock(&state.0)?;
    if let Some(s) = pending.session.as_mut().filter(|s| s.view.token == token) {
        s.ready = true;
    }
    Ok(())
}
#[tauri::command]
pub fn prompt_window_answer(
    window: WebviewWindow,
    token: u32,
    accepted: bool,
) -> Result<(), String> {
    require_child(&window)?;
    let state = window.app_handle().state::<PromptWindow>();
    {
        let mut pending = lock(&state.0)?;
        let session = pending
            .session
            .as_mut()
            .filter(|s| s.view.token == token && s.ready && s.response.is_none())
            .ok_or("stale workspace prompt")?;
        session.response = Some(accepted);
    }
    // Destroyed callback sends the answer after restoring the owner. Closing
    // the titlebar without this explicit answer returns false.
    if let Err(error) = window.close() {
        if let Ok(mut pending) = lock(&state.0) {
            if let Some(session) = pending.session.as_mut().filter(|s| s.view.token == token) {
                session.response = None;
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prompts_are_fixed_and_localized() {
        for kind in [
            "workspace_close_dirty",
            "workspace_close",
            "workspace_close_unrecovered",
            "close_tab",
            "save_baseline",
            "baseline_saved",
            "rrf_review",
        ] {
            let zh = prompt(kind, "zh-TW").unwrap();
            let en = prompt(kind, "en-US").unwrap();
            assert_ne!(zh.title, en.title);
            assert_ne!(zh.message, en.message);
            assert_eq!(zh.inform, kind == "baseline_saved");
            assert_eq!(en.inform, zh.inform);
        }
        for locale in ["zh-TW", "en-US"] {
            assert_eq!(
                prompt_dimensions(&prompt("workspace_close_dirty", locale).unwrap()),
                (420.0, 178.0)
            );
            assert_eq!(
                prompt_dimensions(&prompt("workspace_close", locale).unwrap()),
                (370.0, 148.0)
            );
        }
        assert!(prompt("arbitrary text", "zh-TW").is_err());
        assert!(prompt("close_tab", "unknown").is_err());
    }
}
