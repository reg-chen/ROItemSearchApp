//! Fixed DP endpoints and bounded response/cache/credential handling. No network
//! or filesystem authority is taken from the renderer.
use crate::{files::read_regular_bounded, persistence::write_selected};
use ro_core::monster::Monster;
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const RESPONSE_LIMIT: usize = 2 * 1024 * 1024;
const FIELDS: &[&str] = &[
    "id",
    "region",
    "name",
    "level",
    "vit",
    "int",
    "str",
    "luk",
    "def",
    "mDef",
    "res",
    "mRes",
    "elementLevel",
    "race",
    "size",
    "type",
    "element",
    "attackRange",
    "magicAttackRange",
];
pub fn canonical_id(id: &str) -> Result<u32, String> {
    let n = id.parse::<u32>().map_err(|_| "Invalid Divine Pride ID")?;
    if n == 0 || n.to_string() != id {
        return Err("Invalid Divine Pride ID".into());
    }
    Ok(n)
}
pub fn public_url(kind: &str, id: &str) -> Result<String, String> {
    let category = match kind {
        "equipment" | "card" | "enchant" | "attachment" | "pet" | "rune" | "item" => "item",
        "monster" => "monster",
        _ => return Err("Unsupported Divine Pride entry type".into()),
    };
    // Item IDs in the original files may exceed JS safe integer; use the exact
    // canonical u64 spelling rather than converting to a browser Number.
    let n = id.parse::<u64>().map_err(|_| "Invalid Divine Pride ID")?;
    if n == 0 || n.to_string() != id || (kind == "monster" && n > u64::from(u32::MAX)) {
        return Err("Invalid Divine Pride ID".into());
    }
    Ok(format!(
        "https://www.divine-pride.net/database/{category}/{n}"
    ))
}
pub fn checked_key(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.len() < 8 || key.len() > 1024 || key.chars().any(char::is_control) {
        return Err("Invalid Divine Pride API key".into());
    }
    Ok(key.to_owned())
}
pub fn key_from_config(path: &Path) -> Result<String, String> {
    let bytes =
        read_regular_bounded(path, 64 * 1024).map_err(|_| "Cannot read selected API config")?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid selected API config")?;
    checked_key(
        value["api_key"]
            .as_str()
            .ok_or("API key missing in selected config")?,
    )
}
pub fn api_path(id: u32, key: &str) -> String {
    let encoded = key
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect::<String>();
    format!("/api/database/Monster/{id}?apiKey={encoded}")
}
#[derive(Default)]
pub struct RateLimit {
    next: Option<Instant>,
    backoff: Option<Instant>,
}
impl RateLimit {
    pub fn begin(&mut self) -> Result<(), String> {
        let now = Instant::now();
        if let Some(until) = self.backoff.filter(|until| *until > now) {
            return Err(format!(
                "Divine Pride API 429; retry in {} seconds",
                until.duration_since(now).as_secs().saturating_add(1)
            ));
        }
        if let Some(wait) = self.next.and_then(|next| next.checked_duration_since(now)) {
            std::thread::sleep(wait);
        }
        self.next = Some(Instant::now() + Duration::from_millis(1100));
        Ok(())
    }
    pub fn limited(&mut self, seconds: Option<u64>) -> String {
        let seconds = seconds.unwrap_or(60).max(1);
        self.backoff = Instant::now()
            .checked_add(Duration::from_secs(seconds))
            .or_else(|| Instant::now().checked_add(Duration::from_secs(86400)));
        format!("Divine Pride API 429; retry after {seconds} seconds")
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonsterLookup {
    pub monster: Monster,
    pub source: &'static str,
    pub fetched_at: Option<u64>,
}
fn sanitize(value: &Value, id: u32, key: Option<&str>) -> Result<(Value, Monster), String> {
    if value.get("id").and_then(Value::as_u64) != Some(u64::from(id))
        || value.get("region").and_then(Value::as_str) != Some("twRO")
    {
        return Err("Divine Pride monster ID or region mismatch".into());
    }
    let mut map = Map::new();
    for field in FIELDS {
        let v = value
            .get(*field)
            .ok_or("Divine Pride monster data incomplete")?;
        if v.as_str()
            .is_some_and(|s| s.len() > 4096 || key.is_some_and(|k| s.contains(k)))
        {
            return Err("Invalid Divine Pride response field".into());
        }
        if !(v.is_string() || v.is_number()) {
            return Err("Divine Pride monster data incomplete".into());
        }
        map.insert((*field).into(), v.clone());
    }
    let data = Value::Object(map);
    let parsed = Monster::parse_complete_snapshot(&data, id).map_err(str::to_owned)?;
    Ok((data, parsed))
}
fn cache_path(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!("{id}.json"))
}
pub fn read_cache(dir: &Path, id: u32) -> Result<MonsterLookup, String> {
    let bytes = read_regular_bounded(&cache_path(dir, id), RESPONSE_LIMIT as u64)
        .map_err(|_| "No valid Divine Pride cached monster data")?;
    let v: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid Divine Pride cached monster data")?;
    let (_, monster) = sanitize(&v["data"], id, None)?;
    Ok(MonsterLookup {
        monster,
        source: "api_cache",
        fetched_at: v["fetched_at"].as_u64(),
    })
}
pub fn validate_and_cache(
    dir: &Path,
    id: u32,
    body: &[u8],
    key: &str,
) -> Result<MonsterLookup, String> {
    if body.len() > RESPONSE_LIMIT {
        return Err("Divine Pride response exceeds size limit".into());
    }
    let value: Value =
        serde_json::from_slice(body).map_err(|_| "Invalid Divine Pride JSON response")?;
    let (data, monster) = sanitize(&value, id, Some(key))?;
    let fetched_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs());
    // A cache write failure must not mutate existing source files or invalidate
    // a successful live response. Store only the fields needed by Core.
    if std::fs::create_dir_all(dir).is_ok()
        && std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir())
    {
        let value = serde_json::json!({"fetched_at":fetched_at,"data":data});
        if let Ok(bytes) = serde_json::to_vec(&value) {
            let _ = write_selected(&cache_path(dir, id), &["json"], &bytes, RESPONSE_LIMIT);
        }
    }
    Ok(MonsterLookup {
        monster,
        source: "api_live",
        fetched_at,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_urls_and_rate_limit() {
        assert_eq!(
            public_url("equipment", "24296").unwrap(),
            "https://www.divine-pride.net/database/item/24296"
        );
        assert_eq!(
            public_url("monster", "21064").unwrap(),
            "https://www.divine-pride.net/database/monster/21064"
        );
        assert!(public_url("monster", "../../a").is_err());
        assert!(public_url("file", "1").is_err());
        assert!(canonical_id("01").is_err());
        assert!(api_path(21064, "a+b &").ends_with("a%2Bb%20%26"));
        let mut limit = RateLimit::default();
        limit.begin().unwrap();
        limit.limited(Some(10));
        assert!(limit.begin().is_err());
    }
    #[test]
    fn strict_cache() {
        let dir = crate::files::test_dir("dp-cache");
        let mut data: Value =
            serde_json::from_slice(include_bytes!("../../../../data/monster/21064.json")).unwrap();
        data["api_key"] = Value::String("secret-credential".into());
        let body = serde_json::to_vec(&data).unwrap();
        let fresh = validate_and_cache(&dir, 21064, &body, "secret-credential").unwrap();
        assert_eq!(fresh.monster.monster_id, 21064);
        let cache = read_cache(&dir, 21064).unwrap();
        assert_eq!(cache.monster, fresh.monster);
        assert!(!std::fs::read_to_string(cache_path(&dir, 21064))
            .unwrap()
            .contains("secret-credential"));
        data["region"] = "kRO".into();
        assert!(validate_and_cache(
            &dir,
            21064,
            &serde_json::to_vec(&data).unwrap(),
            "secret-credential"
        )
        .is_err());
        assert_eq!(read_cache(&dir, 21064).unwrap().monster, fresh.monster);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
