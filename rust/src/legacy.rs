//! Read legacy character JSON and encode the separate third-party ROC format.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{Map, Value};

type Object = Map<String, Value>;
const META: &str = "_roitemsearch_build";
const COMBAT: &str = "_roitemsearch_combat";
const SCHEMA: &str = "ROItemSearchApp.CharacterBuild";

#[derive(Debug)]
pub struct LegacyInput {
    pub source_version: u8,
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
        fields,
        combat,
    })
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
    fn roc_preserves_template_data_and_unicode() {
        let data = json!({"Equip":[{"name":"測試"}],"Status":{"STR":99},"extra":null});
        let output = encode_roc(data.as_object().unwrap()).unwrap();
        let bytes = STANDARD.decode(output).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), data);
    }
}
