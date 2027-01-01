//! Shared native window presentation lifecycle. Scope/token checks remain in
//! their owning tool commands; no arbitrary renderer URL or window authority.
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub fn create_hidden(
    app: &AppHandle,
    label: &str,
    page: &str,
    title: &str,
    size: (f64, f64),
    minimum: (f64, f64),
) -> Result<WebviewWindow, tauri::Error> {
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title(title)
        .inner_size(size.0, size.1)
        .min_inner_size(minimum.0, minimum.1)
        .resizable(true)
        .visible(false)
        .disable_drag_drop_handler()
        .build()
}

pub fn focus_visible(window: &WebviewWindow) -> Result<(), String> {
    if window.is_visible().map_err(|e| e.to_string())? {
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn reveal_window(window: &WebviewWindow, background: [u8; 3]) -> Result<(), String> {
    if !window.is_visible().map_err(|e| e.to_string())? {
        let [r, g, b] = background;
        // Set the native window and WebView2 backing color before revealing
        // the themed document, including custom and system-mode palettes.
        if let Err(error) = window.set_background_color(Some(tauri::window::Color(r, g, b, 255))) {
            // A platform backing-color failure must not strand a hidden window.
            eprintln!("Unable to set initial window background: {error}");
        }
        crate::window_geometry::restore(window);
        window.show().map_err(|e| e.to_string())?;
        crate::window_geometry::remember_normal(window);
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}
