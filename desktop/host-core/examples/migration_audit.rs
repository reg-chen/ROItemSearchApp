//! Run the anonymous original projects through native host import without
//! permissive fixture gates. Print case number and category counts, never raw names/notes.
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_host_core::persistence::{Persistence, PersistenceCatalogs};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};
fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = root.join("data");
    let runtime = Arc::new(RuntimeCatalog::load_with_embedded_profiles(&data).unwrap());
    let mut host = Persistence::new(Some(
        PersistenceCatalogs::load_embedded_jobs(&data).unwrap(),
    ));
    host.replace_runtime(Some(runtime));
    let dir = std::env::temp_dir().join(format!("ro-migration-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut pass = 0;
    let mut fail = 0;
    let mut counts = BTreeMap::<String, usize>::new();
    let mut affected = BTreeMap::<String, usize>::new();
    let cases = root.join("rust/fixtures/real_builds");
    for n in 1..=55 {
        let path = cases.join(format!("case-{n:03}.json"));
        match host.open_project(&path, None) {
            Ok(session) => {
                let dst = dir.join("converted.json");
                let saved = host
                    .save_project(&dst, Some(&session.id), &session.draft, None)
                    .unwrap();
                let reopened = host.open_project(&dst, None).unwrap();
                assert_eq!(saved.draft, reopened.draft);
                host.release(&session.id);
                host.release(&saved.id);
                host.release(&reopened.id);
                pass += 1;
            }
            Err(_) => {
                fail += 1;
                let diagnostic = host.diagnose_legacy(&path).unwrap();
                let mut category = BTreeSet::new();
                for blocker in diagnostic.blockers {
                    category.insert(blocker.category.clone());
                    *counts.entry(blocker.category).or_default() += 1;
                }
                for name in &category {
                    *affected.entry(name.clone()).or_default() += 1;
                }
                println!("case-{n:03}: {category:?}");
                host.release(&diagnostic.id);
            }
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
    println!("native migration successful={pass}, blocked={fail}");
    println!("blocker counts={counts:?}");
    println!("affected cases={affected:?}");
}
