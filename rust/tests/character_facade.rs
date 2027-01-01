use ro_core::{
    character::{CharacterError, CharacterRequest},
    core::io::runtime_catalog::RuntimeCatalog,
    loadout::SlotNote,
    stats::StatVector,
    status::PoolInput,
    Build, Equipment, Id, ItemId, SkillId,
};
use serde::Deserialize;
use std::{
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
#[derive(Deserialize)]
struct Fixture {
    schema_version: u32,
    frozen_sha: String,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Case {
    job: u32,
    equipment: Vec<(u16, NonZeroU64, u8, u8)>,
    skills: Vec<(NonZeroU32, u16)>,
    base: StatVector,
    base_level: u16,
    job_level: u16,
    hp: i128,
    sp: i128,
    expected: Expected,
}
#[derive(Deserialize)]
struct Expected {
    stats: Stats,
    hp: i128,
    sp: i128,
    hp_current: i128,
    sp_current: i128,
    aspd: f64,
    aps: f64,
    no_cast: i128,
}
#[derive(Deserialize)]
struct Stats {
    base: StatVector,
    job: StatVector,
    equip: StatVector,
    base_equip: StatVector,
    total: StatVector,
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
                .skills
                .iter()
                .map(|&(id, level)| (SkillId(Id::Official(id)), level))
                .collect(),
            target: None,
        }
    }
    fn request<'a>(&self, build: &'a Build) -> CharacterRequest<'a> {
        CharacterRequest {
            build,
            base_level: self.base_level,
            job_level: self.job_level,
            base_stats: self.base,
            include_job_bonus: true,
            hp: PoolInput {
                manual: self.hp,
                current_percent: 100,
            },
            sp: PoolInput {
                manual: self.sp,
                current_percent: 100,
            },
            use_logout_values: false,
            selected_buffs: &[],
            notes: &[],
            attack_selections: &[],
            dynamic_skills: &[],
            rune: None,
            target: None,
            traced: true,
        }
    }
}
fn fixture() -> Fixture {
    serde_json::from_str(include_str!("../fixtures/character_facade.json")).unwrap()
}

#[test]
fn frozen_character_build_effects_and_status() {
    let fixture = fixture();
    assert_eq!(fixture.schema_version, 1);
    assert_eq!(
        fixture.frozen_sha,
        "699d06cb35eac5f1b1651f56493b8877d01a3273"
    );
    assert_eq!(fixture.cases.len(), 6);
    for (index, case) in fixture.cases.iter().enumerate() {
        let build = case.build();
        let actual = RUNTIME
            .calculate_character(case.request(&build))
            .unwrap_or_else(|e| panic!("case {index}: {e}"));
        let expected = &case.expected;
        let stats = actual.effects.character.final_stats;
        for (name, left, right) in [
            ("base", stats.base, expected.stats.base),
            ("job", stats.job, expected.stats.job),
            ("equip", stats.equip, expected.stats.equip),
            ("base_equip", stats.base_equip, expected.stats.base_equip),
            ("total", stats.total, expected.stats.total),
        ] {
            assert_eq!(left, right, "case {index} {name}");
        }
        assert_eq!(actual.status.hp.maximum, expected.hp, "case {index} HP");
        assert_eq!(actual.status.sp.maximum, expected.sp, "case {index} SP");
        assert_eq!(
            actual.status.hp.current, expected.hp_current,
            "case {index} current HP"
        );
        assert_eq!(
            actual.status.sp.current, expected.sp_current,
            "case {index} current SP"
        );
        let aspd = actual.status.aspd.unwrap();
        assert!(
            (aspd.rounded - expected.aspd).abs() < 1e-9,
            "case {index} ASPD: {} != {}",
            aspd.rounded,
            expected.aspd
        );
        assert!(
            (aspd.attacks_per_second - expected.aps).abs() < 1e-9,
            "case {index} APS"
        );
        assert_eq!(
            actual.status.no_cast.score, expected.no_cast,
            "case {index} no-cast"
        );
    }
}

#[test]
fn reuse_removal_job_change_and_strict_boundary() {
    let fixture = fixture();
    let cases = &fixture.cases;
    let runtime = &*RUNTIME;
    let build = cases[0].build();
    let initial = runtime
        .calculate_character(cases[0].request(&build))
        .unwrap();
    let other = cases[4].build();
    let learned = runtime
        .calculate_character(cases[4].request(&other))
        .unwrap();
    assert_eq!(learned.enabled_skills.get(&43), Some(&5));
    let equipped = cases[1].build();
    let armed = runtime
        .calculate_character(cases[1].request(&equipped))
        .unwrap();
    assert_ne!(armed.hands.right, initial.hands.right);
    // Native serialization order must not change effect execution order.
    let mut two = cases[2].build();
    let before = runtime.calculate_character(cases[2].request(&two)).unwrap();
    two.equipment.reverse();
    let after = runtime.calculate_character(cases[2].request(&two)).unwrap();
    assert_eq!(before.effects.character, after.effects.character);
    assert_eq!(before.status, after.status);

    let rune = ro_core::rune_rules::RuneSelection {
        item: NonZeroU64::new(1260000).unwrap(),
        groups: 4,
        refine: 12,
    };
    let with_rune = runtime
        .calculate_character(CharacterRequest {
            rune: Some(rune),
            ..cases[0].request(&build)
        })
        .unwrap();
    assert_eq!(
        with_rune.rune_limit,
        Some(ro_core::rune_rules::RuneLimit::Official(4))
    );
    assert!(with_rune
        .effects
        .character
        .loadout
        .effects
        .invocations
        .iter()
        .any(|invocation| invocation.slot == 100 && invocation.item == 1260000));
    assert!(matches!(
        runtime.calculate_character(CharacterRequest {
            rune: Some(ro_core::rune_rules::RuneSelection { groups: 6, ..rune }),
            ..cases[0].request(&build)
        }),
        Err(CharacterError::Rune(_))
    ));
    let repeated = runtime
        .calculate_character(cases[0].request(&build))
        .unwrap();
    assert_eq!(initial.enabled_skills, repeated.enabled_skills);
    assert_eq!(initial.used_skills, repeated.used_skills);
    assert_eq!(initial.effects.character, repeated.effects.character);
    assert_eq!(initial.status, repeated.status);
    assert_eq!(repeated.rune_limit, None);

    let mut invalid = cases[0].build();
    invalid.skills = other.skills; // wrong occupation
    assert!(matches!(
        runtime.calculate_character(cases[0].request(&invalid)),
        Err(CharacterError::Skills(_))
    ));
    let mut invalid = cases[1].build();
    invalid.equipment[0].slot = 7; // illegal weapon slot
    assert!(matches!(
        runtime.calculate_character(cases[1].request(&invalid)),
        Err(CharacterError::Placement(_))
    ));
    let notes = [SlotNote {
        slot: 102,
        refine: 0,
        grade: 0,
        script: "EnableSkill(43,5)".into(),
    }];
    assert!(matches!(
        runtime.calculate_character(CharacterRequest {
            notes: &notes,
            ..cases[0].request(&build)
        }),
        Err(CharacterError::InvalidInput(_))
    ));
}

#[test]
fn survival_magnificat_is_selected_and_does_not_modify_combat_stats() {
    let cases = fixture().cases;
    let case = &cases[0];
    let build = case.build();
    let runtime = &*RUNTIME;
    let id = runtime
        .buffs
        .displays()
        .find(|b| b.skill_ids == [74])
        .unwrap()
        .id;
    let clean = runtime.calculate_character(case.request(&build)).unwrap();
    let active = runtime
        .calculate_character(CharacterRequest {
            selected_buffs: &[id],
            ..case.request(&build)
        })
        .unwrap();
    assert!(active.used_skills.contains(&74));
    assert_eq!(clean.status, active.status);
    assert_eq!(
        clean.effects.character.final_stats.total,
        active.effects.character.final_stats.total
    );
    let a = clean.survival.unwrap();
    let b = active.survival.unwrap();
    assert!(a.sp_tick.unwrap() > 0.0);
    assert_eq!(b.sp_tick.unwrap(), a.sp_tick.unwrap() * 2.0);
    assert_eq!(a.hp_tick, b.hp_tick);
    assert_eq!(a.sp_recovery_percent, b.sp_recovery_percent);
    assert_eq!(a.sp_potion_percent, b.sp_potion_percent);
}
