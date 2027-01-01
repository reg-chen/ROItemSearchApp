//! Structured audit output for the data maintainer. No rule evaluation.
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use serde_json::json;
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let raw = args
        .next()
        .ok_or("usage: runtime_catalog_audit <client-data> <ruleset-data>")?;
    let profile = args.next().ok_or("missing ruleset-data")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let c = RuntimeCatalog::load(Path::new(&raw), Path::new(&profile))?;
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"schema_version":1,"counts":{
 "iteminfo":c.items.len(),"equipment":c.placements.catalog.equipment_count(),"cards":c.placements.catalog.card_count(),"exact_enchants":c.placements.catalog.enchant_count(),"slot_enchants":c.placements.catalog.slot_enchant_count(),"runes":c.runes.limits().len(),"job_trees":c.trees.job_ids().count(),"rejected_routes":c.placements.audit.rejected_route_count},"gaps":c.gaps}))?
    );
    Ok(())
}
