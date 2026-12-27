use ro_core::triggers::{Catalog, Effect, Loadout, Term};
use std::collections::HashSet;

fn catalog() -> Catalog {
    let data = include_str!("../../data/USER_SkillTriggers.lua");
    Catalog::parse(data).unwrap()
}

#[test]
fn frozen_catalog() {
    let catalog = catalog();
    assert_eq!(catalog.rules.len(), 83);
    assert!(!catalog.bindings.is_empty());
    let mut state = Loadout::default();
    state.items.insert(400991, (12, 4));
    state.items.insert(550177, (12, 4));
    let checked = HashSet::from([String::from("HN_RULEBREAK")]);
    assert_eq!(catalog.active(&state, &HashSet::new()).count(), 0);
    {
        let mut matches = catalog.active(&state, &checked);
        let (rule, partner) = matches.next().unwrap();
        assert!(matches.next().is_none());
        assert_eq!(partner, 12);
        let effect = &rule.effects[0];
        assert_eq!(effect.opcode, "AddDamage_SKID");
        assert_eq!(effect.selectors, [1, 5227]);
        assert_eq!(effect.amount, [vec![Term::Constant(7), Term::Weapon]]);
    }
    state.items.insert(550177, (11, 4));
    assert_eq!(catalog.active(&state, &checked).count(), 0);
    state.items.insert(550177, (12, 3));
    assert_eq!(catalog.active(&state, &checked).count(), 0);
}

#[test]
fn learned_threshold_and_required_refine() {
    let catalog = catalog();
    let rule = catalog
        .rules
        .iter()
        .find(|r| r.item.get() == 400980)
        .unwrap();
    let mut state = Loadout::default();
    state.items.insert(400980, (12, 4));
    state.items.insert(510192, (12, 4));
    state.learned.insert(6515, 4);
    assert_eq!(rule.partner_refine(&state), None);
    state.learned.insert(6515, 5);
    assert_eq!(rule.partner_refine(&state), Some(12));

    let pair = catalog
        .rules
        .iter()
        .find(|r| r.item.get() == 630006)
        .unwrap();
    state.items.insert(630006, (11, 0));
    assert_eq!(pair.partner_refine(&state), None);
    state.items.insert(450145, (11, 0));
    assert_eq!(pair.partner_refine(&state), Some(11));
}

#[test]
fn reject_executable_or_unknown_input() {
    assert!(Catalog::parse("Bindings = {} Triggers = { run() }").is_err());
    assert!(Effect::parse("Magicimmune(1,2)").is_err());
    assert!(Effect::parse("Magicimmune({unknown})").is_err());
    assert!(Effect::parse("Other(1)").is_err());
}
