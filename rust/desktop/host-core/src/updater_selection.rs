//! Selection over a validated update plan, not a second manifest. The native
//! updater builds these rows from its trusted release/ruleset evidence. The UI
//! receives the tree and its tri-state selection directly; no filename-based
//! dependency guesses, no renderer-controlled paths and no partial ruleset.
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileChange {
    Current,
    Changed,
    Missing,
    Removed,
}

#[derive(Clone, Debug)]
pub enum UpdateKind {
    File(FileChange),
    Group {
        // All changed descendants must be applied to the same candidate snapshot.
        atomic: bool,
        children: Vec<UpdateNode>,
    },
}

#[derive(Clone, Debug)]
pub struct UpdateNode {
    pub id: String,
    pub label: String,
    pub kind: UpdateKind,
}

impl UpdateNode {
    fn changed_ids(&self, out: &mut BTreeSet<String>) {
        match &self.kind {
            UpdateKind::File(change) if *change != FileChange::Current => {
                out.insert(self.id.clone());
            }
            UpdateKind::Group { children, .. } => {
                for child in children {
                    child.changed_ids(out);
                }
            }
            _ => {}
        }
    }

    fn find_toggle_scope<'a>(
        &'a self,
        id: &str,
        atomic_parent: Option<&'a Self>,
    ) -> Option<&'a Self> {
        if self.id == id {
            // Current entries are displayed but never selectable.
            if matches!(self.kind, UpdateKind::File(FileChange::Current)) {
                return None;
            }
            return Some(atomic_parent.unwrap_or(self));
        }
        if let UpdateKind::Group { atomic, children } = &self.kind {
            let parent = atomic_parent.or_else(|| atomic.then_some(self));
            return children
                .iter()
                .find_map(|child| child.find_toggle_scope(id, parent));
        }
        None
    }

    fn validate_tree(&self, depth: usize, ids: &mut BTreeSet<String>) -> Result<(), String> {
        if depth > 32
            || ids.len() >= 10_000
            || self.id.is_empty()
            || self.id.len() > 1024
            || !ids.insert(self.id.clone())
        {
            return Err("invalid or duplicate update plan node".into());
        }
        if let UpdateKind::Group { children, .. } = &self.kind {
            for child in children {
                child.validate_tree(depth + 1, ids)?;
            }
        }
        Ok(())
    }

    fn validate_atomic(&self, selected: &BTreeSet<String>) -> Result<(), String> {
        if let UpdateKind::Group { atomic, children } = &self.kind {
            if *atomic {
                let mut members = BTreeSet::new();
                self.changed_ids(&mut members);
                let count = members.intersection(selected).count();
                if count != 0 && count != members.len() {
                    return Err(format!(
                        "update group {} must be selected together",
                        self.id
                    ));
                }
            }
            for child in children {
                child.validate_atomic(selected)?;
            }
        }
        Ok(())
    }

    fn view(&self, selected: &BTreeSet<String>) -> UpdateChoice {
        let mut members = BTreeSet::new();
        self.changed_ids(&mut members);
        let count = members.intersection(selected).count();
        let (change, atomic, children) = match &self.kind {
            UpdateKind::File(change) => (Some(*change), false, Vec::new()),
            UpdateKind::Group { atomic, children } => (
                None,
                *atomic,
                children.iter().map(|child| child.view(selected)).collect(),
            ),
        };
        UpdateChoice {
            id: self.id.clone(),
            label: self.label.clone(),
            change,
            atomic,
            checked: !members.is_empty() && count == members.len(),
            indeterminate: count > 0 && count < members.len(),
            disabled: members.is_empty(),
            children,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChoice {
    pub id: String,
    pub label: String,
    pub change: Option<FileChange>,
    pub atomic: bool,
    pub checked: bool,
    pub indeterminate: bool,
    pub disabled: bool,
    pub children: Vec<UpdateChoice>,
}

pub struct UpdateSelection {
    roots: Vec<UpdateNode>,
    eligible: BTreeSet<String>,
    selected: BTreeSet<String>,
}

impl UpdateSelection {
    pub fn new(roots: Vec<UpdateNode>) -> Result<Self, String> {
        let mut ids = BTreeSet::new();
        let mut eligible = BTreeSet::new();
        for node in &roots {
            node.validate_tree(0, &mut ids)?;
            node.changed_ids(&mut eligible);
        }
        // Preserve the original default: missing and changed files selected.
        Ok(Self {
            roots,
            selected: eligible.clone(),
            eligible,
        })
    }

    pub fn choices(&self) -> Vec<UpdateChoice> {
        self.roots
            .iter()
            .map(|node| node.view(&self.selected))
            .collect()
    }

    pub fn selected(&self) -> &BTreeSet<String> {
        &self.selected
    }

    pub fn toggle(&mut self, id: &str, checked: bool) -> Result<(), String> {
        let scope = self
            .roots
            .iter()
            .find_map(|node| node.find_toggle_scope(id, None))
            .ok_or("unknown or unchanged update entry")?;
        let mut ids = BTreeSet::new();
        scope.changed_ids(&mut ids);
        if ids.is_empty() {
            return Err("no changed files in update group".into());
        }
        if checked {
            self.selected.extend(ids);
        } else {
            self.selected.retain(|id| !ids.contains(id));
        }
        Ok(())
    }

    /// Validate an explicit choice against the trusted native plan before staging.
    /// This never grants installation permission: candidate hashes, complete
    /// ruleset validation and the verified shutdown handshake remain mandatory.
    pub fn replace(&mut self, selected: BTreeSet<String>) -> Result<(), String> {
        if !selected.is_subset(&self.eligible) {
            return Err("unknown or unchanged update entry".into());
        }
        for node in &self.roots {
            node.validate_atomic(&selected)?;
        }
        self.selected = selected;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(id: &str, change: FileChange) -> UpdateNode {
        UpdateNode {
            id: id.into(),
            label: id.into(),
            kind: UpdateKind::File(change),
        }
    }
    fn group(id: &str, atomic: bool, children: Vec<UpdateNode>) -> UpdateNode {
        UpdateNode {
            id: id.into(),
            label: id.into(),
            kind: UpdateKind::Group { atomic, children },
        }
    }
    fn fixture() -> UpdateSelection {
        UpdateSelection::new(vec![group(
            "all",
            false,
            vec![
                file("app", FileChange::Changed),
                group(
                    "ruleset",
                    true,
                    vec![
                        file("manifest", FileChange::Changed),
                        group(
                            "rules",
                            false,
                            vec![
                                file("rule", FileChange::Missing),
                                file("unchanged", FileChange::Current),
                            ],
                        ),
                    ],
                ),
                file("independent", FileChange::Changed),
            ],
        )])
        .unwrap()
    }
    #[test]
    fn changed_and_missing_are_selected_unchanged_is_disabled() {
        let model = fixture();
        assert_eq!(model.selected().len(), 4);
        let root = &model.choices()[0];
        assert!(root.checked);
        let unchanged = &root.children[1].children[1].children[1];
        assert!(unchanged.disabled && !unchanged.checked);
    }
    #[test]
    fn hierarchy_cascades_and_atomic_groups_cannot_split() {
        let mut model = fixture();
        model.toggle("rule", false).unwrap();
        assert_eq!(
            model.selected(),
            &BTreeSet::from(["app".into(), "independent".into()])
        );
        assert!(model.choices()[0].indeterminate);
        assert!(!model.choices()[0].children[1].checked);
        model.toggle("manifest", true).unwrap();
        assert!(model.choices()[0].checked);
        model.toggle("app", false).unwrap();
        assert!(model.choices()[0].children[1].checked);
        model.toggle("all", false).unwrap();
        assert!(model.selected().is_empty());
        assert!(!model.choices()[0].indeterminate);
        assert!(model.toggle("unchanged", true).is_err());
    }
    #[test]
    fn native_plan_rejects_partial_or_unknown_selections_atomically() {
        let mut model = fixture();
        let previous = model.selected().clone();
        assert!(model.replace(BTreeSet::from(["manifest".into()])).is_err());
        assert!(model.replace(BTreeSet::from(["unknown".into()])).is_err());
        assert_eq!(model.selected(), &previous);
        model.replace(BTreeSet::from(["app".into()])).unwrap();
        assert_eq!(model.selected().len(), 1);
        assert!(UpdateSelection::new(vec![
            file("a", FileChange::Changed),
            file("a", FileChange::Missing)
        ])
        .is_err());
    }
}
