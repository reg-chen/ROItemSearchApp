//! Application-level replay queries over observed packets; not simulated combat.
use super::{
    source::{Direction, SourceIndex, SourceStatus},
    status::{monster_hp_by_hit, target_status_intervals, HpSample, StatusTimeline},
};
use crate::core::entities::skills::SkillIndex;
use crate::io::rrf::viewer_packets::{drop_frame, vanish_frame};
use crate::io::rrf::{
    self,
    actor::{decode_actor_entry, decode_group_member, split_group_members},
    packet::{decode_ground_cast, decode_hit, RecordedHit},
    ReplaySnapshot,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActorChoice {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub start_ms: i32,
    pub end_ms: i32,
    pub sources: Vec<ActorChoice>,
    pub targets: Vec<ActorChoice>,
    pub partial: bool,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Statistics,
    History,
    Drops,
    Death,
    Packets,
}
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chart {
    Total,
    Line,
    Stacked,
    Stairs,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    pub abilities: bool,
    pub zero_damage: bool,
    pub status: bool,
    pub state_change: bool,
    pub packets: bool,
    pub ground_direction: String,
    pub ground_window_ms: i32,
    pub shared_window_ms: i32,
    pub vanish: Vec<u8>,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            abilities: false,
            zero_damage: false,
            status: false,
            state_change: false,
            packets: false,
            ground_direction: "both".into(),
            ground_window_ms: 20,
            shared_window_ms: 100,
            vanish: vec![],
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub file: String,
    pub tab: Tab,
    pub chart: Chart,
    pub source: Option<String>,
    pub target: Option<String>,
    pub start_ms: Option<i32>,
    pub end_ms: Option<i32>,
    pub cursor_ms: Option<i32>,
    pub page: usize,
    pub page_size: usize,
    #[serde(default)]
    pub options: Options,
}
#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub id: String,
    pub cells: Vec<Value>,
    #[serde(rename = "timeMs", skip_serializing_if = "Option::is_none")]
    pub time_ms: Option<i32>,
}
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub rows: Vec<Row>,
    pub has_previous: bool,
    pub has_next: bool,
    pub summary: Option<String>,
    pub chart_geometry: Option<Value>,
    pub chart_rows: Option<Vec<Row>>,
    pub chart_headers: Option<Vec<&'static str>>,
    pub unsupported: bool,
}
#[derive(Debug)]
pub enum ViewerError {
    Replay(rrf::ReplayError),
    InvalidFile,
    InvalidQuery,
}
impl std::fmt::Display for ViewerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ViewerError {}
impl From<rrf::ReplayError> for ViewerError {
    fn from(e: rrf::ReplayError) -> Self {
        Self::Replay(e)
    }
}
pub struct ReplayViewer {
    metadata: Metadata,
    snapshot: ReplaySnapshot,
    hits: Vec<RecordedHit>,
    source_index: SourceIndex,
    hp: BTreeMap<usize, Vec<HpSample>>,
    status: StatusTimeline,
    names: BTreeMap<u32, String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Skill {
    Id(u16),
    Offhand,
}
impl Skill {
    fn name(self) -> String {
        match self {
            Self::Id(id) => format!("#{id}"),
            Self::Offhand => "#0 (offhand)".into(),
        }
    }
    fn display(self, skills: Option<&SkillIndex>) -> String {
        match (self, skills) {
            (Self::Id(0), Some(_)) => "普通攻擊".into(),
            (Self::Offhand, Some(_)) => "普通攻擊（副手）".into(),
            (Self::Id(id), Some(index)) => index
                .name_by_id(u32::from(id))
                .map(str::to_owned)
                .unwrap_or_else(|| self.name()),
            _ => self.name(),
        }
    }
}
struct Observed<'a> {
    hit: &'a RecordedHit,
    skill: Skill,
    damage: u32,
    source: u32,
    source_label: String,
    counts: bool,
    offhand: bool,
}
fn choice(ids: BTreeSet<u32>, names: &BTreeMap<u32, String>) -> Vec<ActorChoice> {
    ids.into_iter()
        .filter(|&id| id != 0)
        .map(|id| ActorChoice {
            id: id.to_string(),
            name: names.get(&id).cloned().unwrap_or_else(|| format!("#{id}")),
        })
        .collect()
}
fn id_filter(value: &Option<String>) -> Result<Option<u32>, ViewerError> {
    value
        .as_ref()
        .map(|id| id.parse().map_err(|_| ViewerError::InvalidQuery))
        .transpose()
}
fn numeric(n: impl ToString) -> Value {
    Value::String(n.to_string())
}
fn row(id: impl ToString, cells: Vec<Value>) -> Row {
    Row {
        id: id.to_string(),
        cells,
        time_ms: None,
    }
}
fn page_rows(mut rows: Vec<Row>, q: &Query, view: &mut View) {
    let size = q.page_size.clamp(1, 1000);
    let start = q.page.saturating_mul(size);
    view.has_previous = start > 0 && !rows.is_empty();
    view.has_next = start.saturating_add(size) < rows.len();
    if start >= rows.len() {
        return;
    }
    rows.truncate(start.saturating_add(size));
    view.rows = rows.split_off(start);
}
impl ReplayViewer {
    pub fn open(id: String, name: String, bytes: &[u8]) -> Result<Self, ViewerError> {
        Self::from_snapshot(id, name, rrf::read(bytes)?)
    }
    pub fn from_snapshot(
        id: String,
        name: String,
        mut snapshot: ReplaySnapshot,
    ) -> Result<Self, ViewerError> {
        if id.is_empty() {
            return Err(ViewerError::InvalidFile);
        }
        snapshot.packets.sort_by_key(|p| (p.time_ms, p.index));
        let start_ms = snapshot.packets.first().map_or(0, |p| p.time_ms.max(0));
        let end_ms = snapshot.packets.last().map_or(0, |p| p.time_ms.max(0));
        let mut names = BTreeMap::new();
        for chunk in snapshot.chunks_for(7) {
            for m in split_group_members(&chunk.data) {
                if let Some(m) = decode_group_member(m) {
                    if !m.name.is_empty() {
                        names.insert(m.sid, m.name);
                    }
                }
            }
        }
        for packet in &snapshot.packets {
            if let Some(a) = decode_actor_entry(packet) {
                if !a.name.is_empty() {
                    if let Some(aid) = rrf::observation::actor_id(&packet.data) {
                        names.insert(aid, a.name);
                    }
                }
            }
        }
        let hits: Vec<_> = snapshot.packets.iter().filter_map(decode_hit).collect();
        let source_index = SourceIndex::new(&snapshot);
        let mut sources = BTreeSet::new();
        for hit in &hits {
            sources.insert(hit.source_aid);
            let a = source_index.resolve(
                hit.source_aid,
                hit.skill_id,
                hit.time_ms,
                Some(hit.packet_index),
                Some(20),
                Direction::Both,
            );
            if a.source_status == SourceStatus::Confirmed {
                sources.insert(a.source);
            }
        }
        let targets = choice(hits.iter().map(|h| h.target_did).collect(), &names);
        let metadata = Metadata {
            id,
            name,
            start_ms,
            end_ms,
            sources: choice(sources, &names),
            targets,
            partial: snapshot.partial_packet || snapshot.partial_chunk,
        };
        let hp = monster_hp_by_hit(&snapshot.packets);
        let status = target_status_intervals(&snapshot.packets);
        Ok(Self {
            metadata,
            snapshot,
            hits,
            source_index,
            hp,
            status,
            names,
        })
    }
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }
    fn name(&self, id: u32) -> String {
        self.names
            .get(&id)
            .map_or_else(|| format!("#{id}"), |name| format!("{name} (#{id})"))
    }
    fn bounds(&self, q: &Query) -> Result<(i32, i32), ViewerError> {
        if q.file != self.metadata.id {
            return Err(ViewerError::InvalidFile);
        }
        let start = q.start_ms.unwrap_or(self.metadata.start_ms);
        let end = q.end_ms.unwrap_or(self.metadata.end_ms);
        if start < self.metadata.start_ms || end > self.metadata.end_ms || start > end {
            return Err(ViewerError::InvalidQuery);
        }
        Ok((start, q.cursor_ms.unwrap_or(end).clamp(start, end)))
    }
    fn observed<'a>(
        &'a self,
        q: &Query,
        start: i32,
        end: i32,
    ) -> Result<Vec<Observed<'a>>, ViewerError> {
        let source = id_filter(&q.source)?;
        let target = id_filter(&q.target)?;
        let dir = match q.options.ground_direction.as_str() {
            "both" => Direction::Both,
            "after" => Direction::After,
            "before" => Direction::Before,
            _ => return Err(ViewerError::InvalidQuery),
        };
        let a = self.hits.partition_point(|h| h.time_ms < start);
        let b = self.hits.partition_point(|h| h.time_ms <= end);
        let mut out = vec![];
        for h in &self.hits[a..b] {
            if target.is_some_and(|t| h.target_did != t) || h.is_sp_damage.unwrap_or(0) != 0 {
                continue;
            }
            let window = if matches!(h.skill_id, 134 | 298) {
                q.options.shared_window_ms
            } else {
                q.options.ground_window_ms
            }
            .clamp(0, 5000);
            let at = self.source_index.resolve(
                h.source_aid,
                h.skill_id,
                h.time_ms,
                Some(h.packet_index),
                Some(window),
                dir,
            );
            let confirmed = at.source_status == SourceStatus::Confirmed;
            let sid = if confirmed { at.source } else { at.raw_source };
            if source.is_some_and(|s| s != sid) {
                continue;
            }
            let source_label = if confirmed {
                self.name(sid)
            } else {
                format!(
                    "#{} [{:?}: {:?}]",
                    sid, at.source_status, at.source_candidates
                )
            };
            let left = h.damage2.unwrap_or(0);
            if h.damage > 0 || (h.damage == 0 && q.options.zero_damage) {
                out.push(Observed {
                    hit: h,
                    skill: Skill::Id(h.skill_id),
                    damage: h.damage as u32,
                    source: sid,
                    source_label: source_label.clone(),
                    counts: h.damage > 0 || left <= 0,
                    offhand: false,
                });
            }
            if left > 0 {
                out.push(Observed {
                    hit: h,
                    skill: Skill::Offhand,
                    damage: left as u32,
                    source: sid,
                    source_label,
                    counts: h.damage <= 0,
                    offhand: true,
                });
            }
        }
        Ok(out)
    }
    pub fn query(&self, q: &Query) -> Result<View, ViewerError> {
        self.query_with_skills(q, None)
    }

    /// Resolve observed skill IDs using the caller's current immutable Catalog.
    /// Missing/ambiguous names do not invalidate replay events.
    pub fn query_with_skills(
        &self,
        q: &Query,
        skills: Option<&SkillIndex>,
    ) -> Result<View, ViewerError> {
        let (start, end) = self.bounds(q)?;
        let mut skill_labels = BTreeMap::<Skill, String>::new();
        let mut view = View::default();
        let rows = match q.tab {
            Tab::History => {
                let observed = self.observed(q, start, end)?;
                let mut rows = Vec::new();
                let mut index = 0usize;
                let limit = q.page_size.clamp(1, 1000);
                let skip = q.page.saturating_mul(limit);
                for hit in observed {
                    if index >= skip && rows.len() < limit {
                        let status = if q.options.status {
                            self.status
                                .hit_states
                                .get(&hit.hit.packet_index)
                                .map(|s| format!("{s:?}"))
                        } else {
                            None
                        };
                        let hp = if !hit.offhand || hit.hit.damage < 0 {
                            self.hp.get(&hit.hit.packet_index).map(|samples| {
                                samples
                                    .iter()
                                    .map(|x| match x.maximum {
                                        Some(m) => format!("{}/{}", x.hp, m),
                                        None => x.hp.to_string(),
                                    })
                                    .collect::<Vec<_>>()
                                    .join(" · ")
                            })
                        } else {
                            None
                        };
                        rows.push(row(
                            format!("{}:{}", hit.hit.packet_index, u8::from(hit.offhand)),
                            vec![
                                numeric(hit.hit.time_ms),
                                json!(skill_labels
                                    .entry(hit.skill)
                                    .or_insert_with(|| hit.skill.display(skills))),
                                json!(hit.source_label),
                                json!(self.name(hit.hit.target_did)),
                                numeric(hit.damage),
                                numeric(hit.hit.level),
                                numeric(hit.hit.hit_count),
                                numeric(hit.hit.attack_mt),
                                numeric(hit.hit.attacked_mt),
                                json!(status),
                                json!(hp),
                            ],
                        ));
                    }
                    index += 1;
                }
                view.rows = rows;
                view.has_previous = skip > 0 && index > 0;
                view.has_next = skip.saturating_add(limit) < index;
                // The legacy viewer inserts non-hit state/ability/vanish rows; not emulated.
                view.unsupported =
                    q.options.abilities || q.options.state_change || !q.options.vanish.is_empty();
                return Ok(view);
            }
            Tab::Statistics => {
                let events = self.observed(q, start, end)?;
                let (rows, geometry, chart_rows) = statistics(&events, q.chart, start, end, skills);
                view.chart_geometry = geometry;
                view.chart_rows = Some(chart_rows);
                view.chart_headers = Some(vec!["replay.time", "replay.name", "replay.damage"]);
                rows
            }
            Tab::Packets => {
                let slice = &self.snapshot.packets;
                let a = slice.partition_point(|p| p.time_ms < start);
                let b = slice.partition_point(|p| p.time_ms <= end);
                let size = q.page_size.clamp(1, 1000);
                let skip = q.page.saturating_mul(size);
                view.has_previous = skip > 0 && a < b;
                view.has_next = skip.saturating_add(size) < b - a;
                view.rows = slice[a..b]
                    .iter()
                    .skip(skip)
                    .take(size)
                    .map(|p| {
                        let mut packet = row(
                            p.index,
                            vec![
                                json!(p.timestamp()),
                                json!(p.packet_name()),
                                numeric(p.data.len()),
                                json!(hex(&p.data, 256)),
                            ],
                        );
                        packet.time_ms = Some(p.time_ms);
                        packet
                    })
                    .collect();
                return Ok(view);
            }
            Tab::Drops => {
                // Raw captures cannot identify whether a player dropped the item.
                // Do not infer a source from mere proximity to death.
                view.unsupported = true;
                if q.source.is_some() || q.target.is_some() {
                    vec![]
                } else {
                    self.snapshot
                        .packets
                        .iter()
                        .filter(|p| (start..=end).contains(&p.time_ms))
                        .filter_map(|p| {
                            let d = drop_frame(p)?;
                            Some(row(
                                p.index,
                                vec![
                                    json!(p.timestamp()),
                                    Value::Null,
                                    json!(format!("#{}", d.item_id)),
                                    numeric(d.amount),
                                    numeric(d.x),
                                    numeric(d.y),
                                    Value::Null,
                                ],
                            ))
                        })
                        .collect()
                }
            }
            Tab::Death => {
                view.unsupported = true;
                // Count only observed monster vanish mode=1 with current actor identity
                // known; do not present drop rates without source attribution.
                let target = id_filter(&q.target)?;
                let mut active = BTreeMap::new();
                let mut deaths: BTreeMap<(i64, String), u64> = BTreeMap::new();
                for p in self
                    .snapshot
                    .packets
                    .iter()
                    .take_while(|p| p.time_ms <= end)
                {
                    if matches!(p.header, 0x0091 | 0x0092 | 0x0ac7) {
                        active.clear()
                    }
                    if let (Some(a), Some(aid)) =
                        (decode_actor_entry(p), rrf::observation::actor_id(&p.data))
                    {
                        if a.fields.get("object_type") == Some(&5) {
                            active.insert(aid, (*a.fields.get("job").unwrap_or(&0), a.name));
                        } else {
                            active.remove(&aid);
                        }
                    }
                    if let Some(v) = vanish_frame(p) {
                        if let Some((job, name)) = active.remove(&v.aid).filter(|_| {
                            v.mode == 1
                                && p.time_ms >= start
                                && target.is_none_or(|t| t == v.aid)
                                && q.source.is_none()
                        }) {
                            *deaths.entry((job, name)).or_default() += 1;
                        }
                    }
                }
                deaths
                    .into_iter()
                    .map(|((job, name), count)| {
                        row(
                            format!("monster:{job}:{name}"),
                            vec![
                                json!(format!("{name} (#{job})")),
                                numeric(count),
                                Value::Null,
                            ],
                        )
                    })
                    .collect()
            }
        };
        page_rows(rows, q, &mut view);
        Ok(view)
    }
    pub fn packet_detail(&self, index: usize) -> Option<View> {
        self.packet_detail_with_skills(index, None)
    }
    pub fn packet_detail_with_skills(
        &self,
        index: usize,
        skills: Option<&SkillIndex>,
    ) -> Option<View> {
        let p = self.snapshot.packets.iter().find(|p| p.index == index)?;
        let mut rows = vec![
            row(
                "opcode",
                vec![json!("opcode"), json!(format!("0x{:04X}", p.header))],
            ),
            row(
                "raw",
                vec![json!("raw_hex"), json!(hex(&p.data, p.data.len()))],
            ),
            row(
                "length",
                vec![json!("captured_size"), numeric(p.data.len())],
            ),
        ];
        let decoded = decode_hit(p)
            .and_then(|h| serde_json::to_value(h).ok())
            .or_else(|| decode_actor_entry(p).and_then(|a| serde_json::to_value(a).ok()))
            .or_else(|| decode_ground_cast(p).and_then(|c| serde_json::to_value(c).ok()))
            .or_else(|| drop_frame(p).and_then(|d| serde_json::to_value(d).ok()))
            .or_else(|| vanish_frame(p).and_then(|d| serde_json::to_value(d).ok()));
        if let Some(Value::Object(fields)) = decoded {
            for (key, value) in fields {
                rows.push(row(&key, vec![json!(key), json!(value.to_string())]));
                if key == "skill_id" && skills.is_some() {
                    if let Some(id) = value.as_u64().and_then(|n| u16::try_from(n).ok()) {
                        rows.push(row(
                            "skill_name",
                            vec![json!("skill_name"), json!(Skill::Id(id).display(skills))],
                        ));
                    }
                }
            }
        }
        Some(View {
            rows,
            unsupported: decode_hit(p).is_none()
                && decode_actor_entry(p).is_none()
                && decode_ground_cast(p).is_none()
                && drop_frame(p).is_none()
                && vanish_frame(p).is_none(),
            ..View::default()
        })
    }
}
fn hex(bytes: &[u8], limit: usize) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in bytes.iter().take(limit) {
        if !out.is_empty() {
            out.push(' ')
        }
        let _ = write!(out, "{b:02X}");
    }
    if bytes.len() > limit {
        out.push_str(" …")
    }
    out
}
#[derive(Default)]
struct Aggregate {
    total: u128,
    count: u128,
    latest: u128,
}
fn statistics(
    events: &[Observed<'_>],
    chart: Chart,
    start: i32,
    end: i32,
    skill_index: Option<&SkillIndex>,
) -> (Vec<Row>, Option<Value>, Vec<Row>) {
    let last_sec = events.last().map(|h| h.hit.time_ms / 1000 - 1);
    let mut groups: BTreeMap<u32, (String, Aggregate, BTreeMap<Skill, Aggregate>)> =
        BTreeMap::new();
    let mut seconds: BTreeMap<(i32, u32), u128> = BTreeMap::new();
    for event in events {
        let group = groups.entry(event.source).or_insert_with(|| {
            (
                event.source_label.clone(),
                Aggregate::default(),
                BTreeMap::new(),
            )
        });
        let sec = event.hit.time_ms / 1000;
        for stat in [&mut group.1, group.2.entry(event.skill).or_default()] {
            stat.total += u128::from(event.damage);
            if event.counts || event.offhand {
                stat.count += 1
            }
            if Some(sec) == last_sec {
                stat.latest += u128::from(event.damage)
            }
        }
        *seconds.entry((sec, event.source)).or_default() += u128::from(event.damage);
    }
    let mut sorted: Vec<_> = groups.iter().collect();
    sorted.sort_by_key(|(id, (_, a, _))| (std::cmp::Reverse(a.total), **id));
    let mut rows = vec![];
    for (&id, (name, total, skills)) in &sorted {
        rows.push(row(
            id,
            vec![
                json!(name),
                Value::Null,
                numeric(total.total),
                numeric(total.latest),
            ],
        ));
        let mut sorted_skills: Vec<_> = skills.iter().collect();
        sorted_skills.sort_by_key(|(id, a)| (std::cmp::Reverse(a.total), **id));
        for (&skill, stat) in sorted_skills {
            let avg = if let Some(quotient) = stat.total.checked_div(stat.count) {
                let rem = stat.total % stat.count;
                quotient
                    + u128::from(
                        rem * 2 > stat.count || (rem * 2 == stat.count && quotient % 2 == 1),
                    )
            } else {
                0
            };
            rows.push(row(
                format!("{id}:{}", skill.name()),
                vec![
                    json!(format!("↳ {} ({})", skill.display(skill_index), stat.count)),
                    numeric(avg),
                    numeric(stat.total),
                    numeric(stat.latest),
                ],
            ));
        }
    }
    let mut chart_rows = vec![];
    let mut series = vec![];
    if matches!(chart, Chart::Total) {
        let max = sorted.first().map(|v| v.1 .1.total).unwrap_or(0).max(1) as f64;
        let width = 1.0 / sorted.len().max(1) as f64;
        for (i, (&id, (name, stat, _))) in sorted.iter().take(64).copied().enumerate() {
            let h = stat.total as f64 / max;
            series.push(json!({"label":name,"marks":[{"type":"rect","x":i as f64*width,"y":1.0-h,"width":width*0.85,"height":h,"label":stat.total.to_string()}]}));
            chart_rows.push(row(id, vec![Value::Null, json!(name), numeric(stat.total)]));
        }
    } else {
        // One-second buckets. Bound chart projections to the latest 2,000 seconds;
        // statistics above still include the entire selected range.
        let first = (start / 1000).max(end / 1000 - 1999);
        let last = end / 1000;
        let len = (last - first + 1).max(1) as f64;
        let mut stacks: BTreeMap<i32, u128> = BTreeMap::new();
        let mut max = 1u128;
        for (&(sec, _), &v) in &seconds {
            if sec >= first {
                let s = stacks.entry(sec).or_default();
                *s += v;
                max = max.max(if matches!(chart, Chart::Stacked) {
                    *s
                } else {
                    v
                });
            }
        }
        stacks.clear();
        for (&id, (name, _, _)) in sorted.iter().take(64).copied() {
            let mut marks = vec![];
            let mut points = vec![];
            for sec in first..=last {
                let value = seconds.get(&(sec, id)).copied().unwrap_or(0);
                let x = f64::from(sec - first) / len;
                let h = value as f64 / max as f64;
                if value > 0 && chart_rows.len() < 2000 {
                    chart_rows.push(row(
                        format!("{id}:{sec}"),
                        vec![numeric(sec), json!(name), numeric(value)],
                    ));
                }
                if matches!(chart, Chart::Stacked) {
                    let offset = stacks.entry(sec).or_default();
                    if value > 0 {
                        marks.push(json!({"type":"rect","x":x,"y":(1.0-(*offset+value) as f64/max as f64).max(0.0),"width":0.9/len,"height":h,"label":value.to_string()}));
                    }
                    *offset += value
                } else {
                    if matches!(chart, Chart::Stairs) && !points.is_empty() {
                        let last_point: &Vec<f64> = points.last().unwrap();
                        points.push(vec![x, last_point[1]])
                    }
                    points.push(vec![x, (1.0 - h).max(0.0)]);
                }
            }
            if points.len() >= 2 {
                marks.push(json!({"type":"line","points":points}));
            }
            series.push(json!({"label":name,"marks":marks}));
        }
    }
    let geometry = (!series.is_empty()).then(|| json!({"label":"Recorded damage","series":series}));
    (rows, geometry, chart_rows)
}
