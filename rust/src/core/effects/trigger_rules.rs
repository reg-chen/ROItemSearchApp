//! Versioned trigger catalogs from the handoff data. Rules use stable IDs
//! and the existing effect executor; no legacy-name lookup or UI selection.
use crate::buffs::BuffId;
use crate::effects::{lower_program, EffectOrigin, EquipmentInstruction, Flag, Instruction};
use crate::equipment::item_owners;
use crate::eval::{Context, GradeInput, Scope, Value};
use crate::execute::{execute_with_scope, EvaluatedAction, Report};
use crate::loadout::{occurrence_owners, Invocation, InvocationPosition};
use crate::script::{parse_lines, Statement};
use crate::triggers::{Effect, Loadout, Rule};
use crate::{
    core::entities::build::{format_custom_id, parse_legacy_effect_id},
    Equipment, Id, ItemId,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TriggerId(u128);

impl TryFrom<String> for TriggerId {
    type Error = String;
    fn try_from(value: String) -> Result<Self, String> {
        Self::parse(&value)
    }
}

impl From<TriggerId> for String {
    fn from(id: TriggerId) -> Self {
        format_custom_id(id.0)
    }
}

impl TriggerId {
    pub fn parse(id: &str) -> Result<Self, String> {
        parse_legacy_effect_id(id, "trigger").map(Self)
    }
}

/// Explicit source occurrence: the original card/attachment position is
/// distinct even if the same item occurs twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Socket {
    Equipment,
    Card(usize),
    Enchant(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttackSelection {
    pub slot: u16,
    pub socket: Socket,
    pub rule: TriggerId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    buff_entry_id: BuffId,
    #[serde(rename = "legacy_label")]
    _legacy_label: String,
    #[serde(rename = "source_skill_codes")]
    _source_skill_codes: Vec<String>,
    skill_ids: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillDocument {
    schema_version: u32,
    bindings: Vec<Binding>,
    rules: Vec<SkillSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SkillSpec {
    rule_code: TriggerId,
    item_id: NonZeroU64,
    skill_ids: Vec<u32>,
    source_skill_codes: Vec<String>,
    seconds: u32,
    description: String,
    effect_lines: Vec<String>,
    minimum_grade: Option<u8>,
    minimum_refine: Option<u8>,
    minimum_combined_refine: Option<u16>,
    partner_item_ids: Option<Vec<u64>>,
    required_item_ids: Option<Vec<u64>>,
    job_ids: Option<Vec<u32>>,
    pure_job_id: Option<u32>,
    weapon_type_ids: Option<Vec<u32>>,
    learned_skill_requirements: Option<Vec<(u32, u16)>>,
    chance_pct: Option<u8>,
    follow_up: Option<String>,
}

struct SkillRule {
    id: TriggerId,
    skills: Vec<u32>,
    condition: Rule,
    program: Vec<EquipmentInstruction>,
}

pub struct SkillTriggerCatalog {
    bindings: HashMap<BuffId, Vec<u32>>,
    dynamic: HashSet<u32>,
    rules: Vec<SkillRule>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillActivation {
    pub rule: TriggerId,
    pub item: u64,
    pub refine: u8,
    pub partner_refine: u8,
    pub seconds: u32,
}

impl SkillTriggerCatalog {
    pub(crate) fn references_item(&self, id: u64) -> bool {
        self.rules.iter().any(|r| {
            r.condition.item.get() == id
                || r.condition.partners.contains(&id)
                || r.condition.requires.contains(&id)
        })
    }

    pub fn read(source: &[u8]) -> Result<Self, String> {
        let doc: SkillDocument = serde_json::from_slice(source).map_err(|e| e.to_string())?;
        if doc.schema_version != 1 {
            return Err("unsupported skill-trigger schema".into());
        }
        let mut bindings = HashMap::new();
        let mut bound = HashSet::new();
        for row in doc.bindings {
            if row.skill_ids.is_empty()
                || row.skill_ids.contains(&0)
                || bindings
                    .insert(row.buff_entry_id, row.skill_ids.clone())
                    .is_some()
            {
                return Err("invalid skill-trigger binding".into());
            }
            bound.extend(row.skill_ids);
        }
        let mut dynamic = HashSet::new();
        let mut rules = Vec::new();
        let mut ids = HashSet::new();
        for row in doc.rules {
            if !ids.insert(row.rule_code)
                || row.skill_ids.is_empty()
                || row.skill_ids.contains(&0)
                || row.effect_lines.is_empty()
            {
                return Err("invalid skill-trigger rule identity".into());
            }
            let grade = row.minimum_grade.unwrap_or(0);
            let refine = row.minimum_refine.unwrap_or(0);
            if grade > 4
                || refine > 20
                || row.minimum_combined_refine.is_some_and(|v| v > 40)
                || row.chance_pct.is_some_and(|v| v > 100)
            {
                return Err("invalid skill-trigger threshold".into());
            }
            // Accept the existing typed if/elseif/else/end program controls.
            // Calls retain the original skill-trigger opcode/argument verifier.
            // Activation thresholds remain Rule fields; conditional effects do
            // not invent a separate formula engine.
            let mut program = Vec::new();
            let mut branches = Vec::new();
            for line in parse_lines(&row.effect_lines.join("\n"), 1) {
                let instruction = match line.statement {
                    Statement::Invoke(_) => {
                        let Effect(mapped) =
                            Effect::parse(line.source.split("--").next().unwrap_or("").trim())?;
                        Instruction::Mapped(mapped)
                    }
                    statement @ Statement::If(_) => {
                        branches.push(false);
                        Instruction::Control(statement)
                    }
                    statement @ Statement::ElseIf(_) => {
                        if branches.last() != Some(&false) {
                            return Err("skill-trigger elseif without open if".into());
                        }
                        Instruction::Control(statement)
                    }
                    Statement::Else => {
                        let seen = branches.last_mut().ok_or("skill-trigger else without if")?;
                        if *seen {
                            return Err("duplicate skill-trigger else".into());
                        }
                        *seen = true;
                        Instruction::Control(Statement::Else)
                    }
                    Statement::End => {
                        branches.pop().ok_or("skill-trigger end without if")?;
                        Instruction::Control(Statement::End)
                    }
                    _ => {
                        return Err(format!(
                            "unsupported skill-trigger statement at {}",
                            line.line
                        ))
                    }
                };
                program.push(EquipmentInstruction {
                    origin: EffectOrigin::SkillTrigger(row.rule_code.0),
                    line: line.line,
                    source: line.source,
                    instruction: std::sync::Arc::new(instruction),
                });
            }
            if !branches.is_empty() || program.is_empty() {
                return Err("unterminated or empty skill-trigger program".into());
            }
            dynamic.extend(
                row.skill_ids
                    .iter()
                    .copied()
                    .filter(|id| !bound.contains(id)),
            );
            rules.push(SkillRule {
                id: row.rule_code,
                skills: row.skill_ids,
                program,
                condition: Rule {
                    item: row.item_id,
                    skills: row.source_skill_codes,
                    seconds: row.seconds,
                    description: row.description,
                    follow_up: row.follow_up,
                    chance: row.chance_pct,
                    refine,
                    grade,
                    sum: row.minimum_combined_refine,
                    partners: row.partner_item_ids.unwrap_or_default(),
                    requires: row.required_item_ids.unwrap_or_default(),
                    jobs: row.job_ids.unwrap_or_default(),
                    pure_job: row.pure_job_id,
                    weapon_types: row.weapon_type_ids.unwrap_or_default(),
                    learned: row.learned_skill_requirements.unwrap_or_default(),
                    effects: Vec::new(),
                },
            });
        }
        Ok(Self {
            bindings,
            dynamic,
            rules,
        })
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    pub fn validate_bindings(&self, ids: impl IntoIterator<Item = BuffId>) -> Result<(), String> {
        let ids: HashSet<_> = ids.into_iter().collect();
        if self.bindings.keys().any(|id| !ids.contains(id)) {
            return Err("unknown buff ID in skill-trigger binding".into());
        }
        Ok(())
    }

    /// Reference snapshot of learned levels is taken before selected buffs and
    /// equipment can grant skills. Equipped duplicate IDs use set owner order.
    pub fn loadout(
        gear: &[Equipment],
        learned: &HashMap<u32, i128>,
        context: &Context,
        job: u32,
    ) -> Result<Loadout, String> {
        Self::loadout_from_items(
            item_owners(gear)
                .into_iter()
                .map(|(id, p)| (id, (p.refine, p.grade)))
                .collect(),
            learned,
            context,
            job,
        )
    }

    pub(crate) fn loadout_occurrences(
        plan: &[Invocation],
        learned: &HashMap<u32, i128>,
        context: &Context,
        job: u32,
    ) -> Result<Loadout, String> {
        let items = occurrence_owners(plan)
            .into_iter()
            .map(|(id, slot)| {
                let slot = u32::from(slot);
                Ok((
                    id,
                    (
                        u8::try_from(context.refine[&slot])
                            .map_err(|_| "invalid occurrence refine")?,
                        u8::try_from(context.slot_grades[&slot])
                            .map_err(|_| "invalid occurrence grade")?,
                    ),
                ))
            })
            .collect::<Result<_, String>>()?;
        Self::loadout_from_items(items, learned, context, job)
    }

    fn loadout_from_items(
        items: HashMap<u64, (u8, u8)>,
        learned: &HashMap<u32, i128>,
        context: &Context,
        job: u32,
    ) -> Result<Loadout, String> {
        Ok(Loadout {
            items,
            learned: learned
                .iter()
                .map(|(&id, &lv)| {
                    u16::try_from(lv)
                        .map(|lv| (id, lv))
                        .map_err(|_| format!("invalid learned skill level {id}"))
                })
                .collect::<Result<_, _>>()?,
            jobs: context
                .pure_jobs
                .iter()
                .copied()
                .chain(std::iter::once(job))
                .collect(),
            weapon_type: Some(
                u32::try_from(context.weapon_classes.get(&4).copied().unwrap_or(0))
                    .map_err(|_| "invalid weapon type")?,
            ),
        })
    }

    /// Eligible rules for a caller to present without reimplementing gates.
    /// The rule code identifies the catalog metadata (including skill choices
    /// and descriptive follow-up attacks), not a second effect source.
    pub fn available_rules(&self, state: &Loadout) -> Vec<SkillActivation> {
        self.rules
            .iter()
            .filter_map(|rule| {
                let partner = rule.condition.partner_refine(state)?;
                let item = rule.condition.item.get();
                Some(SkillActivation {
                    rule: rule.id,
                    item,
                    refine: state.items[&item].0,
                    partner_refine: partner,
                    seconds: rule.condition.seconds,
                })
            })
            .collect()
    }

    /// The actual equipment source associated with this trigger definition.
    pub fn source_item(&self, id: TriggerId) -> Option<u64> {
        self.rules
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.condition.item.get())
    }

    /// Descriptive metadata from the exact compiled rule; read-only and not
    /// an alternate eligibility test or calculation path.
    pub fn display_rule(&self, id: TriggerId) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id).map(|r| &r.condition)
    }

    /// First occurrence order of dynamic skill IDs in the source rules.
    pub fn dynamic_display_order(&self) -> Vec<u32> {
        let mut seen = HashSet::new();
        self.rules
            .iter()
            .flat_map(|rule| rule.skills.iter().copied())
            .filter(|id| self.dynamic.contains(id) && seen.insert(*id))
            .collect()
    }

    /// Buff-ID binding and dynamic skill-ID choices for an eligible rule.
    pub fn choices(&self, id: TriggerId) -> Option<(Vec<BuffId>, Vec<u32>)> {
        let rule = self.rules.iter().find(|r| r.id == id)?;
        let mut buffs: Vec<_> = self
            .bindings
            .iter()
            .filter_map(|(buff, ids)| {
                ids.iter()
                    .any(|skill| rule.skills.contains(skill))
                    .then_some(*buff)
            })
            .collect();
        buffs.sort_by_key(|id| String::from(*id));
        let dynamic = rule
            .skills
            .iter()
            .copied()
            .filter(|skill| self.dynamic.contains(skill))
            .collect();
        Some((buffs, dynamic))
    }

    /// A checked existing buff activates its bound skill rules; dynamic
    /// selections are official skill IDs only when no existing buff represents
    /// that skill. Each rule executes once even if several skills are checked.
    pub fn active(
        &self,
        state: &Loadout,
        selected: &[BuffId],
        dynamic: &[u32],
    ) -> Result<Vec<SkillActivation>, String> {
        let mut checked: HashSet<u32> = selected
            .iter()
            .filter_map(|id| self.bindings.get(id))
            .flatten()
            .copied()
            .collect();
        let mut dynamic_checked = HashSet::new();
        for &id in dynamic {
            if !self.dynamic.contains(&id) || !dynamic_checked.insert(id) {
                return Err(format!("invalid dynamic skill selection {id}"));
            }
        }
        checked.extend(dynamic_checked.iter().copied());
        let mut available_dynamic = HashSet::new();
        let mut activations = Vec::new();
        for activation in self.available_rules(state) {
            let rule = self
                .rules
                .iter()
                .find(|r| r.id == activation.rule)
                .expect("known rule");
            available_dynamic.extend(rule.skills.iter().copied());
            if rule.skills.iter().any(|id| checked.contains(id)) {
                activations.push(activation);
            }
        }
        if let Some(id) = dynamic_checked.difference(&available_dynamic).next() {
            return Err(format!("dynamic skill {id} has no eligible equipment rule"));
        }
        Ok(activations)
    }

    pub(crate) fn execute(
        &self,
        active: &[SkillActivation],
        context: &mut Context,
        traced: bool,
        mut immune: bool,
    ) -> Vec<Report> {
        context.current_slot = None;
        context.grade = GradeInput::Scalar(0);
        let mut reports = Vec::new();
        for activation in active {
            let rule = self
                .rules
                .iter()
                .find(|r| r.id == activation.rule)
                .expect("catalog activation");
            let mut scope = Scope::new(context);
            for (name, value) in [
                ("refine", activation.refine),
                ("weapon", activation.partner_refine),
                ("above6", activation.refine.saturating_sub(6)),
            ] {
                scope
                    .placeholders
                    .insert(name.into(), Value::Int(i128::from(value)));
            }
            let mut report = execute_with_scope(&rule.program, context, scope, traced);
            // Frozen special case: duplicate magic immunity is not applied.
            report.events.retain(|e| {
                if e.action == EvaluatedAction::Flag(Flag::MagicImmune) {
                    if immune {
                        return false;
                    }
                    immune = true;
                }
                true
            });
            reports.push(report);
        }
        reports
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttackDocument {
    schema_version: u32,
    items: Vec<AttackItem>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum AttachmentKind {
    Equipment,
    Card,
    Enchant,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttackItem {
    item_id: NonZeroU64,
    kind: AttachmentKind,
    label: String,
    rules: Vec<AttackSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttackSpec {
    rule_code: TriggerId,
    attack_label: String,
    transform_label: String,
    description: String,
    seconds: Option<u32>,
    chance_pct: Option<f64>,
    requires_any_of: Vec<Vec<u64>>,
    requirement_source: String,
    effect_lines: Vec<String>,
}

struct AttackRule {
    item: NonZeroU64,
    label: String,
    attack_label: String,
    transform_label: String,
    description: String,
    kind: AttachmentKind,
    seconds: Option<u32>,
    chance_pct: Option<f64>,
    requires: Vec<Vec<u64>>,
    program: Vec<EquipmentInstruction>,
}

/// Exact source labels attached to an existing typed trigger ID.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttackDisplay<'a> {
    pub id: TriggerId,
    pub item_id: u64,
    pub label: &'a str,
    pub attack_label: &'a str,
    pub transform_label: &'a str,
    pub description: &'a str,
    pub seconds: Option<u32>,
    pub chance_pct: Option<f64>,
}

pub struct AttackTriggerCatalog {
    rules: HashMap<TriggerId, AttackRule>,
    order: Vec<TriggerId>,
    by_item: HashMap<NonZeroU64, Vec<TriggerId>>,
}

fn occurrence(gear: &[Equipment], selection: AttackSelection) -> Option<&ItemId> {
    let piece = gear.iter().find(|piece| piece.slot == selection.slot)?;
    match selection.socket {
        Socket::Equipment => Some(&piece.item),
        Socket::Card(i) => piece.cards.get(i)?.as_ref(),
        Socket::Enchant(i) => piece.enchants.get(i)?.as_ref(),
    }
}

impl AttackTriggerCatalog {
    pub(crate) fn references_item(&self, id: u64) -> bool {
        self.rules
            .values()
            .any(|r| r.item.get() == id || r.requires.iter().any(|group| group.contains(&id)))
    }

    pub fn read(source: &[u8]) -> Result<Self, String> {
        let doc: AttackDocument = serde_json::from_slice(source).map_err(|e| e.to_string())?;
        if doc.schema_version != 1 {
            return Err("unsupported attack-trigger schema".into());
        }
        let mut rules = HashMap::new();
        let mut order = Vec::new();
        let mut by_item: HashMap<_, Vec<_>> = HashMap::new();
        let mut items = HashSet::new();
        for item in doc.items {
            if !items.insert(item.item_id) || item.rules.is_empty() {
                return Err("invalid attack-trigger item identity".into());
            }
            for spec in item.rules {
                let id = spec.rule_code;
                if rules.contains_key(&id)
                    || spec
                        .chance_pct
                        .is_some_and(|value| !value.is_finite() || !(0.0..=100.0).contains(&value))
                    || !matches!(spec.requirement_source.as_str(), "none" | "explicit")
                    || (spec.requirement_source == "none" && !spec.requires_any_of.is_empty())
                    || spec
                        .requires_any_of
                        .iter()
                        .any(|g| g.is_empty() || g.contains(&0))
                {
                    return Err(format!("invalid attack trigger {:?}", id));
                }
                let program = lower_program(
                    EffectOrigin::AttackTrigger(id.0),
                    parse_lines(&spec.effect_lines.join("\n"), 1),
                );
                if let Some(line) = program.iter().find(|line| {
                    matches!(
                        line.instruction.as_ref(),
                        Instruction::Unmapped { .. }
                            | Instruction::Control(Statement::Unsupported(_))
                    )
                }) {
                    return Err(format!(
                        "invalid attack rule {:?} line {}: {:?}",
                        id, line.line, line.instruction
                    ));
                }
                // An empty block is an explicitly descriptive/no-numeric rule.
                // All nonempty scripts still pass the common semantic verifier.
                rules.insert(
                    id,
                    AttackRule {
                        item: item.item_id,
                        label: item.label.clone(),
                        attack_label: spec.attack_label,
                        transform_label: spec.transform_label,
                        description: spec.description,
                        kind: item.kind,
                        seconds: spec.seconds,
                        chance_pct: spec.chance_pct,
                        requires: spec.requires_any_of,
                        program,
                    },
                );
                order.push(id);
                by_item.entry(item.item_id).or_default().push(id);
            }
        }
        Ok(Self {
            rules,
            order,
            by_item,
        })
    }
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }
    pub fn rule_ids(&self) -> impl Iterator<Item = TriggerId> + '_ {
        self.order.iter().copied()
    }
    pub fn display(&self, id: TriggerId) -> Option<AttackDisplay<'_>> {
        let row = self.rules.get(&id)?;
        Some(AttackDisplay {
            id,
            item_id: row.item.get(),
            label: &row.label,
            attack_label: &row.attack_label,
            transform_label: &row.transform_label,
            description: &row.description,
            seconds: row.seconds,
            chance_pct: row.chance_pct,
        })
    }
    /// Items known to this catalog as card/enchant sources, including frozen
    /// trigger-only attachments with no ordinary equipment script.
    pub fn attachment_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.by_item.iter().filter_map(|(id, rules)| {
            (self.rules[&rules[0]].kind != AttachmentKind::Equipment).then_some(id.get())
        })
    }

    pub fn timing(&self, id: TriggerId) -> Option<(Option<u32>, Option<f64>)> {
        self.rules.get(&id).map(|r| (r.seconds, r.chance_pct))
    }
    /// Return valid selectable source occurrences in slot and catalog order.
    /// Runtime script thresholds still execute normally when selected.
    pub fn available(&self, gear: &[Equipment]) -> Vec<AttackSelection> {
        let owners = item_owners(gear);
        let mut available = Vec::new();
        for piece in gear {
            let occurrences = std::iter::once((Socket::Equipment, &piece.item))
                .chain(
                    piece
                        .cards
                        .iter()
                        .enumerate()
                        .filter_map(|(i, id)| id.as_ref().map(|id| (Socket::Card(i), id))),
                )
                .chain(
                    piece
                        .enchants
                        .iter()
                        .enumerate()
                        .filter_map(|(i, id)| id.as_ref().map(|id| (Socket::Enchant(i), id))),
                );
            for (socket, item) in occurrences {
                let ItemId(Id::Official(id)) = item else {
                    continue;
                };
                for &rule_id in self.by_item.get(id).into_iter().flatten() {
                    let rule = &self.rules[&rule_id];
                    if Self::matches_kind(socket, rule.kind)
                        && Self::requirements_met(rule, &owners)
                    {
                        available.push(AttackSelection {
                            slot: piece.slot,
                            socket,
                            rule: rule_id,
                        });
                    }
                }
            }
        }
        available
    }

    /// Use the exact same occurrence plan as actual trigger validation.
    pub(crate) fn available_occurrences(&self, plan: &[Invocation]) -> Vec<AttackSelection> {
        let owners = occurrence_owners(plan);
        let mut available = Vec::new();
        for inv in plan {
            let socket = match inv.position {
                InvocationPosition::Equipment => Socket::Equipment,
                InvocationPosition::Card(i) => Socket::Card(i),
                InvocationPosition::Enchant(i) => Socket::Enchant(i),
                InvocationPosition::Combo => continue,
            };
            let Some(id) = NonZeroU64::new(inv.item) else {
                continue;
            };
            for &rule_id in self.by_item.get(&id).into_iter().flatten() {
                let rule = &self.rules[&rule_id];
                if Self::matches_kind(socket, rule.kind) && Self::requirements_met(rule, &owners) {
                    available.push(AttackSelection {
                        slot: inv.slot,
                        socket,
                        rule: rule_id,
                    });
                }
            }
        }
        available
    }

    fn matches_kind(socket: Socket, kind: AttachmentKind) -> bool {
        matches!(
            (socket, kind),
            (Socket::Equipment, AttachmentKind::Equipment)
                | (Socket::Card(_), AttachmentKind::Card)
                | (Socket::Enchant(_), AttachmentKind::Enchant)
        )
    }

    fn requirements_met<T>(rule: &AttackRule, owners: &HashMap<u64, T>) -> bool {
        rule.requires.is_empty()
            || rule
                .requires
                .iter()
                .any(|group| group.iter().all(|id| owners.contains_key(id)))
    }

    pub fn validate(
        &self,
        gear: &[Equipment],
        selections: &[AttackSelection],
    ) -> Result<(), String> {
        let owners = item_owners(gear);
        self.validate_sources(selections, &owners, |selection, item| {
            occurrence(gear, selection) == Some(&ItemId(Id::Official(item)))
        })
    }

    fn validate_sources<T>(
        &self,
        selections: &[AttackSelection],
        owners: &HashMap<u64, T>,
        has_occurrence: impl Fn(AttackSelection, NonZeroU64) -> bool,
    ) -> Result<(), String> {
        let mut seen = HashSet::new();
        for &selection in selections {
            if !seen.insert(selection) {
                return Err("duplicate attack trigger selection".into());
            }
            let rule = self
                .rules
                .get(&selection.rule)
                .ok_or("unknown attack trigger ID")?;
            if !has_occurrence(selection, rule.item)
                || !Self::matches_kind(selection.socket, rule.kind)
            {
                return Err(format!("attack trigger owner mismatch: {:?}", selection));
            }
            if !Self::requirements_met(rule, owners) {
                return Err(format!(
                    "attack trigger requirements not met: {:?}",
                    selection
                ));
            }
        }
        Ok(())
    }
    pub(crate) fn validate_occurrences(
        &self,
        plan: &[Invocation],
        selections: &[AttackSelection],
    ) -> Result<(), String> {
        let owners = occurrence_owners(plan);
        self.validate_sources(selections, &owners, |selection, item| {
            plan.iter().any(|p| {
                p.slot == selection.slot
                    && p.item == item.get()
                    && match (p.position, selection.socket) {
                        (InvocationPosition::Equipment, Socket::Equipment) => true,
                        (InvocationPosition::Card(a), Socket::Card(b))
                        | (InvocationPosition::Enchant(a), Socket::Enchant(b)) => a == b,
                        _ => false,
                    }
            })
        })
    }

    pub(crate) fn execute(
        &self,
        selection: AttackSelection,
        context: &mut Context,
        traced: bool,
    ) -> Report {
        let rule = &self.rules[&selection.rule];
        context.current_slot = Some(u32::from(selection.slot));
        context.grade = GradeInput::Scalar(context.slot_grades[&u32::from(selection.slot)]);
        let scope = Scope::new(context);
        execute_with_scope(&rule.program, context, scope, traced)
    }
}

#[cfg(test)]
mod lua_condition_tests {
    use super::*;

    #[test]
    fn step_refine_uses_existing_control_executor() {
        let code = TriggerId(1);
        let doc = serde_json::json!({"schema_version":1,"bindings":[],"rules":[{
            "rule_code":String::from(code),"item_id":1,"skill_ids":[7],
            "source_skill_codes":["SM_MAGNUM"],"seconds":10,"description":"",
            "effect_lines":["if {refine} >= 12 then","AddExtParam(0, 41, 10)","end"]
        }]});
        let catalog = SkillTriggerCatalog::read(&serde_json::to_vec(&doc).unwrap()).unwrap();
        let mut context = Context::default();
        for refine in [11, 12, 13] {
            let active = [SkillActivation {
                rule: code,
                item: 1,
                refine,
                partner_refine: 0,
                seconds: 10,
            }];
            let reports = catalog.execute(&active, &mut context, true, false);
            assert_eq!(reports[0].events.len(), usize::from(refine >= 12));
        }
        let mut invalid = doc;
        invalid["rules"][0]["effect_lines"] =
            serde_json::json!(["if {refine} > 10 then", "AddExtParam(0, 41, 10)"]);
        assert!(SkillTriggerCatalog::read(&serde_json::to_vec(&invalid).unwrap()).is_err());
    }
}
