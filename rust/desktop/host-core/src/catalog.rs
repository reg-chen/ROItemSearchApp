//! Read-only host adapter for the existing Core catalog.
//! The chooser supplies a directory; only the fixed catalog input names may be read.
use crate::files::read_regular_bounded;
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_core::core::tools::{rune, Catalog, Detail, QueryKind, Route, Target};
use serde::Serialize;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const FILES: [&str; 9] = [
    "iteminfo_new.lua",
    "USER_iteminfo_new.lua",
    "ItemDBNameTbl.lua",
    "EnchantList.lua",
    "lapineupgradebox.lub",
    "ItemReformSystem.lua",
    "lapine_random_options.json",
    "AddRandomOptionNameTable.lua",
    "EnchantName.lua",
];
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CATALOG_BYTES: u64 = 128 * 1024 * 1024;
const MAX_QUERY_BYTES: usize = 512;
const MAX_ID_BYTES: usize = 512;
const MAX_ROWS: usize = 50_000;
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Bounded, private staging snapshot for the path-only Core::Catalog::load API.
/// File changes in the selected source directory after capture cannot cause
/// unbounded subsequent reads by Core. No input text is evaluated as code.
struct SnapshotDir(PathBuf);
impl SnapshotDir {
    fn create() -> Result<Self, String> {
        let root = std::env::temp_dir();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        for _ in 0..32 {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!(
                "ro-catalog-{}-{stamp}-{sequence}",
                std::process::id()
            ));
            let builder = DirBuilder::new();
            #[cfg(unix)]
            let builder = {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = builder;
                builder.mode(0o700);
                builder
            };
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("catalog staging: {e}")),
            }
        }
        Err("cannot create catalog staging directory".into())
    }
}
impl Drop for SnapshotDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RandomEnchantOutcome {
    pub item_id: Option<String>,
    pub row_id: Option<String>,
    pub roll: u64,
    pub roll_range: u64,
    pub weight: Option<u64>,
    pub mode: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapineProfileView {
    pub key: String,
    pub profile: ro_core::core::tools::lapine::Profile,
    pub options: Vec<LapineOption>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapineOption {
    pub code: String,
    pub label: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LapineOutcome {
    pub key: String,
    pub attempts: Vec<ro_core::core::tools::lapine::RollResult>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbabilityPreview {
    pub groups: Vec<ProbabilityGroupPreview>,
    pub rows: Vec<ProbabilityRowPreview>,
}
#[derive(Debug, Clone, Serialize)]
pub struct ProbabilityGroupPreview {
    pub name: String,
    pub probability: f64,
    pub total: f64,
    pub overflow: bool,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbabilityRowPreview {
    pub display: String,
    pub effect_template: Option<String>,
}
fn os_u64() -> Result<u64, String> {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(u64::from_le_bytes(bytes))
}
/// Bounded unbiased sample in [0,upper), no game probability logic.
pub fn os_bounded(upper: u64) -> Result<u64, String> {
    if upper == 0 {
        return Err("empty random range".into());
    }
    let cutoff = u64::MAX - u64::MAX % upper;
    for _ in 0..128 {
        let x = os_u64()?;
        if x < cutoff {
            return Ok(x % upper);
        }
    }
    Err("random sample unavailable".into())
}
fn os_unit() -> f64 {
    os_u64()
        .map(|x| ((x >> 11) as f64) / 9007199254740992.0)
        .unwrap_or(f64::NAN)
}
const PROBABILITY_LIMIT: usize = 32 * 1024 * 1024;
pub struct CatalogService {
    catalog: Catalog,
}
impl CatalogService {
    /// Must receive the native chooser's approved directory, not an invoke-supplied path.
    pub fn load(selected_dir: &Path) -> Result<Self, String> {
        Self::load_inner(selected_dir, None)
    }
    pub fn load_with_runtime(
        selected_dir: &Path,
        runtime: &RuntimeCatalog,
    ) -> Result<Self, String> {
        Self::load_inner(selected_dir, Some(runtime))
    }
    fn load_inner(selected_dir: &Path, runtime: Option<&RuntimeCatalog>) -> Result<Self, String> {
        let dir = fs::canonicalize(selected_dir).map_err(|e| format!("catalog directory: {e}"))?;
        if !dir.is_dir() {
            return Err("catalog directory required".into());
        }
        let staged = SnapshotDir::create()?;
        let mut total = 0u64;
        for name in FILES.into_iter().chain(rune::FILES) {
            let source = dir.join(name);
            let meta = fs::symlink_metadata(&source).map_err(|e| format!("{name}: {e}"))?;
            if !meta.file_type().is_file() {
                return Err(format!("{name}: expected regular file"));
            }
            let resolved = fs::canonicalize(&source).map_err(|e| format!("{name}: {e}"))?;
            if resolved.parent() != Some(dir.as_path()) {
                return Err(format!("{name}: outside selected directory"));
            }
            let budget = MAX_FILE_BYTES.min(MAX_CATALOG_BYTES - total);
            let bytes =
                read_regular_bounded(&resolved, budget).map_err(|e| format!("{name}: {e}"))?;
            total += bytes.len() as u64;
            let dest = staged.0.join(name);
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dest)
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        let catalog = match runtime {
            Some(runtime) => Catalog::load_with_runtime(&staged.0, runtime)?,
            None => Catalog::load(&staged.0)?,
        };
        Ok(Self { catalog })
    }
    pub fn targets(
        &self,
        kind: QueryKind,
        query: &str,
        show_all: bool,
    ) -> Result<Vec<Target>, String> {
        if query.len() > MAX_QUERY_BYTES {
            return Err("query too long".into());
        }
        let rows = self.catalog.targets(kind, query, show_all);
        if rows.len() > MAX_ROWS {
            return Err("too many matches; refine query".into());
        }
        Ok(rows)
    }
    pub fn routes(
        &self,
        kind: QueryKind,
        target_id: &str,
        show_all: bool,
    ) -> Result<Vec<Route>, String> {
        validate_id(target_id)?;
        let rows = self.catalog.routes(kind, target_id, show_all);
        if rows.len() > MAX_ROWS {
            return Err("too many routes".into());
        }
        Ok(rows)
    }
    /// Resolve a chosen display row, not a random roll. Confirm the raw
    /// occurrence because merged display tables can contain rows from earlier
    /// occurrences sharing a table ID but belonging to different equipment.
    pub fn resolve_enchant_selection(
        &self,
        runtime: &RuntimeCatalog,
        target_id: &str,
        route_id: &str,
        row_id: &str,
    ) -> Result<(u64, u8), String> {
        use ro_core::core::tools::enchant::{display_rows, EnchantKind};
        validate_id(row_id)?;
        let detail = self.detail(QueryKind::Enchant, target_id, route_id)?;
        let displayed = detail
            .rows
            .iter()
            .find(|r| r.id == row_id)
            .ok_or("unknown enchant row")?;
        if !displayed.can_apply {
            return Err("unresolved enchant output".into());
        }
        let (item, socket) = self.catalog.enchant_output(target_id, route_id, row_id)?;
        let host = target_id
            .parse::<u64>()
            .map_err(|_| "unresolved enchant host ID")?;
        if host == 0 || host.to_string() != target_id {
            return Err("invalid stable enchant host ID".into());
        }
        let (table, route_socket) = route_id.split_once(':').ok_or("invalid enchant route")?;
        let table = table.parse::<u64>().map_err(|_| "invalid enchant table")?;
        if route_socket.parse::<u8>().ok() != Some(socket) || socket >= 4 {
            return Err("invalid enchant route socket".into());
        }
        let index = row_id.parse::<usize>().map_err(|_| "invalid enchant row")?;
        let row = self
            .catalog
            .enchant
            .iter()
            .find(|t| t.id == table)
            .and_then(|t| t.slots.get(&socket))
            .and_then(|s| display_rows(s).get(index).copied())
            .ok_or("missing enchant source row")?;
        // This is a direct simulator selection, not the in-game upgrade
        // operation. Frozen enchant.py emits the destination for all three
        // upgrade kinds without requiring the currently equipped prior tier.
        let upgrade = matches!(
            row.kind,
            EnchantKind::Upgrade | EnchantKind::PerfectUpgrade | EnchantKind::RandomUpgrade
        );
        if upgrade != row.from.is_some() {
            return Err("inconsistent enchant source/destination row".into());
        }
        let unique = |code: &str| {
            runtime
                .item_codes
                .get(code)
                .filter(|ids| ids.len() == 1)
                .and_then(|ids| ids.first().copied())
        };
        if row
            .from
            .as_ref()
            .is_some_and(|source| unique(source).is_none())
        {
            return Err("unresolved upgrade source item identity".into());
        }
        if unique(&row.output) != Some(item) {
            return Err("unverified enchant source output".into());
        }
        // Do not let a same-ID table's merged display rows grant another host's route.
        let exact = runtime.enchant_occurrences.iter().any(|t| {
            t.id == table
                && t.targets.iter().any(|code| unique(code) == Some(host))
                && t.slots.get(&socket).is_some_and(|s| {
                    s.rows.iter().any(|source| {
                        source.kind == row.kind
                            && source.output == row.output
                            && source.from == row.from
                            && source.rate == row.rate
                    })
                })
        });
        if !exact {
            return Err("enchant row is not an exact occurrence for this host/socket".into());
        }
        Ok((item, socket))
    }

    /// Random enchant over the actual occurrence belonging to this host.
    /// Neither selection nor probability is guessed from the display text.
    pub fn roll_enchant_with(
        &self,
        runtime: &RuntimeCatalog,
        target_id: &str,
        route_id: &str,
        current_item_id: Option<&str>,
        draw: impl FnOnce(u64) -> Result<u64, String>,
    ) -> Result<RandomEnchantOutcome, String> {
        use ro_core::core::tools::enchant::{
            candidates, display_rows, pick, roll_range, EnchantKind, Slot,
        };
        let detail = self.detail(QueryKind::Enchant, target_id, route_id)?;
        let host = target_id
            .parse::<u64>()
            .map_err(|_| "unresolved enchant host")?;
        if host.to_string() != target_id {
            return Err("invalid enchant host identity".into());
        }
        let (table, socket) = route_id.split_once(':').ok_or("invalid enchant route")?;
        let table = table.parse::<u64>().map_err(|_| "invalid enchant table")?;
        let socket = socket.parse::<u8>().map_err(|_| "invalid enchant socket")?;
        let unique = |code: &str| {
            runtime
                .item_codes
                .get(code)
                .filter(|ids| ids.len() == 1)
                .and_then(|ids| ids.first().copied())
        };
        let mut slot = Slot::default();
        for occurrence in runtime
            .enchant_occurrences
            .iter()
            .filter(|t| t.id == table && t.targets.iter().any(|c| unique(c) == Some(host)))
        {
            if let Some(source) = occurrence.slots.get(&socket) {
                slot.rows.extend(source.rows.iter().cloned())
            }
        }
        slot.rows
            .iter()
            .filter_map(|r| r.rate)
            .try_fold(0u64, |sum, rate| {
                sum.checked_add(rate).ok_or("enchant weights overflow")
            })?;
        let current = current_item_id
            .map(|s| s.parse::<u64>().map_err(|_| "unresolved current enchant"))
            .transpose()?;
        let codes: std::collections::BTreeSet<_> = slot
            .rows
            .iter()
            .filter(|r| r.kind == EnchantKind::RandomUpgrade && r.rate.unwrap_or(0) > 0)
            .filter_map(|r| r.from.as_deref())
            .filter(|code| current.is_some() && unique(code) == current)
            .collect();
        if codes.len() > 1 {
            return Err("ambiguous upgrade source code".into());
        }
        let source = codes.first().copied();
        let choices = candidates(&slot, source);
        if choices.is_empty() {
            return Err("no random enchant candidates for current socket".into());
        }
        let range = roll_range(&choices);
        let roll = draw(range)?;
        let selected = pick(&choices, roll)?;
        let mode = if source.is_some() {
            "randomUpgrade"
        } else {
            "random"
        }
        .into();
        let Some(selected) = selected else {
            return Ok(RandomEnchantOutcome {
                item_id: None,
                row_id: None,
                roll,
                roll_range: range,
                weight: None,
                mode,
            });
        };
        let item = unique(&selected.output).ok_or("rolled enchant output identity unresolved")?;
        let merged = self
            .catalog
            .enchant
            .iter()
            .find(|t| t.id == table)
            .and_then(|t| t.slots.get(&socket))
            .ok_or("missing display route")?;
        let row_id = display_rows(merged)
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.output == selected.output
                    && if let Some(code) = source {
                        r.kind == EnchantKind::RandomUpgrade && r.from.as_deref() == Some(code)
                    } else {
                        r.kind == EnchantKind::Random
                    }
            })
            .map(|(i, _)| i.to_string())
            .find(|id| {
                detail
                    .rows
                    .iter()
                    .any(|r| &r.id == id && r.item_id == Some(item))
                    && self
                        .resolve_enchant_selection(runtime, target_id, route_id, id)
                        .ok()
                        == Some((item, socket))
            })
            .ok_or("rolled enchant has no exact applicable source row")?;
        Ok(RandomEnchantOutcome {
            item_id: Some(item.to_string()),
            row_id: Some(row_id),
            roll,
            roll_range: range,
            weight: Some(selected.rate),
            mode,
        })
    }
    pub fn roll_enchant_os(
        &self,
        runtime: &RuntimeCatalog,
        target_id: &str,
        route_id: &str,
        current_item_id: Option<&str>,
    ) -> Result<RandomEnchantOutcome, String> {
        self.roll_enchant_with(runtime, target_id, route_id, current_item_id, os_bounded)
    }
    pub fn lapine_profile(
        &self,
        target_id: &str,
        route_id: &str,
    ) -> Result<LapineProfileView, String> {
        let detail = self.detail(QueryKind::Lapine, target_id, route_id)?;
        let key = detail
            .probability_key
            .ok_or("route has no probability profile")?;
        let profile = self
            .catalog
            .probabilities
            .tables
            .get(&key)
            .cloned()
            .unwrap_or_default();
        let options = self
            .catalog
            .effect_names
            .keys()
            .map(|code| LapineOption {
                code: code.clone(),
                label: self
                    .catalog
                    .option_names
                    .get(code)
                    .cloned()
                    .unwrap_or_else(|| code.clone()),
            })
            .collect();
        Ok(LapineProfileView {
            key,
            profile,
            options,
        })
    }
    pub fn roll_lapine_with(
        &self,
        target_id: &str,
        route_id: &str,
        expected_key: &str,
        rng: impl FnMut() -> f64,
    ) -> Result<LapineOutcome, String> {
        let v = self.lapine_profile(target_id, route_id)?;
        if v.key != expected_key {
            return Err("probability route has changed".into());
        }
        let attempts = ro_core::core::tools::lapine::roll(
            &v.profile,
            &self.catalog.option_names,
            &self.catalog.effect_names,
            rng,
        )?;
        Ok(LapineOutcome {
            key: v.key,
            attempts,
        })
    }
    pub fn roll_lapine(
        &self,
        target_id: &str,
        route_id: &str,
        expected_key: &str,
    ) -> Result<LapineOutcome, String> {
        self.roll_lapine_with(target_id, route_id, expected_key, os_unit)
    }
    /// App owns this fixed overlay path; no renderer-supplied file paths.
    pub fn load_probability_overlay(&mut self, path: &Path) -> Result<(), String> {
        match fs::symlink_metadata(path) {
            Ok(_) => {
                let bytes = read_regular_bounded(path, PROBABILITY_LIMIT as u64)?;
                let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                self.catalog.probabilities =
                    ro_core::core::tools::lapine::ProbabilityStore::read(text)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        Ok(())
    }
    pub fn probability_preview(
        &self,
        profile: &ro_core::core::tools::lapine::Profile,
    ) -> Result<ProbabilityPreview, String> {
        if profile.rows.len() > 4096 || profile.groups().len() > 256 {
            return Err("probability preview exceeds bounds".into());
        }
        let groups = profile
            .groups()
            .into_iter()
            .map(|(name, probability)| {
                let total = profile
                    .rows
                    .iter()
                    .filter(|r| r.group() == name)
                    .map(|r| r.probability)
                    .sum::<f64>();
                ProbabilityGroupPreview {
                    name,
                    probability,
                    total,
                    overflow: total > 100.0 + 1e-9,
                }
            })
            .collect();
        let rows = profile
            .rows
            .iter()
            .map(|r| ProbabilityRowPreview {
                display: r.preview(&self.catalog.option_names),
                effect_template: self.catalog.effect_names.get(r.option_code.trim()).cloned(),
            })
            .collect();
        Ok(ProbabilityPreview { groups, rows })
    }
    pub fn update_probability_profile(
        &mut self,
        path: &Path,
        target_id: &str,
        route_id: &str,
        expected_key: &str,
        mut profile: ro_core::core::tools::lapine::Profile,
        confirm_overflow: bool,
    ) -> Result<LapineProfileView, String> {
        // A startup/reload parse failure leaves the source catalog usable, but
        // must never permit a later edit to overwrite the invalid file.
        // A valid externally changed file likewise requires explicit reload.
        match fs::symlink_metadata(path) {
            Ok(_) => {
                let bytes = read_regular_bounded(path, PROBABILITY_LIMIT as u64)?;
                let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
                let stored = ro_core::core::tools::lapine::ProbabilityStore::read(text)?;
                if stored.encode()? != self.catalog.probabilities.encode()? {
                    return Err("probability overlay changed on disk; reload before editing".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
        let old = self.lapine_profile(target_id, route_id)?;
        if old.key != expected_key {
            return Err("probability route has changed".into());
        }
        if profile.rows.len() > 4096 || profile.groups().len() > 256 || profile.title.len() > 1024 {
            return Err("probability profile exceeds bounds".into());
        }
        if profile
            .groups()
            .iter()
            .any(|(_, p)| !p.is_finite() || !(0.0..=100.0).contains(p))
            || profile.rows.iter().any(|r| {
                !r.probability.is_finite()
                    || !(0.0..=100.0).contains(&r.probability)
                    || r.value_choices.len() > 4096
                    || !self.catalog.effect_names.contains_key(r.option_code.trim())
            })
        {
            return Err("invalid probability or unsupported source option".into());
        }
        if !profile.rows.is_empty() {
            let mut names = std::collections::BTreeSet::new();
            let mut group = |name: &str, probability: Option<f64>| -> Result<(), String> {
                if name.trim().is_empty()
                    || !names.insert(name.to_owned())
                    || probability.is_none_or(|p| !p.is_finite() || !(0.0..=100.0).contains(&p))
                {
                    return Err("invalid or duplicate probability group".into());
                }
                Ok(())
            };
            match &profile.groups {
                serde_json::Value::Array(groups) => {
                    for row in groups {
                        group(
                            row.get("name")
                                .or_else(|| row.get("group"))
                                .and_then(serde_json::Value::as_str)
                                .ok_or("missing probability group name")?,
                            row.get("probability").and_then(serde_json::Value::as_f64),
                        )?;
                    }
                }
                serde_json::Value::Object(groups) => {
                    for (name, value) in groups {
                        group(name, value.as_f64())?;
                    }
                }
                _ => return Err("probability groups must be an array or object".into()),
            }
            if profile.rows.iter().any(|r| {
                r.group.trim().is_empty()
                    || !names.contains(r.group.trim())
                    || r.min_value > r.max_value
            }) {
                return Err("invalid row group or value range".into());
            }
            if !confirm_overflow
                && self
                    .probability_preview(&profile)?
                    .groups
                    .iter()
                    .any(|g| g.overflow)
            {
                return Err(
                    "group option total exceeds 100%; confirm relative-weight normalization".into(),
                );
            }
        }
        for (key, value) in old.profile.extra {
            profile.extra.entry(key).or_insert(value);
        }
        let mut candidate = self.catalog.probabilities.clone();
        if profile.rows.is_empty() {
            candidate.tables.remove(expected_key);
        } else {
            candidate.tables.insert(expected_key.into(), profile);
        }
        let bytes = candidate.encode()?;
        if bytes.len() > PROBABILITY_LIMIT {
            return Err("probability store exceeds bounds".into());
        }
        let parent = path.parent().ok_or("invalid probability overlay parent")?;
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        crate::persistence::write_selected(path, &["json"], bytes.as_bytes(), PROBABILITY_LIMIT)?;
        self.catalog.probabilities = candidate;
        self.lapine_profile(target_id, route_id)
    }
    pub fn detail(
        &self,
        kind: QueryKind,
        target_id: &str,
        route_id: &str,
    ) -> Result<Detail, String> {
        validate_id(target_id)?;
        validate_id(route_id)?;
        let detail = self.catalog.detail(kind, target_id, route_id)?;
        if detail.rows.len() > MAX_ROWS
            || detail.materials.len() > MAX_ROWS
            || detail.reset_materials.len() > MAX_ROWS
        {
            return Err("detail exceeds bounds".into());
        }
        Ok(detail)
    }
}
fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > MAX_ID_BYTES || id.chars().any(char::is_control) {
        return Err("invalid catalog identifier".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::test_dir;
    #[test]
    fn queries_actual_catalog() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let service = CatalogService::load(&data).unwrap();
        for kind in [
            QueryKind::Enchant,
            QueryKind::Lapine,
            QueryKind::Reform,
            QueryKind::Rune,
        ] {
            let targets = service.targets(kind, "", true).unwrap();
            let (target, route) = targets
                .iter()
                .find_map(|target| {
                    service
                        .routes(kind, &target.id, true)
                        .unwrap()
                        .into_iter()
                        .next()
                        .map(|route| (target, route))
                })
                .unwrap();
            let detail = service.detail(kind, &target.id, &route.id).unwrap();
            assert!(!detail.title.is_empty());
            assert!(service.detail(kind, &target.id, "invalid-route").is_err());
        }
        assert!(service
            .targets(QueryKind::Rune, &"x".repeat(MAX_QUERY_BYTES + 1), true)
            .is_err());
        assert!(service.routes(QueryKind::Rune, "\0", false).is_err());
    }
    #[test]
    fn catalog_rejects_symlink_or_oversize() {
        let dir = test_dir("catalog");
        let p = dir.join(FILES[0]);
        std::fs::File::create(&p)
            .unwrap()
            .set_len(MAX_FILE_BYTES + 1)
            .unwrap();
        assert!(CatalogService::load(&dir).is_err());
        #[cfg(unix)]
        {
            fs::remove_file(&p).unwrap();
            std::os::unix::fs::symlink("/dev/null", &p).unwrap();
            assert!(CatalogService::load(&dir).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
