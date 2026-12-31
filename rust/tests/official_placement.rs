use ro_core::enchant_source::{item_db, parse_occurrences};
use ro_core::item_info::{ItemInfo, ItemInfoCatalog};
use ro_core::legality::{Attachment, Player};
use ro_core::loadout::LoadoutCatalog;
use ro_core::official_placement::{OfficialPlacements, SourceKind, SourceRules, UnresolvedReason};
use ro_core::stats::JobCatalog;
use ro_core::trigger_rules::AttackTriggerCatalog;
use ro_core::{Equipment, Id, ItemId};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::LazyLock;

fn official(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}
struct Data {
    items: ItemInfoCatalog,
    programs: LoadoutCatalog,
    rules: SourceRules,
    placement: OfficialPlacements,
}
static DATA: LazyLock<Data> = LazyLock::new(|| {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
    let items =
        ItemInfoCatalog::read(&read("iteminfo_new.lua"), &read("USER_iteminfo_new.lua")).unwrap();
    let attacks = AttackTriggerCatalog::read(include_bytes!(
        "../fixtures/migrated_catalogs/attack_triggers.json"
    ))
    .unwrap();
    let programs = LoadoutCatalog::read_with_overrides(
        &read("EquipmentProperties.lua"),
        include_bytes!("../fixtures/migrated_catalogs/equipment_overrides.json"),
        include_str!("../fixtures/migrated_catalogs/equipment_overrides.lua"),
    )
    .unwrap()
    .with_trigger_attachments(&attacks, |id| items.get(id).is_some());
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let rules = SourceRules::read(
        include_bytes!("../data/json/placement_profiles.json"),
        read("equipment_slot_rules.json").as_bytes(),
        include_bytes!("../data/json/legacy_job_names.json"),
        &jobs,
    )
    .unwrap();
    let codes = item_db(&read("ItemDBNameTbl.lua")).unwrap();
    let tables = parse_occurrences(&read("EnchantList.lua")).unwrap();
    let csv = read("skillneme.csv");
    let skills = ro_core::skills::SkillIndex::read(csv.as_bytes()).unwrap();
    let skill_rules = ro_core::skill_rules::SkillRuleCatalog::read_csv(csv.as_bytes()).unwrap();
    let trees = ro_core::core::io::runtime_catalog::SkillTreeCatalog::read(
        include_bytes!("../data/json/skill_tree_profile.json"),
        csv.as_bytes(),
    )
    .unwrap();
    let allocations = trees
        .job_ids()
        .map(|id| (id, trees.allocation(id, &skills)))
        .collect();
    let placement = OfficialPlacements::register(
        &items,
        &programs,
        &rules,
        &codes,
        &tables,
        &allocations,
        &skill_rules,
    )
    .unwrap();
    Data {
        items,
        programs,
        rules,
        placement,
    }
});
fn player(job_id: u32, base_level: u16) -> Player {
    Player { job_id, base_level }
}
fn piece(slot: u16, id: u64) -> Equipment {
    Equipment {
        slot,
        item: official(id),
        refine: 0,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    }
}

#[test]
fn supplemental_enchants_use_the_same_positive_catalog_contract() {
    let d = &*DATA;
    let p = player(4255, 250);
    let rules = &d.placement.catalog;
    for item in [29056, 29358] {
        assert!(rules
            .validate_slot_enchant(&d.programs, p, 44, 0, &official(item))
            .is_ok());
        assert!(rules
            .validate_slot_enchant(&d.programs, p, 41, 0, &official(item))
            .is_err());
    }
    assert!(rules
        .attachment_candidate(
            p,
            10,
            &official(19482),
            1,
            Attachment::Enchant,
            &official(29074)
        )
        .is_ok());
    assert!(rules
        .attachment_candidate(
            p,
            10,
            &official(19482),
            0,
            Attachment::Enchant,
            &official(29074)
        )
        .is_err());
    assert!(rules
        .attachment_candidate(
            p,
            10,
            &official(19482),
            3,
            Attachment::Enchant,
            &official(4700)
        )
        .is_ok());
    assert!(rules
        .attachment_candidate(
            p,
            10,
            &official(19482),
            3,
            Attachment::Enchant,
            &official(4768)
        )
        .is_err());
}
#[test]
fn actual_official_catalog_and_exact_enchant_route() {
    let d = &*DATA;
    let catalog = &d.placement.catalog;
    println!(
        "iteminfo={}, equipment={}, cards={}, exact enchants={}, slot enchants={}",
        d.items.len(),
        catalog.equipment_count(),
        catalog.card_count(),
        catalog.enchant_count(),
        catalog.slot_enchant_count()
    );
    for (reason, ids) in &d.placement.audit.unresolved {
        println!("{reason:?}: {}", ids.len());
    }
    println!(
        "ambiguous/unresolved enchant codes={}, rejected routes={}",
        d.placement.audit.unresolved_enchant_codes.len(),
        d.placement.audit.rejected_route_count
    );
    assert!(catalog.equipment_count() > 6000);
    assert!(catalog.card_count() > 1000);
    assert!(catalog.enchant_count() > 10000);
    assert!(catalog.slot_enchant_count() > 100);
    let p = player(4255, 160);
    let mut shield = piece(3, 460020);
    shield.cards[0] = Some(official(4058));
    shield.enchants[3] = Some(official(310853));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_ok());
    shield.enchants[3] = Some(official(4950));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_err());
    shield.enchants[3] = None;
    shield.enchants[2] = Some(official(310853));
    assert!(catalog.validate_piece(&d.programs, p, &shield).is_err());
    assert!(catalog
        .equipment_candidate(player(4255, 159), 3, &official(460020))
        .is_err());
    assert!(catalog
        .equipment_candidate(player(4253, 150), 4, &official(520002))
        .is_ok());
    assert!(catalog
        .equipment_candidate(p, 4, &official(520002))
        .is_err());
    assert!(catalog
        .equipment_candidate(player(4253, 150), 3, &official(520002))
        .is_err());
    assert!(catalog
        .attachment_candidate(
            p,
            3,
            &official(460020),
            0,
            Attachment::Card,
            &official(4001)
        )
        .is_err());
    assert!(catalog
        .attachment_candidate(
            p,
            3,
            &official(460020),
            1,
            Attachment::Card,
            &official(4058)
        )
        .is_err());
    // User-confirmed dual stone is a costume-slot-specific item. This is
    // separate from ordinary host/socket enchants, including when no host
    // is selected in a legacy project.
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 44, 1, &official(313524))
        .is_ok());
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 41, 1, &official(313524))
        .is_err());
    assert!(catalog
        .validate_slot_enchant(&d.programs, p, 3, 1, &official(313524))
        .is_err());
    assert!(d
        .placement
        .audit
        .unresolved
        .get(&UnresolvedReason::ProjectileContext)
        .is_some_and(|ids| ids.contains(&13200)));
}

#[derive(Deserialize)]
struct Fact {
    id: u64,
    kind: String,
    slots: Vec<u16>,
    sockets: u32,
    jobs: Option<Vec<u32>>,
    minimum: Option<u16>,
}

// Independently reviewed occupation vocabulary. The frozen comparator recognizes
// family suffixes but does not recognize many exact predecessor names without a
// suffix (including groups where only the last name has 系列), 初學者/騎士/刺客,
// or three explicit multi-job phrases. This is test evidence, deliberately not
// read from production placement_profiles.json. See LEGACY_SOURCE_EVIDENCE.md.
fn reviewed_occupation_source(description: &[String]) -> Option<Vec<u32>> {
    static COLOR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\^[0-9a-fA-F]{6}").unwrap());
    static FIELD: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^\s*(?:裝備職業|可裝備職業|適用職業|裝備|職業)\s*[:：]\s*(.*?)\s*$")
            .unwrap()
    });
    const FOURTH: &[u32] = &[
        4252, 4253, 4254, 4255, 4256, 4257, 4258, 4259, 4260, 4261, 4262, 4263, 4264,
    ];
    const ALL: &[u32] = &[
        4252, 4253, 4254, 4255, 4256, 4257, 4258, 4259, 4260, 4261, 4262, 4263, 4264, 4302, 4303,
        4304, 4305, 4306, 4307, 4308,
    ];
    fn family(token: &str) -> Option<&'static [u32]> {
        let name = token
            .strip_suffix("系列")
            .or_else(|| token.strip_suffix("系"))
            .unwrap_or(token);
        Some(match name {
            "初學者" | "超級初學者" => &[4307],
            "劍士" => &[4252, 4258],
            "魔法師" => &[4255, 4261],
            "弓箭手" | "弓劍手" => &[4257, 4263, 4264],
            "服事" => &[4256, 4262],
            "商人" => &[4253, 4259],
            "盜賊" => &[4254, 4260],
            "盧恩騎士" | "騎士" => &[4252],
            "機械工匠" => &[4253],
            "十字斬首者" | "刺客" => &[4254],
            "咒術士" => &[4255],
            "大主教" => &[4256],
            "遊俠" => &[4257],
            "皇家禁衛隊" | "皇家禁衛隊者" | "皇家禁衛軍" => &[4258],
            "基因學者" => &[4259],
            "魅影追蹤者" => &[4260],
            "妖術師" => &[4261],
            "修羅" => &[4262],
            "宮廷樂師" => &[4263],
            "浪姬舞者" => &[4264],
            "神槍手" | "夜行使" | "叛亂者" => &[4306],
            "忍者" => &[4304, 4305],
            "日影忍者" => &[4304],
            "月影忍者" => &[4305],
            "召喚師" | "喵族" | "召喚師(喵族)" => &[4308],
            "拳皇" | "拳皇專用" => &[4302],
            "悟靈士" | "獵靈士" | "獵靈士專用" => &[4303],
            _ => return None,
        })
    }
    let mut found = false;
    let mut allowed: BTreeSet<_> = ALL.iter().copied().collect();
    for line in description {
        let clean = COLOR.replace_all(line, "");
        let Some(field) = FIELD.captures(&clean) else {
            continue;
        };
        found = true;
        let field = field[1].trim();
        let next = match field {
            "四轉及二轉上位擴充職業" => ALL.iter().copied().collect(),
            "4轉職業專用" => FOURTH.iter().copied().collect(),
            "日/月影忍者" => [4304, 4305].into_iter().collect(),
            "除喵族之外的全職業" => ALL.iter().copied().filter(|id| *id != 4308).collect(),
            _ => {
                let mut set = BTreeSet::new();
                for token in field.split(['/', '／', '、', ',', '，']) {
                    set.extend(family(token.trim())?);
                }
                set
            }
        };
        allowed = allowed.intersection(&next).copied().collect();
    }
    found.then(|| allowed.into_iter().collect())
}

fn reviewed_explicit_no_level(description: &[String]) -> Option<u16> {
    static COLOR: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\^[0-9a-fA-F]{6}").unwrap());
    static FIELD: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"(?i)^\s*(?:要求等級|需求等級|限制等級|裝備等級|BaseLv)\s*[:：]\s*(.*?)\s*$",
        )
        .unwrap()
    });
    let mut explicit_none = false;
    let mut minimum = 1;
    for line in description {
        let clean = COLOR.replace_all(line, "");
        let Some(field) = FIELD.captures(&clean) else {
            continue;
        };
        let field = field[1].trim();
        if field == "無" {
            explicit_none = true;
        } else {
            if !field.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            minimum = minimum.max(field.parse().ok()?);
        }
    }
    explicit_none.then_some(minimum)
}

#[test]
fn explicit_source_evidence_requires_exact_known_labels() {
    let fields = |s: &str| vec![s.to_owned()];
    assert_eq!(
        reviewed_occupation_source(&fields("裝備 : 初學者/劍士系列/商人系列/盜賊系列")),
        Some(vec![4252, 4253, 4254, 4258, 4259, 4260, 4307])
    );
    assert_eq!(
        reviewed_occupation_source(&fields("裝備 : 未知職業/劍士系列")),
        None
    );
    assert_eq!(
        reviewed_occupation_source(&fields("裝備 : 夜行使")),
        Some(vec![4306])
    );
    assert_eq!(reviewed_occupation_source(&fields("特效 : 盜賊系列")), None);
    assert_eq!(
        reviewed_explicit_no_level(&fields("要求等級 : 無")),
        Some(1)
    );
    assert_eq!(reviewed_explicit_no_level(&fields("要求等級 : 未知")), None);
    assert_eq!(reviewed_explicit_no_level(&fields("說明 : 無")), None);
    let item = ItemInfo {
        id: 1,
        base_name: "test".into(),
        resource: "test".into(),
        sockets: 0,
        description: vec![
            "系列 : 鎧甲".into(),
            "裝備 : 未知職業/劍士系列".into(),
            "要求等級 : 未知".into(),
        ],
    };
    let actual = DATA.rules.facts(&item);
    assert!(actual.jobs.unwrap().is_empty());
    assert_eq!(actual.minimum_level, None);
}

#[test]
#[ignore = "requires frozen Python source census"]
fn compare_frozen_source_facts() {
    let d = &*DATA;
    let rows: Vec<Fact> =
        serde_json::from_slice(&std::fs::read("target/reference/placement-source.json").unwrap())
            .unwrap();
    assert!(rows.len() > 12000);
    let all_jobs: Vec<_> = JobCatalog::read(include_str!("../data/json/jobs.json"))
        .unwrap()
        .ids()
        .filter(|job| !matches!(job, 0 | 4355))
        .collect();
    let mut registered_checks = 0;
    let mut occupation_corrections = 0;
    let mut level_corrections = 0;
    let mut corrected_rows = 0;
    for row in &rows {
        let info = d
            .items
            .get(row.id)
            .unwrap_or_else(|| panic!("missing iteminfo {}", row.id));
        let facts = d.rules.facts(info);
        let kind = match facts.kind {
            SourceKind::Equipment => "equipment",
            SourceKind::Card => "card",
            SourceKind::Enchant => "enchant",
            // The frozen placement oracle has no browse-only pet category.
            SourceKind::Pet | SourceKind::Unknown => "unknown",
        };
        assert_eq!(kind, row.kind, "kind item {}", row.id);
        let mut slots: Vec<_> = facts.slots.into_iter().collect();
        slots.sort_unstable();
        assert_eq!(slots, row.slots, "slots item {}", row.id);
        assert_eq!(info.sockets, row.sockets, "sockets item {}", row.id);
        let minimum = if row.minimum.is_none() {
            reviewed_explicit_no_level(&info.description).or(row.minimum)
        } else {
            row.minimum
        };
        let corrected_level = minimum != row.minimum;
        if corrected_level {
            level_corrections += 1;
            corrected_rows += 1;
        }
        assert_eq!(facts.minimum_level, minimum, "level item {}", row.id);
        if let Some(old) = &row.jobs {
            let correction = old
                .is_empty()
                .then(|| reviewed_occupation_source(&info.description))
                .flatten();
            let expected = correction.as_ref().unwrap_or(old);
            if expected != old {
                occupation_corrections += 1;
                if !corrected_level {
                    corrected_rows += 1;
                }
            }
            let mut jobs: Vec<_> = facts.jobs.unwrap_or_default().into_iter().collect();
            jobs.sort_unstable();
            assert_eq!(&jobs, expected, "occupation item {}", row.id);
            // Positive registrations and negative occupations against every
            // frozen ordinary source slot. Special projectiles and pets are
            // reported separately rather than compared as normal equipment.
            if !facts.pet
                && !row.slots.contains(&110)
                && row.sockets <= 4
                && d.programs.item_metadata(row.id).is_ok()
            {
                if let Some(minimum) = minimum {
                    for &slot in &row.slots {
                        for &job in &all_jobs {
                            let allowed = expected.contains(&job);
                            assert_eq!(
                                d.placement
                                    .catalog
                                    .equipment_candidate(
                                        player(job, minimum),
                                        slot,
                                        &official(row.id)
                                    )
                                    .is_ok(),
                                allowed,
                                "registration item {} job {} slot {} level {}",
                                row.id,
                                job,
                                slot,
                                minimum
                            );
                            registered_checks += 1;
                            if allowed && minimum > 1 {
                                assert!(
                                    d.placement
                                        .catalog
                                        .equipment_candidate(
                                            player(job, minimum - 1),
                                            slot,
                                            &official(row.id)
                                        )
                                        .is_err(),
                                    "minimum level item {} job {} slot {}",
                                    row.id,
                                    job,
                                    slot
                                );
                                registered_checks += 1;
                            }
                        }
                    }
                } else {
                    for &slot in &row.slots {
                        for &job in expected {
                            assert!(
                                d.placement
                                    .catalog
                                    .equipment_candidate(player(job, 275), slot, &official(row.id))
                                    .is_err(),
                                "unknown level item {} job {} slot {}",
                                row.id,
                                job,
                                slot
                            );
                            registered_checks += 1;
                        }
                    }
                }
            }
        }
    }
    // 62 additional frozen rows use the exact official 夜行使 label.
    // The newly reviewed NPC-host occupation vocabulary independently
    // identifies 103 additional source rows (including non-NPC items using
    // the same exact names). Each source row and native candidate was
    // compared above; the original Python source and oracle remain untouched.
    assert_eq!(
        occupation_corrections,
        739 + 62 + 103,
        "reviewed frozen occupation gaps"
    );
    assert_eq!(level_corrections, 24, "reviewed frozen no-level gaps");
    assert_eq!(corrected_rows, 752 + 62 + 103, "reviewed source delta rows");
    assert!(registered_checks > 100000);
    println!(
        "Matched {} frozen iteminfo classifications, {occupation_corrections} independently reviewed occupation gaps, {level_corrections} no-level gaps, and {registered_checks} native candidate checks",
        rows.len()
    );
}

#[test]
fn incomplete_iteminfo_and_duplicate_override() {
    let base = r#"tbl = {
        [1] = {identifiedDisplayName="old", identifiedResourceName="x", identifiedDescriptionName={"系列 : 鎧甲"}, slotCount=1},
        [2] = {identifiedDisplayName="bad", slotCount=1},
        [1] = {identifiedDisplayName="last", identifiedResourceName="x", identifiedDescriptionName={"系列 : 鞋子"}, slotCount=2},
    }"#;
    let overrides = r#"tbl = {[1] = {identifiedDisplayName="user", identifiedResourceName="x", identifiedDescriptionName={"系列 : 盾牌"}, slotCount=3}}"#;
    let source = ItemInfoCatalog::read(base, overrides).unwrap();
    assert_eq!(source.len(), 1);
    assert_eq!(source.incomplete_ids(), &[2]);
    assert_eq!(source.get(1).unwrap().display_name(), "user [3]");
    assert_eq!(source.get(1).unwrap().description, ["系列 : 盾牌"]);
}
