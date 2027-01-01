//! Native replay and layer timing probe. Its stdout contains private replay data.
//! Invoke through compare-rrf-probe.py; do not save or distribute raw output.
use ro_core::core::{
    io::{
        adapters::rrf_project, rrf, runtime_catalog::RuntimeCatalog,
        source_snapshot::SourceSnapshot,
    },
    tools::replay::viewer::{Chart, Options, Query, Tab},
};
use ro_host_core::{
    persistence::Persistence, replay::ReplayService, startup::LoadedData, status_projection,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};

fn timed<T>(t: &mut BTreeMap<String, Vec<f64>>, name: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let value = f();
    t.entry(name.into())
        .or_default()
        .push(start.elapsed().as_secs_f64() * 1000.0);
    value
}
fn result<T: Serialize, E: ToString>(v: Result<T, E>) -> Value {
    match v {
        Ok(v) => json!({"ok":v}),
        Err(e) => json!({"error":e.to_string()}),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    assert!(
        args.len() >= 3,
        "data dir, nonexistent overlay path, one or more private RRF paths"
    );
    let root = args[0].canonicalize()?;
    let mut startup = BTreeMap::new();
    for _ in 0..3 {
        let source = timed(&mut startup, "source_capture", || {
            SourceSnapshot::capture(&root)
        })?;
        let runtime = timed(&mut startup, "runtime_assembly", || {
            RuntimeCatalog::load_snapshot_with_embedded_profiles(&source)
        })?;
        std::hint::black_box(runtime);
    }
    let data = timed(&mut startup, "host_load", || {
        LoadedData::load(&root, args[1].clone())
    })?;
    let runtime = data.runtime;
    let skills = data.skills;
    let mut persistence = Persistence::new(data.persistence_catalogs);
    persistence.replace_runtime(Some(runtime.clone()));
    let mut cases = Vec::new();
    for path in &args[2..] {
        let mut timings = BTreeMap::new();
        let mut output = Value::Null;
        for repeat in 0..5 {
            let bytes = timed(&mut timings, "file_read", || std::fs::read(path))?;
            let replay = timed(&mut timings, "rrf_decode", || rrf::read(&bytes))
                .map_err(|e| e.to_string())?;
            let observed = timed(&mut timings, "observe", || rrf::import::observe(&replay));
            let observed_value = serde_json::to_value(&observed)?;
            let translation = timed(&mut timings, "rrf_to_project", || {
                rrf_project::from_observations(&runtime, observed)
            });
            let translation_value = match translation {
                Ok(v) => json!({"project":v.project,"warnings":v.warnings}),
                Err(e) => json!({"error":e}),
            };
            let mut service = ReplayService::default();
            let meta = timed(&mut timings, "viewer_open", || service.open(path))?;
            let mut views = Vec::new();
            for (tab, chart) in [
                (Tab::Statistics, Chart::Total),
                (Tab::Statistics, Chart::Line),
                (Tab::Statistics, Chart::Stacked),
                (Tab::Statistics, Chart::Stairs),
                (Tab::History, Chart::Total),
                (Tab::Drops, Chart::Total),
                (Tab::Death, Chart::Total),
                (Tab::Packets, Chart::Total),
            ] {
                let mut q = Query {
                    file: meta.id.clone(),
                    tab,
                    chart,
                    source: None,
                    target: None,
                    start_ms: None,
                    end_ms: None,
                    cursor_ms: None,
                    page: 0,
                    page_size: 1000,
                    options: Options {
                        abilities: true,
                        zero_damage: true,
                        status: true,
                        state_change: true,
                        packets: true,
                        ..Options::default()
                    },
                };
                let mut pages = Vec::new();
                loop {
                    let v = timed(&mut timings, "viewer_query", || {
                        service.query_with_skills(&q, Some(&runtime.skills))
                    });
                    let next = v.as_ref().is_ok_and(|view| view.has_next);
                    pages.push(result(v));
                    if !next {
                        break;
                    }
                    q.page += 1;
                    if q.page > 1000 {
                        return Err("unexpected replay page count".into());
                    }
                }
                views.push(
                    json!({"tab":format!("{tab:?}"),"chart":format!("{chart:?}"),"pages":pages}),
                );
            }
            let mut details = Vec::new();
            for packet in replay.packets.iter().take(3) {
                details.push(result(service.packet_detail_with_skills(
                    &meta.id,
                    &packet.index.to_string(),
                    Some(&runtime.skills),
                )));
            }
            let imported = timed(&mut timings, "host_import", || {
                persistence.import_replay(path)
            });
            let mut import_value = Value::Null;
            let mut pre_review = Value::Null;
            let mut post_review = Value::Null;
            let mut calculation = Value::Null;
            let mut reviewed = false;
            let mut review_error = None;
            if let Ok(imported) = imported {
                let id = imported.session.id.clone();
                let draft = imported.session.draft.clone();
                import_value = serde_json::to_value(&imported)?;
                import_value["session"]
                    .as_object_mut()
                    .unwrap()
                    .remove("id");
                let projection = timed(&mut timings, "host_projection_pre_review", || {
                    status_projection::project_live(&persistence, Some(&id), &draft, skills.rules())
                });
                pre_review = timed(&mut timings, "serialize_pre_review", || result(projection));
                if imported.session.rrf_review_pending {
                    // Isolated test session: verify behavior after simulated explicit acceptance.
                    // The source file is never written and this is not user approval.
                    match persistence.acknowledge_rrf_review(&id, &draft) {
                        Ok(()) => reviewed = true,
                        Err(e) => review_error = Some(e),
                    }
                }
                let native = persistence.calculation_snapshot(&id)?;
                let core = timed(&mut timings, "core_calculation", || {
                    runtime.calculate_project(native, None, skills.rules(), true)
                });
                calculation = match core {
                    Ok(v) => {
                        json!({"totals":v.calculation.skills.iter().map(|s|json!([s.damage.total_damage_min.to_string(),s.damage.total_damage.to_string()])).collect::<Vec<_>>(),"stats":v.calculation.character.effects.character.final_stats.total.0.map(|n|n.to_string())})
                    }
                    Err(e) => json!({"error":e.to_string()}),
                };
                let projection = timed(&mut timings, "host_projection", || {
                    status_projection::project_live(&persistence, Some(&id), &draft, skills.rules())
                });
                post_review = timed(&mut timings, "serialize_projection", || result(projection));
                persistence.release(&id);
            } else if let Err(error) = imported {
                import_value = json!({"error":error});
            }
            if repeat == 0 {
                output = json!({"snapshot":replay,"observed":observed_value,"translation":translation_value,"meta":meta,"views":views,"details":details,"imported":import_value,"pre_review":pre_review,"simulated_review":reviewed,"review_error":review_error,"post_review":post_review,"core":calculation});
            }
        }
        cases.push(json!({"file":path.file_name().unwrap().to_string_lossy(),"timings":timings,"output":output}));
    }
    println!(
        "{}",
        serde_json::to_string(&json!({"startup":startup,"cases":cases}))?
    );
    Ok(())
}
