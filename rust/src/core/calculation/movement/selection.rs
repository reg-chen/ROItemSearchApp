//! Editor-facing activation policy: the same movement identities and
//! cancellation predicate used by calculation, projected as declarative
//! state edits. Renderers do not need a second table of game rules.
use super::{
    CartBoost as CartBoostMode, Debuff as DebuffMode, Mount as MountMode, Posture as PostureMode,
    CLOAKING_EXCEED, GENETIC_CART_BOOST, MADO, MOVEMENT_JELLY, WHITESMITH_CART_BOOST,
    WIND_ELEMENTAL, WIND_WALK,
};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(untagged)]
enum Value {
    Flag(bool),
    CartBoost(CartBoostMode),
    Mount(MountMode),
    Posture(PostureMode),
    Debuff(DebuffMode),
}
use Value::{CartBoost as B, Debuff as D, Flag as F, Mount as M, Posture as P};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Field {
    Cart,
    CartBoost,
    Mount,
    Posture,
    Debuff,
    WindWalk,
    WindElemental,
    Jelly,
}
use Field::*;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Assignment {
    key: Field,
    value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    when_skill: Option<u32>,
}
fn field(key: Field, value: Value) -> Assignment {
    Assignment {
        key,
        value,
        when_skill: None,
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct SkillEdit {
    id: u32,
    selected: bool,
    /// Remove every matching active buff rather than only the preferred row.
    all: bool,
}
fn skill(id: u32, selected: bool) -> SkillEdit {
    SkillEdit {
        id,
        selected,
        all: false,
    }
}
fn clear_all(id: u32) -> SkillEdit {
    SkillEdit {
        id,
        selected: false,
        all: true,
    }
}

#[derive(Debug, Default, Serialize)]
struct Edits {
    fields: Vec<Assignment>,
    skills: Vec<SkillEdit>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Control {
    key: Field,
    value: Value,
    off: Value,
    label: &'static str,
    detail: &'static str,
    category: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback_skill: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    also: Vec<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    preserve_on: Vec<Value>,
    selected_if: Vec<Assignment>,
    selected_if_skills: Vec<u32>,
    select: Edits,
    deselect: Edits,
    cancels_before_after: bool,
}
fn control(key: Field, value: Value, off: Value, label: &'static str) -> Control {
    Control {
        key,
        value,
        off,
        label,
        detail: "movement.manualState",
        category: "skill",
        fallback_skill: None,
        also: vec![],
        preserve_on: vec![],
        selected_if: vec![],
        selected_if_skills: vec![],
        select: Edits::default(),
        deselect: Edits::default(),
        cancels_before_after: false,
    }
}
fn fallback(mut control: Control, skill_id: u32) -> Control {
    control.fallback_skill = Some(skill_id);
    control
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Cancellation {
    debuff: DebuffMode,
    skill_ids: &'static [u32],
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConsumable {
    item_id: u64,
    key: Field,
}

/// Stable semantic projection attached to each BuffOrder, independent of the
/// current draft. Only the Core declares relationships; a client applies the
/// edits to its own local selection state.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MovementSelectionPolicy {
    controls: Vec<Control>,
    cancellations: Vec<Cancellation>,
    legacy_consumables: Vec<LegacyConsumable>,
}

pub fn policy() -> &'static MovementSelectionPolicy {
    static POLICY: std::sync::OnceLock<MovementSelectionPolicy> = std::sync::OnceLock::new();
    POLICY.get_or_init(build_policy)
}

fn build_policy() -> MovementSelectionPolicy {
    const NO_CART_BOOST: Value = B(CartBoostMode::None);
    const NO_MOUNT: Value = M(MountMode::None);
    const NO_DEBUFF: Value = D(DebuffMode::None);
    const NORMAL: Value = P(PostureMode::Normal);
    const WS: Value = B(CartBoostMode::Whitesmith);
    const GN: Value = B(CartBoostMode::Genetic);
    const MADO_MODE: Value = M(MountMode::Mado);
    const MADO_ACCEL: Value = M(MountMode::MadoAcceleration);
    const CLOAK_EXCEED: Value = P(PostureMode::CloakingExceed);

    let mut cart = control(Cart, F(true), F(false), "movement.control.cart");
    cart.selected_if = vec![field(CartBoost, WS), field(CartBoost, GN)];
    cart.selected_if_skills = vec![WHITESMITH_CART_BOOST, GENETIC_CART_BOOST];
    cart.deselect.fields.push(field(CartBoost, NO_CART_BOOST));
    cart.deselect.skills = vec![
        skill(WHITESMITH_CART_BOOST, false),
        skill(GENETIC_CART_BOOST, false),
    ];
    let cart_boost = |id, value, label, other| {
        let mut row = fallback(control(CartBoost, value, NO_CART_BOOST, label), id);
        row.select.fields.push(field(Cart, F(true)));
        row.select.skills.push(skill(other, false));
        row
    };
    let mount = |value, label| {
        let mut row = control(Mount, value, NO_MOUNT, label);
        row.select.skills.push(skill(MADO, false));
        row
    };
    let mut mado = fallback(
        control(Mount, MADO_MODE, NO_MOUNT, "movement.option.mado"),
        MADO,
    );
    mado.also.push(MADO_ACCEL);
    mado.preserve_on.push(MADO_ACCEL);
    let mut accel = control(
        Mount,
        MADO_ACCEL,
        NO_MOUNT,
        "movement.option.mado_acceleration",
    );
    accel.select.skills.push(skill(MADO, true));
    accel.deselect.fields.push(Assignment {
        key: Mount,
        value: NO_MOUNT,
        when_skill: Some(MADO),
    });
    let debuff = |value, label, detail| {
        let mut row = control(Field::Debuff, value, NO_DEBUFF, label);
        row.detail = detail;
        row.cancels_before_after = true;
        row
    };
    let posture = |value, label| {
        let mut row = control(Posture, value, NORMAL, label);
        row.detail = "movement.postureSelection";
        row.select.skills.push(clear_all(CLOAKING_EXCEED));
        row
    };
    let controls = vec![
        cart,
        cart_boost(
            WHITESMITH_CART_BOOST,
            WS,
            "movement.buff.whitesmith",
            GENETIC_CART_BOOST,
        ),
        cart_boost(
            GENETIC_CART_BOOST,
            GN,
            "movement.buff.genetic",
            WHITESMITH_CART_BOOST,
        ),
        mount(M(MountMode::Standard), "movement.option.standard"),
        mount(M(MountMode::Wolf), "movement.option.wolf"),
        mado,
        accel,
        fallback(
            control(WindWalk, F(true), F(false), "movement.control.wind_walk"),
            WIND_WALK,
        ),
        fallback(
            control(
                WindElemental,
                F(true),
                F(false),
                "movement.control.wind_elemental",
            ),
            WIND_ELEMENTAL,
        ),
        debuff(
            D(DebuffMode::DecreaseAgility),
            "movement.option.decrease_agility",
            "movement.manualState",
        ),
        debuff(
            D(DebuffMode::Quagmire),
            "movement.option.quagmire",
            "movement.quagmireCancels",
        ),
        posture(P(PostureMode::Hiding), "movement.option.hiding"),
        posture(P(PostureMode::Cloaking), "movement.option.cloaking"),
        posture(
            P(PostureMode::CloakingWall),
            "movement.option.cloaking_wall",
        ),
        fallback(
            posture(CLOAK_EXCEED, "movement.option.cloaking_exceed"),
            CLOAKING_EXCEED,
        ),
        posture(P(PostureMode::Camouflage), "movement.option.camouflage"),
    ];
    MovementSelectionPolicy {
        controls,
        cancellations: [DebuffMode::DecreaseAgility, DebuffMode::Quagmire]
            .into_iter()
            .filter_map(|debuff| {
                let ids = debuff.cancelled_skill_ids();
                (!ids.is_empty()).then_some(Cancellation {
                    debuff,
                    skill_ids: ids,
                })
            })
            .collect(),
        legacy_consumables: vec![LegacyConsumable {
            key: Jelly,
            item_id: MOVEMENT_JELLY,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_test_fixture_matches_core_policy() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../desktop/tests/fixtures/movement-selection-policy.json"
        ))
        .unwrap();
        assert_eq!(serde_json::to_value(policy()).unwrap(), fixture);
    }
}
