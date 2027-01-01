//! Fixed monster provider endpoints and bounded response/cache/credential handling. No network
//! or filesystem authority is taken from the renderer.
use crate::{
    files::read_regular_bounded,
    io_paths::AppDataFile,
    persistence::{write_selected, write_selected_guarded},
};
use ro_core::{
    core::{
        entities::build::{parse_official_id, parse_official_u32},
        io::source_snapshot::{monster_snapshot_path, MONSTER_SNAPSHOT_DIR},
    },
    monster::Monster,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const RESPONSE_LIMIT: usize = 2 * 1024 * 1024;
const TEMPORARY_CACHE_TTL: u64 = 24 * 60 * 60;
const CACHE_SWEEP_MAX_ENTRIES: usize = 512;
const CACHE_SWEEP_MAX_BYTES: u64 = 8 * 1024 * 1024;

// Native window save confirmation and provider/drop requests use different
// service locks. Serialize temporary-cache file operations across those paths;
// this lock owns no application state and is never held over network IO.
static TEMPORARY_CACHE_IO: Mutex<()> = Mutex::new(());
fn temporary_cache_guard(provider: Provider) -> Option<MutexGuard<'static, ()>> {
    (provider == Provider::RagnaPlace).then(|| {
        TEMPORARY_CACHE_IO
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    })
}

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
    fn cache_dir_name(self) -> &'static str {
        match self {
            Self::DivinePride => "monster-cache",
            Self::RagnaPlace => "monster-cache-ragnaplace-twro",
        }
    }
    pub fn cache_dir(self, root: &Path) -> PathBuf {
        root.join(self.cache_dir_name())
    }
    /// Resolve named candidates from the same bounded, validated provider cache.
    pub fn cached_monster_names(self, root: &Path) -> BTreeMap<u32, CachedMonsterName> {
        let Ok(root) = root.canonicalize() else {
            return BTreeMap::new();
        };
        let Ok(dir) = checked_monster_dir(&root, self.cache_dir_name(), false) else {
            return BTreeMap::new();
        };
        scan_monster_names(&dir, |id| self.read_cache(&root, id))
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
        let (category, n) = public_entry(kind, id)?;
        Ok(match self {
            Self::DivinePride => format!("https://www.divine-pride.net/database/{category}/{n}"),
            Self::RagnaPlace => format!(
                "https://ragnaplace.com/zh-t/ro/tw/{}/{n}",
                if category == "monster" { "mob" } else { "item" }
            ),
        })
    }
    pub fn read_cache(self, root: &Path, id: u32) -> Result<MonsterLookup, String> {
        let _guard = temporary_cache_guard(self);
        let dir = if self == Self::RagnaPlace {
            checked_monster_dir(root, self.cache_dir_name(), false)
                .map_err(|_| "No valid cached monster data")?
        } else {
            self.cache_dir(root)
        };
        let path = monster_snapshot_path(&dir, id);
        let bytes = read_regular_bounded(&path, RESPONSE_LIMIT as u64)
            .map_err(|_| "No valid cached monster data")?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid cached monster data")?;
        let mut result = decode_cache_snapshot(&value, id, self)?;
        if self == Self::RagnaPlace {
            let now = now_seconds()?;
            if !result
                .fetched_at
                .is_some_and(|at| cache_timestamp_valid(at, now))
            {
                if snapshot_expired(&value, now) {
                    remove_unchanged_cache(&path, &bytes);
                }
                return Err("RagnaPlace cache expired".into());
            }
            result.source = "ragnaplace_cache";
        }
        Ok(result)
    }
    /// Same fallback used by explicit lookups and the main view's uncached name queries.
    pub fn offline_lookup(
        self,
        cache_root: Option<&Path>,
        data_root: Option<&Path>,
        id: u32,
    ) -> Option<MonsterLookup> {
        if self == Self::DivinePride {
            if let Some(saved) = data_root.and_then(|root| read_local_monster(root, id).ok()) {
                return Some(saved);
            }
        }
        cache_root.and_then(|root| self.read_cache(root, id).ok())
    }
    pub fn validate_response(
        self,
        id: u32,
        body: &[u8],
        key: &str,
        local: Option<&Monster>,
    ) -> Result<MonsterLookup, String> {
        if body.len() > RESPONSE_LIMIT {
            return Err("Monster response exceeds size limit".into());
        }
        let raw: Value =
            serde_json::from_slice(body).map_err(|_| "Invalid monster JSON response")?;
        match self {
            Self::DivinePride => validated_response(id, &raw, key, self, None),
            Self::RagnaPlace => {
                let (normalized, class_source) = normalize_ragnaplace(&raw, id, local)?;
                validated_response(id, &normalized, key, self, class_source)
            }
        }
    }
    pub fn inspect_response(
        self,
        id: u32,
        body: &[u8],
        key: &str,
        local: Option<&Monster>,
    ) -> Result<MonsterLookupOutcome, String> {
        match self.validate_response(id, body, key, local) {
            Ok(result) => Ok(MonsterLookupOutcome::Full(Box::new(result))),
            Err(reason) => {
                if body.len() > RESPONSE_LIMIT {
                    return Err(reason);
                }
                let raw: Value = serde_json::from_slice(body).map_err(|_| reason.clone())?;
                partial_response(self, id, &raw, key, reason).map(MonsterLookupOutcome::Partial)
            }
        }
    }
    pub fn validate_and_cache(
        self,
        root: &Path,
        id: u32,
        body: &[u8],
        key: &str,
        local: Option<&Monster>,
    ) -> Result<MonsterLookup, String> {
        let result = self.validate_response(id, body, key, local)?;
        let _guard = temporary_cache_guard(self);
        cache_response(&self.cache_dir(root), id, &result);
        Ok(result)
    }
    pub fn restore_selection(self, root: &Path) -> Self {
        read_regular_bounded(&AppDataFile::MonsterApiProvider.resolve(root), 128)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or(self)
    }
    pub fn save_selection(self, root: &Path) -> Result<(), String> {
        std::fs::create_dir_all(root).map_err(|_| "Cannot create preferences directory")?;
        write_selected(
            &AppDataFile::MonsterApiProvider.resolve(root),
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
    let mut normalized = serde_json::json!({
       "id":id,"region":"twRO","name":raw["name"],"level":raw["level"],
       "vit":stat("vit"),"int":stat("int"),"str":stat("str"),"luk":stat("luk"),
       "def":raw["def"],"mDef":raw["mdef"],"res":raw["resistance"],"mRes":raw["magicResistance"],
       "elementLevel":raw["elementLevel"],"race":raw["race"],"size":raw["size"],"type":class,"element":raw["element"],
       "attackRange":null,"magicAttackRange":null,"baseAttack":raw["attack"],"baseMagicAttack":raw["magicAttack"]
    });
    for field in ["agi", "hit", "flee", "criticalHit", "health"] {
        if let Some(value) = raw
            .get(field)
            .or_else(|| raw["stats"].get(field))
            .filter(|v| v.as_u64().is_some())
        {
            normalized[field] = value.clone();
        }
    }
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
    parse_official_u32(id)
        .map(|n| n.get())
        .ok_or_else(|| "Invalid Divine Pride ID".into())
}
fn public_entry(kind: &str, id: &str) -> Result<(&'static str, u64), String> {
    let category = match kind {
        "equipment" | "card" | "enchant" | "attachment" | "pet" | "rune" | "item" => "item",
        "monster" => "monster",
        _ => return Err("Unsupported Divine Pride entry type".into()),
    };
    let n = if category == "monster" {
        u64::from(canonical_id(id)?)
    } else {
        parse_official_id(id)
            .ok_or("Invalid Divine Pride ID")?
            .get()
    };
    Ok((category, n))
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
    #[serde(skip_serializing)]
    pub native_data: Option<Value>,
}
#[derive(Serialize)]
#[serde(untagged)]
pub enum MonsterLookupOutcome {
    Full(Box<MonsterLookup>),
    Partial(PartialMonsterLookup),
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialMonsterLookup {
    pub partial: Map<String, Value>,
    pub reason: String,
    pub source: &'static str,
}
fn partial_response(
    provider: Provider,
    id: u32,
    raw: &Value,
    key: &str,
    reason: String,
) -> Result<PartialMonsterLookup, String> {
    let identity = raw["id"].as_u64() == Some(u64::from(id))
        && match provider {
            Provider::DivinePride => raw["region"].as_str() == Some("twRO"),
            Provider::RagnaPlace => raw["gatewayId"].as_str() == Some("twro"),
        };
    let name = raw["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty() && n.len() <= 4096 && !n.contains(key));
    if !identity || name.is_none() {
        return Err(reason);
    }
    let mut partial = Map::new();
    partial.insert("monster_id".into(), Value::from(id));
    partial.insert("name".into(), Value::from(name.unwrap_or_default()));
    let ragna = provider == Provider::RagnaPlace;
    let field = |dp: &str, rp: &str| raw.get(if ragna { rp } else { dp });
    for (out, dp, rp) in [
        ("level", "level", "level"),
        ("def_after", "def", "def"),
        ("mdef_after", "mDef", "mdef"),
        ("res", "res", "resistance"),
        ("mres", "mRes", "magicResistance"),
        ("element_lv", "elementLevel", "elementLevel"),
        ("monster_base_atk", "baseAttack", "attack"),
        ("monster_base_matk", "baseMagicAttack", "magicAttack"),
        ("hit", "hit", "hit"),
        ("flee", "flee", "flee"),
    ] {
        if let Some(v) = field(dp, rp).and_then(Value::as_u64) {
            partial.insert(out.into(), Value::from(v));
        }
    }
    for (out, group, dp, rp) in [
        ("size_id", "size", "size", "size"),
        ("race_id", "race", "race", "race"),
        ("class_id", "class", "type", "class"),
        ("element_id", "element", "element", "element"),
    ] {
        if let Some(v) = field(dp, rp)
            .and_then(Value::as_str)
            .filter(|v| !v.contains(key))
        {
            let v = if group == "element" {
                v.split_whitespace().next().unwrap_or_default()
            } else {
                v
            };
            if let Some(code) = Monster::known_category(group, v) {
                partial.insert(out.into(), Value::from(code));
            }
        }
    }
    let stats = if ragna { &raw["stats"] } else { raw };
    for k in ["str", "agi", "vit", "int", "dex", "luk"] {
        if let Some(n) = stats[k].as_u64().filter(|n| *n <= 1_000_000) {
            partial.insert(k.into(), Value::from(n));
            if k == "luk" {
                partial.insert("monster_LUK".into(), Value::from(n * 10));
            }
        }
    }
    Ok(PartialMonsterLookup {
        partial,
        reason,
        source: if ragna { "ragnaplace_live" } else { "api_live" },
    })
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
    for field in ["luk", "agi", "hit", "flee", "criticalHit", "hp", "health"] {
        if let Some(v) = value.get(field).filter(|v| v.as_u64().is_some()) {
            map.insert(field.into(), v.clone());
        }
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
fn decode_cache_snapshot(v: &Value, id: u32, provider: Provider) -> Result<MonsterLookup, String> {
    if provider == Provider::RagnaPlace && v["schema"].as_u64() != Some(2) {
        return Err("RagnaPlace cached snapshot requires refresh".into());
    }
    let (data, monster) = sanitize(&v["data"], id, None, provider)?;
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
        native_data: Some(data),
    })
}
fn validated_response(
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
    Ok(MonsterLookup {
        monster,
        source: if provider == Provider::RagnaPlace {
            "ragnaplace_live"
        } else {
            "api_live"
        },
        fetched_at,
        class_source,
        native_data: Some(data),
    })
}
fn cache_value(result: &MonsterLookup) -> Option<Value> {
    Some(
        serde_json::json!({"schema":2,"fetched_at":result.fetched_at,"data":result.native_data.as_ref()?,"class_source":result.class_source}),
    )
}
fn cache_response(dir: &Path, id: u32, result: &MonsterLookup) {
    if std::fs::create_dir_all(dir).is_ok()
        && std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir())
    {
        if let Some(value) = cache_value(result) {
            if let Ok(bytes) = serde_json::to_vec(&value) {
                let _ = write_selected(
                    &monster_snapshot_path(dir, id),
                    &["json"],
                    &bytes,
                    RESPONSE_LIMIT,
                );
            }
        }
    }
}

/// A fixed native directory and canonical numeric ID. The previous bytes are
/// retained until confirmation, preventing a concurrent external edit from
/// being silently overwritten. RagnaPlace remains in its expiring cache.
pub struct PreparedMonsterJson {
    path: PathBuf,
    bytes: Vec<u8>,
    previous: Option<Vec<u8>>,
}
fn checked_monster_dir(root: &Path, name: &str, create: bool) -> Result<PathBuf, String> {
    let root = root
        .canonicalize()
        .map_err(|_| "Monster data directory unavailable")?;
    let dir = root.join(name);
    if create && !dir.exists() {
        match std::fs::create_dir(&dir) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(format!("Cannot create monster data directory: {e}")),
        }
    }
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir())
        || dir.canonicalize().ok().as_deref() != Some(dir.as_path())
    {
        return Err("Invalid monster data directory".into());
    }
    Ok(dir)
}
fn cache_timestamp_valid(at: u64, now: u64) -> bool {
    now.checked_sub(at)
        .is_some_and(|age| age < TEMPORARY_CACHE_TTL)
}
fn cache_timestamp_expired(at: u64, now: u64) -> bool {
    now.checked_sub(at)
        .is_some_and(|age| age >= TEMPORARY_CACHE_TTL)
}
fn snapshot_expired(value: &Value, now: u64) -> bool {
    // Only an envelope actually written by this cache may be deleted. Leave
    // unknown/legacy formats, future timestamps and malformed JSON untouched.
    value.as_object().is_some_and(|fields| {
        fields.len() == 4
            && ["schema", "fetched_at", "data", "class_source"]
                .iter()
                .all(|field| fields.contains_key(*field))
    }) && value["schema"].as_u64() == Some(2)
        && value["fetched_at"]
            .as_u64()
            .is_some_and(|at| cache_timestamp_expired(at, now))
}
fn remove_unchanged_cache(path: &Path, original: &[u8]) -> bool {
    // Callers validated the provider/schema/path under the temporary-cache
    // lock. A changed file (including an external refresh) is not our target.
    if !path.parent().is_some_and(|dir| {
        std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_dir())
            && dir.canonicalize().ok().as_deref() == Some(dir)
    }) || !read_regular_bounded(path, RESPONSE_LIMIT as u64).is_ok_and(|bytes| bytes == original)
    {
        return false;
    }
    std::fs::remove_file(path).is_ok()
}

/// Name-only index entries retain provider expiry without retaining combat data.
#[derive(Debug, PartialEq, Eq)]
pub struct CachedMonsterName {
    pub name: String,
    fetched_at: Option<u64>,
}
impl CachedMonsterName {
    pub fn current_name(&self, now: Option<u64>) -> Option<&str> {
        if let Some(at) = self.fetched_at {
            if !now.is_some_and(|n| cache_timestamp_valid(at, n)) {
                return None;
            }
        }
        Some(&self.name)
    }
    pub(crate) fn from_lookup(result: MonsterLookup) -> Self {
        Self {
            fetched_at: if result.source == "ragnaplace_cache" {
                result.fetched_at
            } else {
                None
            },
            name: result.monster.name,
        }
    }
}

fn snapshot_file_id(name: &std::ffi::OsStr) -> Option<u32> {
    canonical_id(name.to_str()?.strip_suffix(".json")?).ok()
}

/// The window is not a filesystem reader. Both official snapshots and
/// provider caches enumerate only direct, canonical numeric JSON identities,
/// then use their original validated reader (including provider expiry).
fn scan_monster_names(
    directory: &Path,
    mut read: impl FnMut(u32) -> Result<MonsterLookup, String>,
) -> BTreeMap<u32, CachedMonsterName> {
    let mut result = BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(directory) {
        for entry in entries.flatten().take(512) {
            let Some(id) = snapshot_file_id(&entry.file_name()) else {
                continue;
            };
            if let Ok(monster) = read(id) {
                result.insert(id, CachedMonsterName::from_lookup(monster));
            }
        }
    }
    result
}

pub fn local_monster_names(root: &Path) -> BTreeMap<u32, CachedMonsterName> {
    let Ok(dir) = checked_monster_dir(root, MONSTER_SNAPSHOT_DIR, false) else {
        return BTreeMap::new();
    };
    scan_monster_names(&dir, |id| read_local_monster(root, id))
}

pub fn read_local_monster(root: &Path, id: u32) -> Result<MonsterLookup, String> {
    let dir = checked_monster_dir(root, MONSTER_SNAPSHOT_DIR, false)?;
    let bytes = read_regular_bounded(&monster_snapshot_path(&dir, id), RESPONSE_LIMIT as u64)?;
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid local monster JSON")?;
    let monster = Monster::parse_complete_snapshot(&raw, id).map_err(str::to_owned)?;
    Ok(MonsterLookup {
        monster,
        source: "local",
        fetched_at: None,
        class_source: None,
        native_data: None,
    })
}
impl PreparedMonsterJson {
    pub fn prepare(root: &Path, result: &MonsterLookup) -> Result<Self, String> {
        let id = u32::try_from(result.monster.monster_id).map_err(|_| "Invalid monster ID")?;
        if id == 0 {
            return Err("Invalid monster ID".into());
        }
        let (dir_name, value) = match result.source {
            "api_live" => (MONSTER_SNAPSHOT_DIR, result.native_data.as_ref().cloned()),
            "ragnaplace_live" => (Provider::RagnaPlace.cache_dir_name(), cache_value(result)),
            _ => return Err("No new API snapshot to save".into()),
        };
        let mut value = value.ok_or("Missing validated monster data")?;
        let _guard = temporary_cache_guard(if result.source == "ragnaplace_live" {
            Provider::RagnaPlace
        } else {
            Provider::DivinePride
        });
        let dir = checked_monster_dir(root, dir_name, true)?;
        let path = monster_snapshot_path(&dir, id);
        let previous = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_file() => {
                Some(read_regular_bounded(&path, RESPONSE_LIMIT as u64)?)
            }
            Ok(_) => return Err("Invalid monster JSON destination".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Cannot inspect monster JSON: {e}")),
        };
        if result.source == "api_live" {
            if let Some(old) = previous
                .as_ref()
                .and_then(|b| serde_json::from_slice::<Value>(b).ok())
            {
                if old["id"].as_u64() == Some(u64::from(id))
                    && old["region"].as_str() == Some("twRO")
                {
                    for field in [
                        "drops",
                        "mvpDrops",
                        "mapSpecificDrops",
                        "dropVersions",
                        "mvpDropVersions",
                        "mapDropVersions",
                    ] {
                        if let Some(v) = old.get(field) {
                            value[field] = v.clone();
                        }
                    }
                }
            }
        }
        let bytes = serde_json::to_vec_pretty(&value).map_err(|_| "Cannot encode monster JSON")?;
        Ok(Self {
            path,
            bytes,
            previous,
        })
    }
    pub fn requires_confirmation(&self) -> bool {
        self.previous.is_some()
    }
    pub fn commit(self) -> Result<(), String> {
        let root = self
            .path
            .parent()
            .and_then(Path::parent)
            .ok_or("Invalid monster file location")?;
        let dir_name = self
            .path
            .parent()
            .and_then(Path::file_name)
            .and_then(|p| p.to_str())
            .ok_or("Invalid monster directory")?;
        let _guard = temporary_cache_guard(if dir_name == Provider::RagnaPlace.cache_dir_name() {
            Provider::RagnaPlace
        } else {
            Provider::DivinePride
        });
        if checked_monster_dir(root, dir_name, false)?
            != self.path.parent().ok_or("Invalid monster directory")?
        {
            return Err("Monster directory changed".into());
        }
        write_selected_guarded(
            &self.path,
            &["json"],
            &self.bytes,
            RESPONSE_LIMIT,
            self.previous.as_deref(),
            self.previous.is_none(),
        )
    }
}

use ro_core::core::tools::monster_drops::{DropProvider, DropReport};

impl From<Provider> for DropProvider {
    fn from(provider: Provider) -> Self {
        match provider {
            Provider::DivinePride => Self::DivinePride,
            Provider::RagnaPlace => Self::Ragnaplace,
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DropLookup {
    pub report: DropReport,
    pub source: &'static str,
    pub fetched_at: Option<u64>,
    pub save_error: Option<String>,
}
#[derive(serde::Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CachedDrops {
    schema_version: u32,
    fetched_at: u64,
    report: DropReport,
}
fn drop_dir(provider: Provider) -> &'static str {
    match provider {
        Provider::DivinePride => "monster-drop-cache",
        Provider::RagnaPlace => "monster-drop-cache-ragnaplace-twro",
    }
}
fn now_seconds() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| "Invalid clock".into())
}
/// Best-effort maintenance of application-owned temporary RagnaPlace caches.
/// A bounded sweep is called once on application startup, even when DP is
/// selected. Further expired entries are removed on access. Never scan the
/// selected data root, other providers' caches, or descend into subdirectories.
pub fn prune_expired_ragnaplace_cache(root: &Path) -> usize {
    now_seconds().map_or(0, |now| prune_expired_ragnaplace_cache_at(root, now))
}
fn prune_expired_ragnaplace_cache_at(root: &Path, now: u64) -> usize {
    let provider = Provider::RagnaPlace;
    let _guard = temporary_cache_guard(provider);
    let mut removed = 0;
    for (name, drops) in [
        (provider.cache_dir_name(), false),
        (drop_dir(provider), true),
    ] {
        let Ok(dir) = checked_monster_dir(root, name, false) else {
            continue;
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut remaining = CACHE_SWEEP_MAX_BYTES;
        for entry in entries.take(CACHE_SWEEP_MAX_ENTRIES).flatten() {
            let Some(id) = snapshot_file_id(&entry.file_name()) else {
                continue;
            };
            let path = monster_snapshot_path(&dir, id);
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_file()
                || meta.len() > RESPONSE_LIMIT as u64
                || meta.len() > remaining
            {
                continue;
            }
            // Charge every attempted read and reject files that grow after
            // inspection, so failures cannot bypass the aggregate read budget.
            remaining -= meta.len();
            let Ok(bytes) = read_regular_bounded(&path, meta.len()) else {
                continue;
            };
            let expired = if drops {
                serde_json::from_slice::<CachedDrops>(&bytes).is_ok_and(|saved| {
                    saved.schema_version == 1
                        && cache_timestamp_expired(saved.fetched_at, now)
                        && saved.report.validate(id, provider.into()).is_ok()
                })
            } else {
                serde_json::from_slice::<Value>(&bytes).is_ok_and(|value| {
                    snapshot_expired(&value, now)
                        && decode_cache_snapshot(&value, id, provider).is_ok()
                })
            };
            if expired && remove_unchanged_cache(&path, &bytes) {
                removed += 1;
            }
        }
    }
    removed
}

pub fn read_local_drops(root: &Path, id: u32) -> Result<DropLookup, String> {
    let dir = checked_monster_dir(root, MONSTER_SNAPSHOT_DIR, false)?;
    let bytes = read_regular_bounded(&monster_snapshot_path(&dir, id), RESPONSE_LIMIT as u64)?;
    let raw: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid local monster JSON")?;
    Ok(DropLookup {
        report: DropReport::read(&raw, id, DropProvider::DivinePride)?,
        source: "local",
        fetched_at: None,
        save_error: None,
    })
}
pub fn read_drop_cache(root: &Path, id: u32, provider: Provider) -> Result<DropLookup, String> {
    let _guard = temporary_cache_guard(provider);
    let dir = checked_monster_dir(root, drop_dir(provider), false)?;
    let path = monster_snapshot_path(&dir, id);
    let bytes = read_regular_bounded(&path, RESPONSE_LIMIT as u64)?;
    let saved: CachedDrops =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid monster drop cache")?;
    let now = now_seconds()?;
    if saved.schema_version != 1 || saved.fetched_at > now {
        return Err("Monster drop cache expired or invalid".into());
    }
    if provider == Provider::RagnaPlace && cache_timestamp_expired(saved.fetched_at, now) {
        if saved.report.validate(id, provider.into()).is_ok() {
            remove_unchanged_cache(&path, &bytes);
        }
        return Err("Monster drop cache expired or invalid".into());
    }
    saved.report.validate(id, provider.into())?;
    Ok(DropLookup {
        report: saved.report,
        source: "cache",
        fetched_at: Some(saved.fetched_at),
        save_error: None,
    })
}
pub fn validate_and_cache_drops(
    root: &Path,
    id: u32,
    provider: Provider,
    body: &[u8],
    key: &str,
) -> Result<DropLookup, String> {
    if body.len() > RESPONSE_LIMIT {
        return Err("Monster response exceeds size limit".into());
    }
    let raw: Value = serde_json::from_slice(body).map_err(|_| "Invalid monster drop JSON")?;
    let mut report = DropReport::read(&raw, id, provider.into())?;
    // Provider-supplied names are untrusted display text; never retain a key
    // echoed by the API and never retain external URLs or entire responses.
    for row in &mut report.rows {
        for name in [&mut row.name, &mut row.map_name, &mut row.map_code] {
            if name
                .as_deref()
                .is_some_and(|s| !key.is_empty() && s.contains(key))
            {
                *name = None;
            }
        }
    }
    let fetched_at = now_seconds()?;
    let result = (|| {
        let _guard = temporary_cache_guard(provider);
        std::fs::create_dir_all(root).map_err(|_| "Cannot create monster drop cache root")?;
        let dir = checked_monster_dir(root, drop_dir(provider), true)?;
        let path = monster_snapshot_path(&dir, id);
        let previous = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.file_type().is_file() => {
                Some(read_regular_bounded(&path, RESPONSE_LIMIT as u64)?)
            }
            Ok(_) => return Err("Invalid monster drop cache destination".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let bytes = serde_json::to_vec_pretty(&CachedDrops {
            schema_version: 1,
            fetched_at,
            report: report.clone(),
        })
        .map_err(|e| e.to_string())?;
        write_selected_guarded(
            &path,
            &["json"],
            &bytes,
            RESPONSE_LIMIT,
            previous.as_deref(),
            previous.is_none(),
        )
    })();
    Ok(DropLookup {
        report,
        source: "live",
        fetched_at: Some(fetched_at),
        save_error: result.err(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drop_cache_uses_provider_identity_and_never_stores_credentials() {
        let dir = crate::files::test_dir("drop-cache");
        let data = serde_json::json!({"id":1,"region":"twRO","drops":[{"itemId":501,"itemName":"SECRET-key","probability":0.05}],"credential":"SECRET-key"});
        let result = validate_and_cache_drops(
            &dir,
            1,
            Provider::DivinePride,
            &serde_json::to_vec(&data).unwrap(),
            "SECRET-key",
        )
        .unwrap();
        assert!(result.save_error.is_none());
        assert!(result.report.rows[0].name.is_none());
        assert_eq!(result.report.rows[0].chance_percent, Some(5.0));
        let cache = read_drop_cache(&dir, 1, Provider::DivinePride).unwrap();
        assert_eq!(cache.source, "cache");
        assert!(read_drop_cache(&dir, 1, Provider::RagnaPlace).is_err());
        let previous = std::fs::read(dir.join("monster-drop-cache/1.json")).unwrap();
        assert!(!String::from_utf8_lossy(&previous).contains("SECRET-key"));
        assert!(validate_and_cache_drops(
            &dir,
            2,
            Provider::DivinePride,
            &serde_json::to_vec(&data).unwrap(),
            "SECRET-key"
        )
        .is_err());
        assert_eq!(
            std::fs::read(dir.join("monster-drop-cache/1.json")).unwrap(),
            previous
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn drop_cache_refresh_preserves_stats_and_respects_temporary_provider_cache() {
        let dir = crate::files::test_dir("monster-drop-preservation");
        let monster_dir = checked_monster_dir(&dir, "monster", true).unwrap();
        let mut raw: Value =
            serde_json::from_slice(include_bytes!("../../../../data/monster/21064.json")).unwrap();
        raw["drops"] = serde_json::json!([{"itemId":501,"probability":0.05}]);
        let path = monster_snapshot_path(&monster_dir, 21064);
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        let response = Provider::DivinePride
            .validate_response(21064, &serde_json::to_vec(&raw).unwrap(), "secret", None)
            .unwrap();
        let prepared = PreparedMonsterJson::prepare(&dir, &response).unwrap();
        assert!(prepared.requires_confirmation());
        prepared.commit().unwrap();
        assert_eq!(
            read_local_drops(&dir, 21064).unwrap().report.rows[0].chance_percent,
            Some(5.0)
        );
        let ragna = serde_json::json!({"id":21064,"gatewayId":"twro","drops":[{"item":{"id":501},"map":null,"chance":500,"amount":1,"isMvpDrop":false}]});
        let saved = validate_and_cache_drops(
            &dir,
            21064,
            Provider::RagnaPlace,
            &serde_json::to_vec(&ragna).unwrap(),
            "secret",
        )
        .unwrap();
        assert!(saved.save_error.is_none());
        assert_eq!(
            read_drop_cache(&dir, 21064, Provider::RagnaPlace)
                .unwrap()
                .report
                .rows[0]
                .chance_percent,
            Some(5.0)
        );
        let path = dir.join("monster-drop-cache-ragnaplace-twro/21064.json");
        let mut cache: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        cache["fetched_at"] = serde_json::json!(now_seconds().unwrap() - 86401);
        std::fs::write(&path, serde_json::to_vec(&cache).unwrap()).unwrap();
        assert!(read_drop_cache(&dir, 21064, Provider::RagnaPlace).is_err());
        assert!(!path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn startup_prunes_only_recognized_expired_temporary_cache_files() {
        let root = crate::files::test_dir("temporary-cache-prune");
        let provider = Provider::RagnaPlace;
        let now = now_seconds().unwrap();
        let mut mob = serde_json::json!({"id":1002,"gatewayId":"twro","name":"Poring","level":1,"element":"Water","elementLevel":1,"size":"Medium","race":"Plant","class":"Normal","def":0,"mdef":5,"attack":7,"magicAttack":1,"resistance":0,"magicResistance":0,"stats":{"str":1,"vit":1,"int":0,"luk":30},"drops":[{"item":{"id":501},"map":null,"chance":500,"amount":1,"isMvpDrop":false}]});
        let cache_dir = checked_monster_dir(&root, provider.cache_dir_name(), true).unwrap();
        let drop_cache_dir = checked_monster_dir(&root, drop_dir(provider), true).unwrap();
        let set_time = |path: &Path, at: u64| {
            let mut json: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            json["fetched_at"] = at.into();
            std::fs::write(path, serde_json::to_vec(&json).unwrap()).unwrap();
        };
        let write_snapshot_and_drops = |id: u32, at: u64, mob: &Value| {
            let bytes = serde_json::to_vec(mob).unwrap();
            provider
                .validate_and_cache(&root, id, &bytes, "secret", None)
                .unwrap();
            assert!(
                validate_and_cache_drops(&root, id, provider, &bytes, "secret")
                    .unwrap()
                    .save_error
                    .is_none()
            );
            set_time(&monster_snapshot_path(&cache_dir, id), at);
            set_time(&monster_snapshot_path(&drop_cache_dir, id), at);
        };
        // Exact 24-hour boundary and immediately preceding second.
        write_snapshot_and_drops(1002, now - TEMPORARY_CACHE_TTL, &mob);
        mob["id"] = 1003.into();
        write_snapshot_and_drops(1003, now - TEMPORARY_CACHE_TTL + 1, &mob);
        mob["id"] = 1004.into();
        write_snapshot_and_drops(1004, now + 1, &mob);

        // Unknown/edited file shapes, noncanonical names, invalid identity,
        // subdirectories and user-managed locations are outside the cleanup.
        let expired = std::fs::read(monster_snapshot_path(&cache_dir, 1002)).unwrap();
        let expired_drop = std::fs::read(monster_snapshot_path(&drop_cache_dir, 1002)).unwrap();
        let mut unrelated = vec![
            (cache_dir.join("01002.json"), expired.clone()),
            (cache_dir.join("1005.json"), expired.clone()), // mismatched ID
            (drop_cache_dir.join("1005.json"), expired_drop.clone()),
            (cache_dir.join("notes.txt"), expired.clone()),
            (cache_dir.join("1006.json"), b"not a cache".to_vec()),
            (cache_dir.join("nested/1002.json"), expired.clone()),
            (root.join("monster/1002.json"), expired.clone()),
            (root.join("monster-cache/1002.json"), expired.clone()),
            (root.join("monster-drop-cache/1002.json"), expired_drop),
        ];
        let mut edited: Value = serde_json::from_slice(&expired).unwrap();
        edited["notes"] = "user-managed".into();
        edited["data"]["id"] = 1008.into();
        unrelated.push((
            cache_dir.join("1008.json"),
            serde_json::to_vec(&edited).unwrap(),
        ));
        let mut foreign_drop: Value = serde_json::from_slice(
            &std::fs::read(monster_snapshot_path(&drop_cache_dir, 1002)).unwrap(),
        )
        .unwrap();
        foreign_drop["report"]["monsterId"] = 1009.into();
        foreign_drop["report"]["provider"] = "divine_pride".into();
        unrelated.push((
            drop_cache_dir.join("1009.json"),
            serde_json::to_vec(&foreign_drop).unwrap(),
        ));
        for (path, bytes) in &unrelated {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        #[cfg(unix)]
        {
            let target = root.join("monster/1002.json");
            std::os::unix::fs::symlink(&target, cache_dir.join("1007.json")).unwrap();
        }
        assert_eq!(prune_expired_ragnaplace_cache_at(&root, now), 2);
        for dir in [&cache_dir, &drop_cache_dir] {
            assert!(!monster_snapshot_path(dir, 1002).exists());
            assert!(monster_snapshot_path(dir, 1003).exists());
            assert!(monster_snapshot_path(dir, 1004).exists());
        }
        for (path, expected) in unrelated {
            assert_eq!(std::fs::read(path).unwrap(), expected);
        }
        #[cfg(unix)]
        assert!(std::fs::symlink_metadata(cache_dir.join("1007.json"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(prune_expired_ragnaplace_cache_at(&root, now), 0);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn temporary_cache_sweep_never_follows_redirected_directory() {
        let root = crate::files::test_dir("temporary-cache-redirect");
        let target = checked_monster_dir(&root, "monster", true).unwrap();
        let now = now_seconds().unwrap();
        // A perfectly valid expired snapshot in a redirected directory must
        // remain untouched, even though the cache-named directory exists.
        let sample = serde_json::json!({"id":1002,"gatewayId":"twro","name":"Poring","level":1,"element":"Water","elementLevel":1,"size":"Medium","race":"Plant","class":"Normal","def":0,"mdef":5,"attack":7,"magicAttack":1,"resistance":0,"magicResistance":0,"stats":{"str":1,"vit":1,"int":0,"luk":30}});
        let mut snapshot = Provider::RagnaPlace
            .validate_response(1002, &serde_json::to_vec(&sample).unwrap(), "secret", None)
            .unwrap();
        snapshot.fetched_at = Some(now - TEMPORARY_CACHE_TTL);
        let bytes = serde_json::to_vec(&cache_value(&snapshot).unwrap()).unwrap();
        let file = monster_snapshot_path(&target, 1002);
        std::fs::write(&file, &bytes).unwrap();
        std::os::unix::fs::symlink(&target, Provider::RagnaPlace.cache_dir(&root)).unwrap();
        assert_eq!(prune_expired_ragnaplace_cache_at(&root, now), 0);
        assert!(Provider::RagnaPlace.read_cache(&root, 1002).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn expired_snapshot_read_removes_past_timestamp_but_not_future_or_changed_cache() {
        let root = crate::files::test_dir("temporary-cache-read");
        let provider = Provider::RagnaPlace;
        let sample = serde_json::json!({"id":1002,"gatewayId":"twro","name":"Poring","level":1,"element":"Water","elementLevel":1,"size":"Medium","race":"Plant","class":"Normal","def":0,"mdef":5,"attack":7,"magicAttack":1,"resistance":0,"magicResistance":0,"stats":{"str":1,"vit":1,"int":0,"luk":30}});
        let body = serde_json::to_vec(&sample).unwrap();
        provider
            .validate_and_cache(&root, 1002, &body, "secret", None)
            .unwrap();
        let path = monster_snapshot_path(&provider.cache_dir(&root).canonicalize().unwrap(), 1002);
        let mut json: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        json["fetched_at"] = (now_seconds().unwrap() + 3600).into();
        std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(provider.read_cache(&root, 1002).is_err());
        assert!(path.exists());
        json["fetched_at"] = (now_seconds().unwrap() - TEMPORARY_CACHE_TTL).into();
        let expired = serde_json::to_vec(&json).unwrap();
        std::fs::write(&path, &expired).unwrap();
        // A refresh between expiration inspection and deletion must survive.
        provider
            .validate_and_cache(&root, 1002, &body, "secret", None)
            .unwrap();
        assert!(!remove_unchanged_cache(&path, &expired));
        assert!(provider.read_cache(&root, 1002).is_ok());
        std::fs::write(&path, &expired).unwrap();
        assert!(provider.read_cache(&root, 1002).is_err());
        assert!(!path.exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fixed_urls_and_rate_limit() {
        assert_eq!(
            Provider::DivinePride
                .public_url("equipment", "24296")
                .unwrap(),
            "https://www.divine-pride.net/database/item/24296"
        );
        assert_eq!(
            Provider::DivinePride
                .public_url("monster", "21064")
                .unwrap(),
            "https://www.divine-pride.net/database/monster/21064"
        );
        assert!(Provider::DivinePride
            .public_url("monster", "../../a")
            .is_err());
        assert!(Provider::DivinePride.public_url("file", "1").is_err());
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
    fn names_share_validated_snapshot_and_provider_cache_readers() {
        let root = crate::files::test_dir("monster-name-paths");
        let body = include_bytes!("../../../../data/monster/21064.json");
        let local = checked_monster_dir(&root, MONSTER_SNAPSHOT_DIR, true).unwrap();
        std::fs::write(monster_snapshot_path(&local, 21064), body).unwrap();
        std::fs::write(local.join("021064.json"), body).unwrap();
        std::fs::write(local.join("21065.json"), body).unwrap();
        std::fs::write(local.join("21064.txt"), body).unwrap();
        let expected = read_local_monster(&root, 21064).unwrap().monster.name;
        assert_eq!(
            local_monster_names(&root),
            BTreeMap::from([(
                21064,
                CachedMonsterName {
                    name: expected.clone(),
                    fetched_at: None
                }
            )])
        );
        let provider = Provider::DivinePride;
        provider
            .validate_and_cache(&root, 21064, body, "test-key", None)
            .unwrap();
        assert_eq!(
            provider.cached_monster_names(&root),
            BTreeMap::from([(
                21064,
                CachedMonsterName {
                    name: expected,
                    fetched_at: None
                }
            )])
        );
        assert!(Provider::RagnaPlace.cached_monster_names(&root).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cached_name_keeps_provider_expiry() {
        let row = CachedMonsterName {
            name: "monster".into(),
            fetched_at: Some(100),
        };
        assert_eq!(row.current_name(Some(100 + 86399)), Some("monster"));
        assert_eq!(row.current_name(Some(100 + 86400)), None);
        assert_eq!(row.current_name(Some(99)), None);
        assert_eq!(row.current_name(None), None);
    }

    #[test]
    fn strict_cache() {
        let dir = crate::files::test_dir("dp-cache");
        let mut data: Value =
            serde_json::from_slice(include_bytes!("../../../../data/monster/21064.json")).unwrap();
        data["api_key"] = Value::String("secret-credential".into());
        let body = serde_json::to_vec(&data).unwrap();
        let provider = Provider::DivinePride;
        let fresh = provider
            .validate_and_cache(&dir, 21064, &body, "secret-credential", None)
            .unwrap();
        assert_eq!(fresh.monster.monster_id, 21064);
        let cache = provider.read_cache(&dir, 21064).unwrap();
        assert_eq!(cache.monster, fresh.monster);
        assert!(
            !std::fs::read_to_string(monster_snapshot_path(&provider.cache_dir(&dir), 21064))
                .unwrap()
                .contains("secret-credential")
        );
        data["region"] = "kRO".into();
        assert!(provider
            .validate_and_cache(
                &dir,
                21064,
                &serde_json::to_vec(&data).unwrap(),
                "secret-credential",
                None
            )
            .is_err());
        assert_eq!(
            provider.read_cache(&dir, 21064).unwrap().monster,
            fresh.monster
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn optional_accuracy_observations_never_block_usable_monster() {
        let mut data: Value =
            serde_json::from_slice(include_bytes!("../../../../data/monster/21064.json")).unwrap();
        data.as_object_mut().unwrap().remove("luk");
        data.as_object_mut().unwrap().remove("agi");
        data.as_object_mut().unwrap().remove("flee");
        let (_, unknown) = sanitize(&data, 21064, None, Provider::DivinePride).unwrap();
        assert_eq!(
            (unknown.raw_luck, unknown.agility, unknown.flee),
            (None, None, None)
        );
        data["luk"] = 0.into();
        data["agi"] = 123.into();
        data["flee"] = 456.into();
        let (_, observed) = sanitize(&data, 21064, None, Provider::DivinePride).unwrap();
        assert_eq!(
            (observed.raw_luck, observed.agility, observed.flee),
            (Some(0), Some(123), Some(456))
        );
    }

    #[test]
    fn partial_provider_identity_and_unknown_values_are_not_fabricated() {
        let sample = serde_json::json!({"id":22371,"gatewayId":"twro","name":"被侵蝕的坦","level":275,"size":"Medium","element":"Neutral","stats":{"agi":null,"luk":null},"def":null,"hit":null,"class":null,"credential":"secret-key"});
        let bytes = serde_json::to_vec(&sample).unwrap();
        let outcome = Provider::RagnaPlace
            .inspect_response(22371, &bytes, "secret-key", None)
            .unwrap();
        let MonsterLookupOutcome::Partial(partial) = outcome else {
            panic!("must be partial")
        };
        assert_eq!(partial.partial["monster_id"], 22371);
        assert_eq!(partial.partial["size_id"], 1);
        assert_eq!(partial.partial["element_id"], 0);
        assert!(!partial.partial.contains_key("class_id"));
        assert!(!partial.partial.contains_key("def_after"));
        assert!(!partial.partial.contains_key("monster_LUK"));
        assert!(!serde_json::to_string(&partial)
            .unwrap()
            .contains("secret-key"));
        assert!(Provider::RagnaPlace
            .inspect_response(22372, &bytes, "secret-key", None)
            .is_err());
    }

    #[test]
    fn native_monster_json_new_overwrite_decline_and_changed_destination() {
        let dir = crate::files::test_dir("monster-save");
        let mut raw = serde_json::json!({"id":21064,"region":"twRO","name":"測試魔物","level":1,"element":"Neutral","elementLevel":1,"size":"Small","race":"Formless","type":"Normal","vit":1,"int":1,"str":1,"luk":1,"def":0,"mDef":0,"res":0,"mRes":0,"attackRange":"1 - 2","magicAttackRange":"1 - 2","agi":5,"flee":7,"untrusted":"credential-secret"});
        let result = Provider::DivinePride
            .validate_response(
                21064,
                &serde_json::to_vec(&raw).unwrap(),
                "credential-secret",
                None,
            )
            .unwrap();
        let staged = PreparedMonsterJson::prepare(&dir, &result).unwrap();
        assert!(!staged.requires_confirmation());
        staged.commit().unwrap();
        let path = dir.join("monster/21064.json");
        let original = std::fs::read(&path).unwrap();
        let value: Value = serde_json::from_slice(&original).unwrap();
        assert_eq!(value["agi"], 5);
        assert!(!value.as_object().unwrap().contains_key("untrusted"));
        assert_eq!(
            read_local_monster(&dir, 21064).unwrap().monster,
            result.monster
        );
        raw["def"] = 123.into();
        let revised = Provider::DivinePride
            .validate_response(
                21064,
                &serde_json::to_vec(&raw).unwrap(),
                "credential-secret",
                None,
            )
            .unwrap();
        let staged = PreparedMonsterJson::prepare(&dir, &revised).unwrap();
        assert!(staged.requires_confirmation());
        drop(staged); // declining leaves prior bytes unchanged
        assert_eq!(std::fs::read(&path).unwrap(), original);
        let staged = PreparedMonsterJson::prepare(&dir, &revised).unwrap();
        std::fs::write(&path, b"external edit").unwrap();
        assert!(staged.commit().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"external edit");
        std::fs::write(&path, &original).unwrap();
        PreparedMonsterJson::prepare(&dir, &revised)
            .unwrap()
            .commit()
            .unwrap();
        assert_eq!(
            read_local_monster(&dir, 21064).unwrap().monster.def_after,
            123
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
