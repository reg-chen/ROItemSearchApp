use ro_core::{core::io::runtime_catalog::RuntimeCatalog, legality::Player, Equipment, Id, ItemId};
use std::{num::NonZeroU64, path::Path};
fn id(x: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(x).unwrap()))
}
fn catalog() -> RuntimeCatalog {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    RuntimeCatalog::load_with_embedded_profiles(&root.join("../data")).unwrap()
}
#[test]
fn ledger_positive_equipment_evidence_and_rune_name() {
    let c = catalog();
    let p = &c.placements.catalog;
    let player = |job_id| Player {
        job_id,
        base_level: 260,
    };
    for (item, slot, job) in [
        (550089, 4, 4255),
        (24792, 31, 4255),
        (24793, 32, 4255),
        (24318, 32, 4307),
        (24282, 31, 4307),
        (550069, 4, 4255),
        (1202, 4, 4255),
        (630018, 4, 4252),
        (28007, 4, 4254),
        (13301, 4, 4304),
        (410029, 42, 4255),
        (31934, 42, 4255),
        (31847, 42, 4255),
        (490491, 7, 4255),
    ] {
        assert!(
            p.equipment_candidate(player(job), slot, &id(item)).is_ok(),
            "{item}: {:?}",
            p.equipment_candidate(player(job), slot, &id(item))
        );
    }
    assert!(p.equipment_candidate(player(4308), 42, &id(31934)).is_err());
    assert!(p.equipment_candidate(player(4307), 7, &id(490491)).is_err());
    assert!(p.equipment_candidate(player(4255), 32, &id(24753)).is_err());
    assert!(p.equipment_candidate(player(4255), 32, &id(24754)).is_ok());
    for (item, slot, job, refine) in [
        (490906, 7, 4261, 12),
        (490822, 8, 4261, 12),
        (491122, 8, 4255, 13),
    ] {
        let piece = Equipment {
            slot,
            item: id(item),
            refine,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
        };
        assert!(
            p.validate_piece(&c.programs, player(job), &piece).is_ok(),
            "{item}: {:?}",
            p.validate_piece(&c.programs, player(job), &piece)
        );
    }
    // EP19 official event names the dark ice wand as A-grade-eligible.
    let wand = Equipment {
        slot: 4,
        item: id(550089),
        refine: 14,
        grade: 4,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    };
    assert!(p.validate_piece(&c.programs, player(4255), &wand).is_ok());
    for (item, slot, job) in [
        (490905, 7, 4255),
        (490961, 7, 4307),
        (491015, 7, 4257),
        (490893, 7, 4260),
        (490818, 8, 4255),
        (490958, 7, 4252),
    ] {
        let e = Equipment {
            slot,
            item: id(item),
            refine: 12,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
        };
        assert!(
            p.validate_piece(&c.programs, player(job), &e).is_ok(),
            "{item}: {:?}",
            p.validate_piece(&c.programs, player(job), &e)
        );
    }
    // Explicit own refine and grade source, including a refine condition
    // under the A-grade heading rather than a standalone refine line.
    for (item, slot, refine) in [(491123, 7, 14), (490976, 8, 12)] {
        let e = Equipment {
            slot,
            item: id(item),
            refine,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
        };
        assert!(
            p.validate_piece(&c.programs, player(4255), &e).is_ok(),
            "{item}: {:?}",
            p.validate_piece(&c.programs, player(4255), &e)
        );
    }
    for (item, slot, refine, grade) in [(470129, 6, 12, 4), (490704, 8, 12, 4)] {
        let e = Equipment {
            slot,
            item: id(item),
            refine,
            grade,
            cards: vec![None; 4],
            enchants: vec![None; 4],
        };
        assert!(p.validate_piece(&c.programs, player(4255), &e).is_err());
    }
    // Ordinary accessory and wrong projectile context do not inherit exemptions.
    let e = Equipment {
        slot: 8,
        item: id(490622),
        refine: 1,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    };
    assert!(p.validate_piece(&c.programs, player(4255), &e).is_err());
    assert!(p
        .equipment_candidate(player(4260), 110, &id(18000))
        .is_err());
    let rune = NonZeroU64::new(1260024).unwrap();
    assert_eq!(
        c.runes.display_names().get(&rune).map(String::as_str),
        Some("冰河武器")
    );
    assert_eq!(c.runes.limits()[&rune].maximum(), 6);
    assert!(c.programs.item_metadata(rune.get()).is_ok());
}

#[test]
fn ep19_explicit_grade_eligibility_for_official_event_weapons() {
    use ro_core::{
        aggregation::aggregate,
        core::io::official_placement::UnresolvedReason,
        effects::{DamageKind, Metric, SelectorKind},
        eval::{Context, ContextInputs},
        execute::ResolvedTarget,
        item_metadata::ItemField,
    };
    let c = catalog();
    let rules = &c.placements.catalog;
    // Exact independently recorded event list; any unresolved occupation remains
    // independently fail-closed, not inferred from positive grade eligibility.
    let ids = [
        500054, 500055, 510075, 510076, 520021, 530034, 540056, 550089, 550090, 560037, 570032,
        580033, 590047, 590048, 600030, 610041, 620019, 630019, 640034, 650028, 700059, 800015,
        810015, 820011, 830015, 840010,
    ];
    let profile: serde_json::Value =
        serde_json::from_str(include_str!("../data/json/placement_profiles.json")).unwrap();
    assert_eq!(profile["explicit_gradable_weapons"], serde_json::json!(ids));
    let mut unresolved = Vec::new();
    for item in ids {
        assert_eq!(
            c.programs
                .item_metadata(item)
                .unwrap()
                .value_or_zero(ItemField::WeaponLevel),
            5
        );
        let Some(player) = c
            .jobs
            .ids()
            .map(|job_id| Player {
                job_id,
                base_level: 275,
            })
            .find(|player| rules.equipment_candidate(*player, 4, &id(item)).is_ok())
        else {
            assert!(
                c.placements
                    .audit
                    .unresolved
                    .get(&UnresolvedReason::UnknownOccupation)
                    .is_some_and(|ids| ids.contains(&item)),
                "unclassified placement {item}"
            );
            unresolved.push(item);
            continue;
        };
        let requested = Equipment {
            slot: 4,
            item: id(item),
            refine: 12,
            grade: 4,
            cards: vec![None; 4],
            enchants: vec![None; 4],
        };
        let effective = rules.effective_piece(player, &requested).unwrap();
        assert_eq!((effective.refine, effective.grade), (12, 4), "item {item}");
    }
    println!("EP19 separate unresolved occupation cases: {unresolved:?}");
    // Verify the actual grade-aware attachment through normalized equipment,
    // source program execution and effect aggregation; not a private Build.
    let player = Player {
        job_id: 4307,
        base_level: 264,
    };
    let requested = Equipment {
        slot: 4,
        item: id(510076),
        refine: 12,
        grade: 4,
        cards: vec![None; 4],
        enchants: vec![None, Some(id(311458)), None, None],
    };
    let effective = rules.effective_piece(player, &requested).unwrap();
    assert!(rules
        .validate_piece(&c.programs, player, &effective)
        .is_ok());
    let result = c
        .programs
        .evaluate(
            &[effective],
            &ContextInputs::default(),
            &mut Context::default(),
            true,
        )
        .unwrap();
    let report = result
        .effects
        .invocations
        .iter()
        .position(|row| row.item == 311458)
        .unwrap();
    let totals = aggregate(&result.effects.reports[report..report + 1]).unwrap();
    let amount = |metric, target| {
        totals
            .totals
            .iter()
            .find(|row| row.key.metric == metric && row.key.target == target)
            .map(|row| row.exact.numerator())
            .unwrap_or(0)
    };
    for (param, expected) in [(200, 150), (140, 5), (243, 16), (237, 6), (238, 6)] {
        assert_eq!(
            amount(Metric::Parameter(param), ResolvedTarget::Global),
            expected
        );
    }
    for size in 0..=2 {
        assert_eq!(
            amount(
                Metric::Damage(DamageKind::Magical),
                ResolvedTarget::Selected(SelectorKind::Size, size)
            ),
            18
        );
    }
    assert_eq!(
        amount(
            Metric::Damage(DamageKind::Magical),
            ResolvedTarget::Selected(SelectorKind::Element, 10)
        ),
        18
    );
}
