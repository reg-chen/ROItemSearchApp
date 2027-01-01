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
pub struct UpgradeBase {
    pub socket: u8,
    pub item_id: String,
    pub label: String,
    /// A lowest acquired base. Multiple incomparable suggestions require
    /// the user to select a branch; none are silently prioritized by ID.
    pub suggested: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradeOption {
    pub socket: u8,
    pub source_item_id: String,
    pub source_label: String,
    pub target_item_id: String,
    pub label: String,
    pub materials: Vec<BudgetMaterial>,
    pub path: Vec<UpgradeNode>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpgradeNode {
    pub item_id: String,
    pub label: String,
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

// Reachability defines the order of actual source identities, not item IDs,
// localized names or a numeric "Lv" suffix. Only guaranteed upgrade edges
// participate. This also handles ordinary stat enchants that upgrade into Neev.
fn reachable_sources(edges: &[Edge], source: u64) -> BTreeSet<u64> {
    let mut seen = BTreeSet::from([source]);
    let mut pending = vec![source];
    while let Some(from) = pending.pop() {
        for to in edges
            .iter()
            .filter(|edge| edge.mode == Mode::Direct && edge.from == Some(from))
            .filter_map(|edge| edge.to)
        {
            if seen.insert(to) {
                pending.push(to);
            }
        }
    }
    seen
}

// A guaranteed upgrade is an exact scenario quote even when acquisition
// itself was mathematical. Never average the selected base with a higher
// random outcome or round a stochastic quantity into an exact material.
fn upgrade_cost(
    route: &[Edge],
    resolve: &impl Fn(&str) -> Option<u64>,
    label: &impl Fn(u64) -> String,
) -> Option<Vec<BudgetMaterial>> {
    let mut exact = Exact::new();
    for edge in route {
        add_exact(&mut exact, &edge.cost, resolve).ok()?;
    }
    Some(
        exact
            .into_iter()
            .filter_map(|(key, quantity)| match key {
                Metric::Material(id) => Some(BudgetMaterial {
                    item_id: id.map(|id| id.to_string()),
                    name: id.map(label).unwrap_or_else(|| "Zeny".into()),
                    quantity: quantity.to_string(),
                }),
                _ => None,
            })
            .collect(),
    )
}

pub(super) fn options(
    graphs: &SlotGraphs,
    distribution: &SlotDistributions,
    resolve: &impl Fn(&str) -> Option<u64>,
    label: &impl Fn(u64) -> String,
) -> (Vec<AcquiredEnchant>, Vec<UpgradeBase>, Vec<UpgradeOption>) {
    let mut acquired = vec![];
    let mut bases = vec![];
    let mut upgrades = vec![];
    for (&socket, graph) in graphs {
        if matches!(graph.goal, Goal::Skip) {
            continue;
        }
        let empty = Distribution::new();
        let sources = distribution.get(&socket).unwrap_or(&empty);
        acquired.extend(sources.iter().map(|(&id, &probability)| AcquiredEnchant {
            socket,
            item_id: id.to_string(),
            label: label(id),
            probability,
        }));
        let targets: BTreeSet<_> = graph
            .edges
            .iter()
            .filter(|edge| edge.mode == Mode::Direct && edge.from.is_some())
            .filter_map(|edge| edge.to)
            .collect();
        if targets.is_empty() {
            continue;
        }
        // Users can substitute an independently owned, verified upgrade
        // source; the random result is a convenient starting point only.
        let possible_bases: BTreeSet<_> = graph
            .edges
            .iter()
            .filter(|edge| edge.mode == Mode::Direct && edge.to.is_some())
            .filter_map(|edge| edge.from)
            .chain(sources.keys().copied())
            .collect();
        let reach: BTreeMap<_, _> = possible_bases
            .iter()
            .map(|&id| (id, reachable_sources(&graph.edges, id)))
            .collect();

        let acquired_ids: BTreeSet<_> = sources
            .iter()
            .filter(|(_, probability)| **probability > 0.0)
            .map(|(&id, _)| id)
            .collect();
        let mut suggested: BTreeSet<_> = acquired_ids
            .iter()
            .copied()
            .filter(|&id| {
                !acquired_ids.iter().any(|&lower| {
                    lower != id && reach[&lower].contains(&id) && !reach[&id].contains(&lower)
                })
            })
            .collect();
        // In a pooled draw only upgrade-capable incomparable roots are
        // suggestions if any exist. A single realised max-level result still
        // remains the default even when it has no further upgrade.
        if suggested.iter().any(|id| reach[id].len() > 1) {
            suggested.retain(|id| reach[id].len() > 1);
        }
        let mut verified = BTreeSet::new();
        for (&source, descendants) in &reach {
            for &target in targets.intersection(descendants) {
                if source == target {
                    continue;
                }
                let Ok(route) = path(&graph.edges, Some(source), target, Mode::Direct) else {
                    // Ambiguous recipes cannot be quoted.
                    continue;
                };
                let Some(materials) = upgrade_cost(&route, resolve, label) else {
                    continue;
                };
                let path = std::iter::once(source)
                    .chain(route.iter().filter_map(|edge| edge.to))
                    .map(|id| UpgradeNode {
                        item_id: id.to_string(),
                        label: label(id),
                    })
                    .collect();
                verified.insert(source);
                upgrades.push(UpgradeOption {
                    socket,
                    source_item_id: source.to_string(),
                    source_label: label(source),
                    target_item_id: target.to_string(),
                    label: label(target),
                    materials,
                    path,
                });
            }
        }
        if verified.is_empty() {
            continue;
        }
        for id in possible_bases {
            // Include actual acquisitions even if no further upgrade exists;
            // arbitrary non-acquisition sources must have a verified route.
            if verified.contains(&id) || acquired_ids.contains(&id) {
                bases.push(UpgradeBase {
                    socket,
                    item_id: id.to_string(),
                    label: label(id),
                    suggested: suggested.contains(&id),
                });
            }
        }
    }
    (acquired, bases, upgrades)
}
