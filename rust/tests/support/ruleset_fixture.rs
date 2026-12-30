//! Assemble exactly the runtime assets selected by the committed manifest,
//! following the same inventory as stage-portable.py. Build-only data and
//! directories are deliberately not part of the installed ruleset.
use ro_core::core::io::rulesets::RulesetRegistry;
use std::{fs, path::Path, path::PathBuf};

pub fn copy_packaged_ruleset(source: &Path, destination: &Path) {
    let manifest = source.join("json/rulesets.json");
    let registry = RulesetRegistry::read(&fs::read_to_string(manifest).unwrap()).unwrap();
    let profile = registry.select(None).unwrap();
    let assets = profile
        .catalogs
        .values()
        .map(|asset| Path::new("json").join(&asset.path))
        .chain(
            profile
                .custom_lua
                .iter()
                .map(|asset| PathBuf::from(&asset.path)),
        )
        .chain(std::iter::once(PathBuf::from("json/rulesets.json")));
    for relative in assets {
        let input = if relative.parent() == Some(Path::new("lua/custom"))
            && matches!(
                relative.file_name().and_then(|n| n.to_str()),
                Some(
                    "USER_EquipmentProperties.lua"
                        | "USER_SkillTriggers.lua"
                        | "USER_AttackTriggers.lua"
                )
            ) {
            source
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("data")
                .join(relative.file_name().unwrap())
        } else {
            source.join(&relative)
        };
        let output = destination.join(&relative);
        assert!(
            fs::symlink_metadata(&input).unwrap().file_type().is_file(),
            "expected regular runtime asset: {}",
            input.display()
        );
        fs::create_dir_all(output.parent().unwrap()).unwrap();
        fs::copy(input, output).unwrap();
    }
}

/// Development callers explicitly stage the matching portable inventory instead
/// of asking the runtime to probe outside its approved profile directory.
#[allow(dead_code)]
pub struct TempRuleset(pub PathBuf);
impl TempRuleset {
    #[allow(dead_code)]
    pub fn staged(source: &Path, label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ro-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let temp = Self(path);
        copy_packaged_ruleset(source, &temp.0);
        temp
    }
}
impl Drop for TempRuleset {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
