//! Versioned user overlay; only Core compiles formulas. Official CSV is read-only.
use crate::files::read_regular_bounded;
use crate::persistence::write_selected;
use ro_core::{
    skill_rules::{SkillRuleCatalog, SkillRuleSpec},
    Id, SkillId,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    num::NonZeroU32,
    path::{Path, PathBuf},
};
const LIMIT: usize = 4 * 1024 * 1024;
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    spec: Option<SkillRuleSpec>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Overlay {
    version: u32,
    rules: BTreeMap<String, Entry>,
}
/// Lightweight read-only selector for conditional skill IDs, including skills
/// without a damage formula. Conflicting names are not guessed.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SkillLabelView {
    pub id: String,
    pub name: String,
    pub code: Option<String>,
}
pub fn skill_labels(index: &ro_core::skills::SkillIndex) -> Vec<SkillLabelView> {
    let mut seen = std::collections::BTreeSet::new();
    index
        .labels()
        .iter()
        .filter_map(|row| {
            let id = row.id.get();
            if !seen.insert(id) {
                return None;
            }
            index.name_by_id(id).map(|name| SkillLabelView {
                id: id.to_string(),
                name: name.to_owned(),
                code: index
                    .labels()
                    .iter()
                    .filter(|other| other.id == row.id)
                    .all(|other| other.code == row.code)
                    .then(|| row.code.clone()),
            })
        })
        .collect()
}
#[derive(Serialize)]
pub struct SkillRow {
    pub id: String,
    pub name: String,
    pub source: String,
    pub spec: Option<SkillRuleSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_draft: Option<SkillRuleSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_gap: Option<ro_core::skill_rules::SkillSourceGap>,
}
#[derive(Clone)]
pub struct SkillStore {
    official: SkillRuleCatalog,
    effective: SkillRuleCatalog,
    names: BTreeMap<String, String>,
    overlay: Overlay,
    path: PathBuf,
}
fn id(s: &str) -> Result<SkillId, String> {
    if let Some(hex) = s.strip_prefix("custom:") {
        if hex.len() != 32
            || !hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid custom skill ID".into());
        }
        let value = u128::from_str_radix(hex, 16).map_err(|_| "invalid custom skill ID")?;
        if value == 0 {
            return Err("zero custom skill ID".into());
        }
        return Ok(SkillId(Id::Custom(value)));
    }
    let n = s
        .parse::<NonZeroU32>()
        .map_err(|_| "invalid official skill ID")?;
    if n.to_string() != s {
        return Err("noncanonical official skill ID".into());
    }
    Ok(SkillId(Id::Official(n)))
}
impl SkillStore {
    pub fn load(data: &Path, path: PathBuf) -> Result<Self, String> {
        let raw = read_regular_bounded(&data.join("skillneme.csv"), 64 * 1024 * 1024)?;
        let index = ro_core::skills::SkillIndex::read(&raw)?;
        let official = SkillRuleCatalog::read_csv(&raw)?
            .with_reviewed_supplements(&index)?
            .with_reviewed_corrections(&index)?;
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(raw.as_slice());
        let mut names = BTreeMap::new();
        for record in reader.records() {
            let r = record.map_err(|e| e.to_string())?;
            let key = r.get(0).unwrap_or("").trim();
            if let Ok(skill) = id(key) {
                if official.contains_source_rule(&skill) {
                    names.insert(key.to_owned(), r.get(2).unwrap_or(key).to_owned());
                }
            }
        }
        Self::from_official(official, names, path)
    }
    pub(crate) fn from_runtime(
        runtime: &ro_core::io::runtime_catalog::RuntimeCatalog,
        path: PathBuf,
    ) -> Result<Self, String> {
        let official = runtime.skill_rules.clone();
        let mut names = BTreeMap::new();
        for row in runtime.skills.source_names() {
            if row.canonical_id && official.contains_source_rule(&SkillId(Id::Official(row.id))) {
                names.insert(row.id.to_string(), row.name.clone());
            }
        }
        Self::from_official(official, names, path)
    }
    fn from_official(
        official: SkillRuleCatalog,
        names: BTreeMap<String, String>,
        path: PathBuf,
    ) -> Result<Self, String> {
        let overlay = match std::fs::symlink_metadata(&path) {
            Ok(_) => serde_json::from_slice(&read_regular_bounded(&path, LIMIT as u64)?)
                .map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Overlay {
                version: 1,
                rules: BTreeMap::new(),
            },
            Err(e) => return Err(e.to_string()),
        };
        let mut store = Self {
            effective: official.clone(),
            official,
            names,
            overlay,
            path,
        };
        store.effective = store.compile(&store.overlay)?;
        Ok(store)
    }
    fn compile(&self, overlay: &Overlay) -> Result<SkillRuleCatalog, String> {
        if overlay.version != 1 || overlay.rules.len() > 1024 {
            return Err("unsupported skill overlay version or size".into());
        }
        let mut snapshot = self.official.clone();
        for (key, entry) in &overlay.rules {
            let skill = id(key)?;
            let custom = matches!(skill.0, Id::Custom(_));
            if !custom && !self.official.contains_source_rule(&skill) {
                return Err(format!("unknown official skill {key}"));
            }
            if entry.name.len() > 256 || entry.name.trim().is_empty() {
                return Err("invalid skill name".into());
            }
            match &entry.spec {
                Some(spec) => snapshot = snapshot.with_rule(skill, spec.clone())?,
                None if !custom => snapshot = snapshot.without_rule(&skill),
                None => return Err("custom skill cannot have a tombstone".into()),
            }
        }
        Ok(snapshot)
    }
    /// Immutable compiled overlay for the shared calculation facade.
    pub fn rules(&self) -> &SkillRuleCatalog {
        &self.effective
    }

    /// Source list membership is independent of current effective rule availability.
    pub fn annotate_damage_choices(
        &self,
        choices: &mut [crate::damage_choices::DamageSkillChoice],
    ) {
        for choice in choices {
            choice.formula_available = id(&choice.id)
                .ok()
                .and_then(|id| self.effective.get(&id))
                .is_some_and(|r| {
                    let f = r.spec().formula.trim();
                    !f.is_empty() && f != "0"
                });
        }
    }

    pub fn calculation_name(&self, id: &str) -> Option<&str> {
        self.overlay
            .rules
            .get(id)
            .map(|entry| entry.name.as_str())
            .or_else(|| self.names.get(id).map(String::as_str))
    }

    pub fn rows(&self) -> Vec<SkillRow> {
        let mut names = self.names.clone();
        for (key, entry) in &self.overlay.rules {
            names.insert(key.clone(), entry.name.clone());
        }
        names
            .into_iter()
            .filter_map(|(key, name)| {
                let skill = id(&key).ok()?;
                let spec = self.effective.get(&skill).map(|r| r.spec().clone());
                let source = if key.starts_with("custom:") {
                    "custom"
                } else if spec.is_none() {
                    if self.overlay.rules.contains_key(&key) {
                        "disabled"
                    } else {
                        "incomplete"
                    }
                } else if self.overlay.rules.contains_key(&key) {
                    "override"
                } else {
                    "official"
                };
                Some(SkillRow {
                    id: key,
                    name,
                    source: source.into(),
                    spec,
                    source_draft: self.official.source_draft(&skill).cloned(),
                    source_gap: self.official.source_gap(&skill),
                })
            })
            .collect()
    }
    pub fn official(&self, key: &str) -> Result<SkillRuleSpec, String> {
        self.official
            .get(&id(key)?)
            .map(|r| r.spec().clone())
            .ok_or("official formula not found".into())
    }
    fn replace(&mut self, next: Overlay) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        if bytes.len() > LIMIT {
            return Err("skill overlay exceeds size limit".into());
        }
        let compiled = self.compile(&next)?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_selected(&self.path, &["json"], &bytes, LIMIT)?;
        self.overlay = next;
        self.effective = compiled;
        Ok(())
    }
    pub fn set(&mut self, key: String, name: String, spec: SkillRuleSpec) -> Result<(), String> {
        let skill = id(&key)?;
        let name = if matches!(skill.0, Id::Official(_)) {
            self.names
                .get(&key)
                .ok_or("unknown official skill")?
                .clone()
        } else {
            name
        };
        let mut next = self.overlay.clone();
        next.rules.insert(
            key,
            Entry {
                name,
                spec: Some(spec),
            },
        );
        self.replace(next)
    }
    pub fn remove(&mut self, key: &str) -> Result<(), String> {
        let skill = id(key)?;
        let mut next = self.overlay.clone();
        if matches!(skill.0, Id::Custom(_)) {
            if next.rules.remove(key).is_none() {
                return Err("custom skill not found".into());
            }
        } else {
            let name = self.names.get(key).ok_or("unknown official skill")?.clone();
            next.rules.insert(key.into(), Entry { name, spec: None });
        }
        self.replace(next)
    }
    pub fn restore(&mut self, key: &str) -> Result<(), String> {
        if !self.official.contains_source_rule(&id(key)?) {
            return Err("unknown official skill".into());
        }
        let mut next = self.overlay.clone();
        next.rules.remove(key);
        self.replace(next)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::test_dir;
    #[test]
    fn conditional_skill_labels_include_non_damage_and_reject_ambiguous_names() {
        let index = ro_core::skills::SkillIndex::read(
            b"ID,Code,Name,Slv,Calculation\n1,A,Attack,5,100\n2,B,Buff,,\n2,B,Buff,,\n3,C,First,,\n3,D,Second,,\n4,E,Same,,\n4,F,Same,,\n",
        ).unwrap();
        assert_eq!(
            skill_labels(&index),
            vec![
                SkillLabelView {
                    id: "1".into(),
                    name: "Attack".into(),
                    code: Some("A".into())
                },
                SkillLabelView {
                    id: "2".into(),
                    name: "Buff".into(),
                    code: Some("B".into())
                },
                SkillLabelView {
                    id: "4".into(),
                    name: "Same".into(),
                    code: None
                }
            ]
        );
    }
    #[test]
    fn overlay_roundtrip_and_validation() {
        let dir = test_dir("skill-overlay");
        let file = dir.join("rules.json");
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut store = SkillStore::load(&data, file.clone()).unwrap();
        let key = store
            .rows()
            .into_iter()
            .find(|r| r.spec.is_some())
            .unwrap()
            .id;
        let official = store.official(&key).unwrap();
        let mut bad = official.clone();
        bad.formula = "__import__(1)".into();
        assert!(store.set(key.clone(), "ignored".into(), bad).is_err());
        assert!(!file.exists());
        let custom = "custom:1234567890abcdef1234567890abcdef";
        store
            .set(custom.into(), "new".into(), official.clone())
            .unwrap();
        store.remove(&key).unwrap();
        let mut opened = SkillStore::load(&data, file).unwrap();
        assert!(opened
            .rows()
            .iter()
            .any(|r| r.id == custom && r.source == "custom"));
        assert!(opened
            .rows()
            .iter()
            .any(|r| r.id == key && r.source == "disabled"));
        opened.restore(&key).unwrap();
        opened.remove(custom).unwrap();
        assert!(opened.rows().iter().all(|r| r.id != custom));
        // Reviewed partial level recovery is executable, but an actual
        // missing formula remains named/editable and non-executable.
        assert!(opened.official("2278").is_ok());
        assert!(opened.official("2445").is_ok());
        let key = "2017";
        let skill = id(key).unwrap();
        let row = opened.rows().into_iter().find(|r| r.id == key).unwrap();
        assert_eq!(row.source, "incomplete");
        assert!(row.spec.is_none());
        assert!(row.source_gap.unwrap().missing_main_formula);
        assert!(opened.official(key).is_err());
        let mut spec = row.source_draft.unwrap();
        assert!(spec.formula.trim().is_empty());
        assert!(opened
            .set(key.into(), "ignored".into(), spec.clone())
            .is_err());
        spec.max_level = 5;
        spec.formula = "100".into();
        spec.hits = "1".into();
        opened.set(key.into(), "ignored".into(), spec).unwrap();
        assert_eq!(opened.rules().get(&skill).unwrap().spec().max_level, 5);
        let mut reopened = SkillStore::load(&data, dir.join("rules.json")).unwrap();
        assert!(reopened.rules().get(&skill).is_some());
        reopened.restore(key).unwrap();
        assert!(reopened.rules().get(&skill).is_none());
        assert_eq!(
            reopened
                .rows()
                .into_iter()
                .find(|r| r.id == key)
                .unwrap()
                .source,
            "incomplete"
        );

        std::fs::remove_dir_all(dir).unwrap();
    }
}
