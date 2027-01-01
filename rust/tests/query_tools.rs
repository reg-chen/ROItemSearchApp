use ro_core::core::tools::{enchant, lapine, Catalog, QueryKind};
use std::path::Path;
use std::sync::LazyLock;
static DATA: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap()
});

#[test]
fn actual_catalog_queries_and_route_ids() {
    let c = &*DATA;
    let exact = c.targets(QueryKind::Enchant, "\"450294\"", false);
    assert_eq!(exact.len(), 1);
    assert_eq!(exact[0].id, "450294");
    assert!(c
        .targets(QueryKind::Enchant, "朱比特%LT", false)
        .iter()
        .any(|r| r.id == "450294"));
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
        include_current: true,
        slots: vec![BudgetTarget {
            socket: 3,
            initial_item_id: Some(goal.clone()),
            goal_item_id: Some(goal),
            any_goal: false,
            goal_item_ids: vec![],
            mode: None,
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
        include_current: true,
        slots: vec![BudgetTarget {
            socket: 3,
            initial_item_id: None,
            goal_item_id: Some(id("Gear_ATK")),
            any_goal: false,
            goal_item_ids: vec![],
            mode: None,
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
            any_goal: false,
            goal_item_ids: vec![],
            mode: None,
        },
        BudgetTarget {
            socket: 2,
            initial_item_id: None,
            goal_item_id: Some(id("Gear_ATK")),
            any_goal: false,
            goal_item_ids: vec![],
            mode: None,
        },
    ];
    let later = compare(&runtime, &dual, |_| panic!("invalid route must not draw")).unwrap();
    assert!(later.cases.is_empty());
    assert!(later.unavailable.iter().all(|r| r.reason == "priorSlot"));
}

#[test]
fn actual_mixed_budget_uses_verified_per_socket_modes() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::enchant_budget::{
        available_modes, compare, Baseline, BudgetRequest, BudgetTarget, Method, Mode,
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
    let target = id("Solid_Claymore");
    let modes = available_modes(&runtime, &target, "24").unwrap();
    let projection = &modes.grades[&0];
    let all_modes = |socket| {
        projection[&socket]
            .values()
            .flat_map(|goals| goals.values())
            .flatten()
            .map(|r| r.mode)
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        all_modes(3),
        std::collections::BTreeSet::from([Mode::Random, Mode::Direct])
    );
    assert_eq!(
        all_modes(2),
        std::collections::BTreeSet::from([Mode::Direct])
    );
    assert!(!modes.grade_sensitive);
    assert!(!modes.material_names.is_empty());
    let mut request = BudgetRequest {
        target_id: target,
        table_id: "24".into(),
        grade: 0,
        method: Method::Mathematical,
        include_current: true,
        slots: vec![
            BudgetTarget {
                socket: 3,
                initial_item_id: None,
                goal_item_id: Some(id("Gear_ATK")),
                any_goal: false,
                goal_item_ids: vec![],
                mode: Some(Mode::Random),
            },
            BudgetTarget {
                socket: 2,
                initial_item_id: None,
                goal_item_id: Some(id("Gear_DN1")),
                any_goal: false,
                goal_item_ids: vec![],
                mode: Some(Mode::Direct),
            },
        ],
    };
    let math = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let blank = math
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .steps
            .iter()
            .map(|s| (s.socket, s.mode))
            .collect::<Vec<_>>(),
        [(3, Mode::Random), (2, Mode::Direct)]
    );
    assert_eq!(
        blank
            .actions
            .iter()
            .find(|a| a.socket == Some(2))
            .unwrap()
            .attempts,
        "1.00"
    );
    request.method = Method::Simulation;
    let sim = compare(&runtime, &request, |range| {
        assert_eq!(range, 100000);
        Ok(0)
    })
    .unwrap();
    let blank = sim
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .steps
            .iter()
            .map(|s| (s.socket, s.mode))
            .collect::<Vec<_>>(),
        [(3, Mode::Random), (2, Mode::Direct)]
    );
    assert_eq!(
        blank
            .actions
            .iter()
            .find(|a| a.socket == Some(2))
            .unwrap()
            .attempts,
        "1"
    );
    assert_eq!(blank.simulation.as_ref().unwrap().enchant_attempts, 2);
    for case in &sim.cases {
        assert!(case
            .materials
            .iter()
            .all(|m| m.quantity.parse::<u128>().is_ok()));
        assert!(case
            .actions
            .iter()
            .all(|a| [&a.attempts, &a.successes, &a.failures]
                .into_iter()
                .all(|n| n.parse::<u128>().is_ok())));
    }
    request.include_current = false;
    let mut draws = 0;
    let only_blank = compare(&runtime, &request, |_| {
        draws += 1;
        Ok(0)
    })
    .unwrap();
    assert_eq!(only_blank.cases.len(), 1);
    assert_eq!(only_blank.cases[0].baseline, Baseline::Blank);
    assert_eq!(draws, 1);
    request.include_current = true;
    request.slots[1].mode = Some(Mode::Random);
    let unavailable = compare(&runtime, &request, |_| {
        panic!("unavailable mode must not draw")
    })
    .unwrap();
    assert!(unavailable.cases.is_empty());
    assert!(unavailable
        .unavailable
        .iter()
        .all(|r| r.socket == 2 && r.reason == "noRoute"));
}

#[test]
fn jupiter_lt_three_level_three_goals_are_not_truncated_at_a_million() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::enchant_budget::{
        compare, compare_with_cancel, Baseline, BudgetRequest, BudgetTarget, Method,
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
    let mut request = BudgetRequest {
        target_id: id("Jupiter_Armor_TW_LT"),
        table_id: "10002".into(),
        grade: 0,
        method: Method::Mathematical,
        include_current: true,
        slots: [
            (3, "Neev_INT_3"),
            (2, "Nebula_Of_FS3"),
            (1, "Star_Cluster_Of_Spl3"),
        ]
        .into_iter()
        .map(|(socket, code)| {
            let goal = id(code);
            BudgetTarget {
                socket,
                initial_item_id: Some(goal.clone()),
                goal_item_id: Some(goal),
                any_goal: false,
                goal_item_ids: vec![],
                mode: None,
            }
        })
        .collect(),
    };
    let math = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let blank = math
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .steps
            .iter()
            .map(|s| (s.weight, s.range))
            .collect::<Vec<_>>(),
        vec![(600, 100000), (1570, 100000), (225, 100000)]
    );
    let expected_attempts: f64 = blank
        .actions
        .iter()
        .map(|a| a.attempts.parse::<f64>().unwrap())
        .sum();
    assert!(expected_attempts > 10_000_000.0);
    // Actual Jupiter LT fourth-hole alternatives each weigh 600/100000.
    request.slots[0].goal_item_ids = vec![id("Neev_INT_3"), id("Neev_DEX_3"), id("Neev_INT_3")];
    let multi = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let pooled = multi
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        (pooled.steps[0].weight, pooled.steps[0].range),
        (1200, 100000)
    );
    assert_eq!(pooled.steps[0].accepted_item_ids.len(), 2);
    let current = multi
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Current)
        .unwrap();
    assert!(current.steps.is_empty());
    request.slots[0].goal_item_ids.clear();
    request.method = Method::Simulation;
    let mut draws = 0u64;
    let result = compare(&runtime, &request, |_| {
        draws += 1;
        // 500,000 failed first-slot rolls and successful full resets, then
        // all three goals succeed. This must run past the old fixed limit.
        Ok(if draws <= 1_000_000 && draws % 2 == 1 {
            99999
        } else {
            0
        })
    })
    .unwrap();
    let blank = result
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    let stats = blank.simulation.as_ref().unwrap();
    assert_eq!(
        (
            stats.enchant_attempts,
            stats.reset_attempts,
            stats.successful_resets
        ),
        (500003, 500000, 500000)
    );
    assert_eq!(draws, 1_000_003);
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(&id("Silvervine")))
            .unwrap()
            .quantity,
        "2500017"
    );
    let draws = std::cell::Cell::new(0u64);
    let cancelled = compare_with_cancel(
        &runtime,
        &request,
        |_| {
            draws.set(draws.get() + 1);
            Ok(99999)
        },
        || draws.get() >= 8,
    );
    assert_eq!(cancelled.unwrap_err(), "simulationCancelled");
    assert_eq!(draws.get(), 8);
    request.method = Method::Mathematical;
    request.slots[0].goal_item_id = None;
    request.slots[0].any_goal = true;
    request.slots[1].goal_item_id = None;
    request.slots[1].any_goal = true;
    let any = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let blank = any
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .steps
            .iter()
            .map(|s| (s.weight, s.range))
            .collect::<Vec<_>>(),
        vec![(100000, 100000), (100000, 100000), (225, 100000)]
    );
    assert_eq!(blank.steps[0].to_item_id, None);
    assert_eq!(blank.steps[1].to_item_id, None);
    request.method = Method::Simulation;
    let mut draws = [0, 0, 99999, 99999, 0, 0, 0, 0].into_iter();
    let any = compare(&runtime, &request, |_| Ok(draws.next().unwrap())).unwrap();
    let blank = any
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    let stats = blank.simulation.as_ref().unwrap();
    assert_eq!(
        (
            stats.enchant_attempts,
            stats.reset_attempts,
            stats.successful_resets
        ),
        (6, 2, 1)
    );
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(&id("Silvervine")))
            .unwrap()
            .quantity,
        "40"
    );
    request.method = Method::Mathematical;
    request.slots[2].goal_item_id = None;
    request.slots[2].any_goal = false;
    let truncated = compare(&runtime, &request, |_| panic!("math must not draw")).unwrap();
    let blank = truncated
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(
        blank
            .steps
            .iter()
            .map(|step| step.socket)
            .collect::<Vec<_>>(),
        vec![3, 2]
    );
    assert!(blank.actions.iter().all(|a| a.socket != Some(1)));
    assert_eq!(
        blank
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(&id("Silvervine")))
            .unwrap()
            .quantity,
        "7.00"
    );
    request.method = Method::Simulation;
    let mut count = 0;
    let truncated = compare(&runtime, &request, |_| {
        count += 1;
        Ok(0)
    })
    .unwrap();
    let blank = truncated
        .cases
        .iter()
        .find(|c| c.baseline == Baseline::Blank)
        .unwrap();
    assert_eq!(count, 2);
    assert_eq!(blank.simulation.as_ref().unwrap().enchant_attempts, 2);
    for case in &truncated.cases {
        assert!(case
            .materials
            .iter()
            .all(|m| m.quantity.parse::<u128>().is_ok()));
        assert!(case
            .actions
            .iter()
            .all(|a| [&a.attempts, &a.successes, &a.failures]
                .into_iter()
                .all(|n| n.parse::<u128>().is_ok())));
    }
    assert_eq!(
        serde_json::to_value(blank.simulation.as_ref().unwrap()).unwrap()["enchantAttempts"],
        "2"
    );
}

#[test]
fn official_refinement_material_ids_resolve_in_the_live_twro_catalog() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::refinement_budget::{mathematical, RefineMethod, RefineRequest};
    use ro_core::enchant_source::resolve_item_code;
    let source =
        SourceSnapshot::capture(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap();
    let runtime = RuntimeCatalog::load_snapshot_with_embedded_profiles(&source).unwrap();
    assert_eq!(runtime.exchange.recipes().len(), 15);
    let priced = runtime.item_price_reference("1000332").unwrap();
    assert!(!priced.equipment);
    assert!(priced.exchange_cost.is_some());
    assert!(priced.exchange_material_names.contains_key(&984));
    let options = runtime.refinement_options();
    assert!(options.shadow_equipment.iter().any(|item| item.armor));
    assert!(options.shadow_equipment.iter().any(|item| item.weapon));
    let ids: std::collections::BTreeSet<_> = options
        .shadow_equipment
        .iter()
        .map(|item| &item.id)
        .collect();
    assert_eq!(ids.len(), options.shadow_equipment.len());
    for item in options.shadow_equipment.iter().take(4) {
        assert!(runtime.item_price_reference(&item.id).unwrap().equipment);
    }
    assert!(runtime.item_price_reference("bad").is_err());
    for id in runtime
        .refinement
        .material_ids()
        .into_iter()
        .chain(runtime.exchange.material_ids())
    {
        assert!(
            runtime.items.get(id).is_some(),
            "missing refinement material {id}"
        );
    }
    for profile in runtime.refinement.options().profiles {
        let target = if profile.grade {
            14
        } else {
            profile.max_refine
        };
        let request = RefineRequest {
            profile_id: profile.id.clone(),
            equipment_id: None,
            initial_refine: profile.min_initial,
            initial_grade: 0,
            goal_refine: target,
            goal_grade: if profile.grade { 4 } else { 0 },
            blessing_from: 10,
            selections: Default::default(),
            grade_at: [9, 10, 11, 11],
            method: RefineMethod::Mathematical,
            hammer: None,
            optimization: None,
        };
        let policy = runtime.refinement.policy(&request).unwrap();
        let resolve = |code: &str| {
            resolve_item_code(&runtime.item_codes, runtime.items.legacy_name_index(), code)
        };
        let label = |id: u64| runtime.items.get(id).unwrap().display_name();
        let result = mathematical(&policy, resolve, label).unwrap();
        assert!(!result.materials.is_empty());
        if profile.grade {
            let high = RefineRequest {
                initial_refine: 14,
                initial_grade: 4,
                goal_refine: 20,
                goal_grade: 4,
                ..request
            };
            let policy = runtime.refinement.policy(&high).unwrap();
            let cost = mathematical(&policy, resolve, label).unwrap();
            assert!(cost.base_equipment_count.parse::<f64>().unwrap() > 1_000_000.0);
        }
    }
}

#[test]
fn upgrade_quotes_follow_actual_jupiter_and_energy_armor_acquisition_routes() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::enchant_budget::{
        compare, BudgetRequest, BudgetTarget, Method, Mode,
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
    let mut request = BudgetRequest {
        target_id: id("Jupiter_Armor_TW_LT"),
        table_id: "10002".into(),
        grade: 0,
        method: Method::Mathematical,
        include_current: false,
        slots: vec![BudgetTarget {
            socket: 3,
            initial_item_id: None,
            goal_item_id: None,
            any_goal: false,
            goal_item_ids: vec![id("Neev_INT_1"), id("Neev_INT_2"), id("Neev_INT_3")],
            mode: Some(Mode::Random),
        }],
    };
    let math = compare(&runtime, &request, |_| panic!("math cannot draw")).unwrap();
    let case = &math.cases[0];
    assert_eq!(case.acquired.len(), 3);
    let p1 = case
        .acquired
        .iter()
        .find(|a| a.item_id == id("Neev_INT_1"))
        .unwrap()
        .probability;
    assert!((p1 - 1300.0 / 2700.0).abs() < 1e-12);
    let suggested: Vec<_> = case
        .upgrade_bases
        .iter()
        .filter(|base| base.suggested)
        .collect();
    assert_eq!(suggested.len(), 1);
    assert_eq!(suggested[0].item_id, id("Neev_INT_1"));
    let quote = case
        .upgrade_options
        .iter()
        .find(|u| u.source_item_id == id("Neev_INT_1") && u.target_item_id == id("Neev_INT_3"))
        .unwrap();
    assert_eq!(
        quote
            .path
            .iter()
            .map(|n| n.item_id.clone())
            .collect::<Vec<_>>(),
        [id("Neev_INT_1"), id("Neev_INT_2"), id("Neev_INT_3")]
    );
    let material = |quote: &ro_core::core::tools::enchant_budget::UpgradeOption, code| {
        quote
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some(id(code).as_str()))
            .unwrap()
            .quantity
            .clone()
    };
    assert_eq!(material(quote, "Pow_Meteorite_Fragment"), "800");
    assert_eq!(material(quote, "Silvervine"), "100");
    assert_eq!(material(quote, "Enchant_Ticket"), "1");
    let lower = case
        .upgrade_options
        .iter()
        .find(|u| u.source_item_id == id("Neev_INT_1") && u.target_item_id == id("Neev_INT_2"))
        .unwrap();
    assert_eq!(material(lower, "Pow_Meteorite_Fragment"), "300");
    // An independently owned base is selectable even if it was not rolled.
    assert!(case
        .upgrade_bases
        .iter()
        .any(|b| b.item_id == id("Inteligence5") && !b.suggested));
    let manual = case
        .upgrade_options
        .iter()
        .find(|u| u.source_item_id == id("Inteligence5") && u.target_item_id == id("Neev_INT_1"))
        .unwrap();
    assert_eq!(material(manual, "Pow_Meteorite_Fragment"), "200");

    request.slots[0].goal_item_ids.push(id("Inteligence5"));
    let math = compare(&runtime, &request, |_| panic!("math cannot draw")).unwrap();
    let case = &math.cases[0];
    let suggested: Vec<_> = case.upgrade_bases.iter().filter(|b| b.suggested).collect();
    assert_eq!(suggested.len(), 1);
    assert_eq!(suggested[0].item_id, id("Inteligence5"));
    let target = case
        .upgrade_options
        .iter()
        .find(|u| u.source_item_id == id("Inteligence5") && u.target_item_id == id("Neev_INT_2"))
        .unwrap();
    assert_eq!(material(target, "Pow_Meteorite_Fragment"), "500");
    assert_eq!(
        target
            .path
            .iter()
            .map(|n| n.item_id.clone())
            .collect::<Vec<_>>(),
        [id("Inteligence5"), id("Neev_INT_1"), id("Neev_INT_2")]
    );
    assert!(!case
        .upgrade_options
        .iter()
        .any(|u| u.source_item_id == id("Neev_INT_3") && u.target_item_id == id("Neev_INT_2")));

    // Two distinct upgrade families have no single lowest base.
    request.slots[0].goal_item_ids.push(id("Neev_STR_1"));
    let math = compare(&runtime, &request, |_| panic!("math cannot draw")).unwrap();
    let suggested: std::collections::BTreeSet<_> = math.cases[0]
        .upgrade_bases
        .iter()
        .filter(|b| b.suggested)
        .map(|b| b.item_id.clone())
        .collect();
    assert_eq!(
        suggested,
        [id("Inteligence5"), id("Neev_STR_1")].into_iter().collect()
    );
    request.slots[0].goal_item_ids = vec![id("Neev_INT_1"), id("Neev_INT_2")];
    request.method = Method::Simulation;
    let mut outcomes = std::collections::BTreeSet::new();
    for roll in [0, 2099] {
        let sim = compare(&runtime, &request, |_| Ok(roll)).unwrap();
        let case = &sim.cases[0];
        assert_eq!(case.acquired.len(), 1);
        let got = &case.acquired[0].item_id;
        outcomes.insert(got.clone());
        assert_eq!(
            case.upgrade_bases
                .iter()
                .filter(|b| b.suggested)
                .map(|b| &b.item_id)
                .collect::<Vec<_>>(),
            [got]
        );
        let quote = case
            .upgrade_options
            .iter()
            .find(|u| u.source_item_id == *got && u.target_item_id == id("Neev_INT_3"))
            .unwrap();
        assert_eq!(
            material(quote, "Pow_Meteorite_Fragment"),
            if *got == id("Neev_INT_1") {
                "800"
            } else {
                "500"
            }
        );
        assert_eq!(material(quote, "Enchant_Ticket"), "1");
    }
    assert_eq!(outcomes.len(), 2);
    // At the highest realised level, retain the real base and allow the
    // independent base selector without pretending a downgrade exists.
    request.slots[0].goal_item_ids = vec![id("Neev_INT_3")];
    let sim = compare(&runtime, &request, |_| Ok(0)).unwrap();
    let case = &sim.cases[0];
    assert_eq!(case.acquired[0].item_id, id("Neev_INT_3"));
    assert!(case
        .upgrade_bases
        .iter()
        .any(|b| b.item_id == id("Neev_INT_3") && b.suggested));
    assert!(!case
        .upgrade_options
        .iter()
        .any(|u| u.source_item_id == id("Neev_INT_3")));
    assert!(case
        .upgrade_options
        .iter()
        .any(|u| u.source_item_id == id("Inteligence5") && u.target_item_id == id("Neev_INT_1")));
    request.target_id = id("Bar_Ab_E_Suits");
    request.table_id = "10026".into();
    request.slots[0].goal_item_ids.clear();
    request.slots[0].goal_item_id = Some(id("Flame_R_1"));
    request.slots[0].mode = Some(Mode::Direct);
    let sim = compare(&runtime, &request, |_| {
        panic!("specified base must not draw")
    })
    .unwrap();
    let case = &sim.cases[0];
    let quote = case
        .upgrade_options
        .iter()
        .find(|u| u.source_item_id == id("Flame_R_1") && u.target_item_id == id("Flame_R_5"))
        .unwrap();
    assert_eq!(material(quote, "Bar_D_Fl_Energy"), "150");
    assert_eq!(material(quote, "Bar_D_Fl_Crystal"), "50");
    assert_eq!(material(quote, "Enchant_Ticket"), "2");
    assert!(!case
        .upgrade_options
        .iter()
        .any(|u| u.source_item_id == id("Flame_R_1") && u.target_item_id == id("Ice_R_5")));
}

#[test]
fn special_refinement_uses_same_item_reform_and_grade_local_transitions() {
    use ro_core::core::io::{runtime_catalog::RuntimeCatalog, source_snapshot::SourceSnapshot};
    use ro_core::core::tools::refinement_budget::{RefineMethod, RefineRequest, RefineSelection};
    use ro_core::core::tools::reform;
    use ro_core::enchant_source::resolve_item_code;
    let source =
        SourceSnapshot::capture(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../data")).unwrap();
    let runtime = RuntimeCatalog::load_snapshot_with_embedded_profiles(&source).unwrap();
    let resolve = |code: &str| {
        resolve_item_code(&runtime.item_codes, runtime.items.legacy_name_index(), code)
    };
    let options = runtime.refinement_options();
    let mut routes = 0;
    for route in reform::parse(source.text("ItemReformSystem.lua").unwrap()).unwrap() {
        if route.base != route.result || route.change_refine != 1 {
            continue;
        }
        let item = resolve(&route.base).unwrap();
        let tool = resolve(route.group.as_deref().unwrap()).unwrap();
        let rule = options
            .special_rules
            .iter()
            .find(|r| r.item_id == tool && r.target_ids.contains(&item))
            .unwrap();
        assert_eq!(rule.min_refine as i64, route.min_refine);
        assert_eq!(rule.max_refine as i64, route.max_refine);
        for material in route.materials {
            let id = resolve(&material.code).unwrap();
            assert!(rule
                .materials
                .iter()
                .any(|m| m.item_id == id && m.quantity == material.quantity));
        }
        routes += 1;
    }
    assert_eq!(routes, 484);
    const STAFF: u64 = 550152;
    const HAMMER: u64 = 103308;
    assert_eq!(
        runtime.refinement_equipment_profile(STAFF).as_deref(),
        Some("weapon5")
    );
    let mut request = RefineRequest {
        profile_id: "weapon5".into(),
        equipment_id: Some(STAFF.to_string()),
        initial_refine: 0,
        initial_grade: 0,
        goal_refine: 12,
        goal_grade: 2,
        blessing_from: 10,
        selections: (9..=11)
            .map(|from| {
                (
                    from,
                    RefineSelection {
                        item_id: HAMMER,
                        blessing: false,
                    },
                )
            })
            .collect(),
        grade_at: [9, 10, 11, 11],
        method: RefineMethod::Mathematical,
        hammer: None,
        optimization: None,
    };
    let plan = runtime.refinement.policy(&request).unwrap();
    let result =
        ro_core::core::tools::refinement_budget::mathematical(&plan, resolve, |id| id.to_string())
            .unwrap();
    let hammer_actions: Vec<_> = result
        .actions
        .iter()
        .filter(|a| a.special_item_id.as_deref() == Some("103308"))
        .map(|a| (a.from.grade, a.from.refine))
        .collect();
    assert_eq!(hammer_actions, vec![(1, 9), (2, 9), (2, 10), (2, 11)]);
    assert_eq!(
        result
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some("103308"))
            .unwrap()
            .quantity,
        "4.00"
    );
    assert_eq!(
        result
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some("1001556"))
            .unwrap()
            .quantity,
        "8.00"
    );
    request.method = RefineMethod::Simulation;
    runtime.validate_refinement_equipment(&request).unwrap();
    let result = runtime
        .refinement
        .calculate(&request, resolve, |id| id.to_string(), |_| Ok(0), || false)
        .unwrap();
    assert_eq!(
        result
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some("103308"))
            .unwrap()
            .quantity,
        "4"
    );
    assert_eq!(
        result
            .materials
            .iter()
            .find(|m| m.item_id.as_deref() == Some("1001556"))
            .unwrap()
            .quantity,
        "8"
    );
    request.method = RefineMethod::Mathematical;
    request.equipment_id = Some("501".into());
    assert!(runtime.refinement.policy(&request).is_err());
    request.equipment_id = Some("18971".into());
    assert_eq!(
        runtime.refinement_equipment_profile(18971).as_deref(),
        Some("armor1")
    );
    request.profile_id = "armor1".into();
    request.initial_refine = 0;
    request.goal_refine = 12;
    request.goal_grade = 0;
    request.selections = [(
        0,
        RefineSelection {
            item_id: 100270,
            blessing: false,
        },
    )]
    .into();
    let result = runtime
        .refinement
        .calculate(&request, resolve, |id| id.to_string(), |_| Ok(0), || false)
        .unwrap();
    assert_eq!(result.materials.len(), 1);
    assert_eq!(result.materials[0].item_id.as_deref(), Some("100270"));
    assert_eq!(result.materials[0].quantity, "1.00");
}
