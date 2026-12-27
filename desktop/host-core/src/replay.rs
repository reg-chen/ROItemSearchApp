//! One bounded native replay session, no arbitrary path command and no duplicated RRF analytics.
use crate::files::read_regular_bounded;
use ro_core::core::tools::replay::viewer::{Metadata, Query, ReplayViewer, View};
use std::{fs, path::Path};

pub const MAX_REPLAY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PAGE_SIZE: usize = 1000;
const MAX_QUERY_ID: usize = 32;

#[derive(Default)]
pub struct ReplayService {
    generation: u64,
    viewer: Option<ReplayViewer>,
}

impl ReplayService {
    /// Must receive a path directly from the trusted native chooser, never from webview input.
    /// Replaces the previous session only after the new file succeeds.
    pub fn open(&mut self, selected_path: &Path) -> Result<Metadata, String> {
        if !selected_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("rrf"))
        {
            return Err("select an RRF file".into());
        }
        let name = selected_path
            .file_name()
            .ok_or("missing filename")?
            .to_string_lossy()
            .into_owned();
        // Refuse links selected accidentally and canonicalize the selected path.
        if !fs::symlink_metadata(selected_path)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_file()
        {
            return Err("select a regular RRF file".into());
        }
        let path = fs::canonicalize(selected_path).map_err(|e| e.to_string())?;
        let bytes = read_regular_bounded(&path, MAX_REPLAY_BYTES)?;
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("replay generation exhausted")?;
        let id = format!("replay-{generation}");
        let viewer = ReplayViewer::open(id, name, &bytes).map_err(|e| e.to_string())?;
        let metadata = viewer.metadata().clone();
        self.viewer = Some(viewer);
        self.generation = generation;
        Ok(metadata)
    }
    fn current(&self, file: &str) -> Result<&ReplayViewer, String> {
        self.viewer
            .as_ref()
            .filter(|v| v.metadata().id == file)
            .ok_or_else(|| "replay session not found".into())
    }
    pub fn query(&self, query: &Query) -> Result<View, String> {
        if query.page_size == 0
            || query.page_size > MAX_PAGE_SIZE
            || query
                .source
                .as_ref()
                .is_some_and(|id| id.len() > MAX_QUERY_ID)
            || query
                .target
                .as_ref()
                .is_some_and(|id| id.len() > MAX_QUERY_ID)
            || query.options.ground_direction.len() > 8
            || query.options.vanish.len() > 4
            || query.options.vanish.iter().any(|mode| *mode > 3)
            || !(0..=5000).contains(&query.options.ground_window_ms)
            || !(0..=5000).contains(&query.options.shared_window_ms)
        {
            return Err("invalid replay query bounds".into());
        }
        self.current(&query.file)?
            .query(query)
            .map_err(|e| e.to_string())
    }
    pub fn packet_detail(&self, file: &str, index: &str) -> Result<View, String> {
        if index.len() > 20 {
            return Err("invalid packet index".into());
        }
        let index = index.parse().map_err(|_| "invalid packet index")?;
        self.current(file)?
            .packet_detail(index)
            .ok_or_else(|| "packet not found".into())
    }
    pub fn close(&mut self, file: &str) -> Result<(), String> {
        self.current(file)?;
        self.viewer = None;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::test_dir;
    use serde_json::{json, Value};
    fn fixture() -> Vec<u8> {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../rust/fixtures/rrf_synthetic.json"))
                .unwrap();
        fixture["cases"][0]["bytes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u8)
            .collect()
    }
    fn query(id: &str) -> Query {
        serde_json::from_value(json!({"file":id,"tab":"packets","chart":"total","source":null,"target":null,"startMs":null,"endMs":null,"cursorMs":null,"page":0,"pageSize":2})).unwrap()
    }
    #[test]
    fn chooser_to_core_replay_and_stale_session() {
        let dir = test_dir("replay");
        let path = dir.join("capture.RRF");
        fs::write(&path, fixture()).unwrap();
        let mut service = ReplayService::default();
        let a = service.open(&path).unwrap();
        assert_eq!(a.name, "capture.RRF");
        assert_eq!(service.query(&query(&a.id)).unwrap().rows.len(), 2);
        assert!(service.packet_detail(&a.id, "0").is_ok());
        let invalid = dir.join("bad.rrf");
        fs::write(&invalid, b"bad").unwrap();
        assert!(service.open(&invalid).is_err());
        assert!(service.query(&query(&a.id)).is_ok());
        let b = service.open(&path).unwrap();
        assert_ne!(a.id, b.id);
        assert!(service.close(&a.id).is_err());
        assert!(service.query(&query(&a.id)).is_err());
        assert!(service.query(&query(&b.id)).is_ok());
        let mut q = query(&b.id);
        q.page_size = 1001;
        assert!(service.query(&q).is_err());
        assert!(service.packet_detail(&b.id, "../../foo").is_err());
        service.close(&b.id).unwrap();
        assert!(service.query(&query(&b.id)).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn rejects_oversize_and_non_rrf() {
        let dir = test_dir("oversize");
        let path = dir.join("large.rrf");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_REPLAY_BYTES + 1)
            .unwrap();
        let mut service = ReplayService::default();
        assert!(service.open(&path).is_err());
        let p = dir.join("actual.txt");
        fs::write(&p, fixture()).unwrap();
        assert!(service.open(&p).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
