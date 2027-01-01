//! Native read-only catalog searches, source projections, and choices.
use super::{lock, worker, HostState};
use ro_core::core::entities::build::parse_official_id;
use ro_core::core::io::catalog_search::{SearchPage, SearchRequest};
use ro_core::core::tools::{Detail, QueryKind, Route, Target};
use ro_host_core::{catalog::CatalogService, persistence::Draft};
use serde::Deserialize;
use tauri::{AppHandle, Manager, WebviewWindow};

#[tauri::command]
pub async fn catalog_search(app: AppHandle, request: SearchRequest) -> Result<SearchPage, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        runtime.search(&request)
    })
    .await
}
#[tauri::command]
pub async fn catalog_choices(app: AppHandle, request: SearchRequest) -> Result<SearchPage, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?
            .search_choices(&request)
    })
    .await
}
#[tauri::command]
pub async fn item_sources(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<ro_core::core::io::item_sources::ItemSources, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?
            .item_sources(&ids)
    })
    .await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetRequest {
    kind: QueryKind,
    query: String,
    show_all: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RouteRequest {
    kind: QueryKind,
    target_id: String,
    show_all: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DetailRequest {
    kind: QueryKind,
    target_id: String,
    route_id: String,
}
fn with_catalog<T>(
    app: &AppHandle,
    query: impl FnOnce(&CatalogService) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<HostState>();
    let catalog = lock(&state.catalog)?;
    query(
        catalog
            .as_ref()
            .ok_or("Select a game data directory first")?,
    )
}
#[tauri::command]
pub async fn enchant_slots(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
    if ids.len() > 64 {
        return Err("too many item IDs".into());
    }
    worker(move || {
        with_catalog(&app, |c| {
            let mut out = std::collections::BTreeMap::new();
            for id in ids {
                if parse_official_id(&id).is_none() {
                    return Err("invalid item identity".into());
                }
                let slots = c
                    .routes(QueryKind::Enchant, &id, false)?
                    .iter()
                    .filter_map(|row| row.id.rsplit_once(':')?.1.parse::<u8>().ok())
                    .filter(|s| *s < 4)
                    .collect::<std::collections::BTreeSet<_>>();
                out.insert(id, slots.into_iter().collect());
            }
            Ok(out)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_targets(
    app: AppHandle,
    request: TargetRequest,
) -> Result<Vec<Target>, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.targets(request.kind, &request.query, request.show_all)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_routes(app: AppHandle, request: RouteRequest) -> Result<Vec<Route>, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.routes(request.kind, &request.target_id, request.show_all)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_detail(app: AppHandle, request: DetailRequest) -> Result<Detail, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.detail(request.kind, &request.target_id, &request.route_id)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_enchant_budget(
    window: WebviewWindow,
    request: ro_core::core::tools::enchant_budget::BudgetRequest,
) -> Result<ro_core::core::tools::enchant_budget::BudgetResult, String> {
    if !matches!(window.label(), "main" | "query-enchant") {
        return Err("enchant budget window required".into());
    }
    let app = window.app_handle().clone();
    worker(move || {
        let state = app.state::<HostState>();
        let runtime = lock(&state.persistence)?
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        ro_core::core::tools::enchant_budget::compare(
            &runtime,
            &request,
            ro_host_core::catalog::os_bounded,
        )
    })
    .await
}

#[tauri::command]
pub async fn catalog_names(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.item_names(&ids)?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn monster_names(
    app: AppHandle,
    ids: Vec<String>,
    locale: Option<String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let p = lock(&state.persistence)?;
        let result = p.monster_names_localized(&ids, Some(locale.as_deref().unwrap_or("zh-TW")))?;
        let runtime = p.runtime_snapshot();
        drop(p);
        let missing: std::collections::BTreeSet<_> = ids
            .iter()
            .filter(|id| !result.contains_key(*id))
            .filter_map(|id| ro_host_core::monster_api::canonical_id(id).ok())
            .collect();
        if missing.is_empty() {
            return Ok(result);
        }
        let service = lock(&state.monster_apis)?;
        let provider = service.active();
        let cache = crate::app_paths::local_root(&app).ok();
        let root = lock(&state.data_root)?.clone();
        let resolved: Vec<_> = missing
            .into_iter()
            .filter_map(|id| provider.offline_lookup(cache.as_deref(), root.as_deref(), id))
            .collect();
        let mut p = lock(&state.persistence)?;
        if !p
            .runtime_snapshot()
            .zip(runtime)
            .is_some_and(|(current, original)| std::sync::Arc::ptr_eq(&current, &original))
        {
            return Err("runtime catalog changed".into());
        }
        for row in resolved {
            p.remember_offline_monster_name(provider, row);
        }
        let result = p.monster_names_localized(&ids, Some(locale.as_deref().unwrap_or("zh-TW")))?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn rune_choices(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.rune_choices()?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn buff_choices(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.buff_choices()?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn available_attack_triggers(
    app: AppHandle,
    draft: Draft,
) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.available_attack_triggers(&draft)?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn pet_catalog(
    window: WebviewWindow,
) -> Result<ro_core::core::tools::pet::PetCatalogView, String> {
    crate::standalone_windows::context(&window, Some(crate::standalone_windows::Kind::Pet))?;
    let app = window.app_handle().clone();
    worker(move || {
        let state = app.state::<HostState>();
        let runtime = lock(&state.persistence)?
            .runtime_snapshot()
            .ok_or("Select a game data directory first")?;
        Ok(runtime.pet_catalog())
    })
    .await
}
