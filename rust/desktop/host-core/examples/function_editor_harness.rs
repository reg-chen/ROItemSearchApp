//! Browser-QA bridge for the real portable function service, not a mock IPC.
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::function_catalog::{catalog, generate, preview, ArgumentInput};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data = std::env::args().nth(1).ok_or("expected data directory")?;
    let runtime = RuntimeCatalog::load_with_embedded_profiles(Path::new(&data))?;
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let message = serde_json::from_str::<Value>(&line?)?;
        let args = &message["args"];
        let output = match message["command"].as_str() {
            Some("function_catalog") => catalog(Some(&runtime.skills))
                .and_then(|value| serde_json::to_value(value).map_err(|e| e.to_string())),
            Some("function_generate") => (|| {
                let id = args["id"].as_str().ok_or("missing function id")?;
                let inputs = serde_json::from_value::<Vec<ArgumentInput>>(args["args"].clone())
                    .map_err(|error| error.to_string())?;
                let result = generate(Some(&runtime.skills), id, &inputs)?;
                serde_json::to_value(result).map_err(|error| error.to_string())
            })(),
            Some("function_preview") => match args["source"].as_str() {
                Some(source) => serde_json::to_value(preview(source)).map_err(|e| e.to_string()),
                None => Err("missing source".into()),
            },
            _ => Err("unsupported command".into()),
        };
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
