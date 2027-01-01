//! Read-only material planning over the exact official enchant occurrences.
//! Never uses translated names as identities or treats a listed-only result
//! as a recipe. Failed random outcomes reset the entire equipment before retry.
use super::enchant::{candidates, roll_range, Cost, EnchantKind, Reset, Slot};
use crate::core::io::runtime_catalog::RuntimeCatalog;
use crate::enchant_source::resolve_item_code;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetRequest {
    pub target_id: String,
    pub table_id: String,
    pub grade: u8,
    pub method: Method,
    pub slots: Vec<BudgetTarget>,
}
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BudgetTarget {
    pub socket: u8,
    pub initial_item_id: Option<String>,
    pub goal_item_id: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Direct,
    Mathematical,
    Simulation,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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
    to: u64,
    mode: Mode,
    cost: Cost,
    weight: u64,
    range: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetStep {
    pub socket: u8,
    pub from_item_id: Option<String>,
    pub to_item_id: String,
    pub label: String,
    pub weight: u64,
    pub range: u64,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetMaterial {
    pub item_id: Option<String>,
    pub name: String,
    // Integer totals are kept exact, and estimates formatted only at projection.
    pub quantity: String,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetCase {
    pub baseline: Baseline,
    pub method: Method,
    pub materials: Vec<BudgetMaterial>,
    pub steps: Vec<BudgetStep>,
    pub simulation: Option<Simulation>,
    pub actions: Vec<BudgetAction>,
}
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetAction {
    pub socket: Option<u8>,
    pub from_label: Option<String>,
    pub to_label: Option<String>,
    pub attempts: String,
    pub successes: String,
    pub failures: String,
}
struct CaseOutcome {
    materials: Vec<BudgetMaterial>,
    simulation: Option<Simulation>,
    actions: Vec<BudgetAction>,
}
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Simulation {
    pub enchant_attempts: u64,
    pub wrong_enchants: u64,
    pub reset_attempts: u64,
    pub successful_resets: u64,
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
            to,
            mode: Mode::Direct,
            cost: row.cost.clone(),
            weight: 1,
            range: 1,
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
                to,
                mode: Mode::Random,
                cost: cost.clone(),
                weight,
                range,
            };
            if !result.contains(&edge) {
                result.push(edge);
            }
        }
    }
    Ok(result)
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
            let to = Some(edge.to);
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
type MaterialKey = Option<u64>;
// Material and action counts follow the same expected-state/restart
// calculation. An action is identified by its stable socket and item IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ActionKey {
    Enchant {
        socket: u8,
        from: Option<u64>,
        to: u64,
    },
    Reset,
}
impl ActionKey {
    fn enchant(socket: u8, edge: &Edge) -> Self {
        Self::Enchant {
            socket,
            from: edge.from,
            to: edge.to,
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
type SlotGraphs = BTreeMap<u8, (Option<u64>, Option<u64>, Vec<Edge>)>;
type Plan = Vec<(u8, Edge)>;
const MAX_ATTEMPTS: u64 = 1_000_000;
const RESET_RANGE: u64 = 100000;

fn material_lines(
    cost: &Cost,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<Vec<(MaterialKey, u64)>, &'static str> {
    let mut rows = Vec::new();
    if cost.zeny > 0 {
        rows.push((None, cost.zeny));
    }
    for m in &cost.materials {
        rows.push((Some(resolve(&m.code).ok_or("unknownMaterial")?), m.quantity));
    }
    Ok(rows)
}
fn add_exact(
    totals: &mut Exact,
    cost: &Cost,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<(), &'static str> {
    for (id, qty) in material_lines(cost, resolve)? {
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
fn plan(
    graphs: &SlotGraphs,
    order: &[u8],
    baseline: Baseline,
    mode: Mode,
) -> Result<Plan, (u8, &'static str)> {
    let mut result = Vec::new();
    let mut prior_filled = true;
    for &socket in order {
        let Some((initial, goal, rows)) = graphs.get(&socket) else {
            prior_filled = false;
            continue;
        };
        let Some(goal) = goal else {
            prior_filled &= baseline == Baseline::Current && initial.is_some();
            continue;
        };
        let initial = if baseline == Baseline::Current {
            *initial
        } else {
            None
        };
        if initial.is_none() && !prior_filled {
            return Err((socket, "priorSlot"));
        }
        for edge in path(rows, initial, *goal, mode).map_err(|reason| (socket, reason))? {
            result.push((socket, edge));
        }
    }
    Ok(result)
}
fn can_fail(plan: &Plan) -> bool {
    plan.iter().any(|(_, edge)| edge.weight < edge.range)
}
fn cycle(
    plan: &Plan,
    resolve: &impl Fn(&str) -> Option<u64>,
) -> Result<(Expected, f64), &'static str> {
    let mut cost = Expected::new();
    let mut reach = 1.0;
    for (socket, edge) in plan {
        add_weight(&mut cost, &edge.cost, reach, resolve)?;
        let action = ActionKey::enchant(*socket, edge);
        *cost.entry(Metric::Attempt(action)).or_default() += reach;
        reach *= edge.weight as f64 / edge.range as f64;
        *cost.entry(Metric::Success(action)).or_default() += reach;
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
    *repeat.entry(Metric::Attempt(ActionKey::Reset)).or_default() +=
        (1.0 - q) * RESET_RANGE as f64 / reset.rate as f64;
    *repeat.entry(Metric::Success(ActionKey::Reset)).or_default() += 1.0 - q;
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
    *cost.entry(Metric::Attempt(ActionKey::Reset)).or_default() +=
        (1.0 - p) * RESET_RANGE as f64 / reset.rate as f64;
    *cost.entry(Metric::Success(ActionKey::Reset)).or_default() += 1.0 - p;
    for (id, v) in repeat {
        let entry = cost.entry(id).or_default();
        *entry += (1.0 - p) * v;
        if !entry.is_finite() {
            return Err("overflow");
        }
    }
    Ok(cost)
}
fn simulate(
    initial: &Plan,
    blank: &Plan,
    reset: Option<&Reset>,
    resolve: &impl Fn(&str) -> Option<u64>,
    draw: &mut impl FnMut(u64) -> Result<u64, String>,
) -> Result<(Exact, Simulation), &'static str> {
    let mut totals = Exact::new();
    let mut stats = Simulation::default();
    let mut current = initial;
    'restart: loop {
        for (socket, edge) in current {
            if stats.enchant_attempts + stats.reset_attempts >= MAX_ATTEMPTS {
                return Err("simulationLimit");
            }
            add_exact(&mut totals, &edge.cost, resolve)?;
            stats.enchant_attempts += 1;
            let action = ActionKey::enchant(*socket, edge);
            *totals.entry(Metric::Attempt(action)).or_default() += 1;
            let roll = draw(edge.range).map_err(|_| "randomSource")?;
            if roll >= edge.range {
                return Err("randomSource");
            }
            if roll < edge.weight {
                *totals.entry(Metric::Success(action)).or_default() += 1;
                continue;
            }
            stats.wrong_enchants += 1;
            let reset = reset.ok_or("resetUnavailable")?;
            loop {
                if stats.enchant_attempts + stats.reset_attempts >= MAX_ATTEMPTS {
                    return Err("simulationLimit");
                }
                add_exact(&mut totals, &reset.cost, resolve)?;
                stats.reset_attempts += 1;
                *totals.entry(Metric::Attempt(ActionKey::Reset)).or_default() += 1;
                let roll = draw(RESET_RANGE).map_err(|_| "randomSource")?;
                if roll >= RESET_RANGE {
                    return Err("randomSource");
                }
                if roll < reset.rate {
                    stats.successful_resets += 1;
                    *totals.entry(Metric::Success(ActionKey::Reset)).or_default() += 1;
                    break;
                }
            }
            // Successful reset clears the whole piece, not just the failed
            // slot. Everything in the blank plan is now necessary again.
            current = blank;
            continue 'restart;
        }
        return Ok((totals, stats));
    }
}
fn action_view(
    key: ActionKey,
    attempts: String,
    successes: String,
    failures: String,
    label: &impl Fn(u64) -> String,
) -> BudgetAction {
    let (socket, from_label, to_label) = match key {
        ActionKey::Enchant { socket, from, to } => (Some(socket), from.map(label), Some(label(to))),
        ActionKey::Reset => (None, None, None),
    };
    BudgetAction {
        socket,
        from_label,
        to_label,
        attempts,
        successes,
        failures,
    }
}
fn exact_actions(totals: &Exact, label: &impl Fn(u64) -> String) -> Vec<BudgetAction> {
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
            ))
        })
        .collect()
}
fn expected_actions(totals: &Expected, label: &impl Fn(u64) -> String) -> Vec<BudgetAction> {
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
            ))
        })
        .collect()
}
pub fn compare(
    runtime: &RuntimeCatalog,
    request: &BudgetRequest,
    mut draw: impl FnMut(u64) -> Result<u64, String>,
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
    let occurrences: Vec<_> = runtime
        .enchant_occurrences
        .iter()
        .filter(|t| t.id == table && t.targets.iter().any(|code| resolve(code) == Some(host)))
        .collect();
    if occurrences.is_empty() {
        return Err("enchant table is not valid for this item".into());
    }
    let orders: BTreeSet<_> = occurrences.iter().map(|t| t.slot_order.clone()).collect();
    if orders.len() != 1 {
        return Err("ambiguous enchant slot order".into());
    }
    let order = orders.first().unwrap();
    if order.iter().copied().collect::<BTreeSet<_>>().len() != order.len() {
        return Err("invalid enchant slot order".into());
    }
    let mut graphs = BTreeMap::<u8, (Option<u64>, Option<u64>, Vec<Edge>)>::new();
    for target in &request.slots {
        if target.socket >= 4
            || !order.contains(&target.socket)
            || graphs.contains_key(&target.socket)
        {
            return Err("invalid or duplicate enchant socket".into());
        }
        let mut rows = Vec::new();
        for slot in occurrences
            .iter()
            .filter_map(|t| t.slots.get(&target.socket))
        {
            for edge in edges(slot, request.grade, &resolve)? {
                if !rows.contains(&edge) {
                    rows.push(edge);
                }
            }
        }
        if rows.is_empty()
            && !occurrences
                .iter()
                .any(|t| t.slots.contains_key(&target.socket))
        {
            return Err("enchant socket not found".into());
        }
        graphs.insert(
            target.socket,
            (
                target
                    .initial_item_id
                    .as_deref()
                    .map(official)
                    .transpose()?,
                target.goal_item_id.as_deref().map(official).transpose()?,
                rows,
            ),
        );
    }
    if graphs.values().all(|(_, goal, _)| goal.is_none()) {
        return Err("select at least one goal enchantment".into());
    }
    let mut result = BudgetResult {
        cases: vec![],
        unavailable: vec![],
    };
    // All matching source occurrences must agree on how this equipment resets.
    let reset = occurrences
        .first()
        .and_then(|t| t.reset.as_ref())
        .filter(|r| {
            r.enabled
                && r.rate > 0
                && r.rate <= RESET_RANGE
                && occurrences.iter().all(|t| t.reset.as_ref() == Some(*r))
        });
    let blank = plan(&graphs, order, Baseline::Blank, Mode::Random);
    let method = request.method;
    let mode = if method == Method::Direct {
        Mode::Direct
    } else {
        Mode::Random
    };
    for baseline in [Baseline::Current, Baseline::Blank] {
        let route = match plan(&graphs, order, baseline, mode) {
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
            if method == Method::Mathematical {
                let totals = expected(&route, retry, reset, &resolve)?;
                let actions = expected_actions(&totals, &label);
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
                });
            }
            // Validate every potential material before making the first draw.
            for (_, edge) in route.iter().chain(retry.iter()) {
                material_lines(&edge.cost, &resolve)?;
            }
            if can_fail(&route) {
                material_lines(&reset.ok_or("resetUnavailable")?.cost, &resolve)?;
            }
            let (totals, stats) = simulate(&route, retry, reset, &resolve, &mut draw)?;
            let actions = exact_actions(&totals, &label);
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
            })
        })();
        let CaseOutcome {
            materials,
            simulation,
            actions,
        } = match outcome {
            Ok(v) => v,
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
        let steps = route
            .iter()
            .map(|(socket, edge)| BudgetStep {
                socket: *socket,
                from_item_id: edge.from.map(|v| v.to_string()),
                to_item_id: edge.to.to_string(),
                label: label(edge.to),
                weight: edge.weight,
                range: edge.range,
            })
            .collect();
        result.cases.push(BudgetCase {
            baseline,
            method,
            materials,
            steps,
            simulation,
            actions,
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
    fn failed_enchant_resets_until_success_and_restarts_all_slots() {
        let edge = |to, weight, zeny| Edge {
            from: None,
            to,
            mode: Mode::Random,
            cost: Cost {
                zeny,
                materials: vec![],
            },
            weight,
            range: 100000,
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
        let (cost, stats) = simulate(&initial, &blank, Some(&reset), &resolve, &mut |_| {
            Ok(rolls.next().unwrap())
        })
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
        assert_eq!(cost[&Metric::Attempt(ActionKey::Reset)], 3);
        assert_eq!(cost[&Metric::Success(ActionKey::Reset)], 1);
        assert_eq!(expected_blank[&Metric::Attempt(ActionKey::Reset)], 3.75);
        assert_eq!(expected_blank[&Metric::Success(ActionKey::Reset)], 3.0);
        assert_eq!(expected_initial[&Metric::Attempt(ActionKey::Reset)], 2.5);
        assert_eq!(expected_initial[&Metric::Success(ActionKey::Reset)], 2.0);
        let slot3 = ActionKey::enchant(3, &blank[0].1);
        let slot2 = ActionKey::enchant(2, &blank[1].1);
        assert_eq!(expected_blank[&Metric::Attempt(slot3)], 4.0);
        assert_eq!(expected_blank[&Metric::Success(slot3)], 2.0);
        assert_eq!(expected_blank[&Metric::Attempt(slot2)], 2.0);
        assert_eq!(expected_blank[&Metric::Success(slot2)], 1.0);
    }
}
