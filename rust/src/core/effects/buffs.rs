//! Selected food/skill buffs and learned passive skills. Compile the catalog
//! once; each calculation retains its own ordered skill and stat state.
use crate::effects::{lower_program, EffectOrigin, EquipmentInstruction, Flag};
use crate::eval::{Context, GradeInput};
use crate::execute::{execute_equipment, execute_equipment_traced, EvaluatedAction, Report};
use crate::script::parse_lines;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
        format!("custom:{:032x}", id.0)
    }
}

impl BuffId {
    pub fn parse(id: &str) -> Result<Self, String> {
        let hex = id.strip_prefix("custom:").ok_or("invalid buff namespace")?;
        if hex.len() != 32 {
            return Err("invalid buff ID length".into());
        }
        let n = u128::from_str_radix(hex, 16).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("zero buff ID".into());
        }
        Ok(Self(n))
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
    effect_lines: Vec<String>,
}

#[derive(Deserialize)]
struct Document {
    schema_version: u32,
    entries: Vec<Entry>,
}

struct SelectedProgram {
    id: BuffId,
    label: String,
    category: String,
    skill_ids: Vec<u32>,
    job_ids: Vec<u32>,
    buff_ids: Vec<u32>,
    exclusive_groups: Vec<String>,
    instructions: Vec<EquipmentInstruction>,
    deferred: bool,
}

/// Read-only source labels and selectors; not an eligibility or effect grant.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuffDisplay<'a> {
    pub id: BuffId,
    pub label: &'a str,
    pub category: &'a str,
    pub skill_ids: &'a [u32],
    pub job_ids: &'a [u32],
    pub buff_ids: &'a [u32],
    pub exclusive_groups: &'a [String],
}

pub struct BuffCatalog {
    selected: Vec<SelectedProgram>,
    passive: HashMap<u32, Vec<EquipmentInstruction>>,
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
    pub fn load(selected: impl AsRef<Path>, passive: impl AsRef<Path>) -> Result<Self, String> {
        Self::read(
            &std::fs::read(selected).map_err(|e| e.to_string())?,
            &std::fs::read_to_string(passive).map_err(|e| e.to_string())?,
        )
    }

    pub fn read(selected: &[u8], passive: &str) -> Result<Self, String> {
        let doc: Document = serde_json::from_slice(selected).map_err(|e| e.to_string())?;
        if doc.schema_version != 1 {
            return Err("unsupported buff catalog schema".into());
        }
        let total_stat =
            Regex::new(r"\btotal_(STR|AGI|VIT|INT|DEX|LUK|POW|STA|WIS|SPL|CON|CRT)\b").unwrap();
        let mut seen = HashSet::new();
        let mut rows = Vec::new();
        for entry in doc.entries {
            let id = BuffId::parse(&entry.id)?;
            if !seen.insert(id) {
                return Err(format!("duplicate buff {:?}", id));
            }
            let script = entry.effect_lines.join("\n");
            rows.push(SelectedProgram {
                id,
                label: entry.legacy_label,
                category: entry.category,
                skill_ids: entry.skill_ids,
                job_ids: entry.job_ids,
                buff_ids: entry.buff_ids,
                exclusive_groups: entry.exclusive_groups,
                instructions: lower_program(EffectOrigin::Buff(id.0), parse_lines(&script, 1)),
                deferred: total_stat.is_match(&script),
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
        Ok(Self {
            selected: rows,
            passive: blocks,
        })
    }

    /// Frozen legacy checkbox restore: any intersecting effect ID matches,
    /// then first matching entry wins each exclusive group in source order.
    pub fn restore_legacy_ids(&self, ids: &[u32]) -> Vec<BuffId> {
        let ids: HashSet<_> = ids.iter().copied().collect();
        let mut groups = HashSet::new();
        let mut result = Vec::new();
        for row in &self.selected {
            if !row.buff_ids.iter().any(|id| ids.contains(id))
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
            label: &row.label,
            category: &row.category,
            skill_ids: &row.skill_ids,
            job_ids: &row.job_ids,
            buff_ids: &row.buff_ids,
            exclusive_groups: &row.exclusive_groups,
        })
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

    fn run(program: &[EquipmentInstruction], context: &mut Context, traced: bool) -> Report {
        context.current_slot = None;
        let mut report = if traced {
            execute_equipment_traced(program, context)
        } else {
            execute_equipment(program, context)
        };
        // Frozen selected/passive phases add numeric effects only, including
        // the numeric 100% size-penalty bypass represented by a flag. The
        // executor already applied grant/use state on the shared Context.
        report.events.retain(|event| {
            matches!(
                event.action,
                EvaluatedAction::Modify(_) | EvaluatedAction::Flag(Flag::PerfectSizeModifier)
            )
        });
        report
    }

    pub(crate) fn run_selected(
        &self,
        selected: &[BuffId],
        deferred: Option<bool>,
        context: &mut Context,
        traced: bool,
    ) -> Vec<Report> {
        context.grade = GradeInput::Scalar(0);
        let selected: HashSet<_> = selected.iter().copied().collect();
        self.selected
            .iter()
            .filter(|row| {
                selected.contains(&row.id) && deferred.is_none_or(|phase| phase == row.deferred)
            })
            .map(|row| Self::run(&row.instructions, context, traced))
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
