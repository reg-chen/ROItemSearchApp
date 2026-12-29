use super::enchant::RecipeMaterial;
use crate::core::io::query_tables::{read_assignments, Lua};
use serde::Serialize;
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Reform {
    pub id: u64,
    pub base: String,
    pub result: String,
    pub group: Option<String>,
    pub materials: Vec<RecipeMaterial>,
    pub min_refine: i64,
    pub max_refine: i64,
    pub option_min: i64,
    pub empty_socket: bool,
    pub change_refine: i64,
    pub preserve_socket: bool,
    pub preserve_grade: bool,
    pub information: Vec<String>,
}
pub fn parse(source: &str) -> Result<Vec<Reform>, String> {
    let mut namespace = Lua::Table(vec![]);
    read_assignments(source, &mut namespace)?;
    let groups = namespace.field("ReformItemList")?.rows()?;
    let mut result = Vec::new();
    for (id, entry) in namespace.field("ReformInfo")?.rows()? {
        let group = groups
            .iter()
            .find(|(_, g)| g.rows().is_ok_and(|rows| rows.iter().any(|(_, v)| v == id)))
            .and_then(|(k, _)| k.text().ok())
            .map(str::to_owned);
        let materials = entry.field("Material").ok().map_or(Ok(vec![]), |m| {
            m.rows()?
                .iter()
                .map(|(k, v)| {
                    Ok(RecipeMaterial {
                        code: k.text()?.into(),
                        quantity: u64::try_from(v.int()?)
                            .map_err(|_| "negative reform material quantity")?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()
        })?;
        let information = entry
            .field("InformationString")
            .ok()
            .map_or(Ok(vec![]), |v| {
                v.rows()?
                    .iter()
                    .map(|(_, s)| Ok(s.text()?.to_owned()))
                    .collect::<Result<Vec<_>, String>>()
            })?;
        result.push(Reform {
            id: id.int()?.try_into().map_err(|_| "negative reform id")?,
            base: entry.text_or("BaseItem", ""),
            result: entry.text_or("ResultItem", ""),
            group,
            materials,
            min_refine: entry.int_or("NeedRefineMin", 0),
            max_refine: entry.int_or("NeedRefineMax", 0),
            option_min: entry.int_or("NeedOptionNumMin", 0),
            empty_socket: entry.bool_or("IsEmptySocket", false),
            change_refine: entry.int_or("ChangeRefineValue", 0),
            preserve_socket: entry.bool_or("PreserveSocketItem", false),
            preserve_grade: entry.bool_or("PreserveGrade", false),
            information,
        });
    }
    Ok(result)
}
