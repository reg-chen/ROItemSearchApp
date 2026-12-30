// Native startup benchmark; excludes the renderer and IPC.
use ro_host_core::startup::LoadedData;
use serde_json::json;
use std::{path::PathBuf, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let data = PathBuf::from(args.next().ok_or("data path")?).canonicalize()?;
    let overlay = PathBuf::from(
        args.next()
            .ok_or("isolated nonexistent skill overlay path")?,
    );
    if !overlay.is_absolute() || overlay.exists() || args.next().is_some() {
        return Err("expected an absolute nonexistent overlay path".into());
    }
    let start = Instant::now();
    let loaded = LoadedData::load(&data, overlay)?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{}",
        json!({
            "elapsed_ms":elapsed_ms,
            "fingerprint":loaded.runtime.source_fingerprint(),
            "legacy_error":loaded.legacy_error,
            "persistence_ready":loaded.persistence_catalogs.is_some(),
            "gaps":loaded.runtime.gaps,
            "skill_labels":loaded.runtime.skills.labels().len(),
            "monster_count":loaded.runtime.monsters.len(),
        })
    );
    Ok(())
}
