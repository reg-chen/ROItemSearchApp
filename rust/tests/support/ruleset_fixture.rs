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
        let input = source.join(&relative);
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
