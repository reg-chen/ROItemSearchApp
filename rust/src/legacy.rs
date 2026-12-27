//! Read legacy character JSON and encode the separate third-party ROC format.
pub mod enchant_routes;
pub mod migrate;
pub mod names;
pub mod native;
pub mod plan;
pub mod png;
pub mod roc;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{Map, Value};

type Object = Map<String, Value>;
const META: &str = "_roitemsearch_build";
const COMBAT: &str = "_roitemsearch_combat";
const SCHEMA: &str = "ROItemSearchApp.CharacterBuild";

#[derive(Debug)]
pub struct LegacyInput {
    pub source_version: u8,
    pub metadata: Object,
    pub fields: Object,
    pub combat: Object,
}

fn object(value: Option<Value>, key: &str) -> Result<Object, String> {
    match value {
        None | Some(Value::Null) => Ok(Object::new()),
        Some(Value::Object(map)) => Ok(map),
        _ => Err(format!("{key} must be an object")),
    }
}

pub fn import_json(bytes: &[u8]) -> Result<LegacyInput, String> {
    let input = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let mut fields: Object = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    let metadata = object(fields.remove(META), META)?;
    let combat = object(fields.remove(COMBAT), COMBAT)?;
    match metadata.get("schema") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if s.is_empty() || s == SCHEMA => {}
        _ => return Err(format!("unsupported {META}.schema")),
    }
    let source_version = match metadata.get("version") {
        None | Some(Value::Null) => 0,
        Some(Value::String(s)) if s.is_empty() => 0,
        Some(v) => {
            let version = v.as_str().map(str::trim).unwrap_or_default();
            v.as_u64()
                .or_else(|| version.parse().ok())
                .filter(|n| *n <= 2)
                .ok_or_else(|| format!("unsupported {META}.version: {v}"))? as u8
        }
    };
    Ok(LegacyInput {
        source_version,
        metadata,
        fields,
        combat,
    })
}

/// Dispatch standalone JSON and project PNG through the same version selection.
#[derive(Debug)]
pub enum ReadProject {
    Legacy(LegacyInput),
    Native(native::NativeProject),
}

pub fn read_project(bytes: &[u8]) -> Result<ReadProject, String> {
    let png;
    let input = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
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
        native::NativeProject::decode(input).map(ReadProject::Native)
    } else {
        import_json(input).map(ReadProject::Legacy)
    }
}

/// Accept the third-party template after applying its equipment and status mappings.
pub fn encode_roc(mapped_template: &Object) -> Result<String, serde_json::Error> {
    serde_json::to_vec(mapped_template).map(|bytes| STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn import_old_versions_without_dropping_unknown_fields() {
        let sample = include_bytes!("../fixtures/build.json");
        let current = import_json(sample).unwrap();
        assert_eq!(current.source_version, 2);
        let flat = import_json(b"\xef\xbb\xbf{\"unknown\":42}").unwrap();
        assert_eq!(flat.source_version, 0);
        assert_eq!(flat.fields["unknown"], 42);
        let mut payload = json!({"_roitemsearch_build":{"version":"1"}});
        payload[COMBAT] = json!({"active":true});
        let old = import_json(payload.to_string().as_bytes()).unwrap();
        assert_eq!(old.source_version, 1);
        assert_eq!(old.combat["active"], true);
        payload[META]["version"] = json!(3);
        assert!(import_json(payload.to_string().as_bytes()).is_err());
        assert!(import_json(br#"{"_roitemsearch_combat":[]}"#).is_err());
    }

    #[test]
    fn project_png_written_by_frozen_python_dispatches_to_legacy_reader() {
        let bytes = STANDARD
            .decode(include_str!("../fixtures/legacy_project_png.b64").trim())
            .unwrap();
        let ReadProject::Legacy(image) = read_project(&bytes).unwrap() else {
            panic!("expected legacy PNG");
        };
        let original = import_json(include_bytes!("../fixtures/build.json")).unwrap();
        assert_eq!(image.source_version, original.source_version);
        assert_eq!(image.fields, original.fields);
        assert_eq!(image.combat, original.combat);
        assert_eq!(image.metadata, original.metadata);
        let unknown =
            import_json(br#"{"_roitemsearch_build":{"version":2,"newer_flag":true}}"#).unwrap();
        assert_eq!(unknown.metadata["newer_flag"], true);
    }

    #[test]
    fn roc_preserves_template_data_and_unicode() {
        let data = json!({"Equip":[{"name":"測試"}],"Status":{"STR":99},"extra":null});
        let output = encode_roc(data.as_object().unwrap()).unwrap();
        let bytes = STANDARD.decode(output).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), data);
    }
}
