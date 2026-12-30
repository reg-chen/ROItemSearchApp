//! User-confirmed legacy editor compatibility. Active values still pass Core's
//! normal eligibility. Non-applied source values are retained separately.
use super::{
    legacy_attachment_evidence::{LegacyAttachmentEvidence, COSTUME_VISUAL_SOURCE},
    names::NameResult,
    plan::{inspect_names_with_choices, Catalogs, Scope, PARTS},
};
use crate::io::{
    legacy_json::LegacyInput,
    project_json::{
        MigrationCorrection, StoredConfirmedAttachment, StoredDormantAttachment, StoredId,
        StoredSharedOccupancy, StoredUnverifiedEquipment,
    },
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
pub struct PreparedLegacy {
    pub input: LegacyInput,
    pub choices: BTreeMap<String, u64>,
    pub corrections: Vec<MigrationCorrection>,
    pub dormant: Vec<StoredDormantAttachment>,
    pub unverified: Vec<StoredUnverifiedEquipment>,
    pub confirmed: Vec<StoredConfirmedAttachment>,
    pub shared_occupancy: Vec<StoredSharedOccupancy>,
}
fn clone_input(input: &LegacyInput) -> LegacyInput {
    LegacyInput {
        source_version: input.source_version,
        metadata: input.metadata.clone(),
        fields: input.fields.clone(),
        combat: input.combat.clone(),
    }
}
fn catalog_refs<'a>(c: &Catalogs<'a>) -> Catalogs<'a> {
    Catalogs {
        items: c.items,
        jobs: c.jobs,
        skills: c.skills,
        enchant_routes: c.enchant_routes,
    }
}
fn name<'a>(input: &'a LegacyInput, key: &str) -> Option<&'a str> {
    input
        .fields
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}
fn slot_label(slot: u16) -> Option<&'static str> {
    PARTS.iter().find(|(id, _)| *id == slot).map(|(_, n)| *n)
}
fn ids(r: &NameResult) -> Vec<StoredId> {
    match r {
        NameResult::Unique(id) => vec![StoredId::Official(*id)],
        NameResult::Ambiguous(ids) => ids.iter().map(|id| StoredId::Official(*id)).collect(),
        _ => vec![],
    }
}
fn singleton(ids: &[StoredId]) -> Option<StoredId> {
    (ids.len() == 1).then(|| ids[0].clone())
}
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
pub fn prepare(
    input: &LegacyInput,
    catalogs: Catalogs<'_>,
    eligible: impl Fn(&Scope, u64) -> bool,
    job_skill_ids: &BTreeSet<u64>,
) -> Result<PreparedLegacy, String> {
    prepare_with_confirmations(input, catalogs, eligible, job_skill_ids, None, |_, _, _| {
        false
    })
}
pub fn prepare_with_confirmations(
    input: &LegacyInput,
    catalogs: Catalogs<'_>,
    eligible: impl Fn(&Scope, u64) -> bool,
    job_skill_ids: &BTreeSet<u64>,
    confirmed_profile: Option<&LegacyAttachmentEvidence>,
    shared_occupancy: impl Fn(u16, u16, u64) -> bool,
) -> Result<PreparedLegacy, String> {
    let mut result = PreparedLegacy {
        input: clone_input(input),
        choices: BTreeMap::new(),
        corrections: vec![],
        dormant: vec![],
        unverified: vec![],
        confirmed: vec![],
        shared_occupancy: vec![],
    };
    // Reposition accessory only if uniquely identified and complete target mapping
    // is positively eligible. The entire source row follows the item.
    let a = slot_label(7).unwrap();
    let b = slot_label(8).unwrap();
    let row_id = |label: &str| {
        name(&result.input, &format!("{label}_equip")).and_then(|n| {
            if let NameResult::Unique(id) = catalogs.items.resolve(n, |_| true) {
                Some(id)
            } else {
                None
            }
        })
    };
    let (right, left) = (row_id(a), row_id(b));
    let fits = |slot, id| eligible(&Scope::Equipment { slot }, id);
    let wrong_right = right.is_some_and(|id| !fits(7, id) && fits(8, id));
    let wrong_left = left.is_some_and(|id| !fits(8, id) && fits(7, id));
    if (wrong_right || wrong_left)
        && right.map_or_else(|| vacant(&result.input, a), |id| fits(8, id))
        && left.map_or_else(|| vacant(&result.input, b), |id| fits(7, id))
    {
        if let Some(id) = right {
            result.corrections.push(MigrationCorrection {
                field: "equipment.slot".into(),
                from: format!("7:{id}"),
                to: format!("8:{id}"),
                reason: "verified_accessory_side".into(),
            });
        }
        if let Some(id) = left {
            result.corrections.push(MigrationCorrection {
                field: "equipment.slot".into(),
                from: format!("8:{id}"),
                to: format!("7:{id}"),
                reason: "verified_accessory_side".into(),
            });
        }
        exchange(&mut result.input, a, b);
    }
    // Owner-confirmed M002: 24753 is the magical-spell shadow glove,
    // not the distinct Warlock item or a shield. Correct only the exact
    // positively eligible glove occurrence, never alias another item.
    let glove = slot_label(31).unwrap();
    let shield = slot_label(32).unwrap();
    let shield_id = name(&result.input, &format!("{shield}_equip"))
        .map(|n| catalogs.items.resolve(n, |_| true));
    if shield_id == Some(NameResult::Unique(24753)) && fits(31, 24753) && !fits(32, 24753) {
        let glove_id = name(&result.input, &format!("{glove}_equip"))
            .map(|n| catalogs.items.resolve(n, |_| true));
        let shield_child_free = ["_note", "_card1", "_card2", "_card3", "_card4"]
            .iter()
            .all(|suffix| {
                result
                    .input
                    .fields
                    .get(&format!("{shield}{suffix}"))
                    .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()))
            });
        let same_controls = result.input.fields.get(glove) == result.input.fields.get(shield)
            && result.input.fields.get(&format!("{glove}_階級"))
                == result.input.fields.get(&format!("{shield}_階級"));
        let reason = if vacant(&result.input, glove) {
            exchange(&mut result.input, shield, glove);
            Some("user_confirmed_wrong_shadow_glove_move")
        } else if glove_id == Some(NameResult::Unique(24753)) && shield_child_free && same_controls
        {
            // One real glove already exists. The second legacy row carries
            // no independent attachments or note; keep its requested controls
            // as dormant empty-slot metadata rather than a second item.
            result.input.fields.remove(&format!("{shield}_equip"));
            Some("user_confirmed_wrong_shadow_glove_duplicate")
        } else {
            None
        };
        if let Some(reason) = reason {
            result.corrections.push(MigrationCorrection {
                field: "equipment.slot".into(),
                from: "32:24753".into(),
                to: "31:24753".into(),
                reason: reason.into(),
            });
        }
    }
    // Shared occupied costume positions in old UI rows may refer to the same
    // physical item. Only exact known reciprocal exclusivity and compatible
    // source controls permit canonicalization; child attachments keep their
    // own physical slot and are independently verified below.
    let mut shared_hosts = BTreeMap::new();
    let controls = |input: &LegacyInput, label: &str| -> Option<(u8, u8)> {
        let refine = match input.fields.get(label) {
            None | Some(Value::Null) => 0,
            Some(Value::String(s)) if s.trim().is_empty() => 0,
            Some(v) => v
                .as_u64()
                .or_else(|| v.as_str()?.trim().parse().ok())?
                .try_into()
                .ok()?,
        };
        let grade = match input.fields.get(&format!("{label}_階級")) {
            None | Some(Value::Null) => 0,
            Some(v) => match v.as_str()?.trim() {
                "" | "N" => 0,
                "D" => 1,
                "C" => 2,
                "B" => 3,
                "A" => 4,
                _ => return None,
            },
        };
        if refine > 20
            || !input
                .fields
                .get(&format!("{label}_note"))
                .is_none_or(|v| v.is_null() || v.as_str().is_some_and(|s| s.trim().is_empty()))
        {
            return None;
        }
        Some((refine, grade))
    };
    for anchor in 41..=43 {
        let a = slot_label(anchor).unwrap();
        let Some(aname) = name(&result.input, &format!("{a}_equip")) else {
            continue;
        };
        let NameResult::Unique(item) = catalogs.items.resolve(aname, |_| true) else {
            continue;
        };
        let Some(acontrol) = controls(&result.input, a) else {
            continue;
        };
        for secondary in anchor + 1..=43 {
            let b = slot_label(secondary).unwrap();
            let Some(bname) = name(&result.input, &format!("{b}_equip")) else {
                continue;
            };
            if catalogs.items.resolve(bname, |_| true) != NameResult::Unique(item)
                || !shared_occupancy(anchor, secondary, item)
                || controls(&result.input, b) != Some(acontrol)
            {
                continue;
            }
            result.shared_occupancy.push(StoredSharedOccupancy {
                anchor_slot: anchor,
                occupied_slot: secondary,
                item: StoredId::Official(item),
                source_name: bname.into(),
                requested_refine: acontrol.0,
                requested_grade: acontrol.1,
            });
            result.corrections.push(MigrationCorrection {
                field: "equipment.shared_occupancy".into(),
                from: format!("{secondary}:{item}"),
                to: format!("{anchor}:{item}"),
                reason: "verified_shared_costume_occupancy".into(),
            });
            shared_hosts.insert(secondary, StoredId::Official(item));
            for suffix in ["", "_equip", "_階級", "_note"] {
                result.input.fields.remove(&format!("{b}{suffix}"));
            }
        }
    }
    // A persisted explicit ID takes precedence. A same-name ambiguity is resolved
    // only by a unique real node in the current profession's official tree.
    if let Some(n) = name(&result.input, "skill_name") {
        if let NameResult::Ambiguous(candidates) = catalogs.skills.resolve(n, |_| true) {
            let explicit = result
                .input
                .combat
                .get("skill_id")
                .and_then(Value::as_u64)
                .filter(|id| *id > 0);
            if explicit.is_none() {
                let valid = candidates
                    .iter()
                    .filter(|id| job_skill_ids.contains(id))
                    .copied()
                    .collect::<Vec<_>>();
                if let [id] = valid.as_slice() {
                    result.choices.insert("skill_name".into(), *id);
                    result.corrections.push(MigrationCorrection {
                        field: "details.attack_skill".into(),
                        from: candidates
                            .iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(","),
                        to: id.to_string(),
                        reason: "unique_current_profession_skill_tree".into(),
                    });
                }
            }
        }
    }
    let decisions = inspect_names_with_choices(
        &result.input,
        catalog_refs(&catalogs),
        &eligible,
        &result.choices,
    )?;
    let normalized_original = clone_input(&result.input);
    let mut rejected_hosts = BTreeMap::new();
    // Preserve known but non-eligible host selections without applying them.
    // Special rune/pet/skill fields retain their own strict migration.
    for d in &decisions {
        let Scope::Equipment { slot } = d.scope else {
            continue;
        };
        if matches!(slot, 100..=102) || matches!(d.result, NameResult::Unique(_)) {
            continue;
        }
        let candidates = ids(&d.original_candidates);
        if candidates.is_empty() {
            continue;
        }
        let label = slot_label(slot).ok_or("unknown legacy slot")?;
        let refine = match result.input.fields.get(label) {
            None | Some(Value::Null) => 0,
            Some(Value::String(s)) if s.trim().is_empty() => 0,
            Some(v) => v
                .as_u64()
                .or_else(|| v.as_str()?.trim().parse().ok())
                .filter(|v| *v <= 20)
                .ok_or("invalid unverified equipment refine")? as u8,
        };
        let grade = match result
            .input
            .fields
            .get(&format!("{label}_階級"))
            .and_then(Value::as_str)
            .unwrap_or("N")
            .trim()
        {
            "" | "N" => 0,
            "D" => 1,
            "C" => 2,
            "B" => 3,
            "A" => 4,
            _ => return Err("invalid unverified equipment grade".into()),
        };
        let note = result
            .input
            .fields
            .get(&format!("{label}_note"))
            .map(|v| {
                if v.is_null() {
                    Ok("")
                } else {
                    v.as_str().ok_or("non-string unverified equipment note")
                }
            })
            .transpose()?
            .unwrap_or_default()
            .to_owned();
        let item = singleton(&candidates);
        rejected_hosts.insert(slot, item.clone());
        result.unverified.push(StoredUnverifiedEquipment {
            slot,
            item,
            candidates,
            source_name: d.original.clone(),
            refine,
            grade,
            note,
            reason: "known_identity_not_eligible".into(),
        });
        // Remove only from the active input. The complete row is retained separately.
        for suffix in ["", "_equip", "_階級", "_note"] {
            result.input.fields.remove(&format!("{label}{suffix}"));
        }
    }
    for d in decisions {
        let (slot, socket, host, slot_only) = match d.scope {
            Scope::Attachment { slot, socket, host } => (slot, socket, host, false),
            Scope::SlotAttachment { slot, socket } => (slot, socket, None, true),
            _ => continue,
        };
        if matches!(slot, 100..=102) {
            continue;
        }
        let rejected = rejected_hosts.get(&slot);
        if matches!(d.result, NameResult::Unique(_)) && rejected.is_none() {
            continue;
        }
        let candidates = ids(&d.original_candidates);
        // A known existing choice may be preconfigured; a completely missing name
        // still blocks migration rather than becoming a guessed ID.
        if candidates.is_empty() {
            continue;
        }
        let item = singleton(&candidates);
        let intended_host = host
            .map(StoredId::Official)
            .or_else(|| rejected.cloned().flatten())
            .or_else(|| shared_hosts.get(&slot).cloned());
        // A positively identified fourth-slot costume effect is appearance
        // evidence, independent of the particular host used in an old case.
        // Keep the actual host association (including shared occupancy).
        // Rejected or unknown hosts never obtain a generic placement grant.
        if rejected.is_none() {
            if let Some((visual, ledger_id)) = confirmed_profile.and_then(|profile| {
                let StoredId::Official(_) = intended_host.as_ref()? else {
                    return None;
                };
                let mut matches = candidates.iter().filter_map(|candidate| {
                    let StoredId::Official(item) = candidate else {
                        return None;
                    };
                    profile
                        .visual_record(slot, socket, *item)
                        .map(|ledger| (candidate, ledger))
                });
                let first = matches.next()?;
                matches.next().is_none().then_some(first)
            }) {
                result.confirmed.push(StoredConfirmedAttachment {
                    slot,
                    socket,
                    host: intended_host.clone().unwrap(),
                    item: visual.clone(),
                    ledger_id: ledger_id.into(),
                    program_status: "missing".into(),
                    source: COSTUME_VISUAL_SOURCE.into(),
                });
                result.input.fields.remove(&d.path);
                continue;
            }
        }
        // When the legacy display name is ambiguous, only a unique exact
        // user-confirmed host/socket/item tuple can resolve that ambiguity.
        // Keep the original candidates if zero or multiple tuples match.
        if let Some((confirmed_item, ledger_id, present)) = confirmed_profile.and_then(|profile| {
            let StoredId::Official(host) = intended_host.as_ref()? else {
                return None;
            };
            let mut matching = candidates.iter().filter_map(|candidate| {
                let StoredId::Official(item) = candidate else {
                    return None;
                };
                profile
                    .confirmed_record(slot, socket, *host, *item)
                    .map(|(ledger_id, present)| (candidate, ledger_id, present))
            });
            let chosen = matching.next()?;
            matching.next().is_none().then_some(chosen)
        }) {
            result.confirmed.push(StoredConfirmedAttachment {
                slot,
                socket,
                host: intended_host.clone().unwrap(),
                item: confirmed_item.clone(),
                ledger_id: ledger_id.into(),
                program_status: if present { "present" } else { "missing" }.into(),
                source: "user_confirmed_legacy".into(),
            });
            result.input.fields.remove(&d.path);
            continue;
        }
        let host_named = slot_label(slot)
            .and_then(|s| name(&normalized_original, &format!("{s}_equip")))
            .is_some();
        if host_named && host.is_none() && rejected.is_none() && !slot_only {
            continue;
        }
        let requires_review = slot_only || host_named || rejected.is_some() || item.is_none();
        let reason = if rejected.is_some() {
            "unverified_host"
        } else if host.is_some() {
            "unverified_active_attachment"
        } else if slot_only {
            "unverified_slot_only_attachment"
        } else if host_named {
            "unresolved_host"
        } else {
            "preconfigured_without_host"
        };
        result.dormant.push(StoredDormantAttachment {
            slot,
            socket,
            item,
            candidates,
            source_name: d.original,
            intended_host,
            reason: reason.into(),
            requires_review,
        });
        result.input.fields.remove(&d.path);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::{adapters::names::NameIndex, legacy_json::import_json};
    use serde_json::json;
    fn catalog<'a>(
        items: &'a NameIndex,
        skills: &'a NameIndex,
        jobs: &'a NameIndex,
    ) -> Catalogs<'a> {
        Catalogs {
            items,
            jobs,
            skills,
            enchant_routes: None,
        }
    }
    #[test]
    fn ambiguous_legacy_attachment_requires_unique_exact_confirmation() {
        let mut items = NameIndex::default();
        items.add_alias(19482, "host").unwrap();
        items.add_alias(19484, "other host").unwrap();
        items.add_alias(4700, "same name").unwrap();
        items.add_alias(4768, "same name").unwrap();
        let skills = NameIndex::default();
        let jobs = NameIndex::default();
        let profile = LegacyAttachmentEvidence::embedded().unwrap();
        let conflict = LegacyAttachmentEvidence::read(
            &serde_json::to_vec(&json!({
                "schema_version":1,"source":"user_confirmed_legacy","purpose":"test",
                "records":[
                    {"ledger_id":"a","slot":10,"socket":3,"host_id":19482,"item_id":4700,"program_status":"present"},
                    {"ledger_id":"b","slot":10,"socket":3,"host_id":19482,"item_id":4768,"program_status":"missing"}
                ],"pending":[]
            })).unwrap(),
        ).unwrap();
        let prepare_case = |host: &str,
                            socket: u8,
                            profile: &LegacyAttachmentEvidence,
                            official: bool| {
            let mut raw = serde_json::Map::new();
            raw.insert("頭上_equip".into(), json!(host));
            raw.insert(format!("頭上_card{}", socket + 1), json!("same name"));
            let input = import_json(&serde_json::to_vec(&raw).unwrap()).unwrap();
            prepare_with_confirmations(
                &input, catalog(&items, &skills, &jobs),
                |scope, id| matches!(scope, Scope::Equipment{slot:10} if id==19482 || id==19484)
                    || (official && matches!(scope, Scope::Attachment{slot:10,socket:3,host:Some(19482)} if id==4768)),
                &BTreeSet::new(), Some(profile), |_, _, _| false,
            ).unwrap()
        };
        let selected = prepare_case("host", 3, &profile, false);
        assert_eq!(selected.confirmed.len(), 1);
        assert_eq!(selected.confirmed[0].item, StoredId::Official(4700));
        assert_eq!(selected.confirmed[0].ledger_id, "M026");
        assert!(!selected.input.fields.contains_key("頭上_card4"));
        assert!(selected.dormant.is_empty());
        for unresolved in [
            prepare_case("other host", 3, &profile, false),
            prepare_case("host", 2, &profile, false),
            prepare_case("host", 3, &conflict, false),
        ] {
            assert!(unresolved.confirmed.is_empty());
            assert_eq!(unresolved.dormant.len(), 1);
            assert_eq!(
                unresolved.dormant[0].candidates,
                vec![StoredId::Official(4700), StoredId::Official(4768)]
            );
            assert!(unresolved.dormant[0].requires_review);
        }
        let official = prepare_case("host", 3, &profile, true);
        assert!(official.confirmed.is_empty());
        assert!(official.dormant.is_empty());
        assert_eq!(official.input.fields["頭上_card4"], "same name");
    }
    #[test]
    fn correction_moves_complete_row_only_when_other_side_is_eligible_and_not_overwritten() {
        let mut items = NameIndex::default();
        items.add_alias(1, "左飾品").unwrap();
        items.add_alias(2, "右飾品").unwrap();
        items.add_alias(3, "附魔").unwrap();
        let skills = NameIndex::default();
        let jobs = NameIndex::default();
        let input=import_json(&serde_json::to_vec(&json!({"飾品右_equip":"左飾品","飾品右":"12","飾品右_階級":"A","飾品右_card4":"附魔","飾品右_note":"note","飾品左_equip":"右飾品","飾品左":"0"})).unwrap()).unwrap();
        let gate = |scope: &Scope, id| {
            matches!(scope,Scope::Equipment{slot:8} if id==1)
                || matches!(scope,Scope::Equipment{slot:7|8} if id==2)
                || matches!(scope,Scope::Attachment{slot:8,socket:3,host:Some(1)} if id==3)
        };
        let prepared = prepare(
            &input,
            catalog(&items, &skills, &jobs),
            gate,
            &BTreeSet::new(),
        )
        .unwrap();
        assert_eq!(prepared.input.fields["飾品左_equip"], "左飾品");
        assert_eq!(prepared.input.fields["飾品左_card4"], "附魔");
        assert_eq!(prepared.input.fields["飾品左_note"], "note");
        assert_eq!(prepared.input.fields["飾品左"], "12");
        assert_eq!(prepared.input.fields["飾品右_equip"], "右飾品");
        assert_eq!(prepared.corrections.len(), 2);
        let blocked =
            import_json(r#"{"飾品右_equip":"左飾品","飾品左_equip":"左飾品"}"#.as_bytes()).unwrap();
        let prepared = prepare(
            &blocked,
            catalog(&items, &skills, &jobs),
            gate,
            &BTreeSet::new(),
        )
        .unwrap();
        assert!(prepared.corrections.is_empty());
        assert_eq!(prepared.input.fields["飾品左_equip"], "左飾品");
        assert_eq!(prepared.unverified.len(), 1);
    }
    #[test]
    fn skill_identity_only_uses_unique_profession_tree_and_preserves_unverified_attachment() {
        let mut skills = NameIndex::default();
        skills.add_alias(2214, "連鎖電擊").unwrap();
        skills.add_alias(2215, "連鎖電擊").unwrap();
        let mut items = NameIndex::default();
        items.add_alias(1234, "附魔").unwrap();
        let jobs = NameIndex::default();
        let raw = serde_json::to_vec(
            &json!({"skill_name":"連鎖電擊","左手(盾牌)_equip":"","左手(盾牌)_card2":"附魔"}),
        )
        .unwrap();
        let input = import_json(&raw).unwrap();
        let gate = |scope: &Scope, _id| matches!(scope, Scope::AttackSkill);
        let prepared = prepare(
            &input,
            catalog(&items, &skills, &jobs),
            gate,
            &BTreeSet::from([2214]),
        )
        .unwrap();
        assert_eq!(prepared.choices["skill_name"], 2214);
        assert_eq!(prepared.dormant.len(), 1);
        assert!(!prepared.dormant[0].requires_review);
        assert_eq!(prepared.dormant[0].item, Some(StoredId::Official(1234)));
        assert!(!prepared.input.fields.contains_key("左手(盾牌)_card2"));
        let prepared = prepare(
            &input,
            catalog(&items, &skills, &jobs),
            gate,
            &BTreeSet::from([2214, 2215]),
        )
        .unwrap();
        assert!(prepared.choices.is_empty());
    }
}

#[cfg(test)]
mod occupancy_tests {
    use super::*;
    use crate::io::{adapters::names::NameIndex, legacy_json::import_json};
    use serde_json::json;
    #[test]
    fn exact_reciprocal_costume_occupancy_covers_all_head_combinations() {
        let mut items = NameIndex::default();
        items.add_alias(123, "同一服飾").unwrap();
        items.add_alias(124, "別的服飾").unwrap();
        items.add_alias(567, "石").unwrap();
        let jobs = NameIndex::default();
        let skills = NameIndex::default();
        let catalog = || Catalogs {
            items: &items,
            jobs: &jobs,
            skills: &skills,
            enchant_routes: None,
        };
        let gate = |scope: &Scope, id| {
            matches!(scope,Scope::Equipment{slot:41..=43} if id==123||id==124)
                || matches!(scope,Scope::SlotAttachment{slot:41..=43,..} if id==567)
                || matches!(scope,Scope::Attachment{slot:41..=43,host:Some(123),..} if id==567)
        };
        for combination in [vec![41, 42], vec![42, 43], vec![41, 43], vec![41, 42, 43]] {
            let mut raw = serde_json::Map::new();
            for slot in &combination {
                let label = slot_label(*slot).unwrap();
                raw.insert(format!("{label}_equip"), json!("同一服飾"));
                raw.insert(format!("{label}_card1"), json!("石"));
            }
            let input = import_json(&serde_json::to_vec(&raw).unwrap()).unwrap();
            let prepared = prepare_with_confirmations(
                &input,
                catalog(),
                gate,
                &BTreeSet::new(),
                None,
                |a, b, id| id == 123 && combination.contains(&a) && combination.contains(&b),
            )
            .unwrap();
            assert_eq!(prepared.shared_occupancy.len(), combination.len() - 1);
            assert_eq!(prepared.corrections.len(), combination.len() - 1);
            for slot in &combination {
                let label = slot_label(*slot).unwrap();
                assert_eq!(prepared.input.fields[&format!("{label}_card1")], "石");
                assert_eq!(
                    prepared
                        .input
                        .fields
                        .contains_key(&format!("{label}_equip")),
                    *slot == combination[0]
                );
            }
        }
        for raw in [
            json!({"服飾頭上_equip":"同一服飾","服飾頭中_equip":"別的服飾"}),
            json!({"服飾頭上_equip":"同一服飾","服飾頭中_equip":"同一服飾","服飾頭中_階級":"A"}),
            json!({"服飾頭上_equip":"同一服飾","服飾頭中_equip":"同一服飾","服飾頭中_note":"custom"}),
        ] {
            let input = import_json(&serde_json::to_vec(&raw).unwrap()).unwrap();
            let prepared = prepare_with_confirmations(
                &input,
                catalog(),
                gate,
                &BTreeSet::new(),
                None,
                |_, _, _| true,
            )
            .unwrap();
            assert!(prepared.shared_occupancy.is_empty());
        }
    }
}

#[cfg(test)]
mod shadow_glove_correction_tests {
    use super::*;
    use crate::io::{adapters::names::NameIndex, legacy_json::import_json};
    use serde_json::json;
    #[test]
    fn confirmed_shadow_glove_correction_preserves_distinct_conflicts() {
        let mut items = NameIndex::default();
        items.add_alias(24753, "影子咒術手套").unwrap();
        items.add_alias(24296, "影子咒術士手套").unwrap();
        items.add_alias(7, "附魔").unwrap();
        let jobs = NameIndex::default();
        let skills = NameIndex::default();
        let catalog = || Catalogs {
            items: &items,
            jobs: &jobs,
            skills: &skills,
            enchant_routes: None,
        };
        let gate = |scope: &Scope, id| {
            matches!(scope,Scope::Equipment{slot:31} if id==24753||id==24296)
                || matches!(scope,Scope::Attachment{slot:31,host:Some(24753),..} if id==7)
        };
        let parse = |value: Value| import_json(&serde_json::to_vec(&value).unwrap()).unwrap();
        let raw = json!({"影子手套_equip":"影子咒術手套","影子手套":"9","影子手套_階級":"N","影子盾牌_equip":"影子咒術手套","影子盾牌":"9","影子盾牌_階級":"N"});
        let prepared = prepare(&parse(raw.clone()), catalog(), gate, &BTreeSet::new()).unwrap();
        assert_eq!(prepared.input.fields["影子手套_equip"], "影子咒術手套");
        assert!(!prepared.input.fields.contains_key("影子盾牌_equip"));
        assert_eq!(prepared.input.fields["影子盾牌"], "9");
        assert_eq!(
            prepared.corrections[0].reason,
            "user_confirmed_wrong_shadow_glove_duplicate"
        );
        assert!(prepared.unverified.is_empty());
        let move_case = json!({"影子盾牌_equip":"影子咒術手套","影子盾牌":"9","影子盾牌_階級":"N","影子盾牌_note":"note","影子盾牌_card4":"附魔"});
        let moved = prepare(&parse(move_case), catalog(), gate, &BTreeSet::new()).unwrap();
        assert_eq!(moved.input.fields["影子手套_equip"], "影子咒術手套");
        assert_eq!(moved.input.fields["影子手套_card4"], "附魔");
        assert_eq!(moved.input.fields["影子手套_note"], "note");
        assert_eq!(
            moved.corrections[0].reason,
            "user_confirmed_wrong_shadow_glove_move"
        );
        let mut conflict = raw.clone();
        conflict["影子盾牌_card4"] = json!("附魔");
        let pending = prepare(&parse(conflict), catalog(), gate, &BTreeSet::new()).unwrap();
        assert!(pending.corrections.is_empty());
        assert_eq!(pending.unverified.len(), 1);
        assert_eq!(pending.dormant.len(), 1);
        let mut different = raw;
        different["影子手套_equip"] = json!("影子咒術士手套");
        let pending = prepare(&parse(different), catalog(), gate, &BTreeSet::new()).unwrap();
        assert!(pending.corrections.is_empty());
        assert_eq!(pending.unverified.len(), 1);
        assert_eq!(pending.input.fields["影子手套_equip"], "影子咒術士手套");
    }
}
