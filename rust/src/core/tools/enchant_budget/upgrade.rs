//! Post-acquisition upgrade quotes. Only verified guaranteed upgrade edges
//! are combined; stochastic upgrades need their own reset-aware policy.
use super::*;

type Distribution = BTreeMap<u64, f64>;
pub(super) type SlotDistributions = BTreeMap<u8, Distribution>;
pub(super) struct CompletedTrial {
    pub(super) from_initial: bool,
    pub(super) slots: [Option<u64>; 4],
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcquiredEnchant {
    pub socket: u8,
    pub item_id: String,
    pub label: String,
    pub probability: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradeOption {
    pub socket: u8,
    pub target_item_id: String,
    pub label: String,
    pub materials: Vec<BudgetMaterial>,
}

fn edge_distribution(edge: &Edge) -> (f64, Distribution) {
    let mut result = Distribution::new();
    if edge.branches.is_empty() {
        let success = edge.weight as f64 / edge.range as f64;
        if edge.terminal_outcomes.is_empty() {
            if let Some(id) = edge.to {
                result.insert(id, success);
            }
        } else {
            for &(id, weight) in &edge.terminal_outcomes {
                result.insert(id, weight as f64 / edge.range as f64);
            }
        }
        return (success, result);
    }
    let mut success = 0.0;
    for ((&id, (weight, rest)), &(observed_id, observed_weight)) in edge
        .accepted
        .iter()
        .zip(&edge.branches)
        .zip(&edge.terminal_outcomes)
    {
        debug_assert_eq!((id, *weight), (observed_id, observed_weight));
        let reach = *weight as f64 / edge.range as f64;
        let (p, endpoints) = sequence(rest.iter(), Some(id));
        success += reach * p;
        for (id, mass) in endpoints {
            *result.entry(id).or_default() += reach * mass;
        }
    }
    (success, result)
}

fn sequence<'a>(
    edges: impl IntoIterator<Item = &'a Edge>,
    initial: Option<u64>,
) -> (f64, Distribution) {
    let mut probability = 1.0;
    let mut endpoints = initial.into_iter().map(|id| (id, 1.0)).collect();
    for edge in edges {
        let (p, mut next) = edge_distribution(edge);
        for mass in next.values_mut() {
            *mass *= probability;
        }
        endpoints = next;
        probability *= p;
    }
    (probability, endpoints)
}

fn initial_id(graph: &SlotGraph, baseline: Baseline) -> Option<u64> {
    if baseline == Baseline::Current {
        graph.initial
    } else {
        None
    }
}

pub(super) fn plan_distributions(
    graphs: &SlotGraphs,
    plan: &Plan,
    baseline: Baseline,
) -> SlotDistributions {
    graphs
        .iter()
        .filter_map(|(&socket, graph)| {
            if matches!(graph.goal, Goal::Skip) {
                return None;
            }
            let (p, mut endpoints) = sequence(
                plan.iter()
                    .filter(|(slot, _)| *slot == socket)
                    .map(|(_, e)| e),
                initial_id(graph, baseline),
            );
            let known = endpoints.values().sum::<f64>();
            // A direct wildcard can have an unspecified output identity. It
            // cannot establish an exact upgrade source.
            if p <= 0.0 || !p.is_finite() || (known - p).abs() > p * 1e-10 {
                return None;
            }
            for probability in endpoints.values_mut() {
                *probability /= p;
            }
            Some((socket, endpoints))
        })
        .collect()
}

pub(super) fn mathematical_distributions(
    graphs: &SlotGraphs,
    initial: &Plan,
    retry: &Plan,
    baseline: Baseline,
) -> SlotDistributions {
    let initial_dist = plan_distributions(graphs, initial, baseline);
    let p = sequence(initial.iter().map(|(_, edge)| edge), None).0;
    if !can_fail(initial) {
        return initial_dist;
    }
    let retry_dist = plan_distributions(graphs, retry, Baseline::Blank);
    initial_dist
        .into_iter()
        .filter_map(|(socket, mut endpoints)| {
            let retry = retry_dist.get(&socket)?;
            for mass in endpoints.values_mut() {
                *mass *= p;
            }
            for (&id, &mass) in retry {
                *endpoints.entry(id).or_default() += (1.0 - p) * mass;
            }
            endpoints.retain(|_, mass| *mass > 0.0);
            Some((socket, endpoints))
        })
        .collect()
}

pub(super) fn trial_distributions(
    graphs: &SlotGraphs,
    initial: &Plan,
    retry: &Plan,
    baseline: Baseline,
    completed: &CompletedTrial,
) -> SlotDistributions {
    let (plan, baseline) = if completed.from_initial {
        (initial, baseline)
    } else {
        (retry, Baseline::Blank)
    };
    graphs
        .iter()
        .filter_map(|(&socket, graph)| {
            if matches!(graph.goal, Goal::Skip) {
                return None;
            }
            let id = if plan.iter().any(|(slot, _)| *slot == socket) {
                completed.slots[usize::from(socket)]
            } else {
                initial_id(graph, baseline)
            }?;
            Some((socket, BTreeMap::from([(id, 1.0)])))
        })
        .collect()
}

fn upgrade_cost(
    graph: &SlotGraph,
    sources: &Distribution,
    target: u64,
    method: Method,
    resolve: &impl Fn(&str) -> Option<u64>,
    label: &impl Fn(u64) -> String,
) -> Option<Vec<BudgetMaterial>> {
    let mut changed = false;
    let mut expected = Expected::new();
    let mut exact = Exact::new();
    for (&source, &probability) in sources {
        let route = path(&graph.edges, Some(source), target, Mode::Direct).ok()?;
        changed |= !route.is_empty();
        for edge in &route {
            if method == Method::Mathematical {
                add_weight(&mut expected, &edge.cost, probability, resolve).ok()?;
            } else {
                // Simulation and specified source have exactly one realised
                // endpoint, never round a stochastic amount into an integer.
                if sources.len() != 1 || probability != 1.0 {
                    return None;
                }
                add_exact(&mut exact, &edge.cost, resolve).ok()?;
            }
        }
    }
    if !changed {
        return None;
    }
    let project = |id: MaterialKey, quantity| BudgetMaterial {
        item_id: id.map(|id| id.to_string()),
        name: id.map(label).unwrap_or_else(|| "Zeny".into()),
        quantity,
    };
    Some(if method == Method::Mathematical {
        expected
            .into_iter()
            .filter_map(|(key, qty)| match key {
                Metric::Material(id) if qty > 0.0 => Some(project(id, format!("{qty:.2}"))),
                _ => None,
            })
            .collect()
    } else {
        exact
            .into_iter()
            .filter_map(|(key, qty)| match key {
                Metric::Material(id) => Some(project(id, qty.to_string())),
                _ => None,
            })
            .collect()
    })
}

pub(super) fn options(
    graphs: &SlotGraphs,
    distribution: &SlotDistributions,
    method: Method,
    resolve: &impl Fn(&str) -> Option<u64>,
    label: &impl Fn(u64) -> String,
) -> (Vec<AcquiredEnchant>, Vec<UpgradeOption>) {
    let mut acquired = vec![];
    let mut upgrades = vec![];
    for (&socket, sources) in distribution {
        acquired.extend(sources.iter().map(|(&id, &probability)| AcquiredEnchant {
            socket,
            item_id: id.to_string(),
            label: label(id),
            probability,
        }));
        let graph = &graphs[&socket];
        let targets: BTreeSet<_> = graph
            .edges
            .iter()
            .filter(|edge| edge.mode == Mode::Direct && edge.from.is_some())
            .filter_map(|edge| edge.to)
            .collect();
        for target in targets {
            if let Some(materials) = upgrade_cost(graph, sources, target, method, resolve, label) {
                upgrades.push(UpgradeOption {
                    socket,
                    target_item_id: target.to_string(),
                    label: label(target),
                    materials,
                });
            }
        }
    }
    (acquired, upgrades)
}
