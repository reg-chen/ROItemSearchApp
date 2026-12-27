use ro_core::equipment::equip_script;
use ro_core::script::{parse_lines, Call, Expr, Op, Statement};

fn number(value: &str) -> Box<Expr> {
    Box::new(Expr::Number(value.into()))
}

#[test]
fn expression_order_and_groups_remain_explicit() {
    assert_eq!(
        Expr::parse("7 + 2 * (3 / 4)").unwrap(),
        Expr::Binary(
            Op::Add,
            number("7"),
            Box::new(Expr::Binary(
                Op::Mul,
                number("2"),
                Box::new(Expr::Group(Box::new(Expr::Binary(
                    Op::Div,
                    number("3"),
                    number("4"),
                )))),
            )),
        )
    );
    let call = Call::parse("AddExtParam(1, 200, GetRefineLevel(GetLocation()) * 2)").unwrap();
    assert_eq!(call.opcode, "AddExtParam");
    assert_eq!(call.args.len(), 3);
    assert!(matches!(&call.args[2], Expr::Binary(Op::Mul, _, _)));
    assert_eq!(
        Expr::parse("9 / 2 / 3").unwrap(),
        Expr::Binary(
            Op::Div,
            Box::new(Expr::Binary(Op::Div, number("9"), number("2"))),
            number("3"),
        )
    );
}

#[test]
fn equipment_and_trigger_calls_share_the_same_syntax() {
    let script = equip_script(
        r#"{
        OnStartPretendEquip = function()
            AddExtParam(1, 41, 999)
        end,
        OnStartEquip = function()
            local refine = GetRefineLevel(GetLocation())
            if refine >= 12 then
                AddExtParam(1, 41, 30 + 10 * refine)
            elseif refine ~= 0 then
                AddExtParam(1, 41, 5)
            else
                AddExtParam(1, 41, 1)
            end
        end,
    }"#,
    )
    .unwrap();
    assert_eq!(script.len(), 8);
    assert!(matches!(&script[1].statement, Statement::If(_)));
    assert!(matches!(&script[3].statement, Statement::ElseIf(_)));
    assert_eq!(script[7].statement, Statement::End);
    assert_eq!(
        script[2].statement,
        Statement::Invoke(Call::parse("AddExtParam(1, 41, 30 + 10 * refine)").unwrap())
    );
}

#[test]
fn unsupported_syntax_is_not_silently_dropped() {
    let lines = parse_lines("x = 1\n未知(1)\n-- note\nAddExtParam(1, 41, 2)", 7);
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[1].line, 8);
    assert_eq!(lines[1].source, "未知(1)");
    assert!(matches!(&lines[1].statement, Statement::Unsupported(_)));
    assert!(Expr::parse("1 +").is_err());
    assert!(Expr::parse("f(1,)").is_err());
    assert!(Expr::parse("1 2").is_err());
    assert!(equip_script("OnStartEquip = function()\nAddExtParam(1, 41, 2)").is_err());
}
