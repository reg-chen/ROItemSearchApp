//! Independent read-only item reference. No project context or arbitrary URL.
use crate::commands::{lock, worker, HostState};
use ro_core::core::io::{
    catalog_search::{ReferenceCategory, ReferencePart, SearchPage},
    item_sources::ItemPriceReference,
    runtime_catalog::RuntimeCatalog,
};
use ro_core::core::tools::related::{RelatedKind, RelatedReference};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

const LABEL: &str = "tool-item-reference";
#[derive(Default)]
pub struct ItemReference {
    open: Mutex<()>,
    selection: Mutex<ItemReferenceSelection>,
    related_scope: Mutex<RelatedScopeLifecycle>,
}
#[derive(Default, Clone)]
struct ItemReferenceSelection {
    id: Option<String>,
    focus_price: bool,
}

#[derive(Default)]
struct RelatedScopeLifecycle {
    generation: u32,
    alive: bool,
    registered: bool,
}
impl RelatedScopeLifecycle {
    fn start(&mut self) -> Result<u32, String> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("item reference generation exhausted")?;
        self.alive = true;
        self.registered = false;
        Ok(self.generation)
    }
    fn matches(&self, generation: u32) -> bool {
        self.alive && self.generation == generation
    }
    fn register(&mut self, generation: u32) {
        if self.matches(generation) {
            self.registered = true;
        }
    }
    fn can_scope(&self, generation: u32) -> bool {
        self.matches(generation) && self.registered
    }
    fn retire(&mut self, generation: u32) -> bool {
        if !self.matches(generation) {
            return false;
        }
        self.alive = false;
        self.registered = false;
        true
    }
}
fn close_related_generation(app: &AppHandle, generation: u32) {
    let state = app.state::<ItemReference>();
    let Ok(mut lifecycle) = lock(&state.related_scope) else {
        return;
    };
    if lifecycle.retire(generation) {
        crate::commands::catalog::close_scope(app, LABEL);
    }
}

fn valid_id(id: &str) -> Result<u64, String> {
    ro_core::core::entities::build::parse_official_id(id)
        .map(std::num::NonZeroU64::get)
        .ok_or_else(|| "invalid item identity".into())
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
    focus_price: Option<bool>,
) -> Result<(), String> {
    if ![
        "main",
        "query-enchant",
        "query-lapine",
        "query-reform",
        "query-rune",
        "tool-pet",
        "tool-enchant-budget",
        "tool-refinement",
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
    *lock(&state.selection)? = ItemReferenceSelection {
        focus_price: id.is_some() && focus_price.unwrap_or(false),
        id,
    };
    if let Some(child) = app.get_webview_window(LABEL) {
        child
            .emit("ro-item-reference-context", ())
            .map_err(|e| e.to_string())?;
        crate::window_shell::focus_visible(&child)?;
        return Ok(());
    }
    let generation = {
        let mut lifecycle = lock(&state.related_scope)?;
        // Replacing a destroyed window must never inherit its resident scope.
        crate::commands::catalog::close_scope(&app, LABEL);
        lifecycle.start()?
    };
    let child = match crate::window_shell::create_hidden(
        &app,
        LABEL,
        "item-window.html",
        "物品查詢工具",
        (940., 680.),
        (560., 380.),
    ) {
        Ok(child) => child,
        Err(error) => {
            close_related_generation(&app, generation);
            return Err(error.to_string());
        }
    };
    let handle = app.clone();
    child.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            close_related_generation(&handle, generation);
        }
    });
    // The parent can close a hidden child while we register its listener.
    // No panel can hold a resident scope until the listener is installed.
    let present = app.get_webview_window(LABEL).is_some();
    let mut lifecycle = lock(&state.related_scope)?;
    if present {
        lifecycle.register(generation);
    } else if lifecycle.retire(generation) {
        crate::commands::catalog::close_scope(&app, LABEL);
    }
    Ok(())
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemReferenceContext {
    id: Option<String>,
    focus_price: bool,
    window_generation: u32,
}
#[tauri::command]
pub fn item_reference_context(
    window: WebviewWindow,
    state: State<'_, ItemReference>,
) -> Result<ItemReferenceContext, String> {
    require_child(&window)?;
    let lifecycle = lock(&state.related_scope)?;
    if !lifecycle.alive {
        return Err("item reference window closed".into());
    }
    let selection = lock(&state.selection)?.clone();
    Ok(ItemReferenceContext {
        id: selection.id,
        focus_price: selection.focus_price,
        window_generation: lifecycle.generation,
    })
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
) -> Result<ItemPriceReference, String> {
    require_child(&window)?;
    valid_id(&id)?;
    worker(move || runtime(&app)?.item_price_reference(&id)).await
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
// Keep the optional catalog resident only while the related-items panel is
// expanded. Individual queries already hold an independent in-flight lease.
#[tauri::command]
pub fn item_reference_related_scope(
    app: AppHandle,
    window: WebviewWindow,
    active: bool,
    window_generation: u32,
) -> Result<(), String> {
    require_child(&window)?;
    let state = app.state::<ItemReference>();
    // The generation check and scope mutation share the same lock as the
    // Destroyed handler. Neither stale opens nor stale closes can affect a
    // later native window reusing this label.
    let present = app.get_webview_window(LABEL).is_some();
    let lifecycle = lock(&state.related_scope)?;
    if !present || !lifecycle.can_scope(window_generation) {
        return Err("item reference window closed".into());
    }
    if active {
        crate::commands::catalog::open_scope(&app, LABEL)
    } else {
        crate::commands::catalog::close_scope(&app, LABEL);
        Ok(())
    }
}
#[tauri::command]
pub async fn item_reference_related(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    offset: u32,
) -> Result<RelatedPage, String> {
    require_child(&window)?;
    let id = valid_id(&id)?;
    if offset > 50_000 {
        return Err("related offset outside bounds".into());
    }
    worker(move || {
        let rows = crate::commands::catalog::with_catalog_runtime(&app, |catalog, runtime| {
            let mut rows = catalog.related_items(id)?;
            rows.extend(runtime.pet_related_items(id));
            Ok(rows)
        })?;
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
    let source = valid_id(&id)?;
    let target = valid_id(&target_id)?;
    if route_id.len() > 512 {
        return Err("related route outside bounds".into());
    }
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
        crate::commands::catalog::with_catalog(&handle, |catalog| {
            Ok(catalog.has_related_item(source, kind, target, &route))
        })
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
    crate::window_shell::reveal_window(&window, background)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_related_scope_generation_cannot_affect_reopened_window() {
        let mut lifecycle = RelatedScopeLifecycle::default();
        let first = lifecycle.start().unwrap();
        assert!(lifecycle.matches(first));
        assert!(!lifecycle.can_scope(first));
        lifecycle.register(first);
        assert!(lifecycle.can_scope(first));
        assert!(lifecycle.retire(first));
        assert!(!lifecycle.matches(first));
        let second = lifecycle.start().unwrap();
        assert!(!lifecycle.matches(first));
        assert!(!lifecycle.retire(first));
        assert!(lifecycle.matches(second));
        lifecycle.register(first);
        assert!(!lifecycle.can_scope(second));
        lifecycle.register(second);
        assert!(lifecycle.can_scope(second));
        assert!(lifecycle.retire(second));
        assert!(!lifecycle.matches(second));
    }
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
