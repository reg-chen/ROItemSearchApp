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
pub(crate) fn open_scope(app: &AppHandle, label: &str) -> Result<(), String> {
    lock(&app.state::<HostState>().catalog)?.open(label);
    Ok(())
}
pub(crate) fn close_scope(app: &AppHandle, label: &str) {
    if let Ok(mut owner) = lock(&app.state::<HostState>().catalog) {
        owner.close(label);
    }
}
pub(crate) fn with_catalog<T>(
    app: &AppHandle,
    query: impl FnOnce(&CatalogService) -> Result<T, String>,
) -> Result<T, String> {
    with_catalog_runtime(app, |catalog, _| query(catalog))
}
pub(crate) fn with_catalog_runtime<T>(
    app: &AppHandle,
    query: impl FnOnce(
        &CatalogService,
        &ro_core::core::io::runtime_catalog::RuntimeCatalog,
    ) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<HostState>();
    let generation = lock(&state.catalog)?.generation()?;
    let catalog = generation.acquire()?;
    if !lock(&state.catalog)?.is_current(&generation) {
        return Err("catalog selection changed".into());
    }
    let result = {
        let guard = lock(&catalog)?;
        query(&guard, generation.runtime())
    };
    if !lock(&state.catalog)?.is_current(&generation) {
        return Err("catalog selection changed".into());
    }
    result
}
pub(crate) fn with_catalog_mut<T>(
    app: &AppHandle,
    query: impl FnOnce(&mut CatalogService) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<HostState>();
    let generation = lock(&state.catalog)?.generation()?;
    let catalog = generation.acquire()?;
    // Profile persistence cannot race replacement of the selected data source.
    let owner = lock(&state.catalog)?;
    if !owner.is_current(&generation) {
        return Err("catalog selection changed".into());
    }
    let mut guard = lock(&catalog)?;
    query(&mut guard)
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
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        ids.into_iter()
            .map(|id| {
                let parsed = parse_official_id(&id).ok_or("invalid item identity")?;
                Ok((id, runtime.enchant_slot_hints(parsed.get()).to_vec()))
            })
            .collect()
    })
    .await
}
#[tauri::command]
pub async fn lapine_targets(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, bool>, String> {
    if ids.len() > 64 {
        return Err("too many item IDs".into());
    }
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        ids.into_iter()
            .map(|id| {
                let parsed = parse_official_id(&id).ok_or("invalid item identity")?;
                Ok((id, runtime.lapine_target_hint(parsed.get())?))
            })
            .collect()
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
fn budget_trial_window(window: &WebviewWindow) -> Result<(), String> {
    if matches!(window.label(), "tool-enchant-budget" | "tool-refinement") {
        Ok(())
    } else {
        Err("budget window required".into())
    }
}

#[tauri::command]
pub fn budget_trial_begin(window: WebviewWindow) -> Result<String, String> {
    budget_trial_window(&window)?;
    window
        .state::<ro_host_core::budget_trial::BudgetTrials>()
        .begin(window.label())
}

#[tauri::command]
pub fn budget_trial_cancel(window: WebviewWindow, run_id: String) -> Result<(), String> {
    budget_trial_window(&window)?;
    window
        .state::<ro_host_core::budget_trial::BudgetTrials>()
        .cancel(window.label(), Some(&run_id));
    Ok(())
}

fn claim_budget_trial(
    window: &WebviewWindow,
    simulation: bool,
    run_id: Option<&str>,
) -> Result<Option<ro_host_core::budget_trial::TrialPermit>, String> {
    if simulation {
        Ok(Some(
            window
                .state::<ro_host_core::budget_trial::BudgetTrials>()
                .claim(window.label(), run_id.ok_or("Trial ID required")?)?,
        ))
    } else if run_id.is_some() {
        Err("Trial ID not valid for this method".into())
    } else {
        Ok(None)
    }
}
#[tauri::command]
pub async fn catalog_enchant_budget(
    window: WebviewWindow,
    request: ro_core::core::tools::enchant_budget::BudgetRequest,
    run_id: Option<String>,
) -> Result<ro_core::core::tools::enchant_budget::BudgetResult, String> {
    use ro_core::core::tools::enchant_budget::{compare_with_cancel, Method};
    use ro_host_core::budget_trial::TrialPacer;
    crate::standalone_windows::require_enchant_budget(
        &window,
        &request.target_id,
        &request.table_id,
    )?;
    let permit = claim_budget_trial(
        &window,
        request.method == Method::Simulation,
        run_id.as_deref(),
    )?;
    let app = window.app_handle().clone();
    worker(move || {
        let state = app.state::<HostState>();
        let runtime = lock(&state.persistence)?
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        let mut pacer = TrialPacer::default();
        compare_with_cancel(
            &runtime,
            &request,
            |upper| {
                pacer.checkpoint();
                ro_host_core::catalog::os_bounded(upper)
            },
            || permit.as_ref().is_some_and(|trial| trial.cancelled()),
        )
    })
    .await
}

fn refinement_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "tool-refinement" {
        Ok(())
    } else {
        Err("refinement window required".into())
    }
}
fn refinement_snapshot(
    window: &WebviewWindow,
) -> Result<std::sync::Arc<ro_core::core::io::runtime_catalog::RuntimeCatalog>, String> {
    refinement_window(window)?;
    let state = window.state::<HostState>();
    let runtime = lock(&state.refinement_runtime)?
        .clone()
        .ok_or("Select runtime catalog first")?;
    Ok(runtime)
}

pub fn close_refinement_scope(app: &AppHandle) {
    let state = app.state::<HostState>();
    if let Ok(mut runtime) = state.refinement_runtime.lock() {
        *runtime = None;
    };
}

#[tauri::command]
pub async fn refinement_options(
    window: WebviewWindow,
) -> Result<ro_core::core::tools::refinement_budget::RefineOptions, String> {
    refinement_window(&window)?;
    let runtime = {
        let state = window.state::<HostState>();
        let runtime = lock(&state.persistence)?
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        let pinned = lock(&state.refinement_runtime)?
            .get_or_insert(runtime)
            .clone();
        pinned
    };
    worker(move || Ok(runtime.refinement_options())).await
}

#[tauri::command]
pub async fn refinement_rules(
    window: WebviewWindow,
    request: ro_core::core::tools::refinement_budget::RefineRequest,
) -> Result<ro_core::core::tools::refinement_budget::MinimumRules, String> {
    let runtime = refinement_snapshot(&window)?;
    worker(move || runtime.refinement_rules(&request).map_err(str::to_owned)).await
}

#[tauri::command]
pub async fn refinement_candidates(
    window: WebviewWindow,
    request: ro_core::core::tools::refinement_budget::RefineRequest,
) -> Result<ro_core::core::tools::refinement_budget::RefinementCandidates, String> {
    let runtime = refinement_snapshot(&window)?;
    worker(move || {
        runtime
            .refinement_candidates(&request)
            .map_err(str::to_owned)
    })
    .await
}

#[tauri::command]
pub async fn refinement_budget(
    window: WebviewWindow,
    request: ro_core::core::tools::refinement_budget::RefineRequest,
    run_id: Option<String>,
) -> Result<ro_core::core::tools::refinement_budget::RefinementResult, String> {
    use ro_core::core::tools::refinement_budget::RefineMethod;
    use ro_host_core::budget_trial::TrialPacer;
    refinement_window(&window)?;
    let permit = claim_budget_trial(
        &window,
        request.method == RefineMethod::Simulation,
        run_id.as_deref(),
    )?;
    let runtime = refinement_snapshot(&window)?;
    worker(move || {
        let resolve = |code: &str| {
            ro_core::enchant_source::resolve_item_code(
                &runtime.item_codes,
                runtime.items.legacy_name_index(),
                code,
            )
        };
        let label = |id: u64| {
            runtime
                .items
                .get(id)
                .map(|item| item.display_name())
                .unwrap_or_else(|| format!("#{id}"))
        };
        let mut pacer = TrialPacer::default();
        runtime
            .validate_refinement_equipment(&request)
            .map_err(str::to_owned)?;
        let result = runtime.refinement.calculate(
            &request,
            resolve,
            label,
            |range| {
                pacer.checkpoint();
                ro_host_core::catalog::os_bounded(range)
            },
            || permit.as_ref().is_some_and(|p| p.cancelled()),
        );
        result.map_err(str::to_owned)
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
