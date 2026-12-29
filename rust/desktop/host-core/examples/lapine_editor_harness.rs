//! Focused browser QA bridge for real Lapine metadata, preview and persistence.
//! The caller supplies a disposable overlay path; application IPC never accepts paths.
use ro_core::{core::io::runtime_catalog::RuntimeCatalog, core::tools::lapine::Profile};
use ro_host_core::catalog::CatalogService;
use serde_json::{json, Value};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let data = args.next().ok_or("expected data directory")?;
    let overlay = args.next().ok_or("expected disposable overlay path")?;
    let runtime = RuntimeCatalog::load_with_embedded_profiles(Path::new(&data))?;
    let mut service = CatalogService::load_with_runtime(Path::new(&data), &runtime)?;
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let message = serde_json::from_str::<Value>(&line?)?;
        let args = &message["args"];
        let output = (|| -> Result<Value, String> {
            let target = args["targetId"].as_str().ok_or("missing target")?;
            let route = args["routeId"].as_str().ok_or("missing route")?;
            let profile = || {
                serde_json::from_value::<Profile>(args["profile"].clone())
                    .map_err(|e| e.to_string())
            };
            match message["command"].as_str() {
                Some("lapine_profile") => {
                    serde_json::to_value(service.lapine_profile(target, route)?)
                        .map_err(|e| e.to_string())
                }
                Some("probability_preview") => {
                    let key = service.lapine_profile(target, route)?.key;
                    if args["key"].as_str() != Some(&key) {
                        return Err("profile route has changed".into());
                    }
                    serde_json::to_value(service.probability_preview(&profile()?)?)
                        .map_err(|e| e.to_string())
                }
                Some("lapine_save") => {
                    let key = args["key"].as_str().ok_or("missing key")?;
                    let confirm = args["confirmOverflow"]
                        .as_bool()
                        .ok_or("missing confirmation")?;
                    serde_json::to_value(service.update_probability_profile(
                        Path::new(&overlay),
                        target,
                        route,
                        key,
                        profile()?,
                        confirm,
                    )?)
                    .map_err(|e| e.to_string())
                }
                Some("lapine_reload") => {
                    service.load_probability_overlay(Path::new(&overlay))?;
                    serde_json::to_value(service.lapine_profile(target, route)?)
                        .map_err(|e| e.to_string())
                }
                _ => Err("unsupported command".into()),
            }
        })();
        writeln!(
            stdout,
            "{}",
            match output {
                Ok(value) => json!({"ok":value}),
                Err(error) => json!({"error":error}),
            }
        )?;
        stdout.flush()?;
    }
    Ok(())
}
