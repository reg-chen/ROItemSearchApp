//! Selected food/skill buffs and learned passive skills. Compile the catalog
//! once; each calculation retains its own ordered skill and stat state.
use crate::core::calculation::movement::{BuffMovement, JobMovement};
use crate::core::entities::build::{format_custom_id, parse_legacy_effect_id};
use crate::effects::{lower_program, EffectOrigin, EquipmentInstruction};
use crate::eval::{Context, GradeInput};
use crate::execute::{execute_equipment, execute_equipment_traced, EvaluatedAction, Report};
use crate::script::parse_lines;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BuffId(u128);

impl TryFrom<String> for BuffId {
    type Error = String;
    fn try_from(value: String) -> Result<Self, String> {
        Self::parse(&value)
    }
}

impl From<BuffId> for String {
    fn from(id: BuffId) -> Self {
        format_custom_id(id.0)
    }
}

impl BuffId {
    pub fn parse(id: &str) -> Result<Self, String> {
        parse_legacy_effect_id(id, "buff").map(Self)
    }

    pub(crate) fn get(self) -> u128 {
        self.0
    }
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    legacy_label: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    skill_ids: Vec<u32>,
    #[serde(default)]
    job_ids: Vec<u32>,
    #[serde(default)]
    buff_ids: Vec<u32>,
    exclusive_groups: Vec<String>,
    // Old JSON may have used an incorrect EFST for a checkbox.
    #[serde(default)]
    legacy_status_ids: Option<Vec<u32>>,
    #[serde(default)]
    level_policy: Option<BuffLevelPolicy>,
    #[serde(default)]
    target_monster_ids: Option<Vec<u32>>,
    effect_lines: Vec<String>,
    #[serde(default)]
    label_en: Option<String>,
    #[serde(default)]
    movement: Option<BuffMovement>,
}

/// Resolve a selected skill buff from the actual learned/granted level.
/// The explicit preset is used only when no valid local level is available.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BuffLevelPolicy {
    pub skill_id: u32,
    pub max_level: u16,
    pub preset_level: u16,
    /// A teammate-only status cannot infer its caster level from this player.
    #[serde(default)]
    pub external_only: bool,
}

impl BuffLevelPolicy {
    fn resolve(self, id: BuffId, context: &Context) -> u16 {
        self.resolve_level(
            context.selected_buff_levels.get(&id).copied(),
            &context.enabled_skills,
        )
    }
    /// Shared calculation and projection resolution; explicit level is validated by the catalog.
    pub fn resolve_level(self, explicit: Option<u16>, enabled_skills: &HashMap<u32, i128>) -> u16 {
        if let Some(level) = explicit {
            return level;
        }
        if self.external_only {
            return self.preset_level;
        }
        enabled_skills
            .get(&self.skill_id)
            .and_then(|level| u16::try_from(*level).ok())
            .filter(|level| (1..=self.max_level).contains(level))
            .unwrap_or(self.preset_level)
    }
}

#[derive(Deserialize)]
struct Document {
    schema_version: u32,
    entries: Vec<Entry>,
    #[serde(default)]
    selection_presets: Vec<BuffSelectionPreset>,
    #[serde(default)]
    category_overrides: Vec<String>,
    #[serde(default)]
    custom_entries: Vec<Entry>,
    #[serde(default)]
    job_movement: Vec<JobMovement>,
}

/// Item use presets select already existing status IDs. The item itself is
/// never a second effect program and is not stored as a selected buff.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all(serialize = "camelCase"))]
pub struct BuffSelectionPreset {
    pub item_id: u64,
    pub label: String,
    pub seconds: u32,
    pub member_ids: Vec<BuffId>,
    pub unmodeled_effects: Vec<UnmodeledBuffEffect>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all(serialize = "camelCase"))]
pub struct UnmodeledBuffEffect {
    pub kind: UnmodeledBuffKind,
    pub label: String,
    pub item_id: Option<u64>,
    pub seconds: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UnmodeledBuffKind {
    PeriodicHpRecovery,
    PeriodicSpRecovery,
    MovementSpeed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SelectedPhase {
    Ordinary,
    Focus,
    Deferred,
}

struct SelectedProgram {
    id: BuffId,
    supplemental: bool,
    label: String,
    label_en: Option<String>,
    movement: Option<BuffMovement>,
    category: String,
    skill_ids: Vec<u32>,
    job_ids: Vec<u32>,
    buff_ids: Vec<u32>,
    legacy_status_ids: Vec<u32>,
    level_policy: Option<BuffLevelPolicy>,
    exclusive_groups: Vec<String>,
    instructions: Vec<EquipmentInstruction>,
    target_monster_ids: Option<HashSet<u32>>,
    phase: SelectedPhase,
}

/// Read-only source labels and selectors; not an eligibility or effect grant.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffDisplay<'a> {
    pub id: BuffId,
    /// Ordering provenance, independent of calculation and legacy restore.
    pub supplemental: bool,
    pub label: &'a str,
    pub label_en: Option<&'a str>,
    pub movement: Option<&'a BuffMovement>,
    pub category: &'a str,
    pub skill_ids: &'a [u32],
    pub job_ids: &'a [u32],
    pub buff_ids: &'a [u32],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level_policy: Option<BuffLevelPolicy>,
    pub exclusive_groups: &'a [String],
}

pub struct BuffCatalog {
    selected: Vec<SelectedProgram>,
    passive: HashMap<u32, Vec<EquipmentInstruction>>,
    selection_presets: Vec<BuffSelectionPreset>,
    job_movement: Vec<JobMovement>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct BuffResult {
    /// Pre-read enables/uses skills before the equipment prepass; never aggregate.
    pub prepass: Vec<Report>,
    pub selected: Vec<Report>,
    pub passive: Vec<Report>,
    pub deferred: Vec<Report>,
}

impl BuffCatalog {
    pub fn read(selected: &[u8], passive: &str) -> Result<Self, String> {
        let doc: Document = serde_json::from_slice(selected).map_err(|e| e.to_string())?;
        Self::read_document(doc, passive)
    }

    fn read_document(mut doc: Document, passive: &str) -> Result<Self, String> {
        if doc.schema_version != 1 {
            return Err("unsupported buff catalog schema".into());
        }
        // Custom entries use exactly the same Entry format as the frozen
        // corpus, with optional domain-specific structured movement effects.
        let mut overridden = HashSet::new();
        for id in doc.category_overrides {
            if !overridden.insert(id.clone()) {
                return Err("duplicate NPC buff reclassification".into());
            }
            let row = doc
                .entries
                .iter_mut()
                .find(|row| row.id == id)
                .ok_or("unknown NPC buff reclassification ID")?;
            row.category = "npc".to_owned();
        }
        let mut status_ids: HashSet<_> = doc
            .entries
            .iter()
            .flat_map(|row| row.buff_ids.iter().copied())
            .collect();
        let original_count = doc.entries.len();
        for entry in doc.custom_entries {
            if entry.category == "npc"
                && (!entry.skill_ids.is_empty()
                    || !entry.job_ids.is_empty()
                    || entry.buff_ids.is_empty()
                    || entry.effect_lines.is_empty()
                    || entry
                        .buff_ids
                        .iter()
                        .any(|id| *id == 0 || !status_ids.insert(*id)))
            {
                return Err("invalid or duplicate NPC buff status source".into());
            }
            doc.entries.push(entry);
        }
        let mut job_ids = BTreeSet::new();
        if doc.job_movement.iter().any(|row| {
            row.job_id == 0
                || !job_ids.insert(row.job_id)
                || !(1..=100).contains(&row.delay_reduction)
                || row.source.trim().is_empty()
        }) {
            return Err("invalid job movement rules".into());
        }
        let mut movement_items = BTreeSet::new();
        let total_stat =
            Regex::new(r"\btotal_(STR|AGI|VIT|INT|DEX|LUK|POW|STA|WIS|SPL|CON|CRT)\b").unwrap();
        let focus_stat = Regex::new(r"\bskill_focus_(AGI|DEX)\b").unwrap();
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for (index, entry) in doc.entries.into_iter().enumerate() {
            let id = BuffId::parse(&entry.id)?;
            if !seen.insert(id) {
                return Err(format!("duplicate buff {:?}", id));
            }
            let target_monster_ids = entry
                .target_monster_ids
                .map(|ids| {
                    let count = ids.len();
                    let set: HashSet<_> = ids.into_iter().collect();
                    if entry.category != "npc"
                        || count == 0
                        || set.len() != count
                        || set.contains(&0)
                    {
                        return Err("invalid NPC monster ID scope".to_owned());
                    }
                    Ok(set)
                })
                .transpose()?;
            if entry
                .movement
                .as_ref()
                .is_some_and(|rule| !rule.validate(&mut movement_items, &entry.skill_ids))
            {
                return Err("invalid or duplicate movement buff effect".into());
            }
            if entry.level_policy.is_some_and(|policy| {
                !entry.skill_ids.contains(&policy.skill_id)
                    || policy.skill_id == 0
                    || !(1..=policy.max_level).contains(&policy.preset_level)
            }) {
                return Err(format!("invalid selected buff level policy: {}", entry.id));
            }
            let script = entry.effect_lines.join("\n");
            if script.contains("GetBuffLevel(") && entry.level_policy.is_none() {
                return Err(format!("missing level policy: {}", entry.id));
            }
            rows.push(SelectedProgram {
                id,
                supplemental: index >= original_count,
                label: entry.legacy_label,
                label_en: entry.label_en,
                movement: entry.movement,
                category: entry.category,
                skill_ids: entry.skill_ids,
                job_ids: entry.job_ids,
                legacy_status_ids: entry
                    .legacy_status_ids
                    .unwrap_or_else(|| entry.buff_ids.clone()),
                buff_ids: entry.buff_ids,
                level_policy: entry.level_policy,
                exclusive_groups: entry.exclusive_groups,
                instructions: lower_program(EffectOrigin::Buff(id.0), parse_lines(&script, 1)),
                target_monster_ids,
                phase: if total_stat.is_match(&script) {
                    SelectedPhase::Deferred
                } else if focus_stat.is_match(&script) {
                    SelectedPhase::Focus
                } else {
                    SelectedPhase::Ordinary
                },
            });
        }

        // Passive data is the original literal [skill_id] = { script } format.
        // Anchor block boundaries and reject stray content or duplicate IDs.
        let header = Regex::new(r"^\[(\d+)\]\s*=\s*\{$").unwrap();
        let mut blocks = HashMap::new();
        let mut block: Option<(u32, usize, String)> = None;
        for (line, raw) in passive.trim_start_matches('\u{feff}').lines().enumerate() {
            let clean = raw.split("--").next().unwrap_or("").trim();
            if let Some((id, first, body)) = &mut block {
                if clean == "}" || clean == "}," {
                    if blocks
                        .insert(
                            *id,
                            lower_program(
                                EffectOrigin::PassiveSkill(*id),
                                parse_lines(body, *first),
                            ),
                        )
                        .is_some()
                    {
                        return Err(format!("duplicate passive skill {id}"));
                    }
                    block = None;
                } else {
                    body.push_str(raw);
                    body.push('\n');
                }
            } else if let Some(found) = header.captures(clean) {
                let id = found[1].parse::<u32>().map_err(|e| e.to_string())?;
                if id == 0 {
                    return Err("zero passive skill ID".into());
                }
                block = Some((id, line + 2, String::new()));
            } else if !clean.is_empty() {
                return Err(format!("invalid passive definition at line {}", line + 1));
            }
        }
        if block.is_some() {
            return Err("unclosed passive definition".into());
        }
        let catalog = Self {
            selected: rows,
            passive: blocks,
            selection_presets: doc.selection_presets,
            job_movement: doc.job_movement,
        };
        let mut item_ids = HashSet::new();
        for preset in &catalog.selection_presets {
            if preset.item_id == 0
                || !item_ids.insert(preset.item_id)
                || preset.label.trim().is_empty()
                || preset.seconds == 0
                || preset.member_ids.len() < 2
                || preset.unmodeled_effects.iter().any(|effect| {
                    effect.item_id == Some(0)
                        || effect.label.trim().is_empty()
                        || effect.seconds == 0
                })
            {
                return Err("invalid buff selection preset".into());
            }
            catalog.validate_selection(&preset.member_ids)?;
        }
        Ok(catalog)
    }

    pub fn job_movement(&self) -> &[JobMovement] {
        &self.job_movement
    }

    pub fn selection_presets(&self) -> &[BuffSelectionPreset] {
        &self.selection_presets
    }

    /// Frozen legacy checkbox restore: any intersecting effect ID matches,
    /// then first matching entry wins each exclusive group in source order.
    pub fn restore_legacy_ids(&self, ids: &[u32]) -> Vec<BuffId> {
        self.restore_ids(ids, true)
    }

    /// Actual replay EFST identity, separate from historical checkbox IDs.
    pub fn restore_status_ids(&self, ids: &[u32]) -> Vec<BuffId> {
        self.restore_ids(ids, false)
    }

    fn restore_ids(&self, ids: &[u32], legacy: bool) -> Vec<BuffId> {
        let ids: HashSet<_> = ids.iter().copied().collect();
        let mut groups = HashSet::new();
        let mut result = Vec::new();
        for row in &self.selected {
            let sources = if legacy {
                &row.legacy_status_ids
            } else {
                &row.buff_ids
            };
            if !sources.iter().any(|id| ids.contains(id))
                || row.exclusive_groups.iter().any(|g| groups.contains(g))
            {
                continue;
            }
            groups.extend(row.exclusive_groups.iter().cloned());
            result.push(row.id);
        }
        result
    }
    pub fn displays(&self) -> impl Iterator<Item = BuffDisplay<'_>> {
        self.selected.iter().map(|row| BuffDisplay {
            id: row.id,
            supplemental: row.supplemental,
            label: &row.label,
            label_en: row.label_en.as_deref(),
            movement: row.movement.as_ref(),
            category: &row.category,
            skill_ids: &row.skill_ids,
            job_ids: &row.job_ids,
            buff_ids: &row.buff_ids,
            level_policy: row.level_policy,
            exclusive_groups: &row.exclusive_groups,
        })
    }

    /// The compiled source for a catalog entry, without selecting or applying it.
    pub fn display_program(&self, id: BuffId) -> Option<&[EquipmentInstruction]> {
        self.selected
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.instructions.as_slice())
    }

    pub fn display_monster_scope(&self, id: BuffId) -> Vec<u32> {
        let mut ids: Vec<_> = self
            .selected
            .iter()
            .find(|row| row.id == id)
            .and_then(|row| row.target_monster_ids.as_ref())
            .into_iter()
            .flatten()
            .copied()
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn selected_ids(&self) -> impl Iterator<Item = BuffId> + '_ {
        self.selected.iter().map(|row| row.id)
    }

    pub fn passive_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.passive.keys().copied()
    }

    /// Existing skills can be supplied by other players, not just the current
    /// job. Enforce identity and mutually exclusive groups, not current job.
    pub fn validate_selection(&self, selected: &[BuffId]) -> Result<(), String> {
        let selected_set: HashSet<_> = selected.iter().copied().collect();
        if selected_set.len() != selected.len() {
            return Err("duplicate buff selection".into());
        }
        let mut count = 0;
        let mut groups = HashSet::new();
        for row in self
            .selected
            .iter()
            .filter(|r| selected_set.contains(&r.id))
        {
            count += 1;
            for group in &row.exclusive_groups {
                if !groups.insert(group) {
                    return Err(format!("mutually exclusive buffs: {group}"));
                }
            }
        }
        if count != selected.len() {
            return Err("unknown buff ID".into());
        }
        Ok(())
    }

    /// Optional observed/caster-specified levels are kept apart from learned
    /// and granted abilities. An inactive preference never applies effects.
    pub fn validate_levels(&self, levels: &BTreeMap<BuffId, u16>) -> Result<(), String> {
        for (id, level) in levels {
            let policy = self
                .selected
                .iter()
                .find(|row| row.id == *id)
                .and_then(|row| row.level_policy)
                .ok_or_else(|| format!("buff has no configurable level: {id:?}"))?;
            if !(1..=policy.max_level).contains(level) {
                return Err(format!("invalid selected buff level: {id:?} Lv.{level}"));
            }
        }
        Ok(())
    }

    fn run(program: &[EquipmentInstruction], context: &mut Context, traced: bool) -> Report {
        context.current_slot = None;
        let mut report = if traced {
            execute_equipment_traced(program, context)
        } else {
            execute_equipment(program, context)
        };
        // Persistent modifiers and typed effect flags belong to the shared
        // aggregation, regardless of their source. The executor has already
        // applied grant/use state on the shared Context; do not aggregate it.
        report.events.retain(|event| {
            matches!(
                event.action,
                EvaluatedAction::Modify(_) | EvaluatedAction::Flag(_)
            )
        });
        report
    }

    pub(crate) fn run_selected(
        &self,
        selected: &[BuffId],
        phase: Option<SelectedPhase>,
        context: &mut Context,
        traced: bool,
    ) -> Vec<Report> {
        self.run_selected_indexed(selected, phase, context, traced)
            .into_iter()
            .map(|(_, report)| report)
            .collect()
    }

    /// Keep catalog order when a dependent effect executes in a later phase.
    pub(crate) fn run_selected_indexed(
        &self,
        selected: &[BuffId],
        phase: Option<SelectedPhase>,
        context: &mut Context,
        traced: bool,
    ) -> Vec<(usize, Report)> {
        context.grade = GradeInput::Scalar(0);
        let selected: HashSet<_> = selected.iter().copied().collect();
        let target = context.target_monster_id;
        self.selected
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                selected.contains(&row.id)
                    && phase.is_none_or(|phase| phase == row.phase)
                    && row
                        .target_monster_ids
                        .as_ref()
                        .is_none_or(|ids| target.is_some_and(|id| ids.contains(&id)))
            })
            .map(|(index, row)| {
                let level = row
                    .level_policy
                    .map(|policy| policy.resolve(row.id, context));
                let previous = std::mem::replace(&mut context.selected_buff_level, level);
                let report = Self::run(&row.instructions, context, traced);
                context.selected_buff_level = previous;
                (index, report)
            })
            .collect()
    }

    pub(crate) fn run_passive(&self, context: &mut Context, traced: bool) -> Vec<Report> {
        // Snapshot the insertion order before running passive scripts; a newly
        // granted skill must not recursively activate within the same stage.
        let order = context.enabled_skill_order.clone();
        order
            .into_iter()
            .filter_map(|id| self.passive.get(&id))
            .map(|program| Self::run(program, context, traced))
            .collect()
    }
}
