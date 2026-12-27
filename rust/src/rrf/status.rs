//! Observed HP samples and numeric status timeline, no simulated damage.
use super::{packet::decode_hit, RawPacket};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
fn u16_at(d: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(d[offset..offset + 2].try_into().unwrap())
}
fn u32_at(d: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(d[offset..offset + 4].try_into().unwrap())
}
fn i32_at(d: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(d[offset..offset + 4].try_into().unwrap())
}
fn hit_target(packet: &RawPacket) -> Option<u32> {
    let hit = decode_hit(packet)?;
    if hit.is_sp_damage.unwrap_or(0) == 0
        && (hit.damage > 0 || hit.damage2.unwrap_or(0) > 0)
        && hit.target_did != 0
    {
        Some(hit.target_did)
    } else {
        None
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct HpSample {
    pub time_ms: i32,
    pub hp: u32,
    pub maximum: Option<u32>,
    pub packet_header: u16,
}
#[derive(Default)]
struct HpIndex {
    jobs: BTreeMap<u32, u16>,
    last: BTreeMap<u32, (usize, i32)>,
    pending: BTreeMap<u32, HpSample>,
    result: BTreeMap<usize, Vec<HpSample>>,
    sense: Option<(i32, u32)>,
}
fn nearby(later: i32, earlier: i32, window: i64) -> bool {
    (0..=window).contains(&(i64::from(later) - i64::from(earlier)))
}
impl HpIndex {
    fn record(&mut self, aid: u32, now: i32, hp: u32, maximum: Option<u32>, op: u16) {
        if hp == u32::MAX {
            return;
        }
        let maximum = maximum.filter(|&m| m != 0 && m != u32::MAX && m >= hp);
        let sample = HpSample {
            time_ms: now,
            hp,
            maximum,
            packet_header: op,
        };
        if let Some(&(index, time)) = self.last.get(&aid) {
            if nearby(now, time, 2000) {
                self.result.entry(index).or_default().push(sample);
                return;
            }
        }
        self.pending.insert(aid, sample);
    }
}
pub fn monster_hp_by_hit(packets: &[RawPacket]) -> BTreeMap<usize, Vec<HpSample>> {
    let mut state = HpIndex::default();
    for p in packets {
        let op = p.header;
        let d = &p.data;
        let now = p.time_ms;
        let actor_offset = match op {
            0x09fd => Some(79),
            0x09fe => Some(72),
            0x09ff => Some(73),
            _ => None,
        };
        if matches!(op, 0x0091 | 0x0092 | 0x0ac7) {
            state.jobs.clear();
            state.last.clear();
            state.pending.clear();
            state.sense = None;
        } else if op == 0x0080 && d.len() >= 6 {
            let aid = u32_at(d, 2);
            state.jobs.remove(&aid);
            state.last.remove(&aid);
            state.pending.remove(&aid);
        } else if let Some(offset) =
            actor_offset.filter(|offset| d.len() >= offset + 8 && d[4] == 5)
        {
            let aid = u32_at(d, 5);
            state.jobs.insert(aid, u16_at(d, 23));
            state.record(aid, now, u32_at(d, offset + 4), Some(u32_at(d, offset)), op);
        } else if op == 0x0a36 && d.len() == 7 {
            if d[6] <= 20 {
                state.record(u32_at(d, 2), now, d[6].into(), Some(20), op);
            }
        } else if matches!(op, 0x0977 | 0x080e) && d.len() == 14 {
            let aid = u32_at(d, 2);
            if op == 0x0977 || state.jobs.contains_key(&aid) {
                state.record(aid, now, u32_at(d, 6), Some(u32_at(d, 10)), op);
            }
        } else if op == 0x07fb && d.len() >= 16 && u16_at(d, 14) == 93 {
            state.sense = Some((now, u32_at(d, 6)));
        } else if op == 0x018c && d.len() == 29 {
            let job = u16_at(d, 2);
            let mut candidates: Vec<_> = state
                .jobs
                .iter()
                .filter(|(_, value)| **value == job)
                .map(|(&aid, _)| aid)
                .collect();
            if let Some((time, aid)) = state.sense.take() {
                if nearby(now, time, 1000) && candidates.contains(&aid) {
                    candidates = vec![aid];
                }
            }
            if candidates.len() == 1 {
                state.record(candidates[0], now, u32_at(d, 8), None, op);
            }
        } else if let Some(aid) = hit_target(p) {
            state.last.insert(aid, (p.index, now));
            if let Some(sample) = state.pending.remove(&aid) {
                if nearby(now, sample.time_ms, 2000) {
                    state.result.entry(p.index).or_default().push(sample);
                }
            }
        }
    }
    state.result
}
const LEX: u16 = 22;
const RELIEVE: u16 = 1166;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum StatusKey {
    Body(u16),
    Health(u8),
    Efst(u16),
    DamageReduction(Option<i32>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ActiveKey {
    Body(u16),
    Health(u8),
    Efst(u16),
}
impl ActiveKey {
    fn default_label(self) -> StatusKey {
        match self {
            Self::Body(id) => StatusKey::Body(id),
            Self::Health(bit) => StatusKey::Health(bit),
            Self::Efst(RELIEVE) => StatusKey::DamageReduction(None),
            Self::Efst(id) => StatusKey::Efst(id),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Interval {
    pub start_ms: i32,
    pub end_ms: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerKind {
    End,
    Hit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Marker {
    pub time_ms: i32,
    pub kind: MarkerKind,
}
#[derive(Clone, Copy)]
struct Active {
    start: i32,
    deadline: i64,
    label: StatusKey,
}
#[derive(Default)]
pub struct StatusTimeline {
    pub spans: BTreeMap<u32, BTreeMap<StatusKey, Vec<Interval>>>,
    pub markers: BTreeMap<u32, BTreeMap<StatusKey, Vec<Marker>>>,
    pub hit_states: BTreeMap<usize, Vec<StatusKey>>,
}
#[derive(Default)]
struct TimelineBuilder {
    active: BTreeMap<u32, BTreeMap<ActiveKey, Active>>,
    out: StatusTimeline,
}
impl TimelineBuilder {
    fn mark(&mut self, aid: u32, key: ActiveKey, now: i32, kind: MarkerKind) {
        let label = self
            .active
            .get(&aid)
            .and_then(|m| m.get(&key))
            .map_or(key.default_label(), |row| row.label);
        self.out
            .markers
            .entry(aid)
            .or_default()
            .entry(label)
            .or_default()
            .push(Marker { time_ms: now, kind });
    }
    fn finish(&mut self, aid: u32, key: ActiveKey, now: i32) {
        if let Some(row) = self.active.get_mut(&aid).and_then(|m| m.remove(&key)) {
            let end = i64::from(now).min(row.deadline) as i32;
            if end > row.start {
                self.out
                    .spans
                    .entry(aid)
                    .or_default()
                    .entry(row.label)
                    .or_default()
                    .push(Interval {
                        start_ms: row.start,
                        end_ms: end,
                    });
            }
        }
    }
    fn clear(&mut self, aid: u32, now: i32) {
        let keys: Vec<_> = self
            .active
            .get(&aid)
            .into_iter()
            .flat_map(|m| m.keys().copied())
            .collect();
        for key in keys {
            self.finish(aid, key, now);
        }
        self.active.remove(&aid);
    }
    fn options(&mut self, aid: u32, body: u16, health: u16, now: i32) {
        let mut options = BTreeSet::new();
        if matches!(body,1..=4|6..=8) {
            options.insert(ActiveKey::Body(body));
        }
        for bit in 0..9 {
            if health & (1 << bit) != 0 {
                options.insert(ActiveKey::Health(bit));
            }
        }
        let keys: Vec<_> = self
            .active
            .get(&aid)
            .into_iter()
            .flat_map(|m| m.keys().copied())
            .filter(|key| !matches!(key, ActiveKey::Efst(_)) && !options.contains(key))
            .collect();
        for key in keys {
            self.finish(aid, key, now);
        }
        for key in options {
            self.active
                .entry(aid)
                .or_default()
                .entry(key)
                .or_insert(Active {
                    start: now,
                    deadline: i64::MAX,
                    label: key.default_label(),
                });
        }
    }
}
pub fn target_status_intervals(packets: &[RawPacket]) -> StatusTimeline {
    let mut t = TimelineBuilder::default();
    let mut now = 0;
    for p in packets {
        now = p.time_ms;
        let d = &p.data;
        let op = p.header;
        if matches!(op, 0x01de | 0x02e1 | 0x08c8) {
            if d.len() >= 12 {
                let target = u32_at(d, if op == 0x01de { 8 } else { 6 });
                let labels = t
                    .active
                    .get(&target)
                    .into_iter()
                    .flat_map(|rows| rows.iter())
                    .filter(|(key, row)| {
                        i64::from(now) < row.deadline
                            || (**key == ActiveKey::Efst(LEX) && i64::from(now) == row.deadline)
                    })
                    .map(|(_, row)| row.label)
                    .collect::<BTreeSet<_>>();
                t.out
                    .hit_states
                    .insert(p.index, labels.into_iter().collect());
            }
            if let Some(aid) = hit_target(p) {
                if let Some(row) = t
                    .active
                    .get(&aid)
                    .and_then(|m| m.get(&ActiveKey::Efst(LEX)))
                {
                    if i64::from(now) <= row.deadline {
                        t.mark(aid, ActiveKey::Efst(LEX), now, MarkerKind::Hit);
                    }
                    t.finish(aid, ActiveKey::Efst(LEX), now);
                }
            }
            continue;
        }
        if matches!(op, 0x0091 | 0x0092 | 0x0ac7) {
            for aid in t.active.keys().copied().collect::<Vec<_>>() {
                t.clear(aid, now);
            }
            continue;
        }
        if op == 0x0080 && d.len() >= 7 {
            t.clear(u32_at(d, 2), now);
            continue;
        }
        if op == 0x0229 && d.len() >= 15 {
            t.options(u32_at(d, 2), u16_at(d, 6), u16_at(d, 8), now);
            continue;
        }
        if matches!(op, 0x09fd..=0x09ff) && d.len() >= 19 && d[4] == 5 {
            t.options(u32_at(d, 5), u16_at(d, 15), u16_at(d, 17), now);
            continue;
        }
        let (aid, id, state, total, left) = match op {
            0x0984 if d.len() >= 28 => (u32_at(d, 2), u16_at(d, 6), 1, u32_at(d, 8), u32_at(d, 12)),
            0x0196 if d.len() >= 9 => (u32_at(d, 4), u16_at(d, 2), d[8], 0, 0),
            0x043f if d.len() >= 25 => {
                (u32_at(d, 4), u16_at(d, 2), d[8], u32_at(d, 9), u32_at(d, 9))
            }
            0x0983 if d.len() >= 29 => (
                u32_at(d, 4),
                u16_at(d, 2),
                d[8],
                u32_at(d, 9),
                u32_at(d, 13),
            ),
            _ => continue,
        };
        if aid == 0 || state > 1 {
            continue;
        }
        let key = ActiveKey::Efst(id);
        if state == 0 {
            t.mark(aid, key, now, MarkerKind::End);
        }
        if let Some(row) = t.active.get(&aid).and_then(|m| m.get(&key)) {
            if state == 1 && op == 0x0196 && row.deadline > i64::from(now) {
                continue;
            }
            t.finish(aid, key, now);
        }
        if state == 1 {
            let indefinite = (total, left) == (0, 0)
                || (total, left) == (9999, 9999)
                || total.max(left) >= 0xffff0000;
            let label = if id == RELIEVE && op != 0x0196 {
                StatusKey::DamageReduction(Some(i32_at(
                    d,
                    match op {
                        0x043f => 13,
                        0x0983 => 17,
                        _ => 16,
                    },
                )))
            } else {
                key.default_label()
            };
            t.active.entry(aid).or_default().insert(
                key,
                Active {
                    start: now,
                    deadline: if indefinite {
                        i64::MAX
                    } else {
                        i64::from(now) + i64::from(left)
                    },
                    label,
                },
            );
        }
    }
    for aid in t.active.keys().copied().collect::<Vec<_>>() {
        t.clear(aid, now);
    }
    for rows in t.out.spans.values_mut() {
        for intervals in rows.values_mut() {
            intervals.sort_by_key(|i| (i.start_ms, i.end_ms));
            let mut merged: Vec<Interval> = Vec::new();
            for interval in intervals.drain(..) {
                if let Some(last) = merged.last_mut() {
                    if interval.start_ms <= last.end_ms {
                        last.end_ms = last.end_ms.max(interval.end_ms);
                        continue;
                    }
                }
                merged.push(interval);
            }
            *intervals = merged;
        }
    }
    t.out
}
