use ro_core::core::tools::{enchant, lapine, Catalog, QueryKind};
use std::path::Path;
use std::sync::LazyLock;
static DATA: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap()
});

#[test]
fn actual_catalog_queries_and_route_ids() {
    let c = &*DATA;
    assert_eq!(c.enchant.len(), 204);
    assert_eq!(
        c.enchant
            .iter()
            .filter(|t| t.id < 90000000)
            .flat_map(|t| t.slots.values())
            .map(|s| s.rows.len())
            .sum::<usize>(),
        25617
    );
    assert_eq!(c.lapine.len(), 207);
    assert_eq!(c.reform.len(), 1437);
    assert_eq!(c.rune.len(), 43);
    for kind in [
        QueryKind::Enchant,
        QueryKind::Lapine,
        QueryKind::Reform,
        QueryKind::Rune,
    ] {
        let targets = c.targets(kind, "", true);
        assert!(!targets.is_empty());
        for target in &targets {
            for route in c.routes(kind, &target.id, true) {
                assert!(c.detail(kind, &target.id, &route.id).is_ok());
            }
        }
        assert!(c.detail(kind, "unrelated", "unrelated").is_err());
    }
    let all = c.targets(QueryKind::Lapine, "", true);
    let configured = c.targets(QueryKind::Lapine, "", false);
    assert!(all.len() > configured.len());
    let r = c
        .rune
        .iter()
        .flat_map(|s| s.runes.iter().map(move |r| (s, r)))
        .next()
        .unwrap();
    assert!(c
        .targets(QueryKind::Rune, &r.1.rune_id.to_string(), false)
        .iter()
        .any(|t| t.id == r.0.item_id.to_string()));
    let enchant_target = c
        .targets(QueryKind::Enchant, "", true)
        .into_iter()
        .next()
        .unwrap();
    let route = c
        .routes(QueryKind::Enchant, &enchant_target.id, true)
        .into_iter()
        .next()
        .unwrap();
    let detail = c
        .detail(QueryKind::Enchant, &enchant_target.id, &route.id)
        .unwrap();
    let r = detail.rows.iter().find(|r| r.can_apply).unwrap();
    assert_eq!(
        c.enchant_output(&enchant_target.id, &route.id, &r.id)
            .unwrap(),
        (r.item_id.unwrap(), r.slot_id.unwrap())
    );
}
#[test]
fn enchant_random_failure_and_upgrade_priority() {
    let tables = enchant::parse(
        r#"
Table[9] = CreateEnchantInfo()
Table[9]:SetSlotOrder(3)
Table[9]:AddTargetItem("SomeItem")
Table[9].Slot[3]:SetEnchant(0, "A", 20000)
Table[9].Slot[3]:SetEnchant(1, "A", 10000)
Table[9].Slot[3]:SetEnchant(0, "B", 10000)
Table[9].Slot[3]:AddRandomUpgradeEnchant("A", "C", 90000)
"#,
    )
    .unwrap();
    let slot = &tables[0].slots[&3];
    let general = enchant::candidates(slot, None);
    assert_eq!(general[0].rate, 30000);
    assert_eq!(enchant::pick(&general, 29999).unwrap().unwrap().output, "A");
    assert_eq!(enchant::pick(&general, 30000).unwrap().unwrap().output, "B");
    assert!(enchant::pick(&general, 40000).unwrap().is_none());
    let upgrade = enchant::candidates(slot, Some("A"));
    assert_eq!(upgrade[0].output, "C");
    assert!(enchant::pick(&upgrade, 90000).unwrap().is_none());
}
#[test]
fn pure_refinement_tools_are_not_affix_routes_even_with_show_all() {
    use ro_core::core::tools::related::RelatedKind;
    let c = &*DATA;
    let profile: serde_json::Value =
        serde_json::from_str(include_str!("../data/json/lapine_refine_tools.json")).unwrap();
    let ids = profile["refine_only_item_ids"].as_array().unwrap();
    assert_eq!(ids.len(), 45);
    for id in ids {
        let id = id.as_u64().unwrap();
        let b = c.lapine.iter().find(|b| b.item_id == id).unwrap();
        assert!(!b.targets.is_empty());
        let route = format!("lapine:{}", b.key);
        for t in &b.targets {
            let target = t.item_id.to_string();
            assert!(
                !c.routes(QueryKind::Lapine, &target, true)
                    .iter()
                    .any(|r| r.id == route),
                "{id}"
            );
            assert!(c.detail(QueryKind::Lapine, &target, &route).is_err());
        }
        assert!(c
            .related_items(id)
            .unwrap()
            .iter()
            .all(|r| r.kind != RelatedKind::Lapine || r.route_id != route));
    }
    // Refine in the resource code/name is not a classification rule.
    // A configured real LT affix and an unconfigured newer affix both remain.
    for id in [100744, 100745, 108757, 9934, 9935] {
        let b = c.lapine.iter().find(|b| b.item_id == id).unwrap();
        let target = b.targets[0].item_id.to_string();
        let route = format!("lapine:{}", b.key);
        assert!(
            c.routes(QueryKind::Lapine, &target, true)
                .iter()
                .any(|r| r.id == route),
            "{id}"
        );
        assert!(c
            .related_items(id)
            .unwrap()
            .iter()
            .any(|r| r.kind == RelatedKind::Lapine && r.route_id == route));
    }
}

#[test]
fn lapine_group_probability_choices_templates_and_unknown_fields() {
    let source = r#"{"version":2,"extra":"keep","tables":{"BOX":{"groups":[{"name":"1","probability":50},{"name":"2","probability":100}],"rows":[{"group":"1","option_code":"A","probability":25.0,"min_value":1,"max_value":2},{"group":"2","option_code":"B","probability":150,"min_value":0,"max_value":0,"value_choices":[-2,4,-2],"note":"keep"}]}}}"#;
    let store = lapine::ProbabilityStore::read(source).unwrap();
    let profile = &store.tables["BOX"];
    let labels = [("A".into(), "+%d%%".into()), ("B".into(), "選擇%d".into())].into();
    let effects = [
        ("A".into(), "foo(%d)".into()),
        ("B".into(), "bar(%d)".into()),
    ]
    .into();
    // Group 1 skipped; group 2 normalized to 150 weight; select second distinct choice.
    let mut rolls = [0.8, 0.1, 0.9, 0.8].into_iter();
    let results = lapine::roll(profile, &labels, &effects, || rolls.next().unwrap()).unwrap();
    assert_eq!(results[0].selected, None);
    assert_eq!(results[1].option_roll_limit, Some(150.0));
    let selected = results[1].selected.as_ref().unwrap();
    assert_eq!(selected.value, 4);
    assert_eq!(selected.lua_effect, "bar(4)");
    assert_eq!(profile.rows[0].preview(&labels), "+1～2%");
    assert_eq!(profile.rows[1].preview(&labels), "選擇-2、4");
    let encoded: serde_json::Value = serde_json::from_str(&store.encode().unwrap()).unwrap();
    assert_eq!(encoded["extra"], "keep");
    assert_eq!(encoded["tables"]["BOX"]["rows"][1]["note"], "keep");
}

#[test]
fn reverse_item_references_are_derived_and_reopen_exact_routes() {
    use ro_core::core::tools::related::{RelatedKind, RelatedRole};
    let c = &*DATA;
    let assertions =
        |item: u64, kind: RelatedKind, target: &str, route: &str, role: RelatedRole| {
            let rows = c.related_items(item).unwrap();
            let edge = rows
                .iter()
                .find(|r| r.kind == kind && r.target_id == target && r.route_id == route)
                .unwrap_or_else(|| panic!("missing {item} {kind:?} {target} {route} {role:?}"));
            assert!(edge.roles.contains(&role));
            assert!(c.has_related_item(item, kind, target.parse().unwrap(), route));
            assert!(!c.has_related_item(item, kind, target.parse().unwrap(), "unrelated-route"));
            assert!(c.detail(kind.query().unwrap(), target, route).is_ok());
        };

    // Use real display projections for exact known IDs, not fixture-driven
    // name guesses. Every selected relationship must reopen its original route.
    for (kind, related) in [
        (QueryKind::Enchant, RelatedKind::Enchant),
        (QueryKind::Reform, RelatedKind::Reform),
    ] {
        let mut tested = 0;
        for target in c
            .targets(kind, "", true)
            .into_iter()
            .filter(|target| target.id.parse::<u64>().is_ok())
        {
            for route in c.routes(kind, &target.id, true) {
                let detail = c.detail(kind, &target.id, &route.id).unwrap();
                let id = if kind == QueryKind::Enchant {
                    detail.rows.iter().find_map(|row| row.item_id)
                } else {
                    detail.title_item_id
                };
                if let Some(id) = id {
                    assertions(id, related, &target.id, &route.id, RelatedRole::Output);
                    assertions(
                        target.id.parse().unwrap(),
                        related,
                        &target.id,
                        &route.id,
                        RelatedRole::Target,
                    );
                    if let Some(material) = detail.materials.iter().find_map(|m| m.item_id) {
                        assertions(
                            material,
                            related,
                            &target.id,
                            &route.id,
                            RelatedRole::Material,
                        );
                    }
                    tested += 1;
                    break;
                }
            }
            if tested >= 3 {
                break;
            }
        }
        assert_eq!(tested, 3);
    }
    let b = c.lapine.iter().find(|b| !b.targets.is_empty()).unwrap();
    let target = b.targets[0].item_id.to_string();
    assertions(
        b.item_id,
        RelatedKind::Lapine,
        &target,
        &format!("lapine:{}", b.key),
        RelatedRole::Tool,
    );

    let s = c.rune.iter().find(|s| !s.activation.is_empty()).unwrap();
    let target = s.item_id.to_string();
    assertions(
        s.activation[0].item_id,
        RelatedKind::Rune,
        &target,
        &target,
        RelatedRole::ActivationMaterial,
    );
    assert!(c.related_items(0).unwrap().is_empty());
}

#[test]
fn actual_enchant_budget_uses_reset_costs_and_independent_methods() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::enchant_budget::{
        compare, Baseline, BudgetRequest, BudgetTarget, Method,
    };
    use ro_core::enchant_source::resolve_item_code;
    let source =
        SourceSnapshot::capture(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap();
    let runtime = RuntimeCatalog::load_snapshot_with_embedded_profiles(&source).unwrap();
    let id = |code| {
        resolve_item_code(&runtime.item_codes, runtime.items.legacy_name_index(), code)
            .unwrap()
            .to_string()
    };
    let goal = id("Wolf_Orb_Str_1");
    let material = id("Ep18_Amethyst_Fragment");
    let mut request = BudgetRequest {
        target_id: id("Gray_W_Suits"),
        table_id: "1".into(),
        grade: 0,
        method: Method::Direct,
        slots: vec![BudgetTarget {
            socket: 3,
            initial_item_id: Some(goal.clone()),
            goal_item_id: Some(goal),
        }],
    };
    let direct = compare(&runtime, &request, |_| panic!("direct must not draw")).unwrap();
    assert!(direct
        .cases
        .iter()
        .find(|r| r.baseline == Baseline::Current)
        .unwrap()
        .materials
        .is_empty());
    assert!(!direct.cases.iter().any(|r| r.baseline == Baseline::Blank));
    request.method = Method::Mathematical;
    let math = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let blank = math
        .cases
        .iter()
        .find(|r| r.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        (blank.steps[0].weight, blank.steps[0].range),
        (9900, 100000)
    );
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(&material))
            .unwrap()
            .quantity,
        "379.04"
    );
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.is_none())
            .unwrap()
            .quantity,
        "1920202.02"
    );
    let reset_action = blank.actions.iter().find(|a| a.socket.is_none()).unwrap();
    assert_eq!(
        (
            &*reset_action.attempts,
            &*reset_action.successes,
            &*reset_action.failures
        ),
        ("9.10", "9.10", "0.00")
    );
    let enchant = blank.actions.iter().find(|a| a.socket == Some(3)).unwrap();
    assert_eq!(
        (&*enchant.attempts, &*enchant.successes, &*enchant.failures),
        ("10.10", "1.00", "9.10")
    );
    request.method = Method::Simulation;
    let mut draws = [99999, 0, 0].into_iter();
    let rolled = compare(&runtime, &request, |_| Ok(draws.next().unwrap())).unwrap();
    let blank = rolled
        .cases
        .iter()
        .find(|r| r.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(&material))
            .unwrap()
            .quantity,
        "55"
    );
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.is_none())
            .unwrap()
            .quantity,
        "300000"
    );
    assert_eq!(blank.simulation.as_ref().unwrap().reset_attempts, 1);
    let reset_action = blank.actions.iter().find(|a| a.socket.is_none()).unwrap();
    assert_eq!(
        (
            &*reset_action.attempts,
            &*reset_action.successes,
            &*reset_action.failures
        ),
        ("1", "1", "0")
    );
    let enchant = blank.actions.iter().find(|a| a.socket == Some(3)).unwrap();
    assert_eq!(
        (&*enchant.attempts, &*enchant.successes, &*enchant.failures),
        ("2", "1", "1")
    );
    let mut dual = BudgetRequest {
        target_id: id("Solid_Claymore"),
        table_id: "24".into(),
        grade: 0,
        method: Method::Direct,
        slots: vec![BudgetTarget {
            socket: 3,
            initial_item_id: None,
            goal_item_id: Some(id("Gear_ATK")),
        }],
    };
    let d = compare(&runtime, &dual, |_| panic!("direct must not draw")).unwrap();
    assert_eq!(
        d.cases[0]
            .materials
            .iter()
            .find(|m| m.item_id.is_none())
            .unwrap()
            .quantity,
        "5000000"
    );
    dual.method = Method::Mathematical;
    let m = compare(&runtime, &dual, |_| panic!("math must not draw")).unwrap();
    assert_eq!(m.cases[0].steps[0].weight, 7693);
    dual.method = Method::Direct;
    dual.slots = vec![
        BudgetTarget {
            socket: 3,
            initial_item_id: None,
            goal_item_id: None,
        },
        BudgetTarget {
            socket: 2,
            initial_item_id: None,
            goal_item_id: Some(id("Gear_ATK")),
        },
    ];
    let later = compare(&runtime, &dual, |_| panic!("invalid route must not draw")).unwrap();
    assert!(later.cases.is_empty());
    assert!(later.unavailable.iter().all(|r| r.reason == "priorSlot"));
}
