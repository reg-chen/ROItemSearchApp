//! Native equipment and category preset IO and enhancement preview.
use super::{lock, worker, HostState};
use ro_core::legality::{PlacementMode, Player};
use ro_host_core::persistence::{EffectiveEnhancementView, EquipmentDraft};
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayerRequest {
    job_id: u32,
    base_level: u16,
    #[serde(default)]
    placement_mode: PlacementMode,
}
impl From<PlayerRequest> for Player {
    fn from(value: PlayerRequest) -> Self {
        Self {
            job_id: value.job_id,
            base_level: value.base_level,
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnhancementPreviewRequest {
    slot: u16,
    item_id: String,
    refine: u8,
    grade: u8,
    player: PlayerRequest,
    #[serde(default)]
    placement_mode: PlacementMode,
}
#[tauri::command]
pub fn equipment_enhancement_preview(
    state: State<'_, HostState>,
    request: EnhancementPreviewRequest,
) -> Result<EffectiveEnhancementView, String> {
    lock(&state.persistence)?.preview_enhancement_with_mode(
        request.slot,
        &request.item_id,
        request.refine,
        request.grade,
        request.player.into(),
        request.placement_mode,
    )
}
fn preset_store() -> Result<ro_host_core::preset_store::PresetStore, String> {
    ro_host_core::preset_store::PresetStore::beside_executable(
        &std::env::current_exe().map_err(|e| e.to_string())?,
    )
}
fn category_slot(kind: ro_core::core::io::category_preset::PresetKind) -> u16 {
    use ro_core::core::io::category_preset::PresetKind;
    match kind {
        PresetKind::Rune => 100,
        PresetKind::Pet => 101,
        PresetKind::Skill => 102,
    }
}
#[tauri::command]
pub async fn preset_list(slot: u16) -> Result<Vec<String>, String> {
    worker(move || preset_store()?.list(slot)).await
}
#[tauri::command]
pub async fn preset_delete(slot: u16, name: String) -> Result<(), String> {
    worker(move || preset_store()?.delete(slot, &name)).await
}
#[tauri::command]
pub async fn equipment_open(
    app: AppHandle,
    slot: u16,
    player: PlayerRequest,
    name: String,
) -> Result<Option<ro_host_core::preset_store::NamedEquipmentPreset>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let mode = player.placement_mode;
        let result = preset_store()?.open_equipment_with_mode(
            &persistence,
            slot,
            &name,
            player.into(),
            mode,
        )?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn category_preset_open(
    app: AppHandle,
    kind: ro_core::core::io::category_preset::PresetKind,
    name: String,
) -> Result<Option<ro_host_core::preset_store::NamedCategoryPreset>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let result =
            preset_store()?.open_category(&persistence, category_slot(kind), &name, kind)?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn category_preset_save(
    app: AppHandle,
    preset: ro_host_core::persistence::CategoryPresetDraft,
    suggested_name: Option<String>,
    replace: Option<bool>,
    legacy_name: Option<String>,
) -> Result<bool, String> {
    worker(move || {
        let state = app.state::<HostState>();
        use ro_host_core::persistence::CategoryPresetDraft;
        let slot = match &preset {
            CategoryPresetDraft::Rune(_) => 100,
            CategoryPresetDraft::Pet(_) => 101,
            CategoryPresetDraft::Skill(_) => 102,
        };
        preset_store()?.save_migrating(
            slot,
            suggested_name.as_deref().unwrap_or(""),
            replace.unwrap_or(false),
            legacy_name.as_deref(),
            |path| lock(&state.persistence)?.save_category_preset(path, &preset),
        )?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn equipment_save(
    app: AppHandle,
    slot: u16,
    piece: EquipmentDraft,
    player: PlayerRequest,
    suggested_name: Option<String>,
    replace: Option<bool>,
    legacy_name: Option<String>,
) -> Result<bool, String> {
    worker(move || {
        let state = app.state::<HostState>();
        preset_store()?.save_migrating(
            slot,
            suggested_name.as_deref().unwrap_or(""),
            replace.unwrap_or(false),
            legacy_name.as_deref(),
            |path| {
                let mode = player.placement_mode;
                lock(&state.persistence)?.save_equipment_for_player_with_mode(
                    path,
                    slot,
                    &piece,
                    player.into(),
                    mode,
                )
            },
        )?;
        Ok(true)
    })
    .await
}
