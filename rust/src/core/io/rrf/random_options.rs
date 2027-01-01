//! Source-derived random-option note templates. Only data, never execute Lua.
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug)]
pub struct RandomOptionTemplates(BTreeMap<u8, String>);
impl RandomOptionTemplates {
    pub fn read(enumvar: &str, enchant_names: &str) -> Result<Self, String> {
        let enum_row = Regex::new(r"(?m)^\s*([A-Z0-9_]+)\s*=\s*\{\s*(\d+)\s*,\s*(\d+)\s*\}")
            .map_err(|e| e.to_string())?;
        let mut ids = BTreeMap::new();
        let mut duplicate = BTreeSet::new();
        for row in enum_row.captures_iter(enumvar) {
            let Ok(id) = row[2].parse::<u8>() else {
                continue;
            };
            if id == 0 {
                continue;
            }
            if let Some(prior) = ids.insert(id, row[1].to_owned()) {
                if prior != row[1] {
                    duplicate.insert(id);
                }
            }
        }
        let names = crate::core::tools::lapine::name_table(enchant_names);
        let templates = ids
            .into_iter()
            .filter_map(|(id, key)| {
                if duplicate.contains(&id) {
                    return None;
                }
                let name = names.get(&key)?;
                if name.is_empty() || !name.contains("%d") {
                    return None;
                }
                Some((id, name.clone()))
            })
            .collect::<BTreeMap<_, _>>();
        if templates.is_empty() {
            return Err("no matching random-option templates".into());
        }
        Ok(Self(templates))
    }
    /// Preserve frozen Stage19 formatting, then validate with the existing
    /// Core Lua parser in the host before inserting a slot note.
    pub fn note(&self, id: u8, value: u8) -> Option<String> {
        self.0
            .get(&id)
            .map(|template| template.replace("%d", &value.to_string()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_exact_numeric_enum_template() {
        let tables = RandomOptionTemplates::read(
            "VAR_ONE = {1,103},\nVAR_TWO = {2,104},",
            r#"[EnumVAR.VAR_ONE[1]] = "AddExtParam(1, 103, %d)","#,
        )
        .unwrap();
        assert_eq!(tables.note(1, 7).as_deref(), Some("AddExtParam(1, 103, 7)"));
        assert!(tables.note(2, 7).is_none());
    }
}
