//! One cancellable real budget trial per application, with scoped ownership.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct BudgetTrials(Arc<Mutex<Registry>>);
#[derive(Default)]
struct Registry {
    next: u64,
    active: Option<Trial>,
}
struct Trial {
    owner: String,
    id: u64,
    claimed: bool,
    cancelled: Arc<AtomicBool>,
}

impl BudgetTrials {
    pub fn begin(&self, owner: &str) -> Result<String, String> {
        let mut registry = self.0.lock().map_err(|_| "Trial registry unavailable")?;
        if registry.active.is_some() {
            return Err("A budget trial is already running".into());
        }
        registry.next = registry.next.checked_add(1).ok_or("Trial ID overflow")?;
        let id = registry.next;
        registry.active = Some(Trial {
            owner: owner.into(),
            id,
            claimed: false,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        Ok(id.to_string())
    }
    pub fn claim(&self, owner: &str, id: &str) -> Result<TrialPermit, String> {
        let mut registry = self.0.lock().map_err(|_| "Trial registry unavailable")?;
        let trial = registry
            .active
            .as_mut()
            .filter(|trial| trial.owner == owner && trial.id.to_string() == id && !trial.claimed)
            .ok_or("simulationCancelled")?;
        trial.claimed = true;
        Ok(TrialPermit {
            registry: self.clone(),
            id: trial.id,
            cancelled: Arc::clone(&trial.cancelled),
        })
    }
    pub fn cancel(&self, owner: &str, id: Option<&str>) {
        if let Ok(mut registry) = self.0.lock() {
            if let Some(trial) = registry.active.as_ref().filter(|trial| {
                trial.owner == owner && id.is_none_or(|id| trial.id.to_string() == id)
            }) {
                trial.cancelled.store(true, Ordering::Relaxed);
                // A reserved but not yet claimed job has no worker to release it.
                if !trial.claimed {
                    registry.active = None;
                }
            }
        }
    }
}

pub struct TrialPermit {
    registry: BudgetTrials,
    id: u64,
    cancelled: Arc<AtomicBool>,
}
impl TrialPermit {
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}
impl Drop for TrialPermit {
    fn drop(&mut self) {
        if let Ok(mut registry) = self.registry.0.lock() {
            if registry
                .active
                .as_ref()
                .is_some_and(|trial| trial.id == self.id)
            {
                registry.active = None;
            }
        }
    }
}

// Single background thread, with cooperative CPU pacing only on longer runs.
// At most 20 ms of work per checkpoint epoch before a 5 ms respite. The clock
// is sampled once per 1,024 draws, avoiding a timing/syscall per game action.
pub struct TrialPacer {
    epoch: Instant,
    draws: u32,
}
impl Default for TrialPacer {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            draws: 0,
        }
    }
}
impl TrialPacer {
    pub fn checkpoint(&mut self) {
        self.draws += 1;
        if self.draws != 1024 {
            return;
        }
        self.draws = 0;
        if self.epoch.elapsed() >= Duration::from_millis(20) {
            std::thread::sleep(Duration::from_millis(5));
            self.epoch = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserved_and_running_trials_are_scoped_and_released() {
        let trials = BudgetTrials::default();
        let first = trials.begin("main").unwrap();
        assert!(trials.begin("query-enchant").is_err());
        assert!(trials.claim("query-enchant", &first).is_err());
        trials.cancel("query-enchant", Some(&first));
        let permit = trials.claim("main", &first).unwrap();
        assert!(!permit.cancelled());
        trials.cancel("main", Some("wrong"));
        assert!(!permit.cancelled());
        trials.cancel("main", Some(&first));
        assert!(permit.cancelled());
        assert!(trials.begin("main").is_err());
        drop(permit);
        let next = trials.begin("query-enchant").unwrap();
        assert_ne!(next, first);
        trials.cancel("query-enchant", None);
        assert!(trials.claim("query-enchant", &next).is_err());
        assert!(trials.begin("main").is_ok());
    }
}
