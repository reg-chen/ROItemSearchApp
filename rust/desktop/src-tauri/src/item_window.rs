//! Independent read-only item reference. No project context or arbitrary URL.
use crate::commands::{lock, worker, HostState};
use ro_core::core::io::{
    catalog_search::{ReferenceCategory, ReferencePart, SearchPage},
    item_sources::ItemSource,
    runtime_catalog::RuntimeCatalog,
};
use ro_core::core::tools::related::{RelatedKind, RelatedReference};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "tool-item-reference";
#[derive(Default)]
pub struct ItemReference {
    open: Mutex<()>,
    id: Mutex<Option<String>>,
}

fn valid_id(id: &str) -> Result<(), String> {
    if id.len() > 20
        || !id
            .parse::<u64>()
            .is_ok_and(|n| n > 0 && n.to_string() == id)
    {
        return Err("invalid item identity".into());
    }
    Ok(())
}
fn require_child(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != LABEL {
        return Err("item reference window only".into());
    }
    Ok(())
}
fn runtime(app: &AppHandle) -> Result<Arc<RuntimeCatalog>, String> {
    lock(&app.state::<HostState>().persistence)?
        .runtime_snapshot()
        .ok_or("Select runtime catalog first".into())
}
#[tauri::command]
pub async fn item_reference_open(
    app: AppHandle,
    window: WebviewWindow,
    id: Option<String>,
) -> Result<(), String> {
    if ![
        "main",
        "query-enchant",
        "query-lapine",
        "query-reform",
        "query-rune",
        "tool-pet",
        "tool-monster",
    ]
    .contains(&window.label())
    {
        return Err("item reference opener not permitted".into());
    }
    if let Some(id) = id.as_deref() {
        valid_id(id)?;
    }
    let state = app.state::<ItemReference>();
    // Serialize creation, but never hold the context lock while building or
    // notifying the WebView: the page can read its context immediately.
    let _open = lock(&state.open)?;
    *lock(&state.id)? = id;
    if let Some(child) = app.get_webview_window(LABEL) {
        child
            .emit("ro-item-reference-context", ())
            .map_err(|e| e.to_string())?;
        if child.is_visible().map_err(|e| e.to_string())? {
            child.set_focus().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("item-window.html".into()))
        .title("物品查詢工具")
        .inner_size(940., 680.)
        .min_inner_size(560., 380.)
        .visible(false)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub fn item_reference_context(
    window: WebviewWindow,
    state: State<'_, ItemReference>,
) -> Result<Option<String>, String> {
    require_child(&window)?;
    Ok(lock(&state.id)?.clone())
}
#[tauri::command]
pub async fn item_reference_search(
    app: AppHandle,
    window: WebviewWindow,
    query: String,
    offset: u32,
    category: Option<ReferenceCategory>,
    slot: Option<ReferencePart>,
    weapon_class: Option<u32>,
) -> Result<SearchPage, String> {
    require_child(&window)?;
    worker(move || {
        runtime(&app)?.item_reference_search_part(query, offset, category, slot, weapon_class)
    })
    .await
}
#[tauri::command]
pub async fn item_reference_detail(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<ItemSource, String> {
    require_child(&window)?;
    valid_id(&id)?;
    worker(move || {
        runtime(&app)?
            .item_sources(&[id])?
            .items
            .into_iter()
            .next()
            .filter(|item| item.name.is_some())
            .ok_or("Item not present in the selected catalog".into())
    })
    .await
}
#[tauri::command]
pub async fn item_reference_link(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<(), String> {
    require_child(&window)?;
    valid_id(&id)?;
    worker(move || {
        let items = runtime(&app)?.item_sources(std::slice::from_ref(&id))?;
        if !items.items.iter().any(|item| item.name.is_some()) {
            return Err("Item not present in the selected catalog".into());
        }
        let provider = lock(&app.state::<HostState>().monster_apis)?.active();
        crate::monster_api::open_entry(provider, "equipment", &id)
    })
    .await
}
#[derive(Serialize)]
pub struct RelatedPage {
    rows: Vec<RelatedReference>,
    total: usize,
    offset: usize,
}
#[tauri::command]
pub async fn item_reference_related(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    offset: u32,
) -> Result<RelatedPage, String> {
    require_child(&window)?;
    valid_id(&id)?;
    let id = id.parse::<u64>().map_err(|_| "invalid item identity")?;
    if offset > 50_000 {
        return Err("related offset outside bounds".into());
    }
    worker(move || {
        let runtime = runtime(&app)?;
        let state = app.state::<HostState>();
        let mut rows = lock(&state.catalog)?
            .as_ref()
            .ok_or("Select runtime catalog first")?
            .related_items(id)?;
        rows.extend(runtime.pet_related_items(id));
        let total = rows.len();
        Ok(RelatedPage {
            rows: rows.into_iter().skip(offset as usize).take(100).collect(),
            total,
            offset: offset as usize,
        })
    })
    .await
}
#[tauri::command]
pub async fn item_reference_related_open(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    kind: RelatedKind,
    target_id: String,
    route_id: String,
) -> Result<(), String> {
    require_child(&window)?;
    valid_id(&id)?;
    valid_id(&target_id)?;
    if route_id.len() > 512 {
        return Err("related route outside bounds".into());
    }
    let source = id.parse::<u64>().map_err(|_| "invalid item identity")?;
    let target = target_id
        .parse::<u64>()
        .map_err(|_| "invalid target identity")?;
    let handle = app.clone();
    let route = route_id.clone();
    let target_key = target_id.clone();
    let verified = worker(move || {
        if kind == RelatedKind::Pet {
            return Ok(runtime(&handle)?
                .pet_related_items(source)
                .iter()
                .any(|edge| {
                    edge.kind == kind && edge.target_id == target_key && edge.route_id == route
                }));
        }
        let state = handle.state::<HostState>();
        let valid = lock(&state.catalog)?
            .as_ref()
            .ok_or("Select runtime catalog first")?
            .has_related_item(source, kind, target, &route);
        Ok(valid)
    })
    .await?;
    if !verified {
        return Err("item relationship not present in current catalog".into());
    }
    if let Some(query) = kind.query() {
        crate::query_windows::open_related_query(&app, query, target_id, route_id)
    } else if crate::standalone_windows::open_pet_reference(app, target_id).await? {
        Ok(())
    } else {
        Err("pet reference unavailable".into())
    }
}
#[tauri::command]
pub fn item_reference_ready(
    window: WebviewWindow,
    background: [u8; 3],
    locale: Option<String>,
) -> Result<(), String> {
    require_child(&window)?;
    let title = match locale.as_deref() {
        Some("en-US") => "Item lookup",
        None | Some("zh-TW") => "物品查詢工具",
        _ => return Err("unsupported desktop locale".into()),
    };
    window.set_title(title).map_err(|e| e.to_string())?;
    crate::query_windows::reveal_window(&window, background)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_identity_is_not_a_path_or_lossy_number() {
        for id in ["1", "9007199254740993", "18446744073709551615"] {
            assert!(valid_id(id).is_ok());
        }
        for id in [
            "0",
            "01",
            "https://example.test",
            "../1",
            "18446744073709551616",
            "1.0",
            "-1",
        ] {
            assert!(valid_id(id).is_err());
        }
    }
}
