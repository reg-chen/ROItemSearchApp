//! Read-only host adapter for the existing Core catalog.
//! The chooser supplies a directory; only the fixed catalog input names may be read.
use crate::files::read_regular_bounded;
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_core::core::tools::{rune, Catalog, Detail, QueryKind, Route, Target};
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
        if !matches!(row.kind, EnchantKind::Random | EnchantKind::Perfect) || row.from.is_some() {
            return Err(
                "advanced enchant upgrade selection is not supported; no random execution".into(),
            );
        }
        let unique = |code: &str| {
            runtime
                .item_codes
                .get(code)
                .filter(|ids| ids.len() == 1)
                .and_then(|ids| ids.first().copied())
        };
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
