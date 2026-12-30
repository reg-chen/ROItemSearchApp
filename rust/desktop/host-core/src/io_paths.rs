//! Application-owned local storage layout. No platform discovery or file IO.
use std::path::{Path, PathBuf};

/// Fixed application data files, never a renderer-supplied pathname.
#[derive(Clone, Copy, Debug)]
pub enum AppDataFile {
    SkillRules,
    WorkspaceSession,
    LapineProbabilities,
    DamageComparison,
    DefenseComparison,
    MonsterApiProvider,
}
impl AppDataFile {
    pub fn resolve(self, root: &Path) -> PathBuf {
        root.join(match self {
            Self::SkillRules => "skill-rules.json",
            Self::WorkspaceSession => "workspace-session.json",
            Self::LapineProbabilities => "lapine-probabilities.json",
            Self::DamageComparison => "damage-comparison.json",
            Self::DefenseComparison => "defense-comparison.json",
            Self::MonsterApiProvider => "monster-api-provider.json",
        })
    }
}

/// Accept only existing native window label syntax, not a relative path.
pub fn window_geometry(root: &Path, label: &str) -> Option<PathBuf> {
    if (label != "main" && !label.starts_with("tool-") && !label.starts_with("query-"))
        || !label
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'-')
    {
        return None;
    }
    Some(root.join("window-geometry").join(format!("{label}.json")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_storage_layout_is_backward_compatible() {
        let root = Path::new("root");
        for (key, name) in [
            (AppDataFile::SkillRules, "skill-rules.json"),
            (AppDataFile::WorkspaceSession, "workspace-session.json"),
            (
                AppDataFile::LapineProbabilities,
                "lapine-probabilities.json",
            ),
            (AppDataFile::DamageComparison, "damage-comparison.json"),
            (AppDataFile::DefenseComparison, "defense-comparison.json"),
            (AppDataFile::MonsterApiProvider, "monster-api-provider.json"),
        ] {
            assert_eq!(key.resolve(root), root.join(name));
        }
        assert_eq!(
            window_geometry(root, "tool-monster"),
            Some(root.join("window-geometry").join("tool-monster.json"))
        );
        assert!(window_geometry(root, "tool-../x").is_none());
        assert!(window_geometry(root, "other").is_none());
    }
}
