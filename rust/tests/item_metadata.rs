use ro_core::eval::{Context, ContextInputs};
use ro_core::item_metadata::{Declaration, ItemField, ItemKind, ItemMetadata, MetadataProblem};
use ro_core::loadout::LoadoutCatalog;
use ro_core::stats::{CharacterStatInputs, JobCatalog, Stat, StatVector};
use ro_core::{Equipment, Id, ItemId};
use std::collections::HashMap;
use std::num::NonZeroU64;

#[test]
fn type_stat_positions_and_missing_values_have_one_meaning() {
    let meta =
        ItemMetadata::parse("Type = \"Mweapon\"\nStat = {4,,120,30,5,6,7,8,9,10,5}").unwrap();
    assert_eq!(meta.kind, ItemKind::MeleeWeapon);
    assert_eq!(meta.stats.as_ref().unwrap().line, 2);
    assert_eq!(meta.stats.as_ref().unwrap().values[1], None);
    assert_eq!(meta.value(ItemField::WeaponClass), None);
    assert_eq!(meta.value(ItemField::WeaponAtk), Some(120));
    assert_eq!(meta.value(ItemField::WeaponMatk), Some(30));
    assert_eq!(meta.value(ItemField::WeaponLevel), Some(5));
    assert_eq!(meta.static_stats().values.get(Stat::Str), 5);
    assert_eq!(meta.static_stats().values.get(Stat::Agi), 9);

    let no_type = ItemMetadata::parse("Stat = {7,8,,10,0,0,0,0,0,0,2}").unwrap();
    assert_eq!(no_type.kind, ItemKind::Unspecified);
    assert_eq!(no_type.static_stats().values.get(Stat::Str), 8);
    assert_eq!(no_type.static_stats().values.get(Stat::Vit), 10);
    assert_eq!(no_type.value(ItemField::ArmorLevel), None);
    let zero = ItemMetadata::parse("Type = \"armor\", Stat = {0}").unwrap();
    assert_eq!(zero.value(ItemField::Defense), Some(0));
    assert_eq!(zero.value(ItemField::ArmorLevel), None);
    assert_eq!(ItemMetadata::parse("Type = \"armor\"").unwrap().stats, None);
    assert_eq!(
        ItemMetadata::parse("Stat = {}")
            .unwrap()
            .stats
            .unwrap()
            .values
            .len(),
        0
    );
    let ammo = ItemMetadata::parse("Type = \"ammo\", Stat = {2,31}").unwrap();
    assert_eq!(ammo.value(ItemField::ProjectileElement), Some(2));
    assert_eq!(ammo.value(ItemField::AmmoAtk), Some(31));
    assert_eq!(ammo.static_stats().values, StatVector::default());
}

#[test]
fn malformed_or_duplicate_declarations_are_reported_by_field() {
    let error = ItemMetadata::parse("Type = \"armor\"\nStat = {0,bad,2}").unwrap_err();
    assert_eq!(error.field, Declaration::Stat);
    assert_eq!(error.line, 2);
    assert_eq!(
        error.problem,
        MetadataProblem::InvalidValue {
            index: 1,
            token: "bad".into()
        }
    );
    let error = ItemMetadata::parse("Stat = {0,1").unwrap_err();
    assert_eq!(error.problem, MetadataProblem::Malformed);
    let error = ItemMetadata::parse("Type = armor").unwrap_err();
    assert_eq!(error.field, Declaration::Type);
    let error = ItemMetadata::parse("Stat = {0,1}\nStat = {0,2}").unwrap_err();
    assert_eq!(error.problem, MetadataProblem::Duplicate);
    assert_eq!(error.line, 2);
}

fn piece(id: u64, cards: Vec<Option<ItemId>>) -> Equipment {
    Equipment {
        slot: 4,
        item: ItemId(Id::Official(NonZeroU64::new(id).unwrap())),
        refine: 0,
        grade: 0,
        cards,
        enchants: vec![],
    }
}

#[test]
fn both_loadout_paths_reject_bad_metadata_from_the_same_catalog() {
    let catalog = LoadoutCatalog::read(&HashMap::from([
        (1, "Type = \"armor\", Stat = {0,broken,2}".into()),
        (
            2,
            "Type = \"Mweapon\", Stat = {4,,120,30,5,6,7,8,9,10,5}".into(),
        ),
    ]))
    .unwrap();
    let jobs = JobCatalog::read(include_str!("../data/json/jobs.json")).unwrap();
    let inputs = CharacterStatInputs {
        job_id: 0,
        base: StatVector::default(),
        include_job_bonus: false,
    };
    let invalid = [piece(1, vec![])];
    let initial = catalog
        .initial_character_stats(&invalid, inputs, &jobs)
        .unwrap_err();
    let raw = catalog
        .evaluate(
            &invalid,
            &ContextInputs::default(),
            &mut Context::default(),
            true,
        )
        .unwrap_err();
    assert_eq!(initial, raw);
    assert!(raw.contains("item 1"));
    let mut context = Context::default();
    let valid = [piece(2, vec![])];
    catalog
        .evaluate_character_stats(
            &valid,
            inputs,
            &jobs,
            &ContextInputs::default(),
            &mut context,
            true,
        )
        .unwrap();
    assert_eq!(context.weapon_levels[&4], 5);
    assert_eq!(context.weapon_classes[&4], 0);
    assert_eq!(context.weapon_atk[&4], 120);
    assert_eq!(context.weapon_matk[&4], 30);
    let attached = [piece(2, vec![Some(ItemId(Id::Official(NonZeroU64::MIN)))])];
    assert_eq!(
        catalog
            .evaluate(&attached, &ContextInputs::default(), &mut context, true)
            .unwrap_err(),
        raw
    );
}
