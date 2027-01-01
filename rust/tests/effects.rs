use ro_core::effects::{
    lower_equipment, Action, DamageKind, Direction, Flag, Instruction, MappedCall, Metric, Pool,
    SelectorKind, SelectorValue, Sign, Target, Unit,
};
use ro_core::script::{parse_lines, Call, Expr, Statement};
use serde::Deserialize;
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Case {
    call: String,
    metric: String,
    target: String,
    direction: String,
    unit: String,
    sign: String,
    amount: String,
}

#[test]
fn compare_semantic_reference_cases() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("../fixtures/effects.json")).unwrap();
    assert!(cases.len() >= 28);
    for case in cases {
        let call = Call::parse(&case.call).unwrap();
        let mapped = MappedCall::lower(call.clone()).unwrap();
        assert_eq!(mapped.call, call);
        let [Action::Modify(modifier)] = mapped.actions.as_slice() else {
            panic!("expected a single numeric modifier: {}", case.call);
        };
        assert_eq!(
            format!("{:?}", modifier.metric),
            case.metric,
            "{}",
            case.call
        );
        assert_eq!(
            format!("{:?}", modifier.target),
            case.target,
            "{}",
            case.call
        );
        assert_eq!(
            format!("{:?}", modifier.direction),
            case.direction,
            "{}",
            case.call
        );
        assert_eq!(format!("{:?}", modifier.unit), case.unit, "{}", case.call);
        assert_eq!(format!("{:?}", modifier.sign), case.sign, "{}", case.call);
        assert_eq!(
            modifier.amount,
            Expr::parse(&case.amount).unwrap(),
            "{}",
            case.call
        );
    }
}

#[test]
fn multi_effects_flags_state_and_dynamic_selectors() {
    let lower = |source| {
        MappedCall::lower(Call::parse(source).unwrap())
            .unwrap()
            .actions
    };
    let actions = lower("SetInvestigate()");
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0], Action::Flag(Flag::Investigate));
    let Action::Modify(ignore) = &actions[1] else {
        panic!("missing all-race ignore effect");
    };
    assert_eq!(
        ignore.target,
        Target::Selected(SelectorKind::Race, SelectorValue::Id(9999))
    );
    assert_eq!(ignore.amount, Expr::Number("100".into()));
    assert_eq!(lower("Magicimmune(1)"), [Action::Flag(Flag::MagicImmune)]);
    assert_eq!(
        lower("AddSPdrain(5, 3)"),
        [Action::Drain {
            pool: Pool::Sp,
            sign: Sign::Add,
            chance: Expr::Number("5".into()),
            damage_percent: Some(Expr::Number("3".into())),
        }]
    );
    assert_eq!(
        lower("EnableSkill(5227, 3)"),
        [Action::GrantSkill {
            skill: SelectorValue::Id(5227),
            level: Expr::Number("3".into()),
        }]
    );
    let actions = lower("AddSkillSP(get(1), 5)");
    let [Action::Modify(sp)] = actions.as_slice() else {
        panic!("missing dynamic skill SP effect");
    };
    assert!(matches!(
        &sp.target,
        Target::Selected(SelectorKind::Skill, SelectorValue::Expression(_))
    ));
}

#[test]
fn preserve_source_control_flow_and_unmapped_calls() {
    let item = NonZeroU64::new(9_999_999_999).unwrap();
    let lines = parse_lines(
        "if get(1) > 10 then\nAddDamage_SKID(1, 5227, 7 * GetRefineLevel(GetLocation()))\nelse\nFutureOpcode(1)\nend",
        11,
    );
    let program = lower_equipment(item, lines);
    assert_eq!(program.len(), 5);
    assert!(program
        .iter()
        .all(|line| line.origin == ro_core::effects::EffectOrigin::Item(item)));
    assert!(matches!(
        program[0].instruction.as_ref(),
        Instruction::Control(Statement::If(_))
    ));
    let Instruction::Mapped(mapped) = program[1].instruction.as_ref() else {
        panic!("missing mapped attack");
    };
    let [Action::Modify(modifier)] = mapped.actions.as_slice() else {
        panic!("missing modifier");
    };
    assert_eq!(modifier.metric, Metric::Damage(DamageKind::SkillEquipment));
    assert_eq!(modifier.direction, Direction::Outgoing);
    assert_eq!(modifier.unit, Unit::Percent);
    assert!(matches!(&modifier.amount, Expr::Binary(_, _, _)));
    assert!(
        matches!(program[3].instruction.as_ref(), Instruction::Unmapped { call, .. } if call.opcode == "FutureOpcode")
    );
    assert_eq!(program[3].line, 14);
    assert_eq!(program[3].source, "FutureOpcode(1)");
    assert!(MappedCall::lower(Call::parse("AddDamage_HIT(0, 30)").unwrap()).is_err());
    assert!(MappedCall::lower(Call::parse("AddDamage_SKID(1, get(1), 30)").unwrap()).is_err());
    let unknown = MappedCall::lower(Call::parse("AddExtParam(1, 999999, 1)").unwrap()).unwrap();
    let [Action::Modify(modifier)] = unknown.actions.as_slice() else {
        panic!("unknown parameter was discarded");
    };
    assert_eq!(modifier.unit, Unit::Unknown);
    assert_eq!(modifier.metric, Metric::Parameter(999999));
}
