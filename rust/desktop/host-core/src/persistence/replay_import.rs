//! Replay-derived observations and explicit review acknowledgement.
use super::*;

pub(super) fn rrf_warnings(project: &NativeProject) -> Vec<String> {
    project
        .combat
        .get("rrf_import_evidence")
        .and_then(|e| e.get("warnings"))
        .and_then(serde_json::Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}
pub(super) fn rrf_review_pending(project: &NativeProject) -> bool {
    project.combat.get("rrf_import_evidence").is_some_and(|e| {
        e.get("reviewed").and_then(serde_json::Value::as_bool) != Some(true)
            && !e
                .get("warnings")
                .and_then(serde_json::Value::as_array)
                .is_some_and(Vec::is_empty)
    })
}

impl Persistence {
    /// Explicit acknowledgement of omissions after reviewing/editing the
    /// draft. This is not a declaration that omitted observations were known.
    pub fn acknowledge_rrf_review(&mut self, id: &str, draft: &Draft) -> Result<(), String> {
        self.resolve_draft(Some(id), draft)?;
        let session = self.sessions.get_mut(id).ok_or("Unknown project session")?;
        let evidence = session
            .original
            .combat
            .get_mut("rrf_import_evidence")
            .and_then(serde_json::Value::as_object_mut)
            .ok_or("Not an RRF import")?;
        if evidence
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            != Some(1)
        {
            return Err("Unsupported RRF import evidence".into());
        }
        evidence.insert("reviewed".into(), serde_json::Value::Bool(true));
        Ok(())
    }

    /// Import an explicitly chosen replay into a separate unsaved session.
    pub fn import_replay(&mut self, path: &Path) -> Result<ReplayImport, String> {
        self.reserve_session()?;
        let bytes = crate::files::read_regular_bounded(path, crate::replay::MAX_REPLAY_BYTES)?;
        let replay = ro_core::core::io::rrf::read(&bytes).map_err(|e| e.to_string())?;
        let observed = ro_core::core::io::rrf::import::observe(&replay);
        let runtime = self.runtime().ok_or("Select runtime catalog first")?;
        let imported =
            ro_core::core::io::adapters::rrf_project::from_observations(runtime, observed)?;
        let mut original = imported.project;
        let warnings = imported.warnings;
        let unobserved_traits = imported.unobserved_traits;
        // Simulator defaults are UI choices, not observed replay data.
        original.combat.insert("size".into(), serde_json::json!(0));
        let draft = projection(&original)?;
        if let Some(choice) = crate::damage_choices::choices(runtime, &draft)
            .into_iter()
            .find(|choice| choice.maximum > 0 && choice.formula_available)
        {
            original.details.attack_skill = Some(parse_id(&choice.id)?);
            original.details.attack_level = Some(choice.maximum);
        }
        original.validate()?;
        let name = display_name(path)?;
        let draft = projection(&original)?;
        let session = self.insert(Snapshot {
            source: None,
            name,
            original,
            draft,
        });
        Ok(ReplayImport {
            session,
            warnings,
            unobserved_traits,
        })
    }
}
