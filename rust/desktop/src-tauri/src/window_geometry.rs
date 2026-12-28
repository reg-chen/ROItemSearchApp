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
pub struct WindowGeometry(Mutex<BTreeMap<String, Geometry>>);

fn path(window: &Window) -> Option<PathBuf> {
    let label = window.label();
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
pub fn restore(webview: &WebviewWindow) {
    let window = webview.as_ref().window();
    let Some(path) = path(&window) else {
        return;
    };
    let Some(saved) = fs::read(path)
        .ok()
        .filter(|b| b.len() < 4096)
        .and_then(|b| serde_json::from_slice::<Geometry>(&b).ok())
    else {
        return;
    };
    if saved.width == 0 || saved.height == 0 {
        return;
    }
    let Ok(monitors) = window.available_monitors() else {
        return;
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
        return;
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
    if let Ok(mut map) = window.state::<WindowGeometry>().0.lock() {
        map.insert(window.label().into(), g);
    }
    if g.maximized {
        let _ = window.maximize();
    }
}

pub fn remember_normal(webview: &WebviewWindow) {
    let window = webview.as_ref().window();
    if let Some(g) = normal(&window) {
        if let Ok(mut map) = window.state::<WindowGeometry>().0.lock() {
            map.insert(window.label().into(), g);
        }
    }
}

pub fn event(window: &Window, event: &WindowEvent) {
    let Some(path) = path(window) else {
        return;
    };
    let state = window.state::<WindowGeometry>();
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(g) = normal(window) {
                if let Ok(mut map) = state.0.lock() {
                    map.insert(window.label().into(), g);
                }
            }
        }
        WindowEvent::CloseRequested { .. } => {
            let current = normal(window);
            let Ok(map) = state.0.lock() else {
                return;
            };
            let Some(mut g) = current.or_else(|| map.get(window.label()).copied()) else {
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
        WindowEvent::Destroyed => {
            if let Ok(mut map) = state.0.lock() {
                map.remove(window.label());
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
