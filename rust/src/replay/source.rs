//! Source attribution retains candidates and never promotes temporal guesses.
use crate::io::rrf::{
    actor::{decode_group_member, split_group_members},
    observation::{actor_id, session_actor, source_frame, unit_owner, SourceFrame},
    ReplaySnapshot,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Unit {
    start: i32,
    end: Option<i32>,
    owner: u32,
    initial: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    Before,
    #[default]
    After,
    Both,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Confirmed,
    Candidate,
    Unresolved,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceMethod {
    Actor,
    Unit,
    InitialUnit,
    RetiredUnit,
    FutureUnit,
    CastTime,
    AmbiguousUnit,
    Unresolved,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Attribution {
    pub source: u32,
    pub raw_source: u32,
    pub source_status: SourceStatus,
    pub source_method: SourceMethod,
    pub source_candidates: Vec<u32>,
}
#[derive(Default)]
pub struct SourceIndex {
    units: BTreeMap<u32, Vec<Unit>>,
    actors: BTreeSet<u32>,
    casts: BTreeMap<u16, Vec<(i32, usize, u32)>>,
}
impl SourceIndex {
    pub fn new(snapshot: &ReplaySnapshot) -> Self {
        let mut result = Self::default();
        let mut active = BTreeMap::new();
        if let Some(session) = snapshot.chunks_for(3).nth(1) {
            if let Some(aid) = session_actor(&session.data) {
                result.actors.insert(aid);
            }
        }
        for chunk in snapshot.chunks_for(7) {
            for member in split_group_members(&chunk.data) {
                if let Some(record) = decode_group_member(member) {
                    result.actors.insert(record.sid);
                }
            }
        }
        for chunk in &snapshot.chunks {
            result.add_unit(&chunk.data, 0, &mut active, true);
            if chunk.container_type == 15 && matches!(chunk.chunk_id, 214 | 217) {
                result.add_actor(&chunk.data);
            }
        }
        let mut packets: Vec<_> = snapshot.packets.iter().collect();
        packets.sort_by_key(|p| (p.time_ms, p.index));
        for packet in packets {
            let data = &packet.data;
            let time = packet.time_ms;
            result.add_actor(data);
            if result.add_unit(data, time, &mut active, false) {
                continue;
            }
            match source_frame(packet) {
                Some(SourceFrame::Retire { unit }) => {
                    if let Some(i) = active.remove(&unit) {
                        result.units.get_mut(&unit).unwrap()[i].end = Some(time);
                    }
                }
                Some(SourceFrame::Reset) => {
                    for (unit, i) in std::mem::take(&mut active) {
                        result.units.get_mut(&unit).unwrap()[i].end = Some(time);
                    }
                }
                Some(SourceFrame::Cast { skill, source }) => {
                    result
                        .casts
                        .entry(skill)
                        .or_default()
                        .push((time, packet.index, source));
                }
                None => {}
            }
        }
        result.actors.remove(&0);
        for records in result.units.values_mut() {
            records.sort_by_key(|record| record.start);
        }
        result
    }
    fn add_actor(&mut self, data: &[u8]) {
        if let Some(aid) = actor_id(data) {
            self.actors.insert(aid);
        }
    }
    fn add_unit(
        &mut self,
        data: &[u8],
        time: i32,
        active: &mut BTreeMap<u32, usize>,
        initial: bool,
    ) -> bool {
        let Some((unit, owner)) = unit_owner(data) else {
            return false;
        };
        let records = self.units.entry(unit).or_default();
        if let Some(&index) = active.get(&unit) {
            records[index].end = Some(time);
        }
        active.insert(unit, records.len());
        records.push(Unit {
            start: time,
            end: None,
            owner,
            initial,
        });
        true
    }
    fn cast_candidates(
        &self,
        skill: u16,
        time: i32,
        index: Option<usize>,
        window: Option<i32>,
        direction: Direction,
    ) -> Vec<u32> {
        let Some(casts) = self.casts.get(&skill) else {
            return Vec::new();
        };
        let same_or_before = |entry: &(i32, usize, u32)| match index {
            Some(i) => (entry.0, entry.1) < (time, i),
            None => entry.0 <= time,
        };
        let previous = casts.partition_point(same_or_before);
        let within = |delta: i64| window.is_none_or(|w| delta <= i64::from(w));
        if direction != Direction::Before
            && previous > 0
            && within(i64::from(time) - i64::from(casts[previous - 1].0))
        {
            let stamp = casts[previous - 1].0;
            let first = casts.partition_point(|entry| entry.0 < stamp);
            return unique(casts[first..previous].iter().map(|entry| entry.2));
        }
        let next = if index.is_some() {
            previous
        } else {
            casts.partition_point(|entry| entry.0 < time)
        };
        if direction != Direction::After
            && next < casts.len()
            && within(i64::from(casts[next].0) - i64::from(time))
        {
            let stamp = casts[next].0;
            let stop = casts.partition_point(|entry| entry.0 <= stamp);
            return unique(casts[next..stop].iter().map(|entry| entry.2));
        }
        Vec::new()
    }
    pub fn resolve(
        &self,
        source: u32,
        skill: u16,
        time: i32,
        index: Option<usize>,
        window: Option<i32>,
        direction: Direction,
    ) -> Attribution {
        let mut result = Attribution {
            source,
            raw_source: source,
            source_status: SourceStatus::Unresolved,
            source_method: SourceMethod::Unresolved,
            source_candidates: Vec::new(),
        };
        let records = self.units.get(&source).map(Vec::as_slice).unwrap_or(&[]);
        let position = records.partition_point(|record| record.start <= time);
        if let Some(record) = position.checked_sub(1).map(|i| &records[i]) {
            if record.end.is_none_or(|end| time < end) {
                let first = records.partition_point(|earlier| earlier.start < record.start);
                let owners = unique(records[first..position].iter().map(|row| row.owner));
                if owners.len() > 1 {
                    result.source_status = SourceStatus::Candidate;
                    result.source_method = SourceMethod::AmbiguousUnit;
                    result.source_candidates = owners;
                } else {
                    result.source = record.owner;
                    result.source_status = SourceStatus::Confirmed;
                    result.source_method = if record.initial {
                        SourceMethod::InitialUnit
                    } else {
                        SourceMethod::Unit
                    };
                }
                return result;
            }
        }
        if self.actors.contains(&source) {
            result.source_status = SourceStatus::Confirmed;
            result.source_method = SourceMethod::Actor;
        } else {
            let (method, candidates) = if position > 0 {
                (SourceMethod::RetiredUnit, vec![records[position - 1].owner])
            } else if !records.is_empty() {
                (
                    SourceMethod::FutureUnit,
                    unique(
                        records
                            .iter()
                            .take_while(|row| row.start == records[0].start)
                            .map(|row| row.owner),
                    ),
                )
            } else {
                (
                    SourceMethod::CastTime,
                    self.cast_candidates(skill, time, index, window, direction),
                )
            };
            if !candidates.is_empty() {
                result.source_status = SourceStatus::Candidate;
                result.source_method = method;
                result.source_candidates = candidates;
            }
        }
        result
    }
}
fn unique(values: impl Iterator<Item = u32>) -> Vec<u32> {
    values.collect::<BTreeSet<_>>().into_iter().collect()
}
pub fn matches_source(
    row: &Attribution,
    damage: i32,
    filter: Option<i64>,
    include_zero: bool,
) -> bool {
    if !include_zero && damage <= 0 {
        return false;
    }
    let pending = row.source_status != SourceStatus::Confirmed;
    match filter {
        Some(-1) => pending,
        Some(id) => i64::from(row.source) == id,
        None => !pending,
    }
}
