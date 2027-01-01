//! Replay EFST identifiers are protocol observations, not learned skills.
//! Translate only states already represented by the movement domain. The
//! numeric IDs come from data/EFSTIDs.lua (TWRO).
use crate::core::calculation::movement::{CartBoost, Debuff, Mount, MovementState, Posture};
use std::collections::BTreeSet;

pub(super) const WHITESMITH_CART_BOOST: u32 = 118; // EFST_CARTBOOST
pub(super) const GENETIC_CART_BOOST: u32 = 461; // EFST_GN_CARTBOOST

/// Resolve one mutually exclusive state dimension without guessing when
/// different observed statuses cannot coexist in the editor.
fn select<T: Copy>(
    ids: &BTreeSet<u32>,
    candidates: &[(u32, T)],
    mapped: &mut BTreeSet<u32>,
    warnings: &mut Vec<String>,
    dimension: &str,
) -> Option<T> {
    let active: Vec<_> = candidates
        .iter()
        .filter(|(id, _)| ids.contains(id))
        .collect();
    match active.as_slice() {
        [(id, state)] => {
            mapped.insert(*id);
            Some(*state)
        }
        [] => None,
        _ => {
            warnings.push(format!(
                "Conflicting replay {dimension} status IDs: {:?}; raw observations retained",
                active.iter().map(|(id, _)| *id).collect::<Vec<_>>()
            ));
            mapped.extend(active.into_iter().map(|(id, _)| *id));
            None
        }
    }
}

pub(super) fn restore(ids: &[u32]) -> (MovementState, BTreeSet<u32>, Vec<String>) {
    let ids: BTreeSet<_> = ids.iter().copied().collect();
    let mut state = MovementState::default();
    let mut mapped = BTreeSet::new();
    let mut warnings = Vec::new();
    if ids.contains(&673) {
        state.cart = true; // EFST_ON_PUSH_CART
        mapped.insert(673);
    }
    if let Some(boost) = select(
        &ids,
        &[
            (WHITESMITH_CART_BOOST, CartBoost::Whitesmith),
            (GENETIC_CART_BOOST, CartBoost::Genetic),
        ],
        &mut mapped,
        &mut warnings,
        "cart boost",
    ) {
        state.cart = true;
        state.cart_boost = boost;
    }
    if ids.contains(&116) {
        state.wind_walk = true;
        mapped.insert(116); // EFST_WINDWALK
    }
    if let Some(mount) = select(
        &ids,
        &[
            (27, Mount::Standard),
            (357, Mount::Wolf),
            (361, Mount::MadoAcceleration),
        ],
        &mut mapped,
        &mut warnings,
        "mount",
    ) {
        state.mount = mount;
    }
    if let Some(posture) = select(
        &ids,
        &[
            (4, Posture::Hiding),
            (5, Posture::Cloaking),
            (333, Posture::CloakingExceed),
            (360, Posture::Camouflage),
        ],
        &mut mapped,
        &mut warnings,
        "posture",
    ) {
        state.posture = posture;
        if posture == Posture::Cloaking {
            // RRF status alone cannot establish proximity to a wall.
            warnings
                .push("Replay cloaking wall condition unobserved; review movement setting".into());
        }
    }
    if let Some(debuff) = select(
        &ids,
        &[(8, Debuff::Quagmire), (13, Debuff::DecreaseAgility)],
        &mut mapped,
        &mut warnings,
        "movement debuff",
    ) {
        state.debuff = debuff;
    }
    (state, mapped, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_states_and_unknown_statuses_are_distinct() {
        for (id, expected) in [
            (
                673,
                MovementState {
                    cart: true,
                    ..Default::default()
                },
            ),
            (
                116,
                MovementState {
                    wind_walk: true,
                    ..Default::default()
                },
            ),
            (
                118,
                MovementState {
                    cart: true,
                    cart_boost: CartBoost::Whitesmith,
                    ..Default::default()
                },
            ),
            (
                461,
                MovementState {
                    cart: true,
                    cart_boost: CartBoost::Genetic,
                    ..Default::default()
                },
            ),
            (
                27,
                MovementState {
                    mount: Mount::Standard,
                    ..Default::default()
                },
            ),
            (
                357,
                MovementState {
                    mount: Mount::Wolf,
                    ..Default::default()
                },
            ),
            (
                361,
                MovementState {
                    mount: Mount::MadoAcceleration,
                    ..Default::default()
                },
            ),
            (
                4,
                MovementState {
                    posture: Posture::Hiding,
                    ..Default::default()
                },
            ),
            (
                5,
                MovementState {
                    posture: Posture::Cloaking,
                    ..Default::default()
                },
            ),
            (
                333,
                MovementState {
                    posture: Posture::CloakingExceed,
                    ..Default::default()
                },
            ),
            (
                360,
                MovementState {
                    posture: Posture::Camouflage,
                    ..Default::default()
                },
            ),
            (
                8,
                MovementState {
                    debuff: Debuff::Quagmire,
                    ..Default::default()
                },
            ),
            (
                13,
                MovementState {
                    debuff: Debuff::DecreaseAgility,
                    ..Default::default()
                },
            ),
        ] {
            let (state, mapped, warnings) = restore(&[id, 999999]);
            assert_eq!(state, expected);
            assert_eq!(mapped, BTreeSet::from([id]));
            assert_eq!(!warnings.is_empty(), id == 5);
        }
        let (state, _, warnings) = restore(&[4, 360, 27, 357, 8, 13, 118, 461]);
        assert_eq!(state, MovementState::default());
        assert_eq!(warnings.len(), 4);
    }
}
