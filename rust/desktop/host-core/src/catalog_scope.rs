//! The optional query catalog is resident only while a relevant native window
//! is open. In-flight work owns leases independently of window lifetime.
use crate::catalog::CatalogService;
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::{Arc, Mutex, Weak},
};
type Shared<T> = Arc<Mutex<T>>;
struct LeaseCache<T> {
    scopes: BTreeSet<String>,
    resident: Option<Shared<T>>,
    last: Weak<Mutex<T>>,
}
impl<T> Default for LeaseCache<T> {
    fn default() -> Self {
        Self {
            scopes: BTreeSet::new(),
            resident: None,
            last: Weak::new(),
        }
    }
}
struct Leases<T> {
    state: Mutex<LeaseCache<T>>,
    loading: Mutex<()>,
}
impl<T> Default for Leases<T> {
    fn default() -> Self {
        Self {
            state: Mutex::new(LeaseCache::default()),
            loading: Mutex::new(()),
        }
    }
}
impl<T> Leases<T> {
    fn open(&self, label: &str) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.scopes.insert(label.to_owned());
        state.resident = state.last.upgrade();
    }
    fn close(&self, label: &str) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.scopes.remove(label);
        if state.scopes.is_empty() {
            state.resident.take();
        }
    }
    fn retire(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.scopes.clear();
        state.resident.take();
    }
    fn acquire(&self, load: impl FnOnce() -> Result<T, String>) -> Result<Shared<T>, String> {
        let _loading = self.loading.lock().map_err(|e| e.to_string())?;
        if let Some(value) = self.state.lock().map_err(|e| e.to_string())?.last.upgrade() {
            return Ok(value);
        }
        let value = Arc::new(Mutex::new(load()?));
        let mut state = self.state.lock().map_err(|e| e.to_string())?;
        state.last = Arc::downgrade(&value);
        if !state.scopes.is_empty() {
            state.resident = Some(value.clone());
        }
        Ok(value)
    }
}
pub struct CatalogGeneration {
    root: PathBuf,
    runtime: Arc<RuntimeCatalog>,
    overlay: PathBuf,
    leases: Leases<CatalogService>,
}
impl CatalogGeneration {
    pub fn runtime(&self) -> &RuntimeCatalog {
        &self.runtime
    }
    pub fn acquire(&self) -> Result<Shared<CatalogService>, String> {
        self.leases.acquire(|| {
            let mut catalog = CatalogService::load_with_runtime(&self.root, &self.runtime)?;
            if let Err(error) = catalog.load_probability_overlay(&self.overlay) {
                eprintln!("Lapine probability overlay: {error}");
            }
            Ok(catalog)
        })
    }
}
#[derive(Default)]
pub struct CatalogOwner {
    windows: BTreeSet<String>,
    generation: Option<Arc<CatalogGeneration>>,
}
impl CatalogOwner {
    pub fn replace(&mut self, root: PathBuf, runtime: Arc<RuntimeCatalog>, overlay: PathBuf) {
        if let Some(old) = self.generation.take() {
            old.leases.retire();
        }
        let generation = Arc::new(CatalogGeneration {
            root,
            runtime,
            overlay,
            leases: Leases::default(),
        });
        for window in &self.windows {
            generation.leases.open(window);
        }
        self.generation = Some(generation);
    }
    pub fn generation(&self) -> Result<Arc<CatalogGeneration>, String> {
        self.generation
            .clone()
            .ok_or_else(|| "Select a game data directory first".into())
    }
    pub fn is_current(&self, generation: &Arc<CatalogGeneration>) -> bool {
        self.generation
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, generation))
    }
    pub fn open(&mut self, label: &str) {
        self.windows.insert(label.to_owned());
        if let Some(generation) = &self.generation {
            generation.leases.open(label);
        }
    }
    pub fn close(&mut self, label: &str) {
        self.windows.remove(label);
        if let Some(generation) = &self.generation {
            generation.leases.close(label);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_window_releases_resident_cache_and_in_flight_lease_survives() {
        let leases = Leases::default();
        leases.open("a");
        leases.open("b");
        let one = leases.acquire(|| Ok(1)).unwrap();
        leases.close("a");
        let two = leases.acquire(|| panic!("should reuse")).unwrap();
        assert!(Arc::ptr_eq(&one, &two));
        leases.close("b");
        assert_eq!(*one.lock().unwrap(), 1);
        let weak = Arc::downgrade(&one);
        drop(one);
        drop(two);
        assert!(weak.upgrade().is_none());
        let transient = leases.acquire(|| Ok(2)).unwrap();
        assert!(leases.state.lock().unwrap().resident.is_none());
        assert_eq!(*transient.lock().unwrap(), 2);
    }
    #[test]
    fn closure_during_load_and_retired_generation_cannot_retain_data() {
        let leases = Leases::default();
        leases.open("a");
        let value = leases
            .acquire(|| {
                leases.retire();
                Ok(1)
            })
            .unwrap();
        assert!(leases.state.lock().unwrap().resident.is_none());
        let weak = Arc::downgrade(&value);
        drop(value);
        assert!(weak.upgrade().is_none());
    }
}
