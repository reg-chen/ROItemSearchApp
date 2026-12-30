//! Deterministic frozen rotation scheduling (ItemSearchApp.py:1344–1703).
//! Animation metadata is presentation only. No server-tick/hidden-rule model.
use crate::SkillId;
use std::{cmp::Ordering, collections::HashMap};

pub const MAX_EVENTS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationMode {
    Fixed,
    Priority,
    Optimal,
}

#[derive(Clone, Copy, Debug)]
pub struct RotationOptions {
    pub duration_ms: u32,
    pub mode: RotationMode,
    pub max_events: usize,
}

impl Default for RotationOptions {
    fn default() -> Self {
        Self {
            duration_ms: 10_000,
            mode: RotationMode::Priority,
            max_events: MAX_EVENTS,
        }
    }
}

/// A card has its own stable session ID; different cards of the same skill
/// share one cooldown, even at different levels. No localized calculation key.
#[derive(Clone, Debug)]
pub struct RotationSkill {
    pub entry_id: u64,
    pub skill_id: SkillId,
    pub level: u16,
    pub cast_ms: u32,
    pub gcd_ms: u32,
    pub cooldown_ms: u32,
    pub damage: f64,
    pub min_damage: f64,
    pub enabled: bool,
    pub uses_aspd: bool,
    pub auto_cast_target: Option<u64>,
    pub auto_only: bool,
    pub motion_ms: Option<u32>,
}

/// Caller selects only the skill and scheduling options, not damage/timing.
/// The native project adapter supplies the same Core-calculated values.
pub struct RotationCard {
    pub entry_id: u64,
    pub skill_id: SkillId,
    pub level: u16,
    pub element_override: Option<u32>,
    pub enabled: bool,
    pub uses_aspd: bool,
    pub auto_cast_target: Option<u64>,
    pub auto_only: bool,
    pub motion_ms: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CastEvent {
    pub entry_id: u64,
    pub skill_id: SkillId,
    pub level: u16,
    pub start_ms: u64,
    pub cast_end_ms: u64,
    pub gcd_end_ms: u64,
    pub cooldown_end_ms: u64,
    pub aspd_end_ms: u64,
    pub damage: f64,
    pub min_damage: f64,
    pub triggered_by: Option<SkillId>,
    pub triggered_by_entry: Option<u64>,
    pub motion_ms: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkillSummary {
    pub skill_id: SkillId,
    pub level: u16,
    pub count: usize,
    pub damage_per_cast: f64,
    pub min_damage_per_cast: f64,
    pub total_damage: f64,
    pub min_total_damage: f64,
    pub share_percent: f64,
    pub manual_count: usize,
    pub auto_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RotationResult {
    pub duration_ms: u32,
    pub mode: RotationMode,
    pub events: Vec<CastEvent>,
    pub by_skill: Vec<SkillSummary>,
    pub total_damage: f64,
    pub min_total_damage: f64,
    pub dps: f64,
    /// The frozen search is bounded, never a proof of global optimality.
    pub optimality_proven: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RotationError {
    InvalidOptions,
    NoActiveCards,
    NoManualCards,
    InvalidCard(u64),
    DuplicateCard(u64),
    ZeroInterval(u64),
    EventLimit(usize),
    IncompleteProject,
    MissingAspd,
    MissingTiming(u64),
}
impl std::fmt::Display for RotationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for RotationError {}

type Result<T> = std::result::Result<T, RotationError>;

/// Preserve frozen CastBar conversion; only the integer ASPD affects timing.
pub fn aspd_interval_ms(aspd: i128) -> u32 {
    (200 - aspd.clamp(0, 193) as u32) * 20
}

/// Frozen rotation consumes truncated nonnegative native milliseconds.
pub fn timing_ms(value: f64) -> Option<u32> {
    (value.is_finite() && value >= 0.0 && value < f64::from(u32::MAX) + 1.0).then_some(value as u32)
}

fn cycle_interval(cast_ms: u32, gcd_ms: u32, cooldown_ms: u32, aspd_ms: u64) -> u64 {
    u64::from(cast_ms) + u64::from(gcd_ms).max(u64::from(cooldown_ms)).max(aspd_ms)
}

/// Sustained rate for repeatedly casting the selected skill with the existing
/// rotation scheduler's ASPD gate. No hidden server tick or animation model.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillFrequency {
    pub interval_ms: u64,
    pub casts_per_second: f64,
}

pub fn repeated_skill_frequency(
    timing: &crate::timing::SkillTiming,
    capped_aspd: i128,
) -> Option<SkillFrequency> {
    let interval_ms = cycle_interval(
        timing_ms(timing.cast_total_ms)?,
        timing_ms(timing.delays.global_post_ms)?,
        timing_ms(timing.delays.cooldown_ms)?,
        u64::from(aspd_interval_ms(capped_aspd)),
    );
    (interval_ms > 0).then_some(SkillFrequency {
        interval_ms,
        casts_per_second: 1000.0 / interval_ms as f64,
    })
}

#[derive(Clone)]
struct State {
    now: u64,
    ready: Vec<u64>,
    total: f64,
    events: Vec<CastEvent>,
}

struct Schedule<'a> {
    skills: Vec<&'a RotationSkill>,
    manual: Vec<usize>,
    cooldown_index: Vec<usize>,
    by_entry: HashMap<u64, usize>,
    cooldown_count: usize,
    duration: u64,
    aspd: u64,
    limit: usize,
}

// Python 3.12's sum(float iterable) uses compensated summation. This
// matters when damage totals exceed 2^53 or very different hits share a
// timeline. The bounded beam's accumulated score still uses ordinary
// addition of the per-action sum, exactly as in the frozen scheduler.
#[derive(Clone, Copy, Default)]
struct FloatSum {
    high: f64,
    correction: f64,
}
impl FloatSum {
    fn add(&mut self, value: f64) {
        let next = self.high + value;
        self.correction += if self.high.abs() >= value.abs() {
            (self.high - next) + value
        } else {
            (value - next) + self.high
        };
        self.high = next;
    }
    fn total(self) -> f64 {
        self.high + self.correction
    }
}
fn sum(values: impl Iterator<Item = f64>) -> f64 {
    let mut result = FloatSum::default();
    for value in values {
        result.add(value);
    }
    result.total()
}
fn value(events: &[CastEvent]) -> f64 {
    sum(events.iter().map(|e| e.damage))
}

impl Schedule<'_> {
    fn initial(&self) -> State {
        State {
            now: 0,
            ready: vec![0; self.cooldown_count],
            total: 0.0,
            events: Vec::new(),
        }
    }

    fn ready_at(&self, i: usize, state: &State) -> u64 {
        state.ready[self.cooldown_index[i]]
    }
    fn ready(&self, i: usize, state: &State) -> bool {
        !self.skills[i].auto_only && state.now >= self.ready_at(i, state)
    }
    fn auto(&self, i: usize) -> Option<usize> {
        self.skills[i]
            .auto_cast_target
            .and_then(|id| self.by_entry.get(&id).copied())
    }
    fn aspd(&self, i: usize) -> u64 {
        if self.skills[i].uses_aspd {
            self.aspd
        } else {
            0
        }
    }
    fn fire(&self, i: usize, state: &mut State) {
        let s = self.skills[i];
        let start = state.now;
        let end = start + u64::from(s.cast_ms);
        let gcd = end + u64::from(s.gcd_ms);
        let aspd = end + self.aspd(i);
        let cooldown = end + u64::from(s.cooldown_ms);
        state.now = end.max(gcd).max(aspd);
        state.ready[self.cooldown_index[i]] = cooldown;
        if end > self.duration {
            return;
        }
        state.events.push(CastEvent {
            entry_id: s.entry_id,
            skill_id: s.skill_id.clone(),
            level: s.level,
            start_ms: start,
            cast_end_ms: end,
            gcd_end_ms: gcd,
            cooldown_end_ms: cooldown,
            aspd_end_ms: aspd,
            damage: s.damage,
            min_damage: s.min_damage,
            triggered_by: None,
            triggered_by_entry: None,
            motion_ms: s.motion_ms,
        });
        state.total += s.damage;
        if let Some(j) = self
            .auto(i)
            .filter(|&j| self.skills[j].skill_id != s.skill_id)
        {
            let b = self.skills[j];
            let cd = self.ready_at(j, state).max(end + u64::from(b.cooldown_ms));
            state.ready[self.cooldown_index[j]] = cd;
            state.events.push(CastEvent {
                entry_id: b.entry_id,
                skill_id: b.skill_id.clone(),
                level: b.level,
                start_ms: end,
                cast_end_ms: end,
                gcd_end_ms: end,
                cooldown_end_ms: cd,
                aspd_end_ms: end,
                damage: b.damage,
                min_damage: b.min_damage,
                triggered_by: Some(s.skill_id.clone()),
                triggered_by_entry: Some(s.entry_id),
                motion_ms: b.motion_ms,
            });
            state.total += b.damage;
        }
    }
    fn next_available(&self, order: &[usize], state: &mut State) -> Option<usize> {
        if let Some(i) = order.iter().copied().find(|&i| self.ready(i, state)) {
            return Some(i);
        }
        state.now = order.iter().map(|&i| self.ready_at(i, state)).min()?;
        if state.now >= self.duration {
            return None;
        }
        order.iter().copied().find(|&i| self.ready(i, state))
    }
    fn policy(&self, order: &[usize], fixed: bool) -> Result<Vec<CastEvent>> {
        let mut state = self.initial();
        let mut next = 0;
        while state.now < self.duration {
            let i = if fixed {
                let i = order[next % order.len()];
                next += 1;
                state.now = state.now.max(self.ready_at(i, &state));
                i
            } else if let Some(i) = self.next_available(order, &mut state) {
                i
            } else {
                break;
            };
            if state.now >= self.duration {
                break;
            }
            self.fire(i, &mut state);
            if state.events.len() >= self.limit {
                return Err(RotationError::EventLimit(self.limit));
            }
        }
        Ok(state.events)
    }
    fn cycle(&self, i: usize, cooldown: bool) -> f64 {
        let skill = self.skills[i];
        cycle_interval(
            skill.cast_ms,
            skill.gcd_ms,
            if cooldown { skill.cooldown_ms } else { 0 },
            self.aspd(i),
        )
        .max(1) as f64
    }
    fn benefit(&self, i: usize, different_only: bool) -> f64 {
        self.skills[i].damage
            + self
                .auto(i)
                .filter(|&j| !different_only || self.skills[j].skill_id != self.skills[i].skill_id)
                .map_or(0.0, |j| self.skills[j].damage)
    }
    fn optimize(&self, mut best: Vec<CastEvent>) -> Result<Vec<CastEvent>> {
        let peak = self
            .manual
            .iter()
            .map(|&i| self.benefit(i, true) / self.cycle(i, false))
            .fold(0.0, f64::max);
        let mut variants = [
            self.manual.clone(),
            self.manual.clone(),
            self.manual.clone(),
        ];
        for (n, order) in variants.iter_mut().enumerate() {
            let score =
                |i| self.benefit(i, false) / if n == 0 { 1.0 } else { self.cycle(i, n == 2) };
            // Stable sorts preserve card order on ties, as in frozen Python.
            order.sort_by(|&a, &b| descending(score(a), score(b)));
            let candidate = self.policy(order, false)?;
            if value(&candidate) > value(&best) {
                best = candidate;
            }
        }
        if self.duration > 20_000 || self.manual.len() > 9 {
            return Ok(best);
        }
        let mut beam = vec![self.initial()];
        let mut best_total = value(&best);
        for _ in 0..160.min(self.limit) {
            let mut candidates = Vec::new();
            let mut changed = false;
            for state in &beam {
                if state.total > best_total {
                    best.clone_from(&state.events);
                    best_total = state.total;
                }
                if state.now >= self.duration {
                    candidates.push(state.clone());
                    continue;
                }
                let mut options = false;
                for &i in &self.manual {
                    if !self.ready(i, state)
                        || state.now + u64::from(self.skills[i].cast_ms) > self.duration
                    {
                        continue;
                    }
                    options = true;
                    let mut next = state.clone();
                    self.fire(i, &mut next);
                    if next.events.len() >= self.limit {
                        continue;
                    }
                    // Frozen beam adds the sum of the new events to the accumulated total.
                    next.total = state.total + value(&next.events[state.events.len()..]);
                    candidates.push(next);
                    changed = true;
                }
                let mut future: Vec<_> = self
                    .manual
                    .iter()
                    .map(|&i| self.ready_at(i, state))
                    .filter(|&t| t > state.now && t < self.duration)
                    .collect();
                future.sort_unstable();
                future.dedup();
                for &now in future.iter().take(3) {
                    let mut next = state.clone();
                    next.now = now;
                    candidates.push(next);
                    changed = true;
                }
                if !options && future.is_empty() {
                    let mut next = state.clone();
                    next.now = self.duration;
                    candidates.push(next);
                }
            }
            if !changed || candidates.is_empty() {
                break;
            }
            // Insertion order is required for deterministic ties. HashMap is
            // only an index, never a source of iteration order.
            let mut unique: Vec<State> = Vec::new();
            let mut indices = HashMap::new();
            for state in candidates {
                let key = (state.now, state.ready.clone());
                if let Some(&index) = indices.get(&key) {
                    let prev: &mut State = &mut unique[index];
                    if state.total > prev.total {
                        *prev = state;
                    }
                } else {
                    indices.insert(key, unique.len());
                    unique.push(state);
                }
            }
            let score = |s: &State| s.total + (self.duration as f64 - s.now as f64) * peak;
            unique.sort_by(|a, b| {
                descending(score(a), score(b))
                    .then_with(|| descending(a.total, b.total))
                    .then_with(|| a.now.cmp(&b.now))
            });
            unique.truncate(44);
            beam = unique;
        }
        for mut state in beam {
            while state.now < self.duration {
                let Some(i) = self.next_available(&variants[1], &mut state) else {
                    break;
                };
                self.fire(i, &mut state);
                if state.events.len() >= self.limit {
                    break;
                }
            }
            let total = value(&state.events);
            if total > best_total {
                best_total = total;
                best = state.events;
            }
        }
        Ok(best)
    }
}

fn descending(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a).expect("validated finite rotation score")
}

pub fn simulate_rotation(
    skills: &[RotationSkill],
    options: RotationOptions,
    aspd_ms: u32,
) -> Result<RotationResult> {
    if !(1..=3_600_000).contains(&options.duration_ms)
        || !(1..=MAX_EVENTS).contains(&options.max_events)
    {
        return Err(RotationError::InvalidOptions);
    }
    let active: Vec<_> = skills.iter().filter(|s| s.enabled).collect();
    if active.is_empty() {
        return Err(RotationError::NoActiveCards);
    }
    let mut manual = Vec::new();
    let mut by_entry = HashMap::new();
    let mut skill_indices = HashMap::new();
    let mut cooldown_index = Vec::new();
    for (i, s) in active.iter().enumerate() {
        // Finite nonnegative damage and enough f64 headroom for every permitted
        // event and the scoring horizon. Stable card IDs are assigned by host.
        if s.entry_id == 0
            || s.level == 0
            || [s.damage, s.min_damage]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0 || *v > f64::MAX / 1_000_000_000_000.0)
        {
            return Err(RotationError::InvalidCard(s.entry_id));
        }
        if by_entry.insert(s.entry_id, i).is_some() {
            return Err(RotationError::DuplicateCard(s.entry_id));
        }
        let next = skill_indices.len();
        cooldown_index.push(*skill_indices.entry(&s.skill_id).or_insert(next));
        if !s.auto_only {
            if s.cast_ms == 0
                && s.gcd_ms == 0
                && s.cooldown_ms == 0
                && (!s.uses_aspd || aspd_ms == 0)
            {
                return Err(RotationError::ZeroInterval(s.entry_id));
            }
            manual.push(i);
        }
    }
    if manual.is_empty() {
        return Err(RotationError::NoManualCards);
    }
    let schedule = Schedule {
        skills: active,
        manual,
        cooldown_index,
        by_entry,
        cooldown_count: skill_indices.len(),
        duration: u64::from(options.duration_ms),
        aspd: u64::from(aspd_ms),
        limit: options.max_events,
    };
    let mut events = schedule.policy(&schedule.manual, options.mode == RotationMode::Fixed)?;
    if options.mode == RotationMode::Optimal {
        let fixed = schedule.policy(&schedule.manual, true)?;
        if value(&fixed) > value(&events) {
            events = fixed;
        }
        events = schedule.optimize(events)?;
    }
    let total_damage = value(&events);
    let min_total_damage = sum(events.iter().map(|e| e.min_damage));
    let mut by_skill = Vec::new();
    let mut indices = HashMap::new();
    for s in &schedule.skills {
        let key = (s.skill_id.clone(), s.level);
        if indices.contains_key(&key) {
            continue;
        }
        indices.insert(key, by_skill.len());
        by_skill.push(SkillSummary {
            skill_id: s.skill_id.clone(),
            level: s.level,
            count: 0,
            damage_per_cast: s.damage,
            min_damage_per_cast: s.min_damage,
            total_damage: 0.0,
            min_total_damage: 0.0,
            share_percent: 0.0,
            manual_count: 0,
            auto_count: 0,
        });
    }
    let mut sums = vec![(FloatSum::default(), FloatSum::default()); by_skill.len()];
    for e in &events {
        let i = indices[&(e.skill_id.clone(), e.level)];
        let row = &mut by_skill[i];
        sums[i].0.add(e.damage);
        sums[i].1.add(e.min_damage);
        row.count += 1;
        if e.triggered_by.is_some() {
            row.auto_count += 1;
        } else {
            row.manual_count += 1;
        }
    }
    for (row, (damage, minimum)) in by_skill.iter_mut().zip(sums) {
        row.total_damage = damage.total();
        row.min_total_damage = minimum.total();
        if row.count > 0 {
            row.damage_per_cast = row.total_damage / row.count as f64;
            row.min_damage_per_cast = row.min_total_damage / row.count as f64;
        }
        if total_damage > 0.0 {
            row.share_percent = row.total_damage / total_damage * 100.0;
        }
    }
    Ok(RotationResult {
        duration_ms: options.duration_ms,
        mode: options.mode,
        events,
        by_skill,
        total_damage,
        min_total_damage,
        dps: total_damage * 1000.0 / f64::from(options.duration_ms),
        optimality_proven: false,
    })
}
