//! Native presentation deltas for immutable, previously saved worksheet values.
//! The saved baseline is NOT recomputed against a changed ruleset. Numeric
//! subtraction uses Core's exact comparison primitives, never formatted text.
use ro_core::core::calculation::comparison::NumericDelta;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

enum Amount {
    Integer(i64),
    Decimal(f64),
}
fn amount(v: &Value) -> Option<Amount> {
    if let Some(s) = v.as_str() {
        let n = s.parse::<i64>().ok()?;
        return (n.to_string() == s).then_some(Amount::Integer(n));
    }
    if !v.is_number() {
        return None;
    }
    if let Some(n) = v.as_i64() {
        return Some(Amount::Integer(n));
    }
    v.as_f64().filter(|n| n.is_finite()).map(Amount::Decimal)
}
fn numeric_leaves<'a>(v: &'a Value, path: &str, out: &mut BTreeMap<String, &'a Value>) {
    if amount(v).is_some() {
        out.insert(path.to_owned(), v);
    } else if let Some(map) = v.as_object() {
        for (k, child) in map {
            numeric_leaves(child, &format!("{path}.{k}"), out);
        }
    }
}
fn token(v: &Value) -> Option<&str> {
    v.as_str()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
}
fn fields(report: &Value) -> BTreeMap<String, &Value> {
    let d = &report["damage"];
    let mut out = BTreeMap::new();
    for key in [
        "level",
        "decayHits",
        "averageDamagePerDecay",
        "totalMin",
        "totalMax",
        "attack",
    ] {
        numeric_leaves(&d[key], key, &mut out);
    }
    let mut occurrence = HashMap::new();
    for segment in d["segments"].as_array().into_iter().flatten() {
        let Some(label) = token(&segment["label"]) else {
            continue;
        };
        let Some(kind) = token(&segment["input"]["kind"]) else {
            continue;
        };
        let n = occurrence.entry(label).or_insert(0usize);
        let key = format!("segment.{label}.{n}");
        *n += 1;
        for field in [
            "skillResult",
            "hitMin",
            "hitMax",
            "totalMin",
            "totalMax",
            "hits",
        ] {
            numeric_leaves(&segment[field], &format!("{key}.{field}"), &mut out);
        }
        let mut counts = HashMap::new();
        for step in segment["steps"].as_array().into_iter().flatten() {
            let (Some(stage), Some(operation)) = (token(&step["stage"]), token(&step["operation"]))
            else {
                continue;
            };
            let n = counts.entry((stage, operation)).or_insert(0usize);
            numeric_leaves(
                &step["max"]["bonus"],
                &format!("{key}.step.{kind}.{stage}.{operation}.{n}"),
                &mut out,
            );
            *n += 1;
        }
    }
    out
}
pub(crate) fn compare(base: &Value, current: &Value) -> Value {
    let base = fields(base);
    let current = fields(current);
    let rows: BTreeMap<_, _> = current
        .iter()
        .filter_map(|(key, b)| {
            let a = *base.get(key)?;
            let delta = match (amount(a)?, amount(b)?) {
                (Amount::Integer(x), Amount::Integer(y)) => NumericDelta::between_integer(x, y),
                (Amount::Decimal(x), Amount::Decimal(y)) => NumericDelta::between_decimal(x, y),
                // Never convert an exact integer damage outcome to f64.
                _ => return None,
            };
            Some((key, json!({"baseline":a,"current":b,"delta":delta})))
        })
        .collect();
    json!(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_frozen_ranges_and_typed_stage_identity() {
        let base = json!({"damage":{"totalMin":"90071992547409935","totalMax":"90071992547409935","segments":[{"label":"main","input":{"kind":"magic"},"skillResult":"0","steps":[{"stage":"size","operation":"multiply","max":{"bonus":2.0}}]}]}});
        let current = json!({"damage":{"totalMin":"90071992547409936","totalMax":"90071992547409937","segments":[{"label":"main","input":{"kind":"magic"},"skillResult":"1","steps":[{"stage":"size","operation":"multiply","max":{"bonus":2.5}},{"stage":"size","operation":"add","max":{"bonus":5.0}}]}]}});
        let d = compare(&base, &current);
        assert_eq!(d["totalMin"]["delta"]["absolute"], "1");
        assert_eq!(d["totalMax"]["delta"]["absolute"], "2");
        assert_eq!(
            d["segment.main.0.skillResult"]["delta"]["relative_status"],
            "zero_baseline"
        );
        assert_eq!(
            d["segment.main.0.step.magic.size.multiply.0"]["delta"]["absolute"],
            0.5
        );
        assert!(d.get("segment.main.0.step.magic.size.add.0").is_none());
    }
}
