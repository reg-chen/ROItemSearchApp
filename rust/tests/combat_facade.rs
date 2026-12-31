use ro_core::{
    attack::BattleTarget,
    character::CharacterRequest,
    combat::{
        CombatRequest, CustomTarget, DamageModifiers, SkillUse, SkillWeights, TimingUnavailable,
    },
    damage::SpecialDamage,
    io::{
        project_json::BuildDetails, runtime_catalog::RuntimeCatalog,
        skill_timing_source::SkillTimingCatalog,
    },
    loadout::SlotNote,
    monster::Monster,
    skills::SkillIndex,
    special::{CharacterExtras, LegacyAttachmentState, PetSelection, SlotEnchantSelection},
    stats::StatVector,
    status::PoolInput,
    Build, Equipment, Id, ItemId, MonsterId, SkillId,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    num::{NonZeroU32, NonZeroU64},
    path::Path,
    sync::LazyLock,
};

static RUNTIME: LazyLock<RuntimeCatalog> = LazyLock::new(|| {
    RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap()
});
static FIXTURE: LazyLock<Fixture> =
    LazyLock::new(|| serde_json::from_str(include_str!("../fixtures/combat_facade.json")).unwrap());

#[derive(Deserialize)]
struct Fixture {
    schema_version: u32,
    frozen_sha: String,
    cases: Vec<Case>,
    delays: BTreeMap<u32, [Vec<u32>; 4]>,
    unresolved: Vec<String>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    job: u32,
    equipment: Vec<(u16, NonZeroU64, u8, u8)>,
    learned: Vec<(NonZeroU32, u16)>,
    base: StatVector,
    base_level: u16,
    job_level: u16,
    hp: i128,
    sp: i128,
    skill: NonZeroU32,
    level: u16,
    #[serde(default = "full")]
    hp_percent: i32,
    #[serde(default = "full")]
    sp_percent: i32,
    #[serde(default)]
    special: Option<SpecialDamage>,
    #[serde(default)]
    weights: BTreeMap<String, i128>,
    #[serde(default = "percent")]
    multiplier: f64,
    #[serde(default)]
    betel: f64,
    formula: Option<String>,
    element: Option<u32>,
    #[serde(default)]
    notes: Vec<(u16, String)>,
    target: TargetFixture,
    #[serde(default)]
    details: BuildDetails,
    expected: Value,
}
#[derive(Deserialize)]
struct TargetFixture {
    #[serde(flatten)]
    battle: BattleTarget,
    mdefc: f64,
}
fn full() -> i32 {
    100
}
fn percent() -> f64 {
    100.0
}

impl Case {
    fn build(&self) -> Build {
        Build {
            job_id: self.job,
            equipment: self
                .equipment
                .iter()
                .map(|&(slot, item, refine, grade)| Equipment {
                    slot,
                    item: ItemId(Id::Official(item)),
                    refine,
                    grade,
                    cards: vec![],
                    enchants: vec![],
                })
                .collect(),
            skills: self
                .learned
                .iter()
                .map(|&(id, level)| (SkillId(Id::Official(id)), level))
                .collect(),
            target: Some(MonsterId(Id::Custom(42))),
        }
    }
    fn skill(&self) -> SkillUse<'_> {
        SkillUse {
            id: SkillId(Id::Official(self.skill)),
            level: self.level,
            element_override: self.element,
            formula_override: self.formula.as_deref(),
            weights: SkillWeights {
                weapon: self.weights.get("weapon").copied().unwrap_or_default(),
                shield: self.weights.get("shield").copied().unwrap_or_default(),
                cart: self.weights.get("cart").copied().unwrap_or_default(),
            },
        }
    }
    fn request<'a>(&self, build: &'a Build, skills: &'a [SkillUse<'a>]) -> CombatRequest<'a> {
        CombatRequest {
            character: CharacterRequest {
                build,
                base_level: self.base_level,
                job_level: self.job_level,
                base_stats: self.base,
                include_job_bonus: true,
                hp: PoolInput {
                    manual: self.hp,
                    current_percent: self.hp_percent,
                },
                sp: PoolInput {
                    manual: self.sp,
                    current_percent: self.sp_percent,
                },
                use_logout_values: false,
                selected_buffs: &[],
                notes: &[],
                attack_selections: &[],
                dynamic_skills: &[],
                rune: None,
                target: None,
                traced: true,
            },
            custom_target: Some(CustomTarget {
                id: 42,
                battle: self.target.battle,
                mdefc: self.target.mdefc,
            }),
            skills,
            modifiers: DamageModifiers {
                multiplier_percent: self.multiplier,
                betelgeuse_reduction_percent: self.betel,
                special: self.special.unwrap_or_default(),
            },
        }
    }
}

// Compare every field and lane. Integer/floor outcomes must agree exactly;
// only floating pre-round values permit representational tolerance.
fn compare(a: &Value, b: &Value, path: &str, exact: bool) {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(
                a.keys().collect::<Vec<_>>(),
                b.keys().collect::<Vec<_>>(),
                "{path}: fields"
            );
            let rounded = a
                .get("operation")
                .and_then(Value::as_str)
                .map_or(exact, |op| !matches!(op, "add" | "subtract"));
            for key in a.keys() {
                compare(
                    &a[key],
                    &b[key],
                    &format!("{path}.{key}"),
                    matches!(key.as_str(), "after" | "max" | "min") && rounded,
                );
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}: length");
            for (i, (a, b)) in a.iter().zip(b).enumerate() {
                compare(a, b, &format!("{path}[{i}]"), exact);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if let (Some(x), Some(y)) = (a.as_i64(), b.as_i64()) {
                assert_eq!(x, y, "{path}");
            } else if exact || a.is_i64() {
                assert_eq!(x, y, "{path}");
            } else {
                assert!(
                    (x - y).abs() <= 1e-10_f64.max(y.abs() * 1e-12),
                    "{path}: {x} != {y}"
                );
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn all_official_timing_rows_match_frozen_data() {
    let fixture = &*FIXTURE;
    assert_eq!(fixture.schema_version, 1);
    assert_eq!(
        fixture.frozen_sha,
        "699d06cb35eac5f1b1651f56493b8877d01a3273"
    );
    let catalog = RUNTIME.skill_timing.as_ref().unwrap();
    assert_eq!(
        catalog.ids().collect::<Vec<_>>(),
        fixture.delays.keys().copied().collect::<Vec<_>>()
    );
    assert_eq!(catalog.unresolved_codes(), fixture.unresolved);
    for (&id, arrays) in &fixture.delays {
        let row = catalog.get(id).unwrap();
        assert_eq!(
            [
                row.fixed_ms,
                row.variable_ms,
                row.global_post_ms,
                row.cooldown_ms
            ],
            arrays.each_ref().map(Vec::as_slice),
            "skill {id}"
        );
    }
}

#[test]
fn timing_source_reports_missing_and_ambiguous_ids() {
    let skills =
        SkillIndex::read(b"ID,Code,Name,Slv,Calculation\n1,ONE,A,,\n2,TWO,B,,\n3,TWO,C,,\n")
            .unwrap();
    let catalog = SkillTimingCatalog::read("SKILL_DELAY_LIST = {[SKID.ONE] = {SkillCastFixedDelay = {500}},[SKID.TWO] = {},[SKID.UNKNOWN] = {}}", &skills).unwrap();
    assert_eq!(catalog.ids().collect::<Vec<_>>(), vec![1]);
    assert_eq!(catalog.get(1).unwrap().variable_ms, &[0]);
    assert_eq!(catalog.unresolved_codes(), &["TWO", "UNKNOWN"]);
    assert!(catalog.get(2).is_none());
    assert!(SkillTimingCatalog::read(
        "SKILL_DELAY_LIST = {[SKID.ONE] = {},[SKID.ONE] = {}}",
        &skills
    )
    .is_err());
}

#[test]
fn frozen_build_to_attack_damage_and_timing() {
    verify_combat_cases(&FIXTURE.cases);
}

#[derive(Deserialize)]
struct SpecialFixture {
    schema_version: u32,
    frozen_sha: String,
    cases: Vec<Case>,
}
static SPECIAL_FIXTURE: LazyLock<SpecialFixture> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../fixtures/special_inputs.json")).unwrap()
});

#[test]
fn frozen_special_inputs_to_damage_and_timing() {
    assert_eq!(SPECIAL_FIXTURE.schema_version, FIXTURE.schema_version);
    assert_eq!(SPECIAL_FIXTURE.frozen_sha, FIXTURE.frozen_sha);
    assert_eq!(SPECIAL_FIXTURE.cases.len(), 10);
    verify_combat_cases(&SPECIAL_FIXTURE.cases);
}

fn verify_combat_cases(cases: &[Case]) {
    for case in cases {
        let build = case.build();
        let skills = [case.skill()];
        let notes = case
            .notes
            .iter()
            .map(|(slot, script)| SlotNote {
                slot: *slot,
                refine: 0,
                grade: 0,
                script: script.clone(),
            })
            .collect::<Vec<_>>();
        let mut request = case.request(&build, &skills);
        request.character.notes = &notes;
        let extras = CharacterExtras::try_from(&case.details).unwrap();
        let result = RUNTIME
            .calculate_combat_with_extras(request, &extras, &RUNTIME.skill_rules)
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        let actual = &result.skills[0];
        let expected = &case.expected;
        for (key, value) in [
            ("inputs", json!(actual.inputs)),
            ("attack", json!(actual.attack)),
            ("segments", json!(actual.damage.raw_segments)),
            (
                "segment_inputs",
                json!(actual
                    .plan
                    .segments
                    .iter()
                    .map(|s| s.input)
                    .collect::<Vec<_>>()),
            ),
            ("total", json!(actual.damage.total_damage)),
            ("total_min", json!(actual.damage.total_damage_min)),
        ] {
            compare(
                &value,
                &case.expected[key],
                &format!("{}.{key}", case.name),
                false,
            );
        }
        let t = actual.timing.as_ref().unwrap();
        let e = &expected["timing"];
        assert_eq!(e["available"], true);
        let selected = &e["selected"];
        let modifiers = &e["modifiers"];
        let pairs = [
            (t.fixed.base_ms, &selected["fixed_raw_ms"]),
            (t.fixed.flat_delta_ms, &modifiers["equip_fixed_ms"]),
            (t.fixed.percent_delta, &modifiers["equip_fixed_percent"]),
            (t.fixed.final_ms, &selected["fixed_ms"]),
            (t.variable.base_ms, &selected["variable_raw_ms"]),
            (t.variable.base_stat, &modifiers["base_stat"]),
            (
                t.variable.equipment_percent_delta,
                &modifiers["equip_variable_percent"],
            ),
            (
                t.variable.skill_flat_delta_ms,
                &modifiers["selected_variable_cast_ms"],
            ),
            (t.variable.final_ms, &selected["variable_ms"]),
            (
                t.delays.global_post_base_ms,
                &selected["global_post_raw_ms"],
            ),
            (
                t.delays.global_post_percent_delta,
                &modifiers["equip_global_post_percent"],
            ),
            (t.delays.global_post_ms, &selected["global_post_ms"]),
            (t.delays.cooldown_base_ms, &selected["cooldown_raw_ms"]),
            (
                t.delays.cooldown_flat_delta_ms,
                &modifiers["equip_cooldown_ms"],
            ),
            (t.delays.cooldown_ms, &selected["cooldown_ms"]),
            (t.cast_total_ms, &e["desktop_runtime"]["cast_total_ms"]),
        ];
        for (index, (a, b)) in pairs.iter().enumerate() {
            compare(
                &json!(a),
                b,
                &format!("{}.timing[{index}]", case.name),
                false,
            );
        }
        // Intermediate quantities reconstructed from the frozen raw inputs,
        // never from the Rust final result.
        let number = |v: &Value| v.as_f64().unwrap();
        let global_multiplier = (100.0 + number(&modifiers["equip_global_post_percent"])) / 100.0;
        let derived = [
            (
                t.fixed.after_flat_ms,
                number(&selected["fixed_raw_ms"]) + number(&modifiers["equip_fixed_ms"]),
            ),
            (t.delays.global_post_multiplier, global_multiplier),
            (
                t.delays.global_post_before_clamp_ms,
                number(&selected["global_post_raw_ms"]) * global_multiplier,
            ),
            (
                t.delays.cooldown_before_clamp_ms,
                number(&selected["cooldown_raw_ms"]) + number(&modifiers["equip_cooldown_ms"]),
            ),
        ];
        for (i, (a, b)) in derived.into_iter().enumerate() {
            compare(
                &json!(a),
                &json!(b),
                &format!("{}.timing-derived[{i}]", case.name),
                false,
            );
        }
        assert!(
            (t.variable.stat_reduction_percent
                - modifiers["stat_cast_reduction_percent"].as_f64().unwrap())
            .abs()
                < 1e-6
        );

        if let Some(combos) = case.expected.get("combos") {
            assert_eq!(
                json!(result
                    .character
                    .effects
                    .character
                    .loadout
                    .effects
                    .invocations
                    .iter()
                    .filter(|i| i.combo)
                    .map(|i| i.item)
                    .collect::<Vec<_>>()),
                *combos,
                "{} combos",
                case.name
            );
            assert_eq!(
                result.character.status.hp.maximum,
                case.expected["hp"].as_i64().unwrap() as i128
            );
            assert_eq!(
                result.character.status.sp.maximum,
                case.expected["sp"].as_i64().unwrap() as i128
            );
            assert_eq!(result.character.special_effects.pet, extras.pet);
            for outcome in &result.character.special_effects.legacy_attachments {
                let expected = if case.name == "confirmed-missing-program" {
                    // M040 has since been independently confirmed as pure visual;
                    // the immutable fixture's numerical outputs remain unchanged.
                    LegacyAttachmentState::VisualOnly
                } else {
                    LegacyAttachmentState::Applied
                };
                assert_eq!(outcome.state, expected);
            }
        }
    }
}

#[test]
fn immutable_rule_overlay_and_multi_skill_request() {
    let case = &FIXTURE.cases[0];
    let build = case.build();
    let a = [case.skill()];
    let baseline = RUNTIME.calculate_combat(case.request(&build, &a)).unwrap();
    let baseline = &baseline.skills[0];
    let mut spec = RUNTIME.skill_rules.get(&a[0].id).unwrap().spec().clone();
    spec.formula = "10000".into();
    let custom = SkillId(Id::Custom(8));
    let overlay = RUNTIME
        .skill_rules
        .with_rule(custom.clone(), spec.clone())
        .unwrap();
    let skills = [
        case.skill(),
        SkillUse {
            id: custom.clone(),
            level: 1,
            element_override: None,
            formula_override: None,
            weights: SkillWeights::default(),
        },
    ];
    let multiple = RUNTIME
        .calculate_combat_with_rules(case.request(&build, &skills), &overlay)
        .unwrap();
    assert_eq!(multiple.skills[0].damage, baseline.damage);
    assert_eq!(multiple.skills[0].attack, baseline.attack);
    assert_eq!(
        multiple.skills[0].timing.as_ref().unwrap(),
        baseline.timing.as_ref().unwrap()
    );
    assert!(matches!(
        multiple.skills[1].timing,
        Err(TimingUnavailable::CustomSkill)
    ));
    assert_ne!(
        multiple.skills[1].damage.total_damage,
        baseline.damage.total_damage
    );
    let replaced = overlay.with_rule(a[0].id.clone(), spec).unwrap();
    assert_ne!(
        RUNTIME
            .calculate_combat_with_rules(case.request(&build, &skills), &replaced)
            .unwrap()
            .skills[0]
            .damage,
        baseline.damage
    );
    let removed = overlay.without_rule(&custom);
    assert!(RUNTIME
        .calculate_combat_with_rules(case.request(&build, &skills), &removed)
        .is_err());
    assert_eq!(
        RUNTIME
            .calculate_combat_with_rules(case.request(&build, &a), &removed)
            .unwrap()
            .skills[0]
            .damage,
        baseline.damage
    );
    use ro_core::combat::{ResolvedBattleTarget, ResolvedCombatRequest};
    use ro_core::core::calculation::comparison::{CombatComparison, DeltaAmount};
    let snapshot = RUNTIME.calculation_catalog();
    let direct = |skills, rules| {
        let input = case.request(&build, skills);
        let custom = input.custom_target.unwrap();
        snapshot.calculate_resolved_combat(
            ResolvedCombatRequest {
                character: input.character,
                target: ResolvedBattleTarget {
                    id: build.target.clone(),
                    battle: custom.battle,
                    mdefc: custom.mdefc,
                },
                skills,
                modifiers: input.modifiers,
            },
            &Default::default(),
            rules,
        )
    };
    // Two immutable rule snapshots share catalog data, not mutable request state.
    // Do not generate new Python samples for this identity/Context contract.
    let native = std::thread::scope(|scope| {
        let first = scope.spawn(|| direct(&a, &RUNTIME.skill_rules).unwrap());
        let second = scope.spawn(|| direct(&skills, &overlay).unwrap());
        let (one, two) = (first.join().unwrap(), second.join().unwrap());
        assert_eq!(one.skills[0].damage, two.skills[0].damage);
        assert_eq!(one.character.enabled_skills, two.character.enabled_skills);
        assert_eq!(one.character.used_skills, two.character.used_skills);
        let comparison = CombatComparison::between(&one, &two).unwrap();
        assert_eq!(
            comparison.damage[0].maximum.absolute,
            DeltaAmount::Integer(0)
        );
        assert_eq!(comparison.unpaired_damage.len(), 1);
        assert_eq!(
            comparison.unpaired_damage[0].current.as_ref().unwrap().0,
            custom
        );
        assert!(comparison.damage[0]
            .segments
            .iter()
            .all(|row| row.baseline.is_some() && row.current.is_some()));
        one
    });
    assert_eq!(native.skills[0].damage, baseline.damage);
    let status = direct(&[], &RUNTIME.skill_rules).unwrap();
    assert!(status.skills.is_empty());
    assert_eq!(status.character.status, native.character.status);
    let mut request = case.request(&build, &a);
    request.custom_target.as_mut().unwrap().id = 43;
    let issue = RUNTIME.calculate_combat(request).unwrap_err().issue();
    assert_eq!(issue.code, "target_identity_mismatch");
    assert_eq!(issue.location.field.as_deref(), Some("target"));
    assert!(issue.blocks_completion());
    let input = case.request(&build, &a);
    let custom = input.custom_target.unwrap();
    let mismatched = snapshot
        .calculate_resolved_combat(
            ResolvedCombatRequest {
                character: input.character,
                target: ResolvedBattleTarget {
                    id: None,
                    battle: custom.battle,
                    mdefc: custom.mdefc,
                },
                skills: &a,
                modifiers: input.modifiers,
            },
            &Default::default(),
            &RUNTIME.skill_rules,
        )
        .unwrap_err()
        .issue();
    assert_eq!(mismatched.code, "target_identity_mismatch");
}

#[test]
fn official_target_uses_same_numeric_path_and_checks_id() {
    let case = &FIXTURE.cases[0];
    let mut build = case.build();
    let skills = [case.skill()];
    let custom = RUNTIME
        .calculate_combat(case.request(&build, &skills))
        .unwrap();
    let t = case.target.battle;
    // Synthetic numeric target, paired with a mock official identifier to
    // verify the official-profile adapter (not a claim about a real monster).
    let monster = Monster {
        monster_id: 1,
        name: String::new(),
        level: 200,
        element_id: i64::from(t.element),
        element_lv: i64::from(t.element_level),
        size_id: i64::from(t.size),
        race_id: i64::from(t.race),
        class_id: i64::from(t.class),
        def_before: t.defc as i64,
        mdef_before: case.target.mdefc as i64,
        def_after: t.def as i64,
        mdef_after: t.mdef as i64,
        res: t.res as i64,
        mres: t.mres as i64,
        monster_f_atk: 0,
        monster_c_atk: Some(0),
        monster_base_atk: None,
        monster_f_matk: 0,
        monster_c_matk: Some(0),
        monster_base_matk: None,
        luck: (t.luk * 10.0) as i64,
        raw_luck: None,
        agility: None,
        flee: None,
    };
    build.target = monster.id();
    let mut request = case.request(&build, &skills);
    request.custom_target = None;
    request.character.target = Some(&monster);
    let official = RUNTIME.calculate_combat(request).unwrap();
    assert_eq!(official.skills[0].attack, custom.skills[0].attack);
    assert_eq!(official.skills[0].damage, custom.skills[0].damage);
    assert_eq!(
        official.skills[0].timing.as_ref().unwrap(),
        custom.skills[0].timing.as_ref().unwrap()
    );
    let mut optional = monster.clone();
    optional.monster_c_atk = None;
    optional.monster_c_matk = None;
    optional.monster_base_atk = Some(20_380);
    optional.monster_base_matk = Some(7_313);
    let mut request = case.request(&build, &skills);
    request.custom_target = None;
    request.character.target = Some(&optional);
    let partial = RUNTIME.calculate_combat(request).unwrap();
    assert_eq!(official.skills[0].damage, partial.skills[0].damage);
    assert_eq!(official.skills[0].attack, partial.skills[0].attack);
    build.target = Some(MonsterId(Id::Official(NonZeroU32::new(2).unwrap())));
    let mut request = case.request(&build, &skills);
    request.custom_target = None;
    request.character.target = Some(&monster);
    assert!(RUNTIME.calculate_combat(request).is_err());
}

#[test]
fn special_inputs_are_scoped_and_removable() {
    let case = SPECIAL_FIXTURE
        .cases
        .iter()
        .find(|c| c.name == "confirmed-exact-hat")
        .unwrap();
    let mut build = case.build();
    let skills = [case.skill()];
    let mut extras = CharacterExtras::try_from(&case.details).unwrap();
    let calc = |build: &Build, extras: &CharacterExtras| {
        RUNTIME.calculate_combat_with_extras(
            case.request(build, &skills),
            extras,
            &RUNTIME.skill_rules,
        )
    };
    let first = calc(&build, &extras).unwrap();
    assert!(first
        .character
        .special_effects
        .legacy_attachments
        .iter()
        .all(|s| s.state == LegacyAttachmentState::Applied));
    for selection in &extras.confirmed_legacy_attachments {
        assert_eq!(
            first
                .character
                .effects
                .character
                .loadout
                .effects
                .invocations
                .iter()
                .filter(|i| i.slot == selection.slot && i.item == selection.item.get())
                .count(),
            1
        );
    }
    // These previously confirmed attachments now have positive, shared
    // placement evidence. Native selection must give the same result without
    // legacy confirmation, and still reject a socket with no legal route.
    build.equipment[0].enchants.resize(4, None);
    for selected in &extras.confirmed_legacy_attachments {
        build.equipment[0].enchants[usize::from(selected.socket)] =
            Some(ItemId(Id::Official(selected.item)));
    }
    let native = calc(&build, &CharacterExtras::default()).unwrap();
    assert_eq!(native.skills[0].damage, first.skills[0].damage);
    assert_eq!(native.skills[0].attack, first.skills[0].attack);
    assert_eq!(
        native.character.effects.character.final_stats,
        first.character.effects.character.final_stats
    );
    for selected in &extras.confirmed_legacy_attachments {
        assert_eq!(
            native
                .character
                .effects
                .character
                .loadout
                .effects
                .invocations
                .iter()
                .filter(|i| i.slot == selected.slot && i.item == selected.item.get())
                .count(),
            1
        );
    }
    let selected = &extras.confirmed_legacy_attachments[0];
    build.equipment[0].enchants[usize::from(selected.socket)] = None;
    build.equipment[0].enchants[0] = Some(ItemId(Id::Official(selected.item)));
    assert!(calc(&build, &CharacterExtras::default()).is_err());
    build.equipment[0].enchants.clear();
    extras.confirmed_legacy_attachments[0].ledger_id.push('x');
    assert!(calc(&build, &extras).is_err());
    extras = CharacterExtras::try_from(&case.details).unwrap();
    build.equipment.clear();
    let dormant = calc(&build, &extras).unwrap();
    assert!(dormant
        .character
        .special_effects
        .legacy_attachments
        .iter()
        .all(|s| s.state == LegacyAttachmentState::DormantHost));
    assert_eq!(
        dormant.skills[0].damage,
        calc(&build, &CharacterExtras::default()).unwrap().skills[0].damage
    );
    build = case.build();
    extras
        .confirmed_legacy_attachments
        .push(extras.confirmed_legacy_attachments[0].clone());
    assert!(calc(&build, &extras).is_err());

    let pet = PetSelection {
        item: NonZeroU64::new(9134).unwrap(),
        intimacy: 4,
    };
    let extras = CharacterExtras {
        pet: Some(pet),
        ..Default::default()
    };
    let with_pet = calc(&build, &extras).unwrap();
    assert_eq!(with_pet.character.special_effects.pet, Some(pet));
    let plain = calc(&build, &CharacterExtras::default()).unwrap();
    assert!(!plain
        .character
        .effects
        .character
        .loadout
        .effects
        .invocations
        .iter()
        .any(|i| i.slot == 101));
    let mut invalid = extras.clone();
    invalid.pet.as_mut().unwrap().intimacy = 5;
    assert!(calc(&build, &invalid).is_err());
    invalid.pet = Some(PetSelection {
        item: NonZeroU64::new(19482).unwrap(),
        intimacy: 4,
    });
    assert!(calc(&build, &invalid).is_err());
    build.equipment.push(Equipment {
        slot: 101,
        item: ItemId(Id::Official(pet.item)),
        refine: 0,
        grade: 4,
        cards: vec![],
        enchants: vec![],
    });
    assert!(calc(&build, &CharacterExtras::default()).is_err());
}

#[test]
fn hostless_enchants_are_independent_and_do_not_fake_a_host() {
    let case = SPECIAL_FIXTURE
        .cases
        .iter()
        .find(|c| c.name == "hostless-anniversary-combo")
        .unwrap();
    let build = case.build();
    let skills = [case.skill()];
    let mut extras = CharacterExtras::try_from(&case.details).unwrap();
    let calc = |extras: &CharacterExtras| {
        RUNTIME.calculate_combat_with_extras(
            case.request(&build, &skills),
            extras,
            &RUNTIME.skill_rules,
        )
    };
    let first = calc(&extras).unwrap();
    let invocations = &first
        .character
        .effects
        .character
        .loadout
        .effects
        .invocations;
    assert_eq!(
        invocations
            .iter()
            .filter(|i| i.slot == 44 && !i.combo)
            .count(),
        2
    );
    assert!(!invocations
        .iter()
        .any(|i| i.slot == 44
            && matches!(i.position, ro_core::loadout::InvocationPosition::Equipment)));
    assert!(invocations.iter().any(|i| i.item == 2000004595 && i.combo));
    extras.slot_enchants.pop();
    let one = calc(&extras).unwrap();
    assert!(!one
        .character
        .effects
        .character
        .loadout
        .effects
        .invocations
        .iter()
        .any(|i| i.item == 2000004595));
    extras.slot_enchants.push(SlotEnchantSelection {
        slot: 44,
        socket: 0,
        item: NonZeroU64::new(313524).unwrap(),
    });
    assert!(calc(&extras).is_err());
    extras.slot_enchants[1].slot = 41;
    assert!(calc(&extras).is_err());
}

#[test]
fn native_project_adapter_uses_verified_combat_pipeline() {
    use ro_core::io::{
        adapters::project_calculation::{ProjectCalculationError, ProjectTargetSource},
        project_json::{Metadata, NativeProject, StoredEquipment, StoredId},
    };
    let stat_keys = [
        "str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt",
    ];
    for case in FIXTURE.cases.iter().chain(&SPECIAL_FIXTURE.cases) {
        let mut details: BuildDetails = case.details.clone();
        details.attack_skill = Some(StoredId::Official(u64::from(case.skill.get())));
        details.attack_level = Some(case.level);
        details.formula_override = case.formula.clone();
        details.slot_notes = case
            .notes
            .iter()
            .map(|(slot, script)| SlotNote {
                slot: *slot,
                refine: 0,
                grade: 0,
                script: script.clone(),
            })
            .collect();
        let target = case.target.battle;
        let mut combat=json!({"size":target.size,"element":target.element,"element_lv":target.element_level,
            "race":target.race,"class":target.class,"def":target.def,"defc":target.defc,"mdef":target.mdef,
            "res":target.res,"mres":target.mres,"mdefc":case.target.mdefc,"monster_luk":target.luk,
            "hp_percent":case.hp_percent,"sp_percent":case.sp_percent,"damage_multiplier_percent":case.multiplier,
            "betelgeuse_reduction_percent":case.betel,"skill_weights":case.weights,"special":case.special,
            "attack_element":case.element}).as_object().unwrap().clone();
        // An absent formula/element override is distinct from numeric zero.
        if case.element.is_none() {
            combat.remove("attack_element");
        }
        let mut stats: BTreeMap<String, i64> = stat_keys
            .iter()
            .zip(case.base.0)
            .map(|(key, v)| (key.to_string(), v as i64))
            .collect();
        stats.extend([
            ("base_level".into(), i64::from(case.base_level)),
            ("job_level".into(), i64::from(case.job_level)),
            ("mhp".into(), case.hp as i64),
            ("msp".into(), case.sp as i64),
        ]);
        let project = NativeProject {
            metadata: Metadata::default(),
            region: "TWRO".into(),
            job_id: case.job,
            stats,
            equipment: case
                .equipment
                .iter()
                .map(|&(slot, item, refine, grade)| StoredEquipment {
                    slot,
                    item: StoredId::Official(item.get()),
                    refine,
                    grade,
                    cards: vec![],
                    enchants: vec![],
                })
                .collect(),
            skills: case
                .learned
                .iter()
                .map(|&(id, lv)| (StoredId::Official(u64::from(id.get())), lv))
                .collect(),
            target: None,
            details,
            combat,
        };
        let result = RUNTIME
            .calculate_project(&project, None, &RUNTIME.skill_rules, true)
            .unwrap_or_else(|e| panic!("{}: {e}", case.name));
        assert_eq!(result.target_source, ProjectTargetSource::Manual);
        // Legacy monster_luk is not sufficient evidence of raw target LUK.
        assert!(result.calculation.critical_probability.is_err());
        if case.name == FIXTURE.cases[0].name {
            let mut with_evidence = project.clone();
            with_evidence.combat.insert("enemy_flee".into(), json!(210));
            with_evidence
                .combat
                .insert("enemy_required_cri".into(), json!(125));
            let updated = RUNTIME
                .calculate_project(&with_evidence, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(
                updated.calculation.normal_hit.as_ref().unwrap().flee,
                Some(210.0)
            );
            assert_eq!(
                updated
                    .calculation
                    .critical_probability
                    .as_ref()
                    .unwrap()
                    .required_cri,
                125.0
            );
            assert_eq!(
                updated.calculation.skills[0].damage,
                result.calculation.skills[0].damage
            );
            assert_eq!(updated.complete(), result.complete());
            let reread = NativeProject::decode(&with_evidence.encode().unwrap()).unwrap();
            assert_eq!(reread.combat["enemy_flee"], json!(210));
        }
        let k = &result.calculation.skills[0];
        for (key, value) in [
            ("inputs", json!(k.inputs)),
            ("attack", json!(k.attack)),
            ("segments", json!(k.damage.raw_segments)),
            (
                "segment_inputs",
                json!(k.plan.segments.iter().map(|s| s.input).collect::<Vec<_>>()),
            ),
            ("total", json!(k.damage.total_damage)),
            ("total_min", json!(k.damage.total_damage_min)),
        ] {
            compare(
                &value,
                &case.expected[key],
                &format!("native.{}.{key}", case.name),
                false,
            );
        }
        let reread = NativeProject::decode(&project.encode().unwrap()).unwrap();
        let again = RUNTIME
            .calculate_project(&reread, None, &RUNTIME.skill_rules, true)
            .unwrap();
        assert_eq!(json!(again.calculation.skills[0].attack), json!(k.attack));
        assert_eq!(
            again.calculation.character.armor_refinement,
            result.calculation.character.armor_refinement
        );
        if case.name == "confirmed-missing-program" {
            assert!(result.complete());
            assert!(result.diagnostics.iter().any(|d| matches!(d,
                ro_core::io::adapters::project_calculation::ProjectDiagnostic::VisualOnlyAttachment {
                    item: 314213, legacy_confirmed: true, ..
                }
            )));
        }

        if case.name == "magic-split" {
            // Official source placeholders are unavailable on both native
            // default-level selection and explicit multi-skill paths. A request
            // formula override alone cannot manufacture an authoritative max.
            let mut incomplete = project.clone();
            for skill in [116_u32, 2310, 2215] {
                let id = SkillId(Id::Official(NonZeroU32::new(skill).unwrap()));
                incomplete.details.attack_skill = Some(StoredId::Official(skill.into()));
                incomplete.details.attack_level = None;
                incomplete.details.formula_override = Some("123".into());
                let selections = [
                    ro_core::io::adapters::project_calculation::ProjectSkillSelection {
                        id: id.clone(),
                        level: 1,
                        element_override: None,
                    },
                ];
                for error in [
                    RUNTIME
                        .calculate_project(&incomplete, None, &RUNTIME.skill_rules, false)
                        .unwrap_err(),
                    RUNTIME
                        .calculate_project_with_skills(
                            &incomplete,
                            None,
                            &RUNTIME.skill_rules,
                            &selections,
                            false,
                        )
                        .unwrap_err(),
                ] {
                    assert!(
                        error.issues().iter().any(|issue| issue.code
                            == "incomplete_skill_rule_source"
                            && issue.blocks_completion()
                            && issue.location.skill_id.as_deref()
                                == Some(skill.to_string().as_str())),
                        "{error}"
                    );
                }
                let mut spec = RUNTIME.skill_rules.source_draft(&id).unwrap().clone();
                spec.max_level = 5;
                spec.formula = "100".into();
                let rules = RUNTIME.skill_rules.with_rule(id.clone(), spec).unwrap();
                incomplete.details.attack_level = Some(1);
                incomplete.details.formula_override = None;
                let evaluated = RUNTIME
                    .calculate_project(&incomplete, None, &rules, false)
                    .unwrap();
                assert_eq!(evaluated.calculation.skills[0].id, id);
                assert!(RUNTIME
                    .calculate_project(&incomplete, None, &RUNTIME.skill_rules, false)
                    .is_err());
            }
            // A legacy replay may observe the entire available skill list.
            // Evidence must come from the independent effect execution, not
            // the stored note, and an ordinary native learned selection
            // must never gain permission from an equipment grant.
            let mut observed = project.clone();
            observed.skills.push((StoredId::Official(1013), 1));
            assert!(matches!(
                RUNTIME.calculate_project(&observed, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::Combat(
                    ro_core::combat::CombatError::Character(
                        ro_core::character::CharacterError::Skills(_)
                    )
                ))
            ));
            observed.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(1013, 1)".into());
            let error = RUNTIME
                .calculate_project(&observed, None, &RUNTIME.skill_rules, false)
                .unwrap_err();
            assert!(
                matches!(error, ProjectCalculationError::UnverifiedLegacySkills(ref rows)
                if rows.len() == 1 && rows[0].id == 1013 && rows[0].granted == 0)
            );
            // The same legal evaluation now independently grants the skill.
            let weapon = observed.equipment.iter().find(|p| p.slot == 4).unwrap();
            observed.details.slot_notes.push(SlotNote {
                slot: 4,
                refine: weapon.refine,
                grade: weapon.grade,
                script: "EnableSkill(1013, 1)".into(),
            });
            let verified = RUNTIME
                .calculate_project(&observed, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(verified.calculation.character.enabled_skills[&1013], 1);
            assert!(verified.diagnostics.contains(
                &ro_core::io::adapters::project_calculation::ProjectDiagnostic::LegacySkillGrant {
                    id: 1013,
                    reported: 1,
                    granted: 1
                }
            ));
            // A changed note does not match the actual stored skill input.
            observed.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(1013, 2)".into());
            assert!(matches!(
                RUNTIME.calculate_project(&observed, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::Combat(
                    ro_core::combat::CombatError::Character(
                        ro_core::character::CharacterError::Skills(_)
                    )
                ))
            ));
            observed.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(1013, 1)".into());
            observed.details.slot_notes.clear();
            assert!(matches!(
                RUNTIME.calculate_project(&observed, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::UnverifiedLegacySkills(_))
            ));
            // A historic equipment-granted Cart Boost note may coexist
            // with a manually selected buff from a different profession.
            let buff = RUNTIME
                .buffs
                .displays()
                .find(|b| b.skill_ids.contains(&2478))
                .unwrap()
                .id;
            let mut manual = project.clone();
            manual.details.selected_buffs.push(buff);
            manual.details.legacy_buff_ids.push(118);
            let without_observation = RUNTIME
                .calculate_project(&manual, None, &RUNTIME.skill_rules, false)
                .unwrap();
            manual.skills.push((StoredId::Official(2478), 3));
            manual.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(2478, 3)".into());
            let with_observation = RUNTIME
                .calculate_project(&manual, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(
                with_observation.calculation.skills[0].damage.raw_segments,
                without_observation.calculation.skills[0]
                    .damage
                    .raw_segments
            );
            assert!(!with_observation
                .calculation
                .character
                .enabled_skills
                .contains_key(&2478));
            assert!(with_observation.diagnostics.contains(&ro_core::io::adapters::project_calculation::ProjectDiagnostic::LegacyBuffObservation { id: 2478, reported: 3 }));
            // Unchecking the buff never converts the old note into a learned skill.
            manual.details.selected_buffs.retain(|id| *id != buff);
            let unchecked = RUNTIME
                .calculate_project(&manual, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(
                unchecked.calculation.skills[0].damage.raw_segments,
                result.calculation.skills[0].damage.raw_segments
            );
            assert!(!unchecked
                .calculation
                .character
                .enabled_skills
                .contains_key(&2478));
            // Both the legacy checkbox and its normalized ID may be absent
            // after a gear change. The historical buff observation remains
            // inert, without rejecting otherwise valid character/damage work.
            manual.details.legacy_buff_ids.retain(|id| *id != 118);
            let inactive = RUNTIME
                .calculate_project(&manual, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(
                inactive.calculation.skills[0].damage.raw_segments,
                result.calculation.skills[0].damage.raw_segments
            );
            assert!(!inactive
                .calculation
                .character
                .enabled_skills
                .contains_key(&2478));
            assert!(inactive.diagnostics.contains(
                &ro_core::io::adapters::project_calculation::ProjectDiagnostic::InactiveLegacyBuffObservation {
                    id: 2478, reported: 3
                }
            ));
            // An out-of-range observed level still fails validation.
            manual.skills.last_mut().unwrap().1 = 6;
            manual.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(2478, 6)".into());
            assert!(matches!(
                RUNTIME.calculate_project(&manual, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::UnverifiedLegacySkills(_))
            ));
            // Known external observations are not player grants; a matching
            // preserved legacy note may coexist with the normal buff inputs.
            let mut external = project.clone();
            external.skills.push((StoredId::Official(5271), 5));
            external.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(5271, 5)".into());
            let external_result = RUNTIME
                .calculate_project(&external, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(
                external_result.calculation.skills[0].damage.raw_segments,
                result.calculation.skills[0].damage.raw_segments
            );
            assert!(!external_result
                .calculation
                .character
                .enabled_skills
                .contains_key(&5271));
            assert!(external_result.diagnostics.contains(
                &ro_core::io::adapters::project_calculation::ProjectDiagnostic::ExternalSkillObservation {
                    id:5271, reported:5, kind:ro_core::io::runtime_catalog::ExternalSkillKind::PartyEffect,
                }
            ));
            // A legitimate change in learned skill level does not undo the
            // exact legacy external observation. It also cannot grant an
            // edited external skill or alter unrelated Skill IDs.
            let mut edited = external.clone();
            edited
                .skills
                .iter_mut()
                .find(|(id, _)| *id == StoredId::Official(14))
                .unwrap()
                .1 = 4;
            let edited_result = RUNTIME
                .calculate_project(&edited, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert!(edited_result.diagnostics.contains(
                &ro_core::io::adapters::project_calculation::ProjectDiagnostic::ExternalSkillObservation {
                    id:5271, reported:5, kind:ro_core::io::runtime_catalog::ExternalSkillKind::PartyEffect,
                }
            ));
            assert!(!edited_result
                .calculation
                .character
                .enabled_skills
                .contains_key(&5271));
            external.details.legacy_skill_note = None;
            assert!(matches!(
                RUNTIME.calculate_project(&external, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::Combat(
                    ro_core::combat::CombatError::Character(
                        ro_core::character::CharacterError::Skills(_)
                    )
                ))
            ));
            external.skills.last_mut().unwrap().1 = 6;
            external.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(5271, 6)".into());
            assert!(matches!(
                RUNTIME.calculate_project(&external, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::UnverifiedLegacySkills(_))
            ));
            let mut zero = project.clone();
            zero.skills.push((StoredId::Official(5382), 0));
            zero.details.legacy_skill_note =
                Some("EnableSkill(14, 5)\nEnableSkill(5382, 0)".into());
            let zero_result = RUNTIME
                .calculate_project(&zero, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(
                zero_result.calculation.skills[0].damage.raw_segments,
                result.calculation.skills[0].damage.raw_segments
            );
            assert!(zero_result.diagnostics.contains(
                &ro_core::io::adapters::project_calculation::ProjectDiagnostic::LegacyZeroSkillObservation { id: 5382 }
            ));
            zero.details.legacy_skill_note = None;
            assert!(matches!(
                RUNTIME.calculate_project(&zero, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::Combat(
                    ro_core::combat::CombatError::Character(
                        ro_core::character::CharacterError::Skills(_)
                    )
                ))
            ));
            // A requested refinement on an empty slot is editor metadata,
            // not an equipped shield or a left-hand attack input.
            let mut preset = project.clone();
            preset
                .details
                .empty_slot_metadata
                .push(ro_core::io::project_json::StoredEmptySlot {
                    slot: 3,
                    refine: 10,
                    grade: 2,
                });
            let preset = RUNTIME
                .calculate_project(&preset, None, &RUNTIME.skill_rules, true)
                .unwrap();
            assert_eq!(preset.calculation.character.left_weapon.refine, 0);
            assert_eq!(json!(preset.calculation.skills[0].inputs), json!(k.inputs));
            assert_eq!(preset.calculation.skills[0].damage, k.damage);
            let mut bad = project.clone();
            bad.combat.insert("unknown_modifier".into(), json!(19));
            let err = RUNTIME
                .calculate_project(&bad, None, &RUNTIME.skill_rules, false)
                .unwrap_err();
            assert!(matches!(err, ProjectCalculationError::InvalidField(_)));
            let issues = err.issues();
            assert_eq!(issues[0].code, "invalid_project_field");
            assert!(issues[0]
                .location
                .field
                .as_ref()
                .unwrap()
                .contains("unknown_modifier"));
            let mut official = project.clone();
            official.target = Some(StoredId::Official(123));
            assert!(RUNTIME
                .calculate_project(&official, None, &RUNTIME.skill_rules, false)
                .is_err());
            official
                .combat
                .insert("monster".into(), json!({"monster_id":124}));
            assert!(RUNTIME
                .calculate_project(&official, None, &RUNTIME.skill_rules, false)
                .is_err());
            official.combat.insert(
                "monster".into(),
                json!({"monster_id":123,"monster_LUK":9999}),
            );
            let saved = RUNTIME
                .calculate_project(&official, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(saved.target_source, ProjectTargetSource::SavedOfficial(123));
            // Saved manual scenario values, not stale scaled snapshot LUK.
            assert_eq!(json!(saved.calculation.skills[0].inputs), json!(k.inputs));
            // The Python project/screenshot format also kept lookup metadata.
            // These optional fields must survive storage and have no effect
            // on the explicit scenario or its calculated damage.
            let mut legacy_snapshot = official.clone();
            let snapshot = legacy_snapshot
                .combat
                .get_mut("monster")
                .unwrap()
                .as_object_mut()
                .unwrap();
            snapshot.extend(
                json!({
                    "api_server": "twRO",
                    "api_language": "cn",
                    "sprite_url": "https://example.invalid/monster.png",
                    "monster_stats": {"AGI": "50", "LUK": "99"}
                })
                .as_object()
                .unwrap()
                .clone(),
            );
            let restored = NativeProject::decode(&legacy_snapshot.encode().unwrap()).unwrap();
            assert_eq!(restored.combat, legacy_snapshot.combat);
            let with_metadata = RUNTIME
                .calculate_project(&restored, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(with_metadata.target_source, saved.target_source);
            assert_eq!(
                json!(with_metadata.calculation.skills[0].inputs),
                json!(saved.calculation.skills[0].inputs)
            );
            assert_eq!(
                with_metadata.calculation.skills[0].damage,
                saved.calculation.skills[0].damage
            );
            legacy_snapshot
                .combat
                .get_mut("monster")
                .unwrap()
                .as_object_mut()
                .unwrap()
                .insert("unknown_field".into(), json!(1));
            assert!(matches!(
                RUNTIME.calculate_project(&legacy_snapshot, None, &RUNTIME.skill_rules, false),
                Err(ProjectCalculationError::InvalidField(_))
            ));

            let mut custom_target = project.clone();
            custom_target.target = Some(StoredId::Custom(
                "custom:0000000000000000000000000000002a".into(),
            ));
            let custom = RUNTIME
                .calculate_project(&custom_target, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(custom.target_source, ProjectTargetSource::Custom(42));
            assert_eq!(custom.calculation.skills[0].damage, k.damage);

            let mut custom_skill = project.clone();
            custom_skill.details.attack_skill = Some(StoredId::Custom(
                "custom:00000000000000000000000000000008".into(),
            ));
            let id = SkillId(Id::Custom(8));
            let mut spec = RUNTIME.skill_rules.get(&k.id).unwrap().spec().clone();
            spec.formula = "10000".into();
            let rules = RUNTIME.skill_rules.with_rule(id.clone(), spec).unwrap();
            assert!(RUNTIME
                .calculate_project(&custom_skill, None, &RUNTIME.skill_rules, false)
                .is_err());
            let custom = RUNTIME
                .calculate_project(&custom_skill, None, &rules, false)
                .unwrap();
            assert_eq!(custom.calculation.skills[0].id, id);
            assert!(matches!(
                custom.calculation.skills[0].timing,
                Err(TimingUnavailable::CustomSkill)
            ));
            assert_ne!(custom.calculation.skills[0].damage, k.damage);
            let unchanged = RUNTIME
                .calculate_project(&project, None, &rules, false)
                .unwrap();
            assert_eq!(unchanged.calculation.skills[0].damage, k.damage);

            let mut resolved = official.clone();
            for key in [
                "size",
                "element",
                "element_lv",
                "race",
                "class",
                "def",
                "defc",
                "res",
                "mdef",
                "mdefc",
                "mres",
                "monster_luk",
                "monster",
            ] {
                resolved.combat.remove(key);
            }
            let monster = Monster {
                monster_id: 123,
                name: String::new(),
                level: 200,
                element_id: i64::from(target.element),
                element_lv: i64::from(target.element_level),
                size_id: i64::from(target.size),
                race_id: i64::from(target.race),
                class_id: i64::from(target.class),
                def_before: target.defc as i64,
                mdef_before: case.target.mdefc as i64,
                def_after: target.def as i64,
                mdef_after: target.mdef as i64,
                res: target.res as i64,
                mres: target.mres as i64,
                monster_f_atk: 0,
                monster_c_atk: Some(0),
                monster_base_atk: None,
                monster_f_matk: 0,
                monster_c_matk: Some(0),
                monster_base_matk: None,
                luck: (target.luk * 10.0) as i64,
                raw_luck: None,
                agility: None,
                flee: None,
            };
            let actual = RUNTIME
                .calculate_project(&resolved, Some(&monster), &RUNTIME.skill_rules, false)
                .unwrap();
            assert_eq!(
                actual.target_source,
                ProjectTargetSource::ResolvedOfficial(123)
            );
            assert_eq!(actual.calculation.skills[0].damage, k.damage);

            let mut status_only = project.clone();
            status_only.details.attack_skill = None;
            status_only.details.attack_level = None;
            status_only.details.formula_override = None;
            let status = RUNTIME
                .calculate_project(&status_only, None, &RUNTIME.skill_rules, false)
                .unwrap();
            assert!(status.calculation.skills.is_empty());
            assert_eq!(
                status.calculation.character.status,
                result.calculation.character.status
            );
        }
    }
}

#[test]
fn mixed_segments_and_optional_accuracy_have_independent_request_state() {
    use ro_core::combat::{CombatScenario, ResolvedBattleTarget, ResolvedCombatRequest};
    use ro_core::core::calculation::accuracy::{
        EnemyCriticalRequirement, EnemyFlee, HitUnavailable,
    };
    use ro_core::damage::AttackKind;
    use ro_core::skill_rules::ComboRuleSpec;
    let case = &FIXTURE.cases[0];
    let build = case.build();
    let original = case.skill();
    let mut spec = RUNTIME
        .skill_rules
        .get(&original.id)
        .unwrap()
        .spec()
        .clone();
    spec.kind = AttackKind::Physical;
    spec.formula = "100".into();
    spec.hits = "2".into();
    spec.combo = Some(ComboRuleSpec {
        kind: Some(AttackKind::Magic),
        ranged: Some(false),
        critical_formula: None,
        special_atk_formula: None,
        formula: "200".into(),
        hits: "-3".into(),
        element: Some(3),
        special_formula: None,
    });
    let id = SkillId(Id::Custom(981));
    let rules = RUNTIME.skill_rules.with_rule(id.clone(), spec).unwrap();
    let mixed = || SkillUse {
        id: id.clone(),
        level: 1,
        element_override: Some(0),
        formula_override: None,
        weights: SkillWeights::default(),
    };
    let snapshot = RUNTIME.calculation_catalog();
    let evaluate = |skills, scenario: &CombatScenario| {
        let input = case.request(&build, skills);
        let target = input.custom_target.unwrap();
        snapshot
            .calculate_resolved_combat_with_scenario(
                ResolvedCombatRequest {
                    character: input.character,
                    target: ResolvedBattleTarget {
                        id: build.target.clone(),
                        battle: target.battle,
                        mdefc: target.mdefc,
                    },
                    skills,
                    modifiers: input.modifiers,
                },
                &Default::default(),
                &rules,
                scenario,
            )
            .unwrap()
    };
    let scenario = CombatScenario {
        enemy_flee: Some(EnemyFlee::Explicit { flee: 300. }),
        enemy_critical_requirement: Some(EnemyCriticalRequirement::Explicit { required_cri: 130. }),
        ..Default::default()
    };
    let a = [mixed()];
    let one = evaluate(&a, &scenario);
    let b = [case.skill(), mixed()];
    let batch = evaluate(&b, &scenario);
    assert_eq!(one.skills[0].damage, batch.skills[1].damage);
    assert_eq!(one.skills[0].damage.raw_segments.len(), 3);
    assert_eq!(one.skills[0].damage.display_indices, vec![0, 1, 2]);
    assert_eq!(one.skills[0].damage.raw_segments[2].times, 3);
    assert!(one.normal_hit.is_ok());
    assert_eq!(
        one.critical_probability.as_ref().unwrap().required_cri,
        130.
    );
    let absent = evaluate(&a, &CombatScenario::default());
    assert_eq!(absent.skills[0].damage, one.skills[0].damage);
    assert_eq!(absent.normal_hit, Err(HitUnavailable::MissingEnemyFlee));
    assert_eq!(
        absent.critical_probability,
        Err(HitUnavailable::MissingEnemyCriticalRequirement)
    );
    assert_eq!(absent.raw_cri, one.raw_cri);
    assert_eq!(
        one.skills[0].segment_critical_probability,
        batch.skills[1].segment_critical_probability
    );

    // Official selected-skill probabilities are separate from the damage
    // critical coefficient and independent of the other skills in the batch.
    let sharp = || SkillUse {
        id: SkillId(Id::Official(NonZeroU32::new(382).unwrap())),
        level: 1,
        element_override: Some(0),
        formula_override: None,
        weights: SkillWeights::default(),
    };
    let sharp_selections = [sharp()];
    let mixed_selections = [mixed(), sharp()];
    let sharp_only = evaluate(&sharp_selections, &scenario);
    let sharp_batch = evaluate(&mixed_selections, &scenario);
    let sharp_rate = &sharp_only.skills[0].segment_critical_probability;
    assert_eq!(
        sharp_rate,
        &sharp_batch.skills[1].segment_critical_probability
    );
    assert_eq!(sharp_only.skills[0].damage, sharp_batch.skills[1].damage);
    assert_eq!(
        sharp_rate[0].as_ref().unwrap().probability.required_cri,
        80.
    );
    let sharp_unknown = evaluate(&sharp_selections, &CombatScenario::default());
    assert_eq!(sharp_unknown.skills[0].damage, sharp_only.skills[0].damage);
    assert_eq!(
        sharp_unknown.skills[0].segment_critical_probability[0],
        Err(HitUnavailable::MissingEnemyCriticalRequirement)
    );
    assert!(absent
        .capability_issues()
        .iter()
        .any(|issue| issue.code == "missing_enemy_flee" && !issue.blocks_completion()));
}

#[test]
fn native_force_flag_preserves_pipeline_and_reports_actual_violations() {
    use ro_core::io::project_json::{Metadata, NativeProject, StoredEquipment, StoredId};
    use ro_core::legality::PlacementMode;
    let piece = |slot, id| StoredEquipment {
        slot,
        item: StoredId::Official(id),
        refine: 0,
        grade: 0,
        cards: vec![None; 4],
        enchants: vec![None; 4],
    };
    let mut project = NativeProject {
        metadata: Metadata::default(),
        region: "TWRO".into(),
        job_id: 4255,
        stats: [
            ("base_level", 260),
            ("job_level", 60),
            ("str", 1),
            ("agi", 1),
            ("vit", 1),
            ("int", 1),
            ("dex", 1),
            ("luk", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect(),
        equipment: vec![piece(7, 490508), piece(8, 490976), piece(3, 460020)],
        skills: vec![],
        target: None,
        details: BuildDetails::default(),
        combat: Default::default(),
    };
    let calc = |p: &NativeProject| RUNTIME.calculate_project(p, None, &RUNTIME.skill_rules, true);
    let legal = calc(&project).unwrap();
    project
        .combat
        .insert("editor_force_search".into(), json!(true));
    let legal_forced = calc(&project).unwrap();
    let a = &legal.calculation.character;
    let b = &legal_forced.calculation.character;
    assert_eq!(a.status, b.status);
    assert_eq!(a.effects.character.loadout, b.effects.character.loadout);
    assert_eq!(b.special_effects.placement_mode, PlacementMode::Forced);
    assert!(b.special_effects.forced_placement_violations.is_empty());
    let sources = RUNTIME.active_set_sources(b);
    let set = sources
        .iter()
        .find(|s| s.source.id == "2000004883")
        .unwrap();
    assert!(set.source.source_complete && set.source.all_members_present);
    assert_eq!(set.source.members.len(), 2);
    assert!(set.source.name.as_deref().unwrap().contains("凱渥寶樂格"));
    assert!(!set.source.raw_program.is_empty());
    assert!(b.effects.character.loadout.effects.invocations[set.invocation_index].combo);

    // The same program/effect pass executes the hypothetical host/card/enchant.
    project.equipment[2].slot = 2;
    project.equipment[2].cards[1] = Some(StoredId::Official(4005));
    project.equipment[2].enchants[0] = Some(StoredId::Official(310853));
    let forced = calc(&project).unwrap();
    let character = &forced.calculation.character;
    for item in [460020, 4005, 310853] {
        assert!(character
            .effects
            .character
            .loadout
            .effects
            .invocations
            .iter()
            .any(|inv| inv.slot == 2 && inv.item == item && !inv.combo));
    }
    let issues = forced.issues();
    for code in [
        "wrong_equipment_slot",
        "wrong_card_target",
        "wrong_socket",
        "unverified_enchant",
    ] {
        assert!(
            issues.iter().any(|i| i.code == code
                && i.impact == ro_core::core::calculation::diagnostics::Impact::None),
            "{code}: {issues:?}"
        );
    }
    project
        .combat
        .insert("editor_force_search".into(), json!(false));
    assert!(calc(&project).is_err());
    project
        .combat
        .insert("editor_force_search".into(), json!(true));
    project.equipment[2].enchants[0] = Some(StoredId::Official(999_999_999));
    assert!(calc(&project).is_err());
}

#[test]
fn detached_attachments_execute_without_body_and_roundtrip_without_duplication() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use ro_core::io::{
        png::{embed_project_png, read_project_png},
        project_json::{
            Metadata, NativeProject, StoredDetachedAttachment, StoredEmptySlot, StoredEquipment,
            StoredId,
        },
    };
    use ro_core::legality::Attachment;
    use ro_core::loadout::InvocationPosition;
    let mut project = NativeProject {
        metadata: Metadata::default(),
        region: "TWRO".into(),
        job_id: 4255,
        stats: [
            ("base_level", 260),
            ("job_level", 60),
            ("str", 1),
            ("agi", 1),
            ("vit", 1),
            ("int", 1),
            ("dex", 1),
            ("luk", 1),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect(),
        equipment: vec![],
        skills: vec![],
        target: None,
        details: BuildDetails::default(),
        combat: Default::default(),
    };
    project
        .combat
        .insert("editor_force_search".into(), json!(true));
    let calc = |p: &NativeProject| RUNTIME.calculate_project(p, None, &RUNTIME.skill_rules, true);
    let blank = calc(&project).unwrap();
    let mut host = StoredEquipment {
        slot: 4,
        item: StoredId::Official(640034),
        refine: 12,
        grade: 0,
        cards: vec![Some(StoredId::Official(4005)), None, None, None],
        enchants: vec![None, None, None, Some(StoredId::Official(310853))],
    };
    project.equipment.push(host.clone());
    let equipped = calc(&project).unwrap();
    assert_ne!(
        equipped.calculation.character.right_weapon,
        blank.calculation.character.right_weapon
    );
    // Simulate removing the body but retaining the draft sockets and enhancement preference.
    project.equipment.clear();
    project.details.empty_slot_metadata.push(StoredEmptySlot {
        slot: 4,
        refine: 12,
        grade: 4,
    });
    let entries = StoredDetachedAttachment::from_sockets(4, &host.cards, &host.enchants).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].kind, Attachment::Card);
    assert_eq!(entries[1].kind, Attachment::Enchant);
    for entry in &entries {
        project.details.detached_attachments = vec![entry.clone()];
        let result = calc(&project).unwrap();
        let chara = &result.calculation.character;
        let pass = &chara.effects.character.loadout.effects;
        assert_eq!(pass.invocations.len(), 1);
        assert_eq!(
            pass.invocations[0].item.to_string(),
            match &entry.item {
                StoredId::Official(id) => id.to_string(),
                _ => unreachable!(),
            }
        );
        assert!(!pass.reports[0].events.is_empty());
        assert!(pass.reports[0].diagnostics.is_empty());
        assert_eq!(chara.right_weapon, blank.calculation.character.right_weapon);
        assert_eq!(chara.hands, blank.calculation.character.hands);
        assert_eq!(
            chara.armor_refinement,
            blank.calculation.character.armor_refinement
        );
        assert!(result
            .issues()
            .iter()
            .any(|i| i.code == "attachment_without_host" && !i.blocks_completion()));
    }
    project.details.detached_attachments = entries;
    let result = calc(&project).unwrap();
    let chara = &result.calculation.character;
    let pass = &chara.effects.character.loadout.effects;
    assert_eq!(pass.invocations.len(), 2);
    for (id, position) in [
        (4005, InvocationPosition::Card(0)),
        (310853, InvocationPosition::Enchant(3)),
    ] {
        let index = pass
            .invocations
            .iter()
            .position(|i| i.item == id && i.position == position)
            .unwrap();
        let original = &equipped
            .calculation
            .character
            .effects
            .character
            .loadout
            .effects;
        let with_body = original
            .invocations
            .iter()
            .position(|i| i.item == id && i.position == position)
            .unwrap();
        assert_eq!(
            pass.reports[index].events,
            original.reports[with_body].events
        );
    }
    assert!(result.effective_equipment.is_empty());
    assert!(RUNTIME.active_set_sources(chara).is_empty());

    let mut noted = project.clone();
    noted.details.slot_notes.push(SlotNote {
        slot: 4,
        refine: 12,
        grade: 4,
        script: "AddExtParam(0, 51, GetRefineLevel(GetLocation()))".into(),
    });
    let noted_result = calc(&noted).unwrap();
    noted.details.slot_notes[0].refine = 0;
    noted.details.slot_notes[0].grade = 0;
    let zero_note = calc(&noted).unwrap();
    assert_eq!(
        noted_result.calculation.character.right_weapon,
        blank.calculation.character.right_weapon
    );
    assert_eq!(
        noted_result
            .calculation
            .character
            .effects
            .auxiliary
            .slot_reports,
        zero_note
            .calculation
            .character
            .effects
            .auxiliary
            .slot_reports
    );
    let mut triggered = project.clone();
    triggered.details.detached_attachments[0].item = StoredId::Official(4411);
    let mut extras = CharacterExtras::try_from(&triggered.details).unwrap();
    extras.placement_mode = ro_core::legality::PlacementMode::Forced;
    let player = ro_core::legality::Player {
        job_id: 4255,
        base_level: 260,
    };
    let catalog = RUNTIME.calculation_catalog();
    let choices = catalog
        .inspect_attack_triggers(player, &[], &extras, &[])
        .unwrap();
    let trigger = choices
        .into_iter()
        .find(|s| {
            s.slot == 4
                && RUNTIME
                    .attacks
                    .display(s.rule)
                    .is_some_and(|row| row.item_id == 4411)
        })
        .unwrap();
    catalog
        .inspect_attack_triggers(player, &[], &extras, &[trigger])
        .unwrap();
    assert!(catalog
        .inspect_attack_triggers(player, &[], &extras, &[trigger, trigger])
        .is_err());
    triggered.details.attack_selections.push(trigger);
    let triggered_result = calc(&triggered).unwrap();
    assert!(triggered_result
        .calculation
        .character
        .effects
        .auxiliary
        .slot_reports
        .iter()
        .any(|r| !r.events.is_empty() && r.diagnostics.is_empty()));

    let mut duplicated = project.clone();
    duplicated
        .details
        .detached_attachments
        .push(duplicated.details.detached_attachments[0].clone());
    assert!(duplicated.validate().is_err());
    let mut invalid = project.clone();
    invalid.details.detached_attachments[0].item = StoredId::Official(999_999_999);
    assert!(calc(&invalid).is_err());

    let encoded = project.encode().unwrap();
    let mut decoded = NativeProject::decode(&encoded).unwrap();
    assert_eq!(decoded, project);
    let cover = STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
    let png = embed_project_png(&cover, &serde_json::to_value(&decoded).unwrap()).unwrap();
    let png_project: NativeProject =
        serde_json::from_value(read_project_png(&png).unwrap()).unwrap();
    assert_eq!(png_project, decoded);
    assert_eq!(
        calc(&png_project)
            .unwrap()
            .calculation
            .character
            .effects
            .character
            .loadout,
        chara.effects.character.loadout
    );

    decoded
        .combat
        .insert("editor_force_search".into(), json!(false));
    assert!(decoded.encode().is_ok()); // toggling mode must not erase the selected IDs
    let error = calc(&decoded).unwrap_err();
    assert!(error
        .issues()
        .iter()
        .any(|i| i.code == "attachment_without_host" && i.blocks_completion()));
    decoded
        .combat
        .insert("editor_force_search".into(), json!(true));
    assert!(calc(&decoded).is_ok());

    // A duplicate record with a body (even a free socket) is rejected.
    decoded.details.empty_slot_metadata.clear();
    decoded.equipment.push(host.clone());
    assert!(decoded.validate().is_err());
    decoded.equipment.clear();
    let before = decoded.details.clone();
    assert!(decoded.details.reattach_to(&mut host).is_err());
    assert_eq!(decoded.details, before);
    host.cards.fill(None);
    host.enchants.fill(None);
    decoded.details.reattach_to(&mut host).unwrap();
    assert!(decoded.details.detached_attachments.is_empty());
    decoded.equipment.push(host);
    let restored = calc(&decoded).unwrap();
    assert_eq!(
        restored.calculation.character.status,
        equipped.calculation.character.status
    );
    assert_eq!(
        restored.calculation.character.effects.character.loadout,
        equipped.calculation.character.effects.character.loadout
    );
}
