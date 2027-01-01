//! Read-only material planning over the exact official enchant occurrences.
//! Never uses translated names as identities or treats a listed-only result
//! as a recipe. Failed random outcomes reset the entire equipment before retry.
use super::enchant::{candidates, roll_range, Cost, EnchantKind, EnchantTable, Reset, Slot};
use crate::core::io::runtime_catalog::RuntimeCatalog;
use crate::enchant_source::resolve_item_code;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod upgrade;
pub use upgrade::{AcquiredEnchant, UpgradeBase, UpgradeNode, UpgradeOption};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetRequest {
    pub target_id: String,
    pub table_id: String,
    pub grade: u8,
    pub method: Method,
    #[serde(default = "include_current_default")]
    pub include_current: bool,
    pub slots: Vec<BudgetTarget>,
}
fn include_current_default() -> bool {
    true
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetTarget {
    pub socket: u8,
    pub initial_item_id: Option<String>,
    pub goal_item_id: Option<String>,
    #[serde(default)]
    pub any_goal: bool,
    #[serde(default)]
    pub goal_item_ids: Vec<String>,
    #[serde(default)]
    pub mode: Option<Mode>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Direct,
    Mathematical,
    Simulation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Direct,
    Random,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Baseline {
    Current,
    Blank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Edge {
    from: Option<u64>,
    to: Option<u64>,
    mode: Mode,
    cost: Cost,
    weight: u64,
    range: u64,
    // Combined verified outcomes of one random distribution. Empty for single or wildcard.
    accepted: Vec<u64>,
    branches: Vec<(u64, Vec<Edge>)>,
    // Exact outcome IDs/weights for terminal pooled draws, including wildcard.
    terminal_outcomes: Vec<(u64, u64)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStep {
    pub socket: u8,
    pub mode: Mode,
    pub from_item_id: Option<String>,
    pub to_item_id: Option<String>,
    pub label: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accepted_item_ids: Vec<String>,
    pub weight: u64,
    pub range: u64,
}
pub use super::budget_cost::BudgetMaterial;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetCase {
    pub baseline: Baseline,
    pub method: Method,
    pub materials: Vec<BudgetMaterial>,
    pub steps: Vec<BudgetStep>,
    pub simulation: Option<Simulation>,
    pub actions: Vec<BudgetAction>,
    pub acquired: Vec<AcquiredEnchant>,
    pub upgrade_bases: Vec<UpgradeBase>,
    pub upgrade_options: Vec<UpgradeOption>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetAction {
    pub socket: Option<u8>,
    pub mode: Option<Mode>,
    pub from_label: Option<String>,
    pub to_label: Option<String>,
    pub attempts: String,
    pub successes: String,
    pub failures: String,
    pub weight: u64,
    pub range: u64,
}
struct CaseOutcome {
    materials: Vec<BudgetMaterial>,
    simulation: Option<Simulation>,
    actions: Vec<BudgetAction>,
    distribution: upgrade::SlotDistributions,
}
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Simulation {
    #[serde(serialize_with = "decimal_count")]
    pub enchant_attempts: u64,
    #[serde(serialize_with = "decimal_count")]
    pub wrong_enchants: u64,
    #[serde(serialize_with = "decimal_count")]
    pub reset_attempts: u64,
    #[serde(serialize_with = "decimal_count")]
    pub successful_resets: u64,
}
fn decimal_count<S: serde::Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetResult {
    pub cases: Vec<BudgetCase>,
    pub unavailable: Vec<Unavailable>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unavailable {
    pub baseline: Baseline,
    pub method: Method,
    pub socket: u8,
    pub reason: &'static str,
}
fn official(s: &str) -> Result<u64, String> {
    let id = s.parse::<u64>().map_err(|_| "invalid enchant item ID")?;
    if id == 0 || id.to_string() != s {
        return Err("invalid enchant item ID".into());
    }
    Ok(id)
}
fn edges(
    slot: &Slot,
    grade: u8,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Vec<Edge>, String> {
    let mut result = Vec::<Edge>::new();
    for row in slot.rows.iter().filter(|r| {
        matches!(
            r.kind,
            EnchantKind::Perfect | EnchantKind::Upgrade | EnchantKind::PerfectUpgrade
        )
    }) {
        let Some(to) = resolve(&row.output) else {
            continue;
        };
        let from = match row.from.as_deref() {
            Some(code) => match resolve(code) {
                Some(id) => Some(id),
                None => continue,
            },
            None => None,
        };
        let edge = Edge {
            from,
            to: Some(to),
            mode: Mode::Direct,
            cost: row.cost.clone(),
            weight: 1,
            range: 1,
            accepted: vec![],
            branches: vec![],
            terminal_outcomes: vec![],
        };
        if !result.contains(&edge) {
            result.push(edge);
        }
    }
    // A grade selects one official distribution, not a sum across grades.
    // Some tables have only grade 0, signifying a grade-independent list.
    let uses_grades = slot
        .rows
        .iter()
        .any(|r| r.kind == EnchantKind::Random && r.grade.is_some_and(|g| g != 0));
    let mut selected = slot.clone();
    selected.rows.retain(|r| {
        r.kind != EnchantKind::Random
            || r.grade == Some(if uses_grades { u64::from(grade) } else { 0 })
    });
    let normal_allowed = slot.require_observed
        && slot.success_rate == Some(100000)
        && slot.grade_bonus.values().all(|v| *v == 0);
    for source in std::iter::once(None).chain(
        selected
            .rows
            .iter()
            .filter(|r| r.kind == EnchantKind::RandomUpgrade && r.rate.unwrap_or(0) > 0)
            .filter_map(|r| r.from.as_deref())
            .map(Some)
            .collect::<BTreeSet<_>>(),
    ) {
        if source.is_none() && !normal_allowed {
            continue;
        }
        let from = match source {
            Some(code) => match resolve(code) {
                Some(id) => Some(id),
                None => continue,
            },
            None => None,
        };
        // Distinct raw rows and the same selection logic as the simulator,
        // restricted to the exact grade and actual starting item.
        selected
            .rows
            .iter()
            .filter_map(|r| r.rate)
            .try_fold(0u64, |a, b| {
                a.checked_add(b).ok_or("enchant weights overflow")
            })?;
        let options = candidates(&selected, source);
        let range = roll_range(&options);
        let cost = match source {
            Some(code) => match slot.random_require.get(code) {
                Some(cost) => cost.clone(),
                None => continue,
            },
            None => slot.require.clone(),
        };
        let mut weights = BTreeMap::<u64, u64>::new();
        for option in options {
            if let Some(id) = resolve(&option.output) {
                let entry = weights.entry(id).or_default();
                *entry = entry
                    .checked_add(option.rate)
                    .ok_or("enchant weight overflow")?;
            }
        }
        for (to, weight) in weights {
            if weight == 0 || weight > range {
                continue;
            }
            let edge = Edge {
                from,
                to: Some(to),
                mode: Mode::Random,
                cost: cost.clone(),
                weight,
                range,
                accepted: vec![],
                branches: vec![],
                terminal_outcomes: vec![],
            };
            if !result.contains(&edge) {
                result.push(edge);
            }
        }
    }
    Ok(result)
}
fn matching_occurrences<'a>(
    runtime: &'a RuntimeCatalog,
    host: u64,
    table: u64,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Vec<&'a EnchantTable>, String> {
    let occurrences: Vec<_> = runtime
        .enchant_occurrences
        .iter()
        .filter(|t| t.id == table && t.targets.iter().any(|code| resolve(code) == Some(host)))
        .collect();
    if occurrences.is_empty() {
        return Err("enchant table is not valid for this item".into());
    }
    Ok(occurrences)
}

fn slot_edges(
    occurrences: &[&EnchantTable],
    socket: u8,
    grade: u8,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Vec<Edge>, String> {
    let mut rows = Vec::new();
    for slot in occurrences.iter().filter_map(|t| t.slots.get(&socket)) {
        for edge in edges(slot, grade, resolve)? {
            if !rows.contains(&edge) {
                rows.push(edge);
            }
        }
    }
    Ok(rows)
}

/// Recipe preview by grade, socket, start ("" = blank), target ("*" = any) and mode.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeRoute {
    pub mode: Mode,
    pub materials: Vec<String>,
}
type GoalOptions = BTreeMap<String, Vec<ModeRoute>>;
type StartOptions = BTreeMap<String, GoalOptions>;
type GradeOptions = BTreeMap<u8, StartOptions>;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeOptions {
    pub grade_sensitive: bool,
    pub grades: BTreeMap<u8, GradeOptions>,
    pub material_names: BTreeMap<u64, String>,
    pub exchange_costs: BTreeMap<u64, super::exchange::ExchangeUnitCost>,
}
fn verified_reset<'a>(occurrences: &[&'a EnchantTable]) -> Option<&'a Reset> {
    occurrences
        .first()
        .and_then(|t| t.reset.as_ref())
        .filter(|r| {
            r.enabled
                && r.rate > 0
                && r.rate <= RESET_RANGE
                && occurrences.iter().all(|t| t.reset.as_ref() == Some(*r))
        })
}
fn route_preview(
    mode: Mode,
    route: &[Edge],
    reset: Option<&Reset>,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Option<ModeRoute> {
    if route.is_empty() {
        return None;
    }
    let mut ids = BTreeSet::new();
    fn collect(
        route: &[Edge],
        ids: &mut BTreeSet<u64>,
        resolve: &impl Fn(&str) -> Option<u64>,
    ) -> Option<()> {
        for edge in route {
            ids.extend(
                material_lines(&edge.cost, resolve)
                    .ok()?
                    .into_iter()
                    .filter_map(|(id, _)| id),
            );
            for (_, rest) in &edge.branches {
                collect(rest, ids, resolve)?;
            }
        }
        Some(())
    }
    collect(route, &mut ids, resolve)?;
    if route.iter().any(edge_can_fail) {
        if let Some(reset) = reset {
            ids.extend(
                material_lines(&reset.cost, resolve)
                    .ok()?
                    .into_iter()
                    .filter_map(|(id, _)| id),
            );
        }
    }
    Some(ModeRoute {
        mode,
        materials: ids.into_iter().map(|id| id.to_string()).collect(),
    })
}
fn slot_mode_preview(
    rows: &[Edge],
    reset: Option<&Reset>,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> StartOptions {
    let starts: BTreeSet<_> = std::iter::once(None)
        .chain(rows.iter().filter_map(|e| e.from.map(Some)))
        .collect();
    let goals: BTreeSet<_> = rows.iter().filter_map(|e| e.to).collect();
    let mut result = BTreeMap::new();
    for start in starts {
        let mut targets = BTreeMap::<String, Vec<ModeRoute>>::new();
        for mode in [Mode::Random, Mode::Direct] {
            if start.is_none() {
                if let Ok(edge) = any_edge(rows, mode) {
                    if let Some(p) = route_preview(mode, &[edge], reset, resolve) {
                        targets.entry("*".into()).or_default().push(p);
                    }
                }
            }
            for &goal in &goals {
                if let Ok(route) = path(rows, start, goal, mode) {
                    if let Some(p) = route_preview(mode, &route, reset, resolve) {
                        targets.entry(goal.to_string()).or_default().push(p);
                    }
                }
            }
        }
        if !targets.is_empty() {
            result.insert(start.map(|id| id.to_string()).unwrap_or_default(), targets);
        }
    }
    result
}
pub fn available_modes(
    runtime: &RuntimeCatalog,
    target_id: &str,
    table_id: &str,
) -> Result<ModeOptions, String> {
    let resolve = |code: &str| {
        resolve_item_code(&runtime.item_codes, runtime.items.legacy_name_index(), code)
    };
    let occurrences =
        matching_occurrences(runtime, official(target_id)?, official(table_id)?, &resolve)?;
    let sockets: BTreeSet<_> = occurrences
        .iter()
        .flat_map(|t| t.slots.keys().copied())
        .collect();
    let edges_by_grade = (0..=4)
        .map(|grade| {
            sockets
                .iter()
                .map(|&socket| Ok((socket, slot_edges(&occurrences, socket, grade, &resolve)?)))
                .collect::<Result<BTreeMap<_, _>, String>>()
        })
        .collect::<Result<Vec<_>, String>>()?;
    let grade_sensitive = edges_by_grade
        .iter()
        .skip(1)
        .any(|g| g != &edges_by_grade[0]);
    let reset = verified_reset(&occurrences);
    let grades: BTreeMap<_, _> = edges_by_grade
        .iter()
        .take(if grade_sensitive { 5 } else { 1 })
        .enumerate()
        .map(|(grade, sockets)| {
            (
                grade as u8,
                sockets
                    .iter()
                    .map(|(&socket, rows)| (socket, slot_mode_preview(rows, reset, &resolve)))
                    .collect::<GradeOptions>(),
            )
        })
        .collect();
    let ids: BTreeSet<u64> = grades
        .values()
        .flat_map(|sockets| sockets.values())
        .flat_map(|starts| starts.values())
        .flat_map(|goals| goals.values())
        .flatten()
        .flat_map(|route| route.materials.iter())
        .filter_map(|id| id.parse().ok())
        .collect();
    let material_names = ids
        .into_iter()
        .map(|id| {
            (
                id,
                runtime
                    .items
                    .get(id)
                    .map(|item| item.display_name())
                    .unwrap_or_else(|| format!("#{id}")),
            )
        })
        .collect();
    Ok(ModeOptions {
        grade_sensitive,
        grades,
        material_names,
        exchange_costs: runtime.exchange.unit_costs().clone(),
    })
}
/// Find a minimal-step legal chain, not a cheapest-money path. Different
/// equally short routes can trade materials; no arbitrary winner is chosen.
fn path(
    edges: &[Edge],
    initial: Option<u64>,
    goal: u64,
    mode: Mode,
) -> Result<Vec<Edge>, &'static str> {
    if initial == Some(goal) {
        return Ok(vec![]);
    }
    let mut queue = VecDeque::from([initial]);
    let mut distance = BTreeMap::from([(initial, 0usize)]);
    let mut paths = BTreeMap::<Option<u64>, Vec<Edge>>::from([(initial, vec![])]);
    let mut ambiguous = BTreeSet::new();
    while let Some(from) = queue.pop_front() {
        let length = distance[&from] + 1;
        for edge in edges.iter().filter(|e| e.mode == mode && e.from == from) {
            let to = edge.to;
            if distance.get(&to).is_some_and(|&n| n < length) {
                continue;
            }
            let mut next = paths[&from].clone();
            next.push(edge.clone());
            if distance.get(&to) == Some(&length) {
                if paths[&to] != next || ambiguous.contains(&from) {
                    ambiguous.insert(to);
                }
            } else {
                distance.insert(to, length);
                paths.insert(to, next);
                queue.push_back(to);
                if ambiguous.contains(&from) {
                    ambiguous.insert(to);
                }
            }
        }
    }
    if ambiguous.contains(&Some(goal)) {
        return Err("ambiguous");
    }
    paths.remove(&Some(goal)).ok_or("noRoute")
}
use super::budget_cost::{material_lines, MaterialKey};
// Material and action counts follow the same expected-state/restart
// calculation. Distinct success probabilities must never merge even when
// the same socket and target IDs recur in a different route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ActionKey {
    Enchant {
        socket: u8,
        mode: Mode,
        from: Option<u64>,
        to: Option<u64>,
        weight: u64,
        range: u64,
    },
    Reset {
        weight: u64,
    },
}
impl ActionKey {
    fn enchant(socket: u8, edge: &Edge) -> Self {
        Self::Enchant {
            socket,
            mode: edge.mode,
            from: edge.from,
            to: edge.to,
            weight: edge.weight,
            range: edge.range,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Metric {
    Material(MaterialKey),
    Attempt(ActionKey),
    Success(ActionKey),
}
type Exact = BTreeMap<Metric, u128>;
type Expected = BTreeMap<Metric, f64>;
#[derive(Clone)]
enum Goal {
    Skip,
    Any,
    Items(BTreeSet<u64>),
}
struct SlotGraph {
    initial: Option<u64>,
    mode: Mode,
    goal: Goal,
    edges: Vec<Edge>,
}
type SlotGraphs = BTreeMap<u8, SlotGraph>;
type Plan = Vec<(u8, Edge)>;
const RESET_RANGE: u64 = 100000;

fn add_exact(
    totals: &mut Exact,
    cost: &Cost,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<(), &'static str> {
    add_materials(totals, &material_lines(cost, resolve)?)
}
fn add_materials(totals: &mut Exact, rows: &[(MaterialKey, u64)]) -> Result<(), &'static str> {
    for &(id, qty) in rows {
        let entry = totals.entry(Metric::Material(id)).or_default();
        *entry = entry.checked_add(u128::from(qty)).ok_or("overflow")?;
    }
    Ok(())
}
fn add_weight(
    totals: &mut Expected,
    cost: &Cost,
    weight: f64,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<(), &'static str> {
    for (id, qty) in material_lines(cost, resolve)? {
        let entry = totals.entry(Metric::Material(id)).or_default();
        *entry += qty as f64 * weight;
        if !entry.is_finite() {
            return Err("overflow");
        }
    }
    Ok(())
}
// An unspecified target accepts any verified result. Random weights are
// summed only within one unambiguous official distribution; direct recipes
// can be pooled only when their material costs agree.
fn any_edge(rows: &[Edge], mode: Mode) -> Result<Edge, &'static str> {
    let candidates: Vec<_> = rows
        .iter()
        .filter(|edge| edge.mode == mode && edge.from.is_none())
        .collect();
    let first = candidates.first().ok_or("noRoute")?;
    if candidates
        .iter()
        .any(|edge| edge.cost != first.cost || edge.range != first.range)
    {
        return Err("ambiguous");
    }
    let mut terminal_outcomes = Vec::new();
    let weight = if mode == Mode::Direct {
        1
    } else {
        let mut weights = BTreeMap::new();
        for edge in &candidates {
            let id = edge.to.ok_or("ambiguous")?;
            if weights
                .insert(id, edge.weight)
                .is_some_and(|old| old != edge.weight)
            {
                return Err("ambiguous");
            }
        }
        terminal_outcomes.extend(weights.iter().map(|(&id, &weight)| (id, weight)));
        weights.values().try_fold(0u64, |sum, weight| {
            sum.checked_add(*weight).ok_or("overflow")
        })?
    };
    if weight == 0 || weight > first.range {
        return Err("ambiguous");
    }
    Ok(Edge {
        from: None,
        to: None,
        mode,
        cost: first.cost.clone(),
        weight,
        range: first.range,
        accepted: vec![],
        branches: vec![],
        terminal_outcomes,
    })
}
// Each accepted endpoint contributes only once. Branches share one verified
// random distribution (same source, cost and range); later upgrade draws are
// evaluated on the actually selected branch instead of pretending every
// alternative follows a single chain.
fn merge_random_paths(paths: Vec<Vec<Edge>>) -> Result<Vec<Edge>, &'static str> {
    if paths.iter().any(Vec::is_empty) {
        return Ok(vec![]);
    }
    let mut grouped: BTreeMap<u64, (Edge, Vec<Vec<Edge>>)> = BTreeMap::new();
    for mut path in paths {
        let first = path.remove(0);
        let id = first.to.ok_or("ambiguous")?;
        let group = grouped.entry(id).or_insert_with(|| (first.clone(), vec![]));
        if group.0 != first {
            return Err("ambiguous");
        }
        group.1.push(path);
    }
    let first = grouped.values().next().ok_or("noRoute")?.0.clone();
    if grouped.values().any(|(edge, _)| {
        edge.from != first.from || edge.cost != first.cost || edge.range != first.range
    }) {
        return Err("ambiguous");
    }
    if grouped.len() == 1 {
        let (_, (edge, rest)) = grouped.into_iter().next().unwrap();
        let mut route = vec![edge];
        route.extend(merge_random_paths(rest)?);
        return Ok(route);
    }
    let mut pooled = first;
    pooled.to = None;
    pooled.weight = 0;
    pooled.terminal_outcomes.clear();
    for (id, (edge, paths)) in grouped {
        pooled.weight = pooled.weight.checked_add(edge.weight).ok_or("overflow")?;
        pooled.accepted.push(id);
        pooled.terminal_outcomes.push((id, edge.weight));
        pooled
            .branches
            .push((edge.weight, merge_random_paths(paths)?));
    }
    if pooled.weight == 0 || pooled.weight > pooled.range {
        return Err("ambiguous");
    }
    // If all alternatives are terminal, a single pooled draw is sufficient.
    if pooled.branches.iter().all(|(_, rest)| rest.is_empty()) {
        pooled.branches.clear();
    }
    Ok(vec![pooled])
}
fn paths_for_goals(
    edges: &[Edge],
    initial: Option<u64>,
    goals: &BTreeSet<u64>,
    mode: Mode,
) -> Result<Vec<Edge>, &'static str> {
    if initial.is_some_and(|id| goals.contains(&id)) {
        return Ok(vec![]);
    }
    let mut paths = Vec::new();
    for &goal in goals {
        match path(edges, initial, goal, mode) {
            Ok(route) => paths.push(route),
            Err("noRoute") => {}
            Err(reason) => return Err(reason),
        }
    }
    if paths.is_empty() {
        return Err("noRoute");
    }
    if mode == Mode::Random {
        return merge_random_paths(paths);
    }
    // A specified route is deterministic. Do not silently select between
    // alternative recipes with differing material costs.
    let costs = |route: &[Edge]| {
        route
            .iter()
            .map(|edge| edge.cost.clone())
            .collect::<Vec<_>>()
    };
    let first_costs = costs(&paths[0]);
    if paths.iter().any(|route| costs(route) != first_costs) {
        return Err("ambiguous");
    }
    Ok(paths.remove(0))
}
fn plan(graphs: &SlotGraphs, order: &[u8], baseline: Baseline) -> Result<Plan, (u8, &'static str)> {
    let mut result = Vec::new();
    let mut prior_filled = true;
    for &socket in order {
        let Some(graph) = graphs.get(&socket) else {
            prior_filled = false;
            continue;
        };
        let initial = if baseline == Baseline::Current {
            graph.initial
        } else {
            None
        };
        if matches!(graph.goal, Goal::Skip) {
            prior_filled &= initial.is_some();
            continue;
        }
        if initial.is_none() && !prior_filled {
            return Err((socket, "priorSlot"));
        }
        let steps = match &graph.goal {
            Goal::Skip => unreachable!(),
            Goal::Any if initial.is_some() => vec![],
            Goal::Any => {
                vec![any_edge(&graph.edges, graph.mode).map_err(|reason| (socket, reason))?]
            }
            Goal::Items(goals) => paths_for_goals(&graph.edges, initial, goals, graph.mode)
                .map_err(|reason| (socket, reason))?,
        };
        for edge in steps {
            result.push((socket, edge));
        }
    }
    Ok(result)
}
fn edge_can_fail(edge: &Edge) -> bool {
    edge.weight < edge.range
        || edge
            .branches
            .iter()
            .any(|(_, rest)| rest.iter().any(edge_can_fail))
}
fn can_fail(plan: &Plan) -> bool {
    plan.iter().any(|(_, edge)| edge_can_fail(edge))
}
fn cycle_edge(
    socket: u8,
    edge: &Edge,
    reach: f64,
    cost: &mut Expected,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<f64, &'static str> {
    add_weight(cost, &edge.cost, reach, resolve)?;
    let action = ActionKey::enchant(socket, edge);
    *cost.entry(Metric::Attempt(action)).or_default() += reach;
    let success = reach * edge.weight as f64 / edge.range as f64;
    *cost.entry(Metric::Success(action)).or_default() += success;
    if edge.branches.is_empty() {
        return Ok(success);
    }
    let mut total = 0.0;
    for (weight, rest) in &edge.branches {
        let mut branch_reach = reach * (*weight as f64) / edge.range as f64;
        for next in rest {
            branch_reach = cycle_edge(socket, next, branch_reach, cost, resolve)?;
        }
        total += branch_reach;
    }
    Ok(total)
}
fn cycle(
    plan: &Plan,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<(Expected, f64), &'static str> {
    let mut cost = Expected::new();
    let mut reach = 1.0;
    for (socket, edge) in plan {
        reach = cycle_edge(*socket, edge, reach, &mut cost, resolve)?;
    }
    if reach <= 0.0 || !reach.is_finite() {
        return Err("overflow");
    }
    Ok((cost, reach))
}
fn expected(
    initial: &Plan,
    blank: &Plan,
    reset: Option<&Reset>,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Expected, &'static str> {
    let (mut cost, p) = cycle(initial, resolve)?;
    if !can_fail(initial) {
        return Ok(cost);
    }
    let reset = reset.ok_or("resetUnavailable")?;
    let (mut repeat, q) = cycle(blank, resolve)?;
    // E_blank=(C_blank+(1-P_blank)*E_reset)/P_blank.
    add_weight(
        &mut repeat,
        &reset.cost,
        (1.0 - q) * RESET_RANGE as f64 / reset.rate as f64,
        resolve,
    )?;
    *repeat
        .entry(Metric::Attempt(ActionKey::Reset { weight: reset.rate }))
        .or_default() += (1.0 - q) * RESET_RANGE as f64 / reset.rate as f64;
    *repeat
        .entry(Metric::Success(ActionKey::Reset { weight: reset.rate }))
        .or_default() += 1.0 - q;
    for v in repeat.values_mut() {
        *v /= q;
        if !v.is_finite() {
            return Err("overflow");
        }
    }
    // E_initial=C_initial+(1-P_initial)*(E_reset+E_blank).
    add_weight(
        &mut cost,
        &reset.cost,
        (1.0 - p) * RESET_RANGE as f64 / reset.rate as f64,
        resolve,
    )?;
    *cost
        .entry(Metric::Attempt(ActionKey::Reset { weight: reset.rate }))
        .or_default() += (1.0 - p) * RESET_RANGE as f64 / reset.rate as f64;
    *cost
        .entry(Metric::Success(ActionKey::Reset { weight: reset.rate }))
        .or_default() += 1.0 - p;
    for (id, v) in repeat {
        let entry = cost.entry(id).or_default();
        *entry += (1.0 - p) * v;
        if !entry.is_finite() {
            return Err("overflow");
        }
    }
    Ok(cost)
}
struct PreparedEdge {
    socket: u8,
    to: Option<u64>,
    terminal_outcomes: Vec<(u64, u64)>,
    mode: Mode,
    weight: u64,
    range: u64,
    action: ActionKey,
    materials: Vec<(MaterialKey, u64)>,
    branches: Vec<(u64, Vec<PreparedEdge>)>,
}
fn prepare_edge(
    socket: u8,
    edge: &Edge,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<PreparedEdge, &'static str> {
    Ok(PreparedEdge {
        socket,
        to: edge.to,
        terminal_outcomes: edge.terminal_outcomes.clone(),
        mode: edge.mode,
        weight: edge.weight,
        range: edge.range,
        action: ActionKey::enchant(socket, edge),
        materials: material_lines(&edge.cost, resolve)?,
        branches: edge
            .branches
            .iter()
            .map(|(weight, rest)| {
                Ok((
                    *weight,
                    rest.iter()
                        .map(|next| prepare_edge(socket, next, resolve))
                        .collect::<Result<Vec<_>, _>>()?,
                ))
            })
            .collect::<Result<Vec<_>, &'static str>>()?,
    })
}
fn roll_prepared(
    steps: &[PreparedEdge],
    totals: &mut Exact,
    stats: &mut Simulation,
    draw: &mut impl FnMut(u64) -> Result<u64, String>,
    cancelled: &impl Fn() -> bool,
    completed: &mut [Option<u64>; 4],
) -> Result<bool, &'static str> {
    for edge in steps {
        if cancelled() {
            return Err("simulationCancelled");
        }
        add_materials(totals, &edge.materials)?;
        stats.enchant_attempts = stats.enchant_attempts.checked_add(1).ok_or("overflow")?;
        *totals.entry(Metric::Attempt(edge.action)).or_default() += 1;
        let mut roll = if edge.mode == Mode::Direct {
            0
        } else {
            draw(edge.range).map_err(|_| "randomSource")?
        };
        if roll >= edge.range {
            return Err("randomSource");
        }
        if roll >= edge.weight {
            stats.wrong_enchants = stats.wrong_enchants.checked_add(1).ok_or("overflow")?;
            return Ok(false);
        }
        *totals.entry(Metric::Success(edge.action)).or_default() += 1;
        let mut pick = roll;
        completed[usize::from(edge.socket)] = if edge.terminal_outcomes.is_empty() {
            edge.to
        } else {
            edge.terminal_outcomes.iter().find_map(|&(id, weight)| {
                if pick < weight {
                    Some(id)
                } else {
                    pick -= weight;
                    None
                }
            })
        };
        for (weight, rest) in &edge.branches {
            if roll < *weight {
                if !roll_prepared(rest, totals, stats, draw, cancelled, completed)? {
                    return Ok(false);
                }
                break;
            }
            roll -= *weight;
        }
    }
    Ok(true)
}
fn simulate(
    initial: &Plan,
    blank: &Plan,
    reset: Option<&Reset>,
    resolve: &impl Fn(&str) -> Option<u64>,
    draw: &mut impl FnMut(u64) -> Result<u64, String>,
    cancelled: &impl Fn() -> bool,
) -> Result<(Exact, Simulation, upgrade::CompletedTrial), &'static str> {
    let reset_materials = if can_fail(initial) {
        Some(material_lines(
            &reset.ok_or("resetUnavailable")?.cost,
            resolve,
        )?)
    } else {
        None
    };
    let prepare = |plan: &Plan| {
        plan.iter()
            .map(|(socket, edge)| prepare_edge(*socket, edge, resolve))
            .collect::<Result<Vec<_>, _>>()
    };
    let initial = prepare(initial)?;
    let blank = prepare(blank)?;
    let mut totals = Exact::new();
    let mut stats = Simulation::default();
    let mut current = &initial;
    let mut from_initial = true;
    loop {
        let mut slots = [None; 4];
        if roll_prepared(
            current,
            &mut totals,
            &mut stats,
            draw,
            cancelled,
            &mut slots,
        )? {
            return Ok((
                totals,
                stats,
                upgrade::CompletedTrial {
                    from_initial,
                    slots,
                },
            ));
        }
        let reset = reset.ok_or("resetUnavailable")?;
        loop {
            if cancelled() {
                return Err("simulationCancelled");
            }
            add_materials(
                &mut totals,
                reset_materials.as_deref().ok_or("resetUnavailable")?,
            )?;
            stats.reset_attempts = stats.reset_attempts.checked_add(1).ok_or("overflow")?;
            *totals
                .entry(Metric::Attempt(ActionKey::Reset { weight: reset.rate }))
                .or_default() += 1;
            let roll = draw(RESET_RANGE).map_err(|_| "randomSource")?;
            if roll >= RESET_RANGE {
                return Err("randomSource");
            }
            if roll < reset.rate {
                stats.successful_resets =
                    stats.successful_resets.checked_add(1).ok_or("overflow")?;
                *totals
                    .entry(Metric::Success(ActionKey::Reset { weight: reset.rate }))
                    .or_default() += 1;
                break;
            }
        }
        current = &blank;
        from_initial = false;
    }
}
fn action_view(
    key: ActionKey,
    attempts: String,
    successes: String,
    failures: String,
    label: &impl Fn(u64) -> String,
    alternatives: &BTreeMap<ActionKey, BTreeSet<u64>>,
) -> BudgetAction {
    let (socket, mode, from_label, to_label, weight, range) = match key {
        ActionKey::Enchant {
            socket,
            mode,
            from,
            to,
            weight,
            range,
        } => (
            Some(socket),
            Some(mode),
            from.map(label),
            to.map(label).or_else(|| {
                alternatives.get(&key).map(|ids| {
                    ids.iter()
                        .map(|&id| label(id))
                        .collect::<Vec<_>>()
                        .join(" / ")
                })
            }),
            weight,
            range,
        ),
        ActionKey::Reset { weight } => (None, None, None, None, weight, RESET_RANGE),
    };
    BudgetAction {
        socket,
        mode,
        from_label,
        to_label,
        attempts,
        successes,
        failures,
        weight,
        range,
    }
}
fn exact_actions(
    totals: &Exact,
    label: &impl Fn(u64) -> String,
    alternatives: &BTreeMap<ActionKey, BTreeSet<u64>>,
) -> Vec<BudgetAction> {
    totals
        .iter()
        .filter_map(|(key, &n)| {
            let Metric::Attempt(action) = key else {
                return None;
            };
            let success = totals.get(&Metric::Success(*action)).copied().unwrap_or(0);
            Some(action_view(
                *action,
                n.to_string(),
                success.to_string(),
                n.saturating_sub(success).to_string(),
                label,
                alternatives,
            ))
        })
        .collect()
}
fn expected_actions(
    totals: &Expected,
    label: &impl Fn(u64) -> String,
    alternatives: &BTreeMap<ActionKey, BTreeSet<u64>>,
) -> Vec<BudgetAction> {
    totals
        .iter()
        .filter_map(|(key, &n)| {
            let Metric::Attempt(action) = key else {
                return None;
            };
            if n <= 0.0 {
                return None;
            }
            let success = totals
                .get(&Metric::Success(*action))
                .copied()
                .unwrap_or(0.0);
            Some(action_view(
                *action,
                format!("{n:.2}"),
                format!("{success:.2}"),
                format!("{:.2}", (n - success).max(0.0)),
                label,
                alternatives,
            ))
        })
        .collect()
}
pub fn compare(
    runtime: &RuntimeCatalog,
    request: &BudgetRequest,
    draw: impl FnMut(u64) -> Result<u64, String>,
) -> Result<BudgetResult, String> {
    compare_with_cancel(runtime, request, draw, || false)
}
/// Same exact trials, cooperatively cancellable by the embedding host.
pub fn compare_with_cancel(
    runtime: &RuntimeCatalog,
    request: &BudgetRequest,
    mut draw: impl FnMut(u64) -> Result<u64, String>,
    cancelled: impl Fn() -> bool,
) -> Result<BudgetResult, String> {
    if request.grade > 4 || request.slots.is_empty() || request.slots.len() > 4 {
        return Err("invalid enchant budget scope".into());
    }
    let host = official(&request.target_id)?;
    let table = official(&request.table_id)?;
    let resolve = |code: &str| {
        resolve_item_code(&runtime.item_codes, runtime.items.legacy_name_index(), code)
    };
    let label = |id: u64| {
        runtime
            .items
            .get(id)
            .map(|x| x.display_name())
            .unwrap_or_else(|| format!("#{id}"))
    };
    let occurrences = matching_occurrences(runtime, host, table, &resolve)?;
    let orders: BTreeSet<_> = occurrences.iter().map(|t| t.slot_order.clone()).collect();
    if orders.len() != 1 {
        return Err("ambiguous enchant slot order".into());
    }
    let order = orders.first().unwrap();
    if order.iter().copied().collect::<BTreeSet<_>>().len() != order.len() {
        return Err("invalid enchant slot order".into());
    }
    let mut graphs = SlotGraphs::new();
    for target in &request.slots {
        if target.socket >= 4
            || !order.contains(&target.socket)
            || graphs.contains_key(&target.socket)
        {
            return Err("invalid or duplicate enchant socket".into());
        }
        let rows = slot_edges(&occurrences, target.socket, request.grade, &resolve)?;
        let mode = target.mode.unwrap_or(if request.method == Method::Direct {
            Mode::Direct
        } else {
            Mode::Random
        });
        if request.method == Method::Direct && mode != Mode::Direct {
            return Err("random mode conflicts with direct estimate".into());
        }
        if rows.is_empty()
            && !occurrences
                .iter()
                .any(|t| t.slots.contains_key(&target.socket))
        {
            return Err("enchant socket not found".into());
        }
        let mut goals = target
            .goal_item_ids
            .iter()
            .map(|id| official(id))
            .collect::<Result<BTreeSet<_>, _>>()?;
        if let Some(id) = target.goal_item_id.as_deref() {
            goals.insert(official(id)?);
        }
        let goal = if target.any_goal {
            if !goals.is_empty() {
                return Err("conflicting enchant goals".into());
            }
            Goal::Any
        } else if goals.is_empty() {
            Goal::Skip
        } else {
            Goal::Items(goals)
        };
        graphs.insert(
            target.socket,
            SlotGraph {
                mode,
                initial: target
                    .initial_item_id
                    .as_deref()
                    .map(official)
                    .transpose()?,
                goal,
                edges: rows,
            },
        );
    }
    if graphs
        .values()
        .all(|graph| matches!(graph.goal, Goal::Skip))
    {
        return Err("select at least one goal enchantment".into());
    }
    let mut result = BudgetResult {
        cases: vec![],
        unavailable: vec![],
    };
    let reset = verified_reset(&occurrences);
    // A reset wipes all previous slots; the restart uses exactly the same
    // per-slot mode choices, including previously guaranteed enchantments.
    let blank = plan(&graphs, order, Baseline::Blank);
    let method = request.method;
    for baseline in [Baseline::Current, Baseline::Blank]
        .into_iter()
        .filter(|b| request.include_current || *b == Baseline::Blank)
    {
        if cancelled() {
            return Err("simulationCancelled".into());
        }
        let route = match plan(&graphs, order, baseline) {
            Ok(route) => route,
            Err((socket, reason)) => {
                result.unavailable.push(Unavailable {
                    baseline,
                    method,
                    socket,
                    reason,
                });
                continue;
            }
        };
        let socket = route.first().map(|(s, _)| *s).unwrap_or(0);
        let project = |id: MaterialKey, quantity: String| BudgetMaterial {
            item_id: id.map(|v| v.to_string()),
            name: id.map(label).unwrap_or_else(|| "Zeny".into()),
            quantity,
        };
        fn collect_alternatives(
            socket: u8,
            edge: &Edge,
            out: &mut BTreeMap<ActionKey, BTreeSet<u64>>,
        ) {
            if !edge.accepted.is_empty() {
                out.entry(ActionKey::enchant(socket, edge))
                    .or_default()
                    .extend(&edge.accepted);
            }
            for (_, rest) in &edge.branches {
                for next in rest {
                    collect_alternatives(socket, next, out);
                }
            }
        }
        let outcome = (|| -> Result<CaseOutcome, &'static str> {
            if method == Method::Direct {
                let mut totals = Exact::new();
                for (_, edge) in &route {
                    add_exact(&mut totals, &edge.cost, &resolve)?;
                }
                let materials = totals
                    .into_iter()
                    .filter_map(|(key, count)| match key {
                        Metric::Material(id) => Some(project(id, count.to_string())),
                        _ => None,
                    })
                    .collect();
                return Ok(CaseOutcome {
                    materials,
                    simulation: None,
                    actions: vec![],
                    distribution: upgrade::plan_distributions(&graphs, &route, baseline),
                });
            }
            let retry = if can_fail(&route) {
                if reset.is_none() {
                    return Err("resetUnavailable");
                }
                blank.as_ref().map_err(|_| "resetRouteUnavailable")?
            } else {
                &route
            };
            let mut alternatives = BTreeMap::new();
            for (socket, edge) in route.iter().chain(retry) {
                collect_alternatives(*socket, edge, &mut alternatives);
            }
            if method == Method::Mathematical {
                let totals = expected(&route, retry, reset, &resolve)?;
                let actions = expected_actions(&totals, &label, &alternatives);
                let materials = totals
                    .into_iter()
                    .filter_map(|(key, v)| match key {
                        Metric::Material(id) if v > 0.0 => Some(project(id, format!("{v:.2}"))),
                        _ => None,
                    })
                    .collect();
                return Ok(CaseOutcome {
                    materials,
                    simulation: None,
                    actions,
                    distribution: upgrade::mathematical_distributions(
                        &graphs, &route, retry, baseline,
                    ),
                });
            }
            let (totals, stats, completed) =
                simulate(&route, retry, reset, &resolve, &mut draw, &cancelled)?;
            let actions = exact_actions(&totals, &label, &alternatives);
            let materials = totals
                .into_iter()
                .filter_map(|(key, count)| match key {
                    Metric::Material(id) => Some(project(id, count.to_string())),
                    _ => None,
                })
                .collect();
            Ok(CaseOutcome {
                materials,
                simulation: Some(stats),
                actions,
                distribution: upgrade::trial_distributions(
                    &graphs, &route, retry, baseline, &completed,
                ),
            })
        })();
        let CaseOutcome {
            materials,
            simulation,
            actions,
            distribution,
        } = match outcome {
            Ok(v) => v,
            Err("simulationCancelled") => return Err("simulationCancelled".into()),
            Err(reason) => {
                result.unavailable.push(Unavailable {
                    baseline,
                    method,
                    socket,
                    reason,
                });
                continue;
            }
        };
        fn emit_steps(
            socket: u8,
            edge: &Edge,
            label: &impl Fn(u64) -> String,
            steps: &mut Vec<BudgetStep>,
        ) {
            steps.push(BudgetStep {
                socket,
                mode: edge.mode,
                from_item_id: edge.from.map(|v| v.to_string()),
                to_item_id: edge.to.map(|id| id.to_string()),
                label: if edge.accepted.is_empty() {
                    edge.to.map(label).unwrap_or_default()
                } else {
                    edge.accepted
                        .iter()
                        .map(|&id| label(id))
                        .collect::<Vec<_>>()
                        .join(" / ")
                },
                accepted_item_ids: edge.accepted.iter().map(ToString::to_string).collect(),
                weight: edge.weight,
                range: edge.range,
            });
            for (_, rest) in &edge.branches {
                for next in rest {
                    emit_steps(socket, next, label, steps);
                }
            }
        }
        let mut steps = Vec::new();
        for (socket, edge) in &route {
            emit_steps(*socket, edge, &label, &mut steps);
        }
        let (acquired, upgrade_bases, upgrade_options) =
            upgrade::options(&graphs, &distribution, &resolve, &label);
        result.cases.push(BudgetCase {
            baseline,
            method,
            materials,
            steps,
            simulation,
            actions,
            acquired,
            upgrade_bases,
            upgrade_options,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enchant_source::{EnchantRow, RecipeMaterial};
    fn row(
        kind: EnchantKind,
        from: Option<&str>,
        target: &str,
        grade: Option<u64>,
        rate: Option<u64>,
        zeny: u64,
    ) -> EnchantRow {
        EnchantRow {
            kind,
            grade,
            from: from.map(str::to_owned),
            output: target.into(),
            rate,
            cost: Cost {
                zeny,
                materials: vec![],
            },
        }
    }
    fn resolve(s: &str) -> Option<u64> {
        s.parse().ok()
    }
    #[test]
    fn direct_chain_starts_at_baseline_and_never_mixes_random() {
        let mut slot = Slot {
            rows: vec![
                row(EnchantKind::Perfect, None, "1", None, None, 10),
                row(EnchantKind::Upgrade, Some("1"), "2", None, None, 20),
                row(EnchantKind::PerfectUpgrade, Some("2"), "3", None, None, 30),
                row(EnchantKind::Random, None, "3", Some(0), Some(25000), 0),
            ],
            ..Default::default()
        };
        slot.require_observed = true;
        slot.success_rate = Some(100000);
        slot.require = Cost {
            zeny: 7,
            materials: vec![RecipeMaterial {
                code: "42".into(),
                quantity: 3,
            }],
        };
        let graph = edges(&slot, 0, &resolve).unwrap();
        assert_eq!(path(&graph, Some(2), 3, Mode::Direct).unwrap().len(), 1);
        assert_eq!(
            path(&graph, None, 3, Mode::Direct)
                .unwrap()
                .iter()
                .map(|e| e.cost.zeny)
                .sum::<u64>(),
            60
        );
        assert_eq!(
            path(&graph, None, 3, Mode::Random).unwrap()[0].weight,
            25000
        );
        assert!(path(&graph, Some(2), 3, Mode::Random).is_err());
    }
    #[test]
    fn probability_is_grade_specific_and_materials_aggregate_by_identity() {
        let slot = Slot {
            rows: vec![
                row(EnchantKind::Random, None, "1", Some(0), Some(10000), 0),
                row(EnchantKind::Random, None, "1", Some(4), Some(50000), 0),
                row(EnchantKind::Random, None, "2", Some(4), Some(50000), 0),
            ],
            require_observed: true,
            success_rate: Some(100000),
            require: Cost {
                zeny: 10,
                materials: vec![
                    RecipeMaterial {
                        code: "42".into(),
                        quantity: 2,
                    },
                    RecipeMaterial {
                        code: "042".into(),
                        quantity: 1,
                    },
                ],
            },
            ..Default::default()
        };
        let graph = edges(&slot, 4, &resolve).unwrap();
        let edge = path(&graph, None, 1, Mode::Random).unwrap().remove(0);
        assert_eq!((edge.weight, edge.range), (50000, 100000));
        let (total, p) = cycle(&vec![(3, edge)], &resolve).unwrap();
        assert_eq!(p, 0.5);
        assert_eq!(total[&Metric::Material(Some(42))], 3.0);
        assert_eq!(total[&Metric::Material(None)], 10.0);
    }

    #[test]
    fn alternative_targets_pool_weights_and_follow_actual_upgrade_branch() {
        let edge = |from, to, weight, zeny| Edge {
            from,
            to: Some(to),
            mode: Mode::Random,
            cost: Cost {
                zeny,
                materials: vec![],
            },
            weight,
            range: 100000,
            accepted: vec![],
            branches: vec![],
            terminal_outcomes: vec![],
        };
        let edges = vec![
            edge(None, 1, 20000, 10),
            edge(None, 2, 30000, 10),
            edge(Some(2), 3, 50000, 20),
        ];
        let goals = BTreeSet::from([1, 3]);
        let route = paths_for_goals(&edges, None, &goals, Mode::Random).unwrap();
        assert_eq!(route[0].weight, 50000);
        let plan = vec![(3, route[0].clone())];
        let (cost, p) = cycle(&plan, &resolve).unwrap();
        assert!((p - 0.35).abs() < 1e-12);
        assert!((cost[&Metric::Material(None)] - 16.0).abs() < 1e-12);
        let reset = Reset {
            enabled: true,
            rate: 100000,
            cost: Cost {
                zeny: 5,
                materials: vec![],
            },
        };
        let mut rolls = [25000, 99999, 0, 0].into_iter();
        let (cost, stats, _) = simulate(
            &plan,
            &plan,
            Some(&reset),
            &resolve,
            &mut |_| Ok(rolls.next().unwrap()),
            &|| false,
        )
        .unwrap();
        assert_eq!(cost[&Metric::Material(None)], 45);
        assert_eq!((stats.enchant_attempts, stats.reset_attempts), (3, 1));
        assert!(paths_for_goals(&edges, Some(1), &goals, Mode::Random)
            .unwrap()
            .is_empty());
        let pooled = paths_for_goals(&edges, None, &BTreeSet::from([1, 2]), Mode::Random).unwrap();
        assert_eq!(pooled[0].weight, 50000);
        assert!(pooled[0].branches.is_empty());
    }
    #[test]
    fn mixed_plan_reapplies_guaranteed_slot_after_random_failure() {
        let direct = Edge {
            from: None,
            to: Some(1),
            mode: Mode::Direct,
            cost: Cost {
                zeny: 10,
                materials: vec![],
            },
            weight: 1,
            range: 1,
            accepted: vec![],
            branches: vec![],
            terminal_outcomes: vec![],
        };
        let random = Edge {
            from: None,
            to: Some(2),
            mode: Mode::Random,
            cost: Cost {
                zeny: 20,
                materials: vec![],
            },
            weight: 50000,
            range: 100000,
            accepted: vec![],
            branches: vec![],
            terminal_outcomes: vec![],
        };
        let graphs = BTreeMap::from([
            (
                3,
                SlotGraph {
                    initial: Some(1),
                    mode: Mode::Direct,
                    goal: Goal::Items(BTreeSet::from([1])),
                    edges: vec![direct],
                },
            ),
            (
                2,
                SlotGraph {
                    initial: None,
                    mode: Mode::Random,
                    goal: Goal::Items(BTreeSet::from([2])),
                    edges: vec![random],
                },
            ),
        ]);
        let initial = plan(&graphs, &[3, 2], Baseline::Current).unwrap();
        let blank = plan(&graphs, &[3, 2], Baseline::Blank).unwrap();
        assert_eq!(initial.len(), 1);
        assert_eq!(
            blank
                .iter()
                .map(|(socket, edge)| (*socket, edge.mode))
                .collect::<Vec<_>>(),
            [(3, Mode::Direct), (2, Mode::Random)]
        );
        let reset = Reset {
            enabled: true,
            rate: 80000,
            cost: Cost {
                zeny: 5,
                materials: vec![],
            },
        };
        let math_blank = expected(&blank, &blank, Some(&reset), &resolve).unwrap();
        let math_current = expected(&initial, &blank, Some(&reset), &resolve).unwrap();
        // Blank: (30 + 0.5*6.25)/0.5, current: 20+0.5*(6.25+66.25).
        assert_eq!(math_blank[&Metric::Material(None)], 66.25);
        assert_eq!(math_current[&Metric::Material(None)], 56.25);
        let direct_action = ActionKey::enchant(3, &blank[0].1);
        assert_eq!(math_blank[&Metric::Attempt(direct_action)], 2.0);
        assert_eq!(math_current[&Metric::Attempt(direct_action)], 1.0);
        // A misses random; two failed resets and one success; direct is
        // paid again and consumes no RNG draw.
        let mut rolls = [99999, 99999, 80000, 0, 0].into_iter();
        let (cost, stats, _) = simulate(
            &initial,
            &blank,
            Some(&reset),
            &resolve,
            &mut |range| {
                assert_eq!(range, 100000);
                Ok(rolls.next().unwrap())
            },
            &|| false,
        )
        .unwrap();
        assert!(rolls.next().is_none());
        assert_eq!(cost[&Metric::Material(None)], 65);
        assert_eq!(cost[&Metric::Attempt(direct_action)], 1);
        assert_eq!(cost[&Metric::Success(direct_action)], 1);
        assert_eq!(
            (
                stats.enchant_attempts,
                stats.reset_attempts,
                stats.successful_resets
            ),
            (3, 3, 1)
        );
    }

    #[test]
    fn failed_enchant_resets_until_success_and_restarts_all_slots() {
        let edge = |to, weight, zeny| Edge {
            from: None,
            to: Some(to),
            mode: Mode::Random,
            cost: Cost {
                zeny,
                materials: vec![],
            },
            weight,
            range: 100000,
            accepted: vec![],
            branches: vec![],
            terminal_outcomes: vec![],
        };
        let blank = vec![(3, edge(1, 50000, 10)), (2, edge(2, 50000, 20))];
        let initial = vec![blank[1].clone()];
        let reset = Reset {
            enabled: true,
            rate: 80000,
            cost: Cost {
                zeny: 5,
                materials: vec![],
            },
        };
        // A fails on the second slot, reset fails twice, then succeeds.
        // Both slots must be paid again; the first one's existing value is gone.
        let mut rolls = [99999, 99999, 80000, 0, 0, 0].into_iter();
        let (cost, stats, _) = simulate(
            &initial,
            &blank,
            Some(&reset),
            &resolve,
            &mut |_| Ok(rolls.next().unwrap()),
            &|| false,
        )
        .unwrap();
        assert_eq!(cost[&Metric::Material(None)], 65);
        assert_eq!(
            (
                stats.enchant_attempts,
                stats.reset_attempts,
                stats.successful_resets
            ),
            (3, 3, 1)
        );
        let expected_blank = expected(&blank, &blank, Some(&reset), &resolve).unwrap();
        // C=10+0.5*20=20; P=0.25; R=5/0.8=6.25.
        assert_eq!(expected_blank[&Metric::Material(None)], 98.75);
        let expected_initial = expected(&initial, &blank, Some(&reset), &resolve).unwrap();
        assert_eq!(expected_initial[&Metric::Material(None)], 72.5);
        assert_eq!(
            cost[&Metric::Attempt(ActionKey::Reset { weight: reset.rate })],
            3
        );
        assert_eq!(
            cost[&Metric::Success(ActionKey::Reset { weight: reset.rate })],
            1
        );
        assert_eq!(
            expected_blank[&Metric::Attempt(ActionKey::Reset { weight: reset.rate })],
            3.75
        );
        assert_eq!(
            expected_blank[&Metric::Success(ActionKey::Reset { weight: reset.rate })],
            3.0
        );
        assert_eq!(
            expected_initial[&Metric::Attempt(ActionKey::Reset { weight: reset.rate })],
            2.5
        );
        assert_eq!(
            expected_initial[&Metric::Success(ActionKey::Reset { weight: reset.rate })],
            2.0
        );
        let action_rows = exact_actions(&cost, &|id| id.to_string(), &BTreeMap::new());
        let reset_row = action_rows.iter().find(|a| a.socket.is_none()).unwrap();
        assert_eq!((reset_row.weight, reset_row.range), (80000, RESET_RANGE));
        assert_eq!(
            (reset_row.attempts.as_str(), reset_row.successes.as_str()),
            ("3", "1")
        );
        let mut other_edge = blank[0].1.clone();
        other_edge.weight = 25000;
        assert_ne!(
            ActionKey::enchant(3, &other_edge),
            ActionKey::enchant(3, &blank[0].1)
        );
        let slot3 = ActionKey::enchant(3, &blank[0].1);
        let slot2 = ActionKey::enchant(2, &blank[1].1);
        assert_eq!(expected_blank[&Metric::Attempt(slot3)], 4.0);
        assert_eq!(expected_blank[&Metric::Success(slot3)], 2.0);
        assert_eq!(expected_blank[&Metric::Attempt(slot2)], 2.0);
        assert_eq!(expected_blank[&Metric::Success(slot2)], 1.0);
    }
}
