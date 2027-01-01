//! External data formats and wire adapters; domain computation lives outside.
pub mod adapters;
pub mod bounded_file;
pub mod combat_fields;
pub mod custom_catalogs;
mod domain_loaders;
pub mod equipment_json;
pub mod legacy_json;
pub mod lua;
pub mod png;
pub mod png_chunks;
pub mod project_json;
pub mod roc;
pub mod rrf;
pub mod rulesets;
pub mod skill_allocation_json;

use legacy_json::{import_json, LegacyInput, META};
use serde_json::Value;

/// Dispatch standalone JSON and project PNG through the same version selection.
#[derive(Debug)]
pub enum ReadProject {
    Legacy(LegacyInput),
    // Keep the large native payload indirect; the common legacy dispatch
    // should not reserve its size in every enum value.
    Native(Box<project_json::NativeProject>),
}

pub fn read_project(bytes: &[u8]) -> Result<ReadProject, String> {
    let png;
    let input = if bytes.starts_with(png_chunks::SIGNATURE) {
        png = serde_json::to_vec(&png::read_project_png(bytes)?).map_err(|e| e.to_string())?;
        png.as_slice()
    } else {
        bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)
    };
    let payload: Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    if payload
        .get(META)
        .and_then(|m| m.get("version"))
        .and_then(Value::as_u64)
        == Some(3)
    {
        project_json::NativeProject::decode(input)
            .map(Box::new)
            .map(ReadProject::Native)
    } else {
        import_json(input).map(ReadProject::Legacy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    #[test]
    fn project_png_written_by_frozen_python_dispatches_to_legacy_reader() {
        let bytes = STANDARD
            .decode(
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/fixtures/legacy_project_png.b64"
                ))
                .trim(),
            )
            .unwrap();
        let ReadProject::Legacy(image) = read_project(&bytes).unwrap() else {
            panic!("expected legacy PNG");
        };
        let original = import_json(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/build.json"
        )))
        .unwrap();
        assert_eq!(image.source_version, original.source_version);
        assert_eq!(image.fields, original.fields);
        assert_eq!(image.combat, original.combat);
        assert_eq!(image.metadata, original.metadata);
        let unknown =
            import_json(br#"{"_roitemsearch_build":{"version":2,"newer_flag":true}}"#).unwrap();
        assert_eq!(unknown.metadata["newer_flag"], true);
    }
}
pub(crate) mod query_tables;
pub mod skill_cost_source;
pub mod skill_timing_source;

pub mod monster_navigation;
pub mod runtime_catalog;
pub mod source_snapshot;

pub mod catalog_search;
pub mod category_preset;
pub mod enchant_source;
pub mod item_info;
pub mod official_placement;
pub(crate) mod search_query;

pub mod item_sources;
