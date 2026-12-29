//! Fixed monster provider endpoints and bounded response/cache/credential handling. No network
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

/// The selected provider is a fixed native allowlist, never a renderer URL.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    DivinePride,
    #[serde(rename = "ragnaplace")]
    RagnaPlace,
}
impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::DivinePride => "Divine Pride",
            Self::RagnaPlace => "RagnaPlace",
        }
    }
    pub fn host(self) -> &'static str {
        match self {
            Self::DivinePride => "www.divine-pride.net",
            Self::RagnaPlace => "api.ragnaplace.com",
        }
    }
    pub fn credential_target(self) -> &'static str {
        match self {
            Self::DivinePride => "ROItemSearchApp/DivinePride",
            Self::RagnaPlace => "ROItemSearchApp/RagnaPlace",
        }
    }
    pub fn cache_dir(self, root: &Path) -> PathBuf {
        root.join(match self {
            Self::DivinePride => "monster-cache",
            Self::RagnaPlace => "monster-cache-ragnaplace-twro",
        })
    }
    pub fn request(self, id: u32, key: &str) -> (String, String) {
        match self {
            Self::DivinePride => (
                api_path(id, key),
                "Accept-Language: cn\r\nx-server: twRO\r\nAccept: application/json\r\n".into(),
            ),
            Self::RagnaPlace => (
                format!("/v1/twro/mob/{id}"),
                format!("x-api-key: {key}\r\nAccept: application/json\r\n"),
            ),
        }
    }
    pub fn checked_key(self, key: &str) -> Result<String, String> {
        let key = checked_key(key).map_err(|_| format!("Invalid {} API key", self.name()))?;
        if self == Self::RagnaPlace && !key.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
            return Err("Invalid RagnaPlace API key".into());
        }
        Ok(key)
    }
    pub fn public_url(self, kind: &str, id: &str) -> Result<String, String> {
        let dp = public_url(kind, id)?;
        match self {
            Self::DivinePride => Ok(dp),
            Self::RagnaPlace => Ok(format!(
                "https://ragnaplace.com/zh-t/ro/tw/{}/{id}",
                if kind == "monster" { "mob" } else { "item" }
            )),
        }
    }
    pub fn read_cache(self, root: &Path, id: u32) -> Result<MonsterLookup, String> {
        let mut result = read_cache_for(&self.cache_dir(root), id, self)?;
        if self == Self::RagnaPlace {
            // RagnaPlace allows temporary caching; do not retain stale data as live.
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| "Invalid clock")?
                .as_secs();
            if !result
                .fetched_at
                .is_some_and(|at| at <= now && now - at < 86400)
            {
                return Err("RagnaPlace cache expired".into());
            }
            result.source = "ragnaplace_cache";
        }
        Ok(result)
    }
    pub fn validate_and_cache(
        self,
        root: &Path,
        id: u32,
        body: &[u8],
        key: &str,
        local: Option<&Monster>,
    ) -> Result<MonsterLookup, String> {
        let dir = self.cache_dir(root);
        if body.len() > RESPONSE_LIMIT {
            return Err("Monster response exceeds size limit".into());
        }
        let raw: Value =
            serde_json::from_slice(body).map_err(|_| "Invalid monster JSON response")?;
        match self {
            Self::DivinePride => validate_and_cache_value(&dir, id, &raw, key, self, None),
            Self::RagnaPlace => {
                let (normalized, class_source) = normalize_ragnaplace(&raw, id, local)?;
                validate_and_cache_value(&dir, id, &normalized, key, self, class_source)
            }
        }
    }
    pub fn restore_selection(self, root: &Path) -> Self {
        read_regular_bounded(&root.join("monster-api-provider.json"), 128)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or(self)
    }
    pub fn save_selection(self, root: &Path) -> Result<(), String> {
        std::fs::create_dir_all(root).map_err(|_| "Cannot create preferences directory")?;
        write_selected(
            &root.join("monster-api-provider.json"),
            &["json"],
            &serde_json::to_vec(&self).map_err(|_| "Cannot encode provider")?,
            128,
        )
    }
}

/// RagnaPlace's scalar attack/magicAttack are base values, not the upper
/// endpoint of DP's damage range. Distance fields are never attack numbers.
/// A missing Class can only be resolved from explicit MVP evidence or a
/// matching already-loaded Taiwan snapshot, never from the creature's name.
fn normalize_ragnaplace(
    raw: &Value,
    id: u32,
    local: Option<&Monster>,
) -> Result<(Value, Option<&'static str>), String> {
    if raw["id"].as_u64() != Some(u64::from(id)) || raw["gatewayId"].as_str() != Some("twro") {
        return Err("RagnaPlace monster ID or gateway mismatch".into());
    }
    let stat = |key: &str| raw["stats"][key].clone();
    if !raw["class"].is_null() && !raw["class"].is_string() {
        return Err("RagnaPlace invalid class field".into());
    }
    let class = raw["class"]
        .as_str()
        .filter(|v| !v.trim().is_empty() && v.trim() != "-");
    let mvp = raw["modes"].as_array().is_some_and(|modes| {
        modes
            .iter()
            .any(|mode| mode.as_str().is_some_and(|v| v.eq_ignore_ascii_case("mvp")))
    }) || raw["drops"].as_array().is_some_and(|drops| {
        drops
            .iter()
            .any(|drop| drop["isMvpDrop"].as_bool() == Some(true))
    });
    let (class, class_source) = if let Some(class) = class {
        (class, None)
    } else if mvp {
        ("MVP", Some("mvp_evidence"))
    } else if let Some(local) = local.filter(|m| m.monster_id == i64::from(id)) {
        let class = match local.class_id {
            0 => "Normal",
            1 => "Boss",
            2 => "Guardian",
            _ => return Err("RagnaPlace class missing; local classification unavailable".into()),
        };
        (class, Some("local"))
    } else {
        return Err("RagnaPlace class missing; no verified Taiwan classification".into());
    };
    let normalized = serde_json::json!({
       "id":id,"region":"twRO","name":raw["name"],"level":raw["level"],
       "vit":stat("vit"),"int":stat("int"),"str":stat("str"),"luk":stat("luk"),
       "def":raw["def"],"mDef":raw["mdef"],"res":raw["resistance"],"mRes":raw["magicResistance"],
       "elementLevel":raw["elementLevel"],"race":raw["race"],"size":raw["size"],"type":class,"element":raw["element"],
       "attackRange":null,"magicAttackRange":null,"baseAttack":raw["attack"],"baseMagicAttack":raw["magicAttack"]
    });
    if class_source == Some("local") {
        let observed = Monster::parse_snapshot_with_optional_attack_ranges(&normalized, id)
            .map_err(str::to_owned)?;
        let known = local.ok_or("RagnaPlace class missing")?;
        // Validate the local class belongs to the same stat/version identity.
        // Neither a different region/gateway nor a changed monster is silently merged.
        let identity = |m: &Monster| {
            [
                m.monster_id,
                m.level,
                m.size_id,
                m.race_id,
                m.element_id,
                m.element_lv,
                m.def_before,
                m.def_after,
                m.mdef_before,
                m.mdef_after,
                m.res,
                m.mres,
                m.monster_f_atk,
                m.monster_f_matk,
                m.luck,
            ]
        };
        if identity(&observed) != identity(known) {
            return Err("RagnaPlace class missing; local Taiwan snapshot differs".into());
        }
    }
    Ok((normalized, class_source))
}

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
                "API 429; retry in {} seconds",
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
        format!("API 429; retry after {seconds} seconds")
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonsterLookup {
    pub monster: Monster,
    pub source: &'static str,
    pub fetched_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_source: Option<&'static str>,
}
fn sanitize(
    value: &Value,
    id: u32,
    key: Option<&str>,
    provider: Provider,
) -> Result<(Value, Monster), String> {
    if value.get("id").and_then(Value::as_u64) != Some(u64::from(id))
        || value.get("region").and_then(Value::as_str) != Some("twRO")
    {
        return Err("Monster snapshot ID or region mismatch".into());
    }
    let mut map = Map::new();
    let optional = provider == Provider::RagnaPlace;
    let fields = FIELDS.iter().copied().chain(
        optional
            .then_some(["baseAttack", "baseMagicAttack"])
            .into_iter()
            .flatten(),
    );
    for field in fields {
        let v = value
            .get(field)
            .ok_or_else(|| format!("Monster snapshot missing field: {field}"))?;
        if v.as_str()
            .is_some_and(|s| s.len() > 4096 || key.is_some_and(|k| s.contains(k)))
        {
            return Err("Invalid monster response field".into());
        }
        if !(v.is_string()
            || v.is_number()
            || optional
                && matches!(
                    field,
                    "attackRange" | "magicAttackRange" | "baseAttack" | "baseMagicAttack"
                )
                && v.is_null())
        {
            return Err(format!(
                "Monster snapshot missing or invalid field: {field}"
            ));
        }
        map.insert(field.into(), v.clone());
    }
    let data = Value::Object(map);
    let parsed = if optional {
        Monster::parse_snapshot_with_optional_attack_ranges(&data, id)
    } else {
        Monster::parse_complete_snapshot(&data, id)
    }
    .map_err(str::to_owned)?;
    Ok((data, parsed))
}
fn cache_path(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!("{id}.json"))
}
pub fn read_cache(dir: &Path, id: u32) -> Result<MonsterLookup, String> {
    read_cache_for(dir, id, Provider::DivinePride)
}
fn read_cache_for(dir: &Path, id: u32, provider: Provider) -> Result<MonsterLookup, String> {
    let bytes = read_regular_bounded(&cache_path(dir, id), RESPONSE_LIMIT as u64)
        .map_err(|_| "No valid cached monster data")?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid cached monster data")?;
    if provider == Provider::RagnaPlace && v["schema"].as_u64() != Some(2) {
        return Err("RagnaPlace cached snapshot requires refresh".into());
    }
    let (_, monster) = sanitize(&v["data"], id, None, provider)?;
    let class_source = match v["class_source"].as_str() {
        Some("local") => Some("local"),
        Some("mvp_evidence") => Some("mvp_evidence"),
        _ => None,
    };
    Ok(MonsterLookup {
        monster,
        source: "api_cache",
        fetched_at: v["fetched_at"].as_u64(),
        class_source,
    })
}
pub fn validate_and_cache(
    dir: &Path,
    id: u32,
    body: &[u8],
    key: &str,
) -> Result<MonsterLookup, String> {
    if body.len() > RESPONSE_LIMIT {
        return Err("Monster response exceeds size limit".into());
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| "Invalid monster JSON response")?;
    validate_and_cache_value(dir, id, &value, key, Provider::DivinePride, None)
}
fn validate_and_cache_value(
    dir: &Path,
    id: u32,
    value: &Value,
    key: &str,
    provider: Provider,
    class_source: Option<&'static str>,
) -> Result<MonsterLookup, String> {
    let (data, monster) = sanitize(value, id, Some(key), provider)?;
    let fetched_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs());
    // Store only whitelisted stats; no credentials, item drops, or untrusted strings.
    if std::fs::create_dir_all(dir).is_ok()
        && std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir())
    {
        let value = serde_json::json!({"schema":2,"fetched_at":fetched_at,"data":data,"class_source":class_source});
        if let Ok(bytes) = serde_json::to_vec(&value) {
            let _ = write_selected(&cache_path(dir, id), &["json"], &bytes, RESPONSE_LIMIT);
        }
    }
    Ok(MonsterLookup {
        monster,
        source: if provider == Provider::RagnaPlace {
            "ragnaplace_live"
        } else {
            "api_live"
        },
        fetched_at,
        class_source,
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
    fn provider_contract_separates_keys_caches_and_gateway() {
        let dir = crate::files::test_dir("monster-provider");
        let p = Provider::RagnaPlace;
        assert_eq!(p.request(1002, "test-only").0, "/v1/twro/mob/1002");
        assert!(p
            .request(1002, "test-only")
            .1
            .contains("x-api-key: test-only"));
        assert!(p.checked_key("test-only\r\nheader: bad").is_err());
        assert_eq!(
            p.public_url("monster", "1002").unwrap(),
            "https://ragnaplace.com/zh-t/ro/tw/mob/1002"
        );
        assert!(p.public_url("monster", "../x").is_err());
        p.save_selection(&dir).unwrap();
        assert_eq!(Provider::default().restore_selection(&dir), p);
        assert_eq!(serde_json::to_string(&p).unwrap(), "\"ragnaplace\"");
        assert_eq!(
            serde_json::from_str::<Provider>("\"ragnaplace\"").unwrap(),
            p
        );
        let mut sample = serde_json::json!({"id":1002,"gatewayId":"twro","name":"Poring","level":1,"element":"Water","elementLevel":1,"size":"Medium","race":"Plant","class":"Normal","def":0,"mdef":5,"attack":7,"magicAttack":1,"attackRange":99,"resistance":0,"magicResistance":0,"stats":{"str":1,"vit":1,"int":0,"luk":30}});
        let result = p
            .validate_and_cache(
                &dir,
                1002,
                &serde_json::to_vec(&sample).unwrap(),
                "test-only",
                None,
            )
            .unwrap();
        assert_eq!(result.source, "ragnaplace_live");
        assert_eq!(result.monster.monster_base_atk, Some(7));
        assert_eq!(result.monster.monster_c_atk, None);
        assert_eq!(result.monster.monster_base_matk, Some(1));
        assert_eq!(result.monster.monster_c_matk, None);
        assert_eq!(p.read_cache(&dir, 1002).unwrap().source, "ragnaplace_cache");
        assert!(Provider::DivinePride.read_cache(&dir, 1002).is_err());
        for (key, bad) in [
            ("gatewayId", Value::String("roztw".into())),
            ("resistance", Value::Null),
            ("class", Value::Null),
        ] {
            let original = sample[key].clone();
            sample[key] = bad;
            assert!(p
                .validate_and_cache(
                    &dir,
                    1002,
                    &serde_json::to_vec(&sample).unwrap(),
                    "test-only",
                    None,
                )
                .is_err());
            sample[key] = original;
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn ragna_lasgand_missing_class_uses_explicit_evidence_or_matching_local() {
        let dir = crate::files::test_dir("ragna-lasgand");
        let raw: Value =
            serde_json::from_slice(include_bytes!("../../../../data/monster/21981.json")).unwrap();
        let local = Monster::parse_complete_snapshot(&raw, 21981).unwrap();
        // RagnaPlace public twRO page 21981 reports these stats, but Class
        // is absent and its attack fields are scalar base values.
        let mut remote = serde_json::json!({"id":21981,"gatewayId":"twro","name":"終極拉斯甘德","level":215,"element":"Poison","elementLevel":4,"size":"Large","race":"Undead","class":null,"def":527,"mdef":286,"attack":20380,"magicAttack":7313,"resistance":424,"magicResistance":321,"stats":{"str":112,"vit":107,"int":112,"luk":107}});
        let p = Provider::RagnaPlace;
        assert!(p
            .validate_and_cache(
                &dir,
                21981,
                &serde_json::to_vec(&remote).unwrap(),
                "test-only",
                None
            )
            .is_err());
        let result = p
            .validate_and_cache(
                &dir,
                21981,
                &serde_json::to_vec(&remote).unwrap(),
                "test-only",
                Some(&local),
            )
            .unwrap();
        assert_eq!(result.monster.class_id, 1);
        assert_eq!(result.monster.monster_c_atk, None);
        assert_eq!(result.monster.monster_base_atk, Some(20380));
        assert_eq!(result.monster.monster_base_matk, Some(7313));
        assert_eq!(result.class_source, Some("local"));
        assert_eq!(
            p.read_cache(&dir, 21981).unwrap().class_source,
            Some("local")
        );
        remote["level"] = 216.into();
        assert!(p
            .validate_and_cache(
                &dir,
                21981,
                &serde_json::to_vec(&remote).unwrap(),
                "test-only",
                Some(&local)
            )
            .is_err());
        remote["level"] = 215.into();
        remote["drops"] = serde_json::json!([{"isMvpDrop":true}]);
        let m = p
            .validate_and_cache(
                &dir,
                21981,
                &serde_json::to_vec(&remote).unwrap(),
                "test-only",
                None,
            )
            .unwrap();
        assert_eq!(m.class_source, Some("mvp_evidence"));
        assert_eq!(m.monster.class_id, 1);
        assert_eq!(m.monster.monster_c_atk, None);
        std::fs::remove_dir_all(dir).unwrap();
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
