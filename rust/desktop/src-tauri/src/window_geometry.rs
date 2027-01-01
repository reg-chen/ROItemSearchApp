//! Native window geometry only: no renderer IPC, project data, or credentials.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::Mutex};
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow, Window, WindowEvent};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct Geometry {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}
#[derive(Default)]
pub struct WindowGeometry {
    normal: Mutex<BTreeMap<String, Geometry>>,
    profiles: Mutex<BTreeMap<String, String>>,
}

fn active_key(window: &Window) -> String {
    window
        .state::<WindowGeometry>()
        .profiles
        .lock()
        .ok()
        .and_then(|profiles| profiles.get(window.label()).cloned())
        .unwrap_or_else(|| window.label().to_owned())
}

fn path(window: &Window, label: &str) -> Option<PathBuf> {
    if label != "main" && !label.starts_with("tool-") && !label.starts_with("query-") {
        return None;
    }
    if !label
        .bytes()
        .all(|v| v.is_ascii_alphanumeric() || v == b'-')
    {
        return None;
    }
    Some(
        window
            .app_handle()
            .path()
            .app_local_data_dir()
            .ok()?
            .join("window-geometry")
            .join(format!("{label}.json")),
    )
}

// Only the window's actual normal placement is captured, never the minimized
// offscreen position or the maximized monitor rectangle.
fn normal(window: &Window) -> Option<Geometry> {
    if !window.is_visible().ok()? || window.is_minimized().ok()? || window.is_maximized().ok()? {
        return None;
    }
    let p = window.outer_position().ok()?;
    let s = window.inner_size().ok()?;
    (s.width > 0 && s.height > 0).then_some(Geometry {
        x: p.x,
        y: p.y,
        width: s.width,
        height: s.height,
        maximized: false,
    })
}

fn fit(mut g: Geometry, area: (i32, i32, u32, u32), frame: (u32, u32)) -> Geometry {
    let (x, y, width, height) = area;
    let max_width = width.saturating_sub(frame.0).max(1);
    let max_height = height.saturating_sub(frame.1).max(1);
    g.width = g.width.clamp(1, max_width);
    g.height = g.height.clamp(1, max_height);
    // Use wide coordinates for monitors at negative desktop coordinates.
    g.x = i64::from(g.x).clamp(i64::from(x), i64::from(x) + i64::from(max_width - g.width)) as i32;
    g.y = i64::from(g.y).clamp(
        i64::from(y),
        i64::from(y) + i64::from(max_height - g.height),
    ) as i32;
    g
}
fn intersection(g: Geometry, area: (i32, i32, u32, u32)) -> i64 {
    let (x, y, w, h) = area;
    let ix = (i64::from(g.x) + i64::from(g.width)).min(i64::from(x) + i64::from(w))
        - i64::from(g.x.max(x));
    let iy = (i64::from(g.y) + i64::from(g.height)).min(i64::from(y) + i64::from(h))
        - i64::from(g.y.max(y));
    ix.max(0).saturating_mul(iy.max(0))
}
fn work_area(m: &tauri::Monitor) -> (i32, i32, u32, u32) {
    let r = m.work_area();
    (r.position.x, r.position.y, r.size.width, r.size.height)
}

/// Called just before the first reveal of every independent native window.
pub fn restore(webview: &WebviewWindow) -> bool {
    let window = webview.as_ref().window();
    let key = active_key(&window);
    let Some(path) = path(&window, &key) else {
        return false;
    };
    let Some(saved) = fs::read(path)
        .ok()
        .filter(|b| b.len() < 4096)
        .and_then(|b| serde_json::from_slice::<Geometry>(&b).ok())
    else {
        return false;
    };
    if saved.width == 0 || saved.height == 0 {
        return false;
    }
    let Ok(monitors) = window.available_monitors() else {
        return false;
    };
    let area = monitors
        .iter()
        .map(work_area)
        .max_by_key(|a| intersection(saved, *a))
        .filter(|a| intersection(saved, *a) > 0)
        .or_else(|| {
            window
                .primary_monitor()
                .ok()
                .flatten()
                .as_ref()
                .map(work_area)
        });
    let Some(area) = area else {
        return false;
    };
    let frame = window
        .outer_size()
        .ok()
        .zip(window.inner_size().ok())
        .map(|(o, i)| {
            (
                o.width.saturating_sub(i.width),
                o.height.saturating_sub(i.height),
            )
        })
        .unwrap_or_default();
    let g = fit(saved, area, frame);
    let _ = window.set_size(PhysicalSize::new(g.width, g.height));
    let _ = window.set_position(PhysicalPosition::new(g.x, g.y));
    if let Ok(mut map) = window.state::<WindowGeometry>().normal.lock() {
        map.insert(key, g);
    }
    if g.maximized {
        let _ = window.maximize();
    }
    true
}

pub fn remember_normal(webview: &WebviewWindow) {
    let window = webview.as_ref().window();
    let key = active_key(&window);
    if let Some(g) = normal(&window) {
        if let Ok(mut map) = window.state::<WindowGeometry>().normal.lock() {
            map.insert(key, g);
        }
    }
}

fn persist(window: &Window, key: &str) {
    let Some(path) = path(window, key) else {
        return;
    };
    let current = normal(window);
    let state = window.state::<WindowGeometry>();
    let Ok(map) = state.normal.lock() else {
        return;
    };
    let Some(mut g) = current.or_else(|| map.get(key).copied()) else {
        return;
    };
    g.maximized = window.is_maximized().unwrap_or(g.maximized);
    drop(map);
    if let Some(parent) = path.parent() {
        let temp = path.with_extension("tmp");
        let result = fs::create_dir_all(parent)
            .and_then(|_| {
                fs::write(
                    &temp,
                    serde_json::to_vec(&g).map_err(std::io::Error::other)?,
                )
            })
            .and_then(|_| fs::rename(&temp, &path));
        if let Err(e) = result {
            eprintln!("Unable to persist window geometry: {e}");
        }
    }
}

/// Switch between two fixed native tool presentation profiles. The caller
/// chooses an internal profile, never a renderer-supplied file name or size.
pub fn use_profile(
    webview: &WebviewWindow,
    suffix: &str,
    default: (f64, f64),
    min: (f64, f64),
) -> Result<(), String> {
    let window = webview.as_ref().window();
    let old = active_key(&window);
    let key = format!("{}-{suffix}", window.label());
    if key == old {
        return Ok(());
    }
    let visible = window.is_visible().map_err(|e| e.to_string())?;
    if visible {
        persist(&window, &old);
    }
    {
        let state = window.state::<WindowGeometry>();
        state
            .profiles
            .lock()
            .map_err(|_| "window geometry lock poisoned")?
            .insert(window.label().into(), key);
    }
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(|e| e.to_string())?;
    }
    window
        .set_min_size(Some(tauri::LogicalSize::new(min.0, min.1)))
        .map_err(|e| e.to_string())?;
    window
        .set_size(tauri::LogicalSize::new(default.0, default.1))
        .map_err(|e| e.to_string())?;
    if visible {
        if !restore(webview) {
            let _ = window.center();
        }
        remember_normal(webview);
    }
    Ok(())
}

pub fn event(window: &Window, event: &WindowEvent) {
    let key = active_key(window);
    if path(window, &key).is_none() {
        return;
    }
    let state = window.state::<WindowGeometry>();
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(g) = normal(window) {
                if let Ok(mut map) = state.normal.lock() {
                    map.insert(key, g);
                }
            }
        }
        WindowEvent::CloseRequested { .. } => persist(window, &key),
        WindowEvent::Destroyed => {
            if let Ok(mut map) = state.normal.lock() {
                let prefix = format!("{}-", window.label());
                map.retain(|k, _| k != window.label() && !k.starts_with(&prefix));
            }
            if let Ok(mut profiles) = state.profiles.lock() {
                profiles.remove(window.label());
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_negative_monitor_and_fits_removed_monitor() {
        let g = Geometry {
            x: -1700,
            y: 80,
            width: 1200,
            height: 700,
            maximized: false,
        };
        assert_eq!(fit(g, (-1920, 0, 1920, 1040), (16, 40)), g);
        assert_eq!(
            fit(g, (0, 0, 1024, 768), (16, 40)),
            Geometry {
                x: 0,
                y: 28,
                width: 1008,
                height: 700,
                maximized: false
            }
        );
        assert_eq!(intersection(g, (0, 0, 1920, 1080)), 0);
        assert!(intersection(g, (-1920, 0, 1920, 1080)) > 0);
    }
}
