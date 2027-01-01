//! Read-only, versioned single-monster drop observations. No drop calculation,
//! server fallback, or field inference is performed here.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DropProvider {
    DivinePride,
    Ragnaplace,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DropKind {
    Normal,
    Mvp,
    Map,
    Unknown,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DropRow {
    pub item_id: String,
    pub name: Option<String>,
    pub kind: DropKind,
    pub chance_percent: Option<f64>,
    pub min_quantity: Option<u32>,
    pub max_quantity: Option<u32>,
    pub map_code: Option<String>,
    pub map_name: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DropReport {
    pub monster_id: u32,
    pub provider: DropProvider,
    pub rows: Vec<DropRow>,
    pub unresolved: usize,
    /// A missing list is different from an observed empty list.
    pub ordinary_reported: bool,
    pub mvp_reported: bool,
    pub map_reported: bool,
}
fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 512 && !s.chars().any(char::is_control))
        .map(str::to_owned)
}
fn count(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .filter(|v| *v > 0)
}
fn id(value: &Value) -> Option<String> {
    value.as_u64().filter(|v| *v > 0).map(|v| v.to_string())
}
impl DropReport {
    pub fn read(raw: &Value, monster_id: u32, provider: DropProvider) -> Result<Self, String> {
        if monster_id == 0
            || raw["id"].as_u64() != Some(u64::from(monster_id))
            || match provider {
                DropProvider::DivinePride => raw["region"].as_str() != Some("twRO"),
                DropProvider::Ragnaplace => raw["gatewayId"].as_str() != Some("twro"),
            }
        {
            return Err("monster drop identity or server mismatch".into());
        }
        let mut report = Self {
            monster_id,
            provider,
            rows: Vec::new(),
            unresolved: 0,
            ordinary_reported: raw["drops"].is_array(),
            mvp_reported: false,
            map_reported: false,
        };
        match provider {
            DropProvider::DivinePride => {
                report.mvp_reported = raw["mvpDrops"].is_array();
                report.map_reported = raw["mapSpecificDrops"].is_array();
                for (field, kind) in [
                    ("drops", DropKind::Normal),
                    ("mvpDrops", DropKind::Mvp),
                    ("mapSpecificDrops", DropKind::Map),
                ] {
                    if let Some(rows) = raw[field].as_array() {
                        for value in rows {
                            let Some(item_id) = id(&value["itemId"]) else {
                                report.unresolved += 1;
                                continue;
                            };
                            report.rows.push(DropRow {
                                item_id,
                                name: text(&value["itemName"])
                                    .or_else(|| text(&value["displayName"])),
                                kind,
                                // DP snapshot probability is a fraction; null is unknown.
                                chance_percent: value["probability"]
                                    .as_f64()
                                    .filter(|v| (0.0..=1.0).contains(v))
                                    .map(|v| v * 100.0),
                                min_quantity: count(&value["minQuantity"]),
                                max_quantity: count(&value["maxQuantity"]),
                                map_code: if kind == DropKind::Map {
                                    text(&value["mapName"])
                                } else {
                                    None
                                },
                                map_name: if kind == DropKind::Map {
                                    text(&value["mapDisplayName"])
                                } else {
                                    None
                                },
                            });
                        }
                    }
                }
            }
            DropProvider::Ragnaplace => {
                // The MobDrop OpenAPI contract uses one combined list; chance is
                // per 10000, item.id and map.id are nested references.
                if let Some(rows) = raw["drops"].as_array() {
                    report.mvp_reported = true;
                    report.map_reported = true;
                    for value in rows {
                        let Some(item_id) = id(&value["item"]["id"]) else {
                            report.unresolved += 1;
                            continue;
                        };
                        let map_code = text(&value["map"]["id"]);
                        let map_name = text(&value["map"]["name"]);
                        let kind = match value["isMvpDrop"].as_bool() {
                            Some(true) => DropKind::Mvp,
                            Some(false) if value.get("map").is_none() => DropKind::Unknown,
                            Some(false) if !value["map"].is_null() => DropKind::Map,
                            Some(false) => DropKind::Normal,
                            None => DropKind::Unknown,
                        };
                        let amount = count(&value["amount"]);
                        report.rows.push(DropRow {
                            item_id,
                            name: text(&value["item"]["name"]),
                            kind,
                            chance_percent: value["chance"]
                                .as_u64()
                                .filter(|&n| n <= 10000)
                                .map(|v| v as f64 / 100.0),
                            min_quantity: amount,
                            max_quantity: amount,
                            map_code,
                            map_name,
                        });
                    }
                }
            }
        }
        report.validate(monster_id, provider)?;
        Ok(report)
    }
    pub fn validate(&self, monster_id: u32, provider: DropProvider) -> Result<(), String> {
        if self.monster_id != monster_id
            || self.provider != provider
            || monster_id == 0
            || !(self.ordinary_reported || self.mvp_reported || self.map_reported)
            || self.rows.len() > 10000
            || self.unresolved > 10000
            || self.rows.iter().any(|row| {
                !row.item_id
                    .parse::<u64>()
                    .is_ok_and(|n| n > 0 && n.to_string() == row.item_id)
                    || row
                        .chance_percent
                        .is_some_and(|v| !(0.0..=100.0).contains(&v))
                    || [&row.name, &row.map_code, &row.map_name]
                        .into_iter()
                        .flatten()
                        .any(|s| s.len() > 512 || s.chars().any(char::is_control))
                    || row
                        .min_quantity
                        .zip(row.max_quantity)
                        .is_some_and(|(a, b)| a > b)
            })
        {
            return Err("missing or invalid monster drop data".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn provider_units_unknowns_and_server_identity() {
        let dp = json!({"id":1,"region":"twRO","drops":[{"itemId":501,"itemName":"Potion","probability":0.05},{"itemId":502,"probability":null}],"mvpDrops":[{"itemId":503,"probability":0.0}],"mapSpecificDrops":[{"itemId":501,"probability":0.01,"mapName":"map_1"}]});
        let result = DropReport::read(&dp, 1, DropProvider::DivinePride).unwrap();
        assert_eq!(result.rows[0].chance_percent, Some(5.0));
        assert_eq!(result.rows[1].chance_percent, None);
        assert_eq!(result.rows[2].kind, DropKind::Mvp);
        assert_eq!(result.rows[2].chance_percent, Some(0.0));
        assert_eq!(result.rows[3].map_code.as_deref(), Some("map_1"));
        assert!(DropReport::read(&dp, 2, DropProvider::DivinePride).is_err());
        let rp = json!({"id":1,"gatewayId":"twro","drops":[{"item":{"id":501,"name":"Potion"},"map":null,"chance":7000,"amount":2,"isMvpDrop":false}]});
        let result = DropReport::read(&rp, 1, DropProvider::Ragnaplace).unwrap();
        assert_eq!(result.rows[0].chance_percent, Some(70.0));
        assert_eq!(result.rows[0].min_quantity, Some(2));
        assert!(DropReport::read(
            &json!({"id":1,"region":"twRO"}),
            1,
            DropProvider::DivinePride
        )
        .is_err());
        assert!(DropReport::read(
            &json!({"id":1,"region":"twRO","drops":[]}),
            1,
            DropProvider::DivinePride
        )
        .unwrap()
        .rows
        .is_empty());
    }
}
