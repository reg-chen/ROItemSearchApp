//! Single lossless desktop wire representation of an evaluated Core defense
//! profile, used by live reports and the independent defense comparison.
//! The persisted benchmark remains the original native DefenseProfile.
use ro_core::{core::calculation::comparison::NumericDelta, defense::DefenseProfile};
use serde::{Serialize, Serializer};
use serde_json::{json, Value};

fn serialize_integer<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

/// Define the wire profile and its comparison worksheet from one typed field
/// list. Exhaustive destructuring makes an added Core field a compile-time
/// change here, rather than silently omitting it from one of the reports.
macro_rules! defense_wire {
    (integers: $($integer:ident),+; decimals: $($decimal:ident),+ $(;)?) => {
        #[derive(Debug, Serialize, PartialEq)]
        pub struct DefenseView {
            $(
                #[serde(serialize_with = "serialize_integer")]
                pub $integer: i64,
            )+
            $(pub $decimal: f64,)+
        }

        impl From<DefenseProfile> for DefenseView {
            fn from(profile: DefenseProfile) -> Self {
                let DefenseProfile { $($integer,)+ $($decimal,)+ } = profile;
                Self { $($integer,)+ $($decimal,)+ }
            }
        }

        pub(crate) fn worksheet(a: DefenseView, b: DefenseView) -> Value {
            let mut rows = serde_json::Map::new();
            $(rows.insert(stringify!($integer).into(), json!({
                "baseline": a.$integer.to_string(),
                "current": b.$integer.to_string(),
                "delta": NumericDelta::between_integer(a.$integer,b.$integer)
            }));)+
            $(rows.insert(stringify!($decimal).into(), json!({
                "baseline": a.$decimal,
                "current": b.$decimal,
                "delta": NumericDelta::between_decimal(a.$decimal,b.$decimal)
            }));)+
            Value::Object(rows)
        }
    };
}
defense_wire! {
    integers: front_def, after_def, front_mdef, stat_res, stat_mres, total_res, total_mres;
    decimals:
        body_size_phys,
        body_size_magic,
        body_element_phys,
        body_element_magic,
        body_race_phys,
        body_class_phys,
        body_class_magic,
        body_attr_resist,
        body_melee_phys,
        body_range_phys,
        body_def,
        body_mdef,
        body_res,
        body_mres,
        back_physical_multiplier,
        res_multiplier,
        def_multiplier,
        mres_multiplier,
        mdef_multiplier,
        full_melee_multiplier,
        full_range_multiplier,
        full_magic_multiplier;
}
