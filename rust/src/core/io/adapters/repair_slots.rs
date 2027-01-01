//! Lossless legacy equipment-row and attachment-socket relocation.
//! Decisions use stable item identities and the same positive Core placement
//! predicates as the importer; source fields follow the identified occurrence.
use super::{
    compatibility::{name, slot_label, PreparedLegacy},
    names::NameResult,
    plan::{Catalogs, Scope, PARTS},
};
use crate::io::{legacy_json::LegacyInput, project_json::MigrationCorrection};
use serde_json::Value;
use std::collections::BTreeMap;

fn exchange(input: &mut LegacyInput, a: &str, b: &str) {
    for suffix in [
        "", "_equip", "_階級", "_note", "_card1", "_card2", "_card3", "_card4",
    ] {
        let ka = format!("{a}{suffix}");
        let kb = format!("{b}{suffix}");
        let va = input.fields.remove(&ka);
        let vb = input.fields.remove(&kb);
        if let Some(v) = va {
            input.fields.insert(kb, v);
        }
        if let Some(v) = vb {
            input.fields.insert(ka, v);
        }
    }
}
fn vacant(input: &LegacyInput, label: &str) -> bool {
    ["_equip", "_note", "_card1", "_card2", "_card3", "_card4"]
        .iter()
        .all(|s| {
            input
                .fields
                .get(&format!("{label}{s}"))
                .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|v| v.trim().is_empty()))
        })
        && input.fields.get(label).is_none_or(|v| {
            v.is_null()
                || v.as_u64() == Some(0)
                || v.as_str()
                    .is_some_and(|s| s.trim().is_empty() || s.trim() == "0")
        })
        && input
            .fields
            .get(&format!("{label}_階級"))
            .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| matches!(s.trim(), "" | "N")))
}
/// Resolve legacy rows from the actual item identity and positive placement rules.
/// All movement is lossless: the original row (including attachments and custom
/// note) follows the item. Never overwrite a distinct occupied or preconfigured
/// destination, and never choose between multiple viable placements.
pub(super) fn repair_equipment_slots(
    result: &mut PreparedLegacy,
    items: &super::names::NameIndex,
    eligible: &impl Fn(&Scope, u64) -> bool,
) {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Repair {
        Move,
        Swap(u64),
        Duplicate,
    }
    // Special editors (runes, pets, skill list) use different field schemas.
    let slots: Vec<_> = PARTS
        .iter()
        .copied()
        .filter(|(s, _)| !matches!(s, 100..=102))
        .collect();
    let fits = |slot, id| eligible(&Scope::Equipment { slot }, id);
    let record = |result: &mut PreparedLegacy, from, to, id, reason: &str| {
        result.corrections.push(MigrationCorrection {
            field: "equipment.slot".into(),
            from: format!("{from}:{id}"),
            to: format!("{to}:{id}"),
            reason: reason.into(),
        });
    };
    // Each successful iteration reduces the number of misplaced physical rows.
    // The number of physical equipment rows bounds the repair process.
    for _ in 0..slots.len() {
        let known: BTreeMap<_, _> = slots
            .iter()
            .filter_map(|&(slot, label)| {
                let NameResult::Unique(id) =
                    items.resolve(name(&result.input, &format!("{label}_equip"))?, |_| true)
                else {
                    return None;
                };
                Some((slot, id))
            })
            .collect();
        let wrong: BTreeMap<_, _> = known
            .iter()
            .filter(|(slot, id)| !fits(**slot, **id))
            .map(|(&s, &id)| (s, id))
            .collect();
        let mut proposals = BTreeMap::new();
        let mut forced = BTreeMap::new();
        let mut incoming = BTreeMap::<u16, usize>::new();
        for (&from, &id) in &wrong {
            let a = slot_label(from).unwrap();
            let legal: Vec<_> = slots
                .iter()
                .filter(|(s, _)| fits(*s, id))
                .copied()
                .collect();
            if let [(to, _)] = legal.as_slice() {
                forced.insert(from, *to);
            }
            let possible: Vec<_> = legal
                .iter()
                .filter_map(|&(to, b)| {
                    if vacant(&result.input, b) {
                        return Some((to, Repair::Move));
                    }
                    let other = *known.get(&to)?;
                    if other == id {
                        // A uniquely placed identical item with identical controls
                        // and no independent data in the wrong row is a duplicate
                        // observation, not a second physical equipped item.
                        let child_free =
                            ["_note", "_card1", "_card2", "_card3", "_card4"]
                                .iter()
                                .all(|suffix| {
                                    result.input.fields.get(&format!("{a}{suffix}")).is_none_or(
                                        |v| {
                                            v.is_null()
                                                || v.as_str().is_some_and(|s| s.trim().is_empty())
                                        },
                                    )
                                });
                        let same = result.input.fields.get(a) == result.input.fields.get(b)
                            && result.input.fields.get(&format!("{a}_階級"))
                                == result.input.fields.get(&format!("{b}_階級"));
                        return (legal.len() == 1 && child_free && same)
                            .then_some((to, Repair::Duplicate));
                    }
                    fits(from, other).then_some((to, Repair::Swap(other)))
                })
                .collect();
            if let [(to, repair)] = possible.as_slice() {
                proposals.insert(from, (*to, *repair));
                *incoming.entry(*to).or_default() += 1;
            }
        }
        let next = proposals.iter().find(|(from, (to, kind))| {
            incoming.get(to) == Some(&1)
                && (!matches!(kind, Repair::Swap(_))
                    || proposals.get(to).is_none_or(|(dest, _)| dest == *from))
        });
        if let Some((&from, &(to, repair))) = next {
            let id = known[&from];
            let a = slot_label(from).unwrap();
            let b = slot_label(to).unwrap();
            if repair == Repair::Duplicate {
                // Keep dormant requested controls rather than deleting source fields.
                result.input.fields.remove(&format!("{a}_equip"));
                record(result, from, to, id, "verified_duplicate_equipment_row");
            } else {
                exchange(&mut result.input, a, b);
                record(result, from, to, id, "verified_equipment_slot");
                if let Repair::Swap(other) = repair {
                    record(result, to, from, other, "verified_equipment_slot");
                }
            }
            continue;
        }
        // A closed permutation of three or more misplaced rows is safe only
        // when every item has exactly one target and every target is unique.
        // Rotate the full rows without temporary overwrites.
        let mut cycle = None;
        for &start in forced.keys() {
            let mut path = vec![start];
            let mut pos = start;
            while let Some(&dest) = forced.get(&pos) {
                if dest == start && path.len() >= 3 {
                    let unique = path.iter().all(|target| {
                        forced.values().filter(|id| *id == target).count() == 1
                            && incoming.get(target).copied().unwrap_or(0) == 0
                    });
                    if unique {
                        cycle = Some(path);
                    }
                    break;
                }
                if path.contains(&dest) || !wrong.contains_key(&dest) {
                    break;
                }
                path.push(dest);
                pos = dest;
            }
            if cycle.is_some() {
                break;
            }
        }
        let Some(cycle) = cycle else {
            break;
        };
        // start->next->...->start: swap start with each following slot.
        for &slot in &cycle[1..] {
            exchange(
                &mut result.input,
                slot_label(cycle[0]).unwrap(),
                slot_label(slot).unwrap(),
            );
        }
        for &from in &cycle {
            record(
                result,
                from,
                forced[&from],
                known[&from],
                "verified_equipment_slot",
            );
        }
    }
}
/// Match legacy attachments to the real host's verified physical sockets. The
/// old editor allowed arbitrary ordering; no item is dropped or guessed. Cards
/// in interchangeable sockets use their old relative order; all non-card
/// positions and identities must have a unique minimum-movement assignment.
pub(super) fn repair_attachment_sockets(
    result: &mut PreparedLegacy,
    catalogs: &Catalogs<'_>,
    eligible: &impl Fn(&Scope, u64) -> bool,
) {
    #[derive(Clone)]
    struct Entry {
        original: u8,
        value: Value,
        candidates: Vec<(u8, Option<u64>)>,
    }
    type Assignment = Vec<(u8, Option<u64>)>;
    fn enumerate(entries: &[Entry], assignment: &mut Assignment, out: &mut Vec<Assignment>) {
        if assignment.len() == entries.len() {
            out.push(assignment.clone());
            return;
        }
        for &candidate in &entries[assignment.len()].candidates {
            if assignment.iter().any(|a| a.0 == candidate.0) {
                continue;
            }
            assignment.push(candidate);
            enumerate(entries, assignment, out);
            assignment.pop();
        }
    }
    for &(slot, label) in PARTS {
        // Logical costume rows have independent attachment semantics; their
        // relative old slot positions are preserved. Special editors differ.
        if matches!(slot,41..=44|100..=102|110) {
            continue;
        }
        let Some(host_name) = name(&result.input, &format!("{label}_equip")) else {
            continue;
        };
        let NameResult::Unique(host) = catalogs
            .items
            .resolve(host_name, |id| eligible(&Scope::Equipment { slot }, id))
        else {
            continue;
        };
        let Some(holes) = catalogs.items.socket_count(host) else {
            continue;
        };
        let mut entries = Vec::new();
        for original in 0u8..4 {
            let key = format!("{label}_card{}", original + 1);
            let Some(value) = result.input.fields.get(&key) else {
                continue;
            };
            if value.is_null() || value.as_str().is_some_and(|s| s.trim().is_empty()) {
                continue;
            }
            let Some(raw) = value.as_str() else {
                entries.push(Entry {
                    original,
                    value: value.clone(),
                    candidates: vec![(original, None)],
                });
                continue;
            };
            let mut candidates: Vec<_> = (0u8..4)
                .filter_map(|socket| {
                    let (_, r) = super::plan::resolve_scoped_name(
                        catalogs.items,
                        catalogs.enchant_routes,
                        &Scope::Attachment {
                            slot,
                            socket,
                            host: Some(host),
                        },
                        raw,
                        eligible,
                    );
                    if let NameResult::Unique(id) = r {
                        Some((socket, Some(id)))
                    } else {
                        None
                    }
                })
                .collect();
            if let Some((_, id)) = candidates.iter().find(|(s, _)| *s == original).copied() {
                candidates.retain(|(_, other)| *other == id);
            }
            if candidates.is_empty() {
                candidates.push((original, None));
            }
            entries.push(Entry {
                original,
                value: value.clone(),
                candidates,
            });
        }
        if entries.is_empty() {
            continue;
        }
        let mut options = Vec::new();
        enumerate(&entries, &mut Vec::new(), &mut options);
        let cost = |a: &Assignment| {
            a.iter()
                .zip(&entries)
                .filter(|(x, e)| x.0 != e.original)
                .count()
        };
        let Some(best_cost) = options.iter().map(cost).min() else {
            continue;
        };
        if best_cost == 0 {
            continue;
        }
        let mut best = options.into_iter().filter(|a| cost(a) == best_cost);
        let chosen = best.next().unwrap();
        // Different permutations of positively identified actual cards have
        // no physical-slot meaning on the same host. All enchant positions and
        // resolved identities must otherwise agree; an unresolved input is fixed.
        let signature = |a: &Assignment| {
            let mut cards = Vec::new();
            let mut rest = Vec::new();
            for (entry, &(socket, id)) in entries.iter().zip(a) {
                if u32::from(socket) < holes && id.is_some() {
                    cards.push(id);
                } else {
                    rest.push((socket, id, entry.value.to_string()));
                }
            }
            cards.sort();
            rest.sort();
            (cards, rest)
        };
        let sig = signature(&chosen);
        if best.any(|a| signature(&a) != sig) {
            continue;
        }
        for entry in &entries {
            result
                .input
                .fields
                .remove(&format!("{label}_card{}", entry.original + 1));
        }
        for (entry, (socket, id)) in entries.into_iter().zip(chosen) {
            result
                .input
                .fields
                .insert(format!("{label}_card{}", socket + 1), entry.value);
            if socket != entry.original {
                let id = id.expect("only positively resolved attachments move");
                result.corrections.push(MigrationCorrection {
                    field: "equipment.attachment_socket".into(),
                    from: format!("{slot}:{}:{id}", entry.original + 1),
                    to: format!("{slot}:{}:{id}", socket + 1),
                    reason: "verified_attachment_socket".into(),
                });
            }
        }
    }
}
