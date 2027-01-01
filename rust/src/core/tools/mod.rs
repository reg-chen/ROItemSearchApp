//! Read-only auxiliary queries and replay. No character formulas or V3 mutation.
mod budget_cost;
pub mod buff_order;
pub mod enchant;
pub mod enchant_budget;
pub mod exchange;
pub mod lapine;
pub mod monster_drops;
pub mod pet;
pub mod refinement_budget;
pub mod reform;
pub mod related;
pub mod replay;
pub mod rune;
use crate::core::io::adapters::names::NameIndex;
use enchant::{Cost, EnchantKind, EnchantTable};
use lapine::{BoxItem, ProbabilityStore};
use reform::Reform;
use rune::Stone;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub(crate) use crate::enchant_source::item_db;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QueryKind {
    Enchant,
    Lapine,
    Reform,
    Rune,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub id: String,
    pub label: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub id: String,
    pub label: String,
    pub group_id: Option<String>,
    pub group_label: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub cells: Vec<String>,
    pub can_apply: bool,
    pub materials: Vec<Material>,
    pub item_id: Option<u64>,
    pub from_item: Option<Target>,
    pub output_item: Option<Target>,
    pub slot_id: Option<u8>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Material {
    pub cells: Vec<String>,
    pub item_id: Option<u64>,
    pub quantity: u64,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub title: String,
    pub title_item_id: Option<u64>,
    pub summary: String,
    pub rows: Vec<Row>,
    pub materials: Vec<Material>,
    pub reset_materials: Vec<Material>,
    pub description: String,
    pub can_random: bool,
    pub can_edit_probability: bool,
    pub can_reload: bool,
    pub probability_key: Option<String>,
}
pub struct Catalog {
    names: NameIndex,
    db: BTreeMap<String, BTreeSet<u64>>,
    pub enchant: Vec<EnchantTable>,
    pub lapine: Vec<BoxItem>,
    pub reform: Vec<Reform>,
    pub rune: Vec<Stone>,
    pub probabilities: ProbabilityStore,
    pub option_names: BTreeMap<String, String>,
    pub effect_names: BTreeMap<String, String>,
    codes_by_id: BTreeMap<String, BTreeSet<String>>,
    enchant_index: BTreeMap<String, Vec<usize>>,
    lapine_index: BTreeMap<String, Vec<usize>>,
    lapine_refine_only: BTreeSet<u64>,
    reform_index: BTreeMap<String, Vec<usize>>,
    related: Result<related::RelatedIndex, String>,
}
impl Catalog {
    pub fn load(data: &Path) -> Result<Self, String> {
        Self::load_from_snapshot(&crate::io::source_snapshot::SourceSnapshot::capture(data)?)
    }
    pub fn load_from_snapshot(
        source: &crate::io::source_snapshot::SourceSnapshot,
    ) -> Result<Self, String> {
        let names = NameIndex::from_iteminfo(
            source.text("iteminfo_new.lua")?,
            source.text("USER_iteminfo_new.lua")?,
        )?;
        let db = item_db(source.text("ItemDBNameTbl.lua")?)?;
        let mut tables = enchant::parse_occurrences(source.text("EnchantList.lua")?)?;
        crate::enchant_source::append_npc_tables(
            &mut tables,
            crate::io::rulesets::embedded_reviewed_catalog("npc_enchants.json")
                .expect("embedded NPC enchant catalog"),
            &db,
            &names,
        )?;
        let refine_only = lapine::refine_only_ids(
            crate::io::rulesets::embedded_reviewed_catalog("lapine_refine_tools.json")
                .expect("embedded Lapine tool profile"),
        )?;
        Self::load_parts(
            source,
            names,
            db,
            enchant::merge_occurrences(tables),
            refine_only,
        )
    }
    pub fn load_with_runtime(
        data: &Path,
        runtime: &crate::core::io::runtime_catalog::RuntimeCatalog,
    ) -> Result<Self, String> {
        Self::load_with_snapshot(
            &crate::io::source_snapshot::SourceSnapshot::capture(data)?,
            runtime,
        )
    }
    pub fn load_with_snapshot(
        source: &crate::io::source_snapshot::SourceSnapshot,
        runtime: &crate::core::io::runtime_catalog::RuntimeCatalog,
    ) -> Result<Self, String> {
        if source.fingerprint() != runtime.source_fingerprint() {
            return Err("query catalog source differs from loaded runtime snapshot".into());
        }
        Self::load_parts(
            source,
            runtime.items.legacy_name_index().clone(),
            runtime.item_codes.clone(),
            enchant::merge_occurrences(runtime.enchant_occurrences.clone()),
            runtime.lapine_refine_only.clone(),
        )
    }
    fn load_parts(
        source: &crate::io::source_snapshot::SourceSnapshot,
        names: NameIndex,
        db: BTreeMap<String, BTreeSet<u64>>,
        enchant: Vec<EnchantTable>,
        lapine_refine_only: BTreeSet<u64>,
    ) -> Result<Self, String> {
        let read = |name: &str| source.text(name);
        let lapine = lapine::parse(read("lapineupgradebox.lub")?)?;
        let reform = reform::parse(read("ItemReformSystem.lua")?)?;
        let rune = rune::load_from_snapshot(source)?;
        let probabilities = ProbabilityStore::read(read("lapine_random_options.json")?)?;
        let option_names = lapine::name_table(read("AddRandomOptionNameTable.lua")?);
        let effect_names = lapine::name_table(read("EnchantName.lua")?);
        let mut c = Self {
            names,
            db,
            enchant,
            lapine,
            reform,
            rune,
            probabilities,
            option_names,
            effect_names,
            codes_by_id: BTreeMap::new(),
            enchant_index: BTreeMap::new(),
            lapine_index: BTreeMap::new(),
            lapine_refine_only,
            reform_index: BTreeMap::new(),
            related: Ok(related::RelatedIndex::default()),
        };
        for (code, ids) in &c.db {
            for id in ids {
                c.codes_by_id
                    .entry(id.to_string())
                    .or_default()
                    .insert(code.clone());
            }
        }
        let mut order: Vec<_> = (0..c.enchant.len()).rev().collect();
        order.sort_by_key(|&i| c.enchant[i].targets.len());
        for i in order {
            let table = &c.enchant[i];
            if table.slots.values().all(|s| s.rows.is_empty()) {
                continue;
            }
            for code in &table.targets {
                let id = c.key(code);
                c.codes_by_id
                    .entry(id.clone())
                    .or_default()
                    .insert(code.clone());
                let entries = c.enchant_index.entry(id).or_default();
                if !entries.contains(&i) {
                    entries.push(i)
                }
            }
        }
        for (i, b) in c.lapine.iter().enumerate() {
            if !c.lapine_affix_eligible(b) {
                continue;
            }
            for t in &b.targets {
                c.codes_by_id
                    .entry(t.item_id.to_string())
                    .or_default()
                    .insert(t.internal_name.clone());
                let entries = c.lapine_index.entry(t.item_id.to_string()).or_default();
                if !entries.contains(&i) {
                    entries.push(i)
                }
            }
        }
        for (i, r) in c.reform.iter().enumerate() {
            let id = c.key(&r.base);
            c.codes_by_id
                .entry(id.clone())
                .or_default()
                .insert(r.base.clone());
            c.reform_index.entry(id).or_default().push(i);
        }
        c.related = related::RelatedIndex::build(&c);
        Ok(c)
    }
    fn item_id(&self, code: &str) -> Option<u64> {
        crate::enchant_source::resolve_item_code(&self.db, &self.names, code)
    }
    fn key(&self, code: &str) -> String {
        self.item_id(code)
            .map_or_else(|| format!("db:{code}"), |id| id.to_string())
    }
    fn name(&self, id: u64) -> String {
        self.names
            .display_name(id)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ID:{id}"))
    }
    fn name_code(&self, code: &str) -> String {
        self.item_id(code)
            .and_then(|id| self.names.display_name(id))
            .unwrap_or(code)
            .to_owned()
    }
    fn name_key(&self, key: &str) -> String {
        if let Ok(id) = key.parse() {
            self.names
                .display_name(id)
                .map(str::to_owned)
                .or_else(|| {
                    self.codes_by_id
                        .get(key)
                        .and_then(|codes| codes.first())
                        .cloned()
                })
                .unwrap_or_else(|| self.name(id))
        } else {
            key.strip_prefix("db:").unwrap_or(key).to_owned()
        }
    }
    fn owner(&self, r: &Reform) -> String {
        match r.group.as_deref() {
            Some(g) => self
                .db
                .get(g)
                .and_then(|ids| if ids.len() == 1 { ids.first() } else { None })
                .map_or_else(
                    || format!("REFORM_TAB_DB::{g}"),
                    |id| format!("REFORM_TAB_ITEM::{id}"),
                ),
            None => format!("REFORM_TAB_ID::{}", r.id),
        }
    }
    fn lapine_affix_eligible(&self, b: &BoxItem) -> bool {
        lapine::affix_eligible(b, &self.lapine_refine_only)
    }
    fn reform_eligible(&self, r: &Reform) -> bool {
        self.item_id(&r.base).is_some() && self.item_id(&r.result).is_some()
    }
    pub fn targets(&self, kind: QueryKind, query: &str, show_all: bool) -> Vec<Target> {
        let mut rows = Vec::new();
        let query = crate::core::io::search_query::SearchQuery::new(query);
        match kind {
            QueryKind::Rune => {
                for stone in &self.rune {
                    let detail = self.rune_detail(stone);
                    let search = format!(
                        "{} {}",
                        serde_json::to_string(stone).unwrap_or_default(),
                        serde_json::to_string(&detail).unwrap_or_default()
                    );
                    let lower = search.to_lowercase();
                    if if query.exact() {
                        query.exact_identity(&stone.item_id.to_string(), &stone.name)
                    } else {
                        query.terms(|word| word.matches_lower(&lower))
                    } {
                        rows.push(Target {
                            id: stone.item_id.to_string(),
                            label: format!("{}（{}）", stone.name, stone.item_id),
                        })
                    }
                }
            }
            _ => {
                let keys: BTreeSet<_> = match kind {
                    QueryKind::Enchant => self.enchant_index.keys().collect(),
                    QueryKind::Reform => self.reform_index.keys().collect(),
                    QueryKind::Lapine => self
                        .lapine_index
                        .keys()
                        .chain(self.reform_index.keys())
                        .filter(|id| !id.starts_with("db:"))
                        .collect(),
                    QueryKind::Rune => unreachable!(),
                };
                for id in keys {
                    if kind == QueryKind::Lapine && self.routes(kind, id, show_all).is_empty() {
                        continue;
                    }
                    let name = self.name_key(id);
                    let codes = self
                        .codes_by_id
                        .get(id)
                        .into_iter()
                        .flatten()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(" ");
                    if if query.exact() {
                        query.exact_identity(id, &name)
                    } else {
                        query.phrase(&format!("{name} {id} {codes}"))
                    } {
                        rows.push(Target {
                            id: id.clone(),
                            label: format!("{name}  [{id}]"),
                        })
                    }
                }
                rows.sort_by(|a, b| {
                    a.label
                        .to_lowercase()
                        .cmp(&b.label.to_lowercase())
                        .then(a.id.cmp(&b.id))
                });
            }
        }
        rows
    }
    pub fn routes(&self, kind: QueryKind, target: &str, show_all: bool) -> Vec<Route> {
        let simple = |id: String, label: String| Route {
            id,
            label,
            group_id: None,
            group_label: None,
        };
        match kind {
            QueryKind::Enchant => self
                .enchant_index
                .get(target)
                .into_iter()
                .flatten()
                .flat_map(|&i| {
                    let t = &self.enchant[i];
                    t.slot_order
                        .iter()
                        .rev()
                        .filter(|s| t.slots.get(s).is_some_and(|x| !x.rows.is_empty()))
                        .map(move |s| Route {
                            id: format!("{}:{s}", t.id),
                            label: match s {
                                0 => "第一洞".into(),
                                1 => "第二洞".into(),
                                2 => "第三洞".into(),
                                3 => "第四洞".into(),
                                _ => format!("第{s}洞"),
                            },
                            group_id: Some(t.id.to_string()),
                            group_label: Some(t.label.clone()),
                        })
                })
                .collect(),
            QueryKind::Lapine => {
                let mut result: Vec<_> = self
                    .lapine_index
                    .get(target)
                    .into_iter()
                    .flatten()
                    .map(|&i| &self.lapine[i])
                    .filter(|b| show_all || self.probabilities.configured(&b.key))
                    .map(|b| {
                        simple(
                            format!("lapine:{}", b.key),
                            self.names
                                .display_name(b.item_id)
                                .unwrap_or(&b.key)
                                .to_owned(),
                        )
                    })
                    .collect();
                result.extend(
                    self.reform_index
                        .get(target)
                        .into_iter()
                        .flatten()
                        .map(|&i| &self.reform[i])
                        .filter(|r| {
                            self.reform_eligible(r)
                                && (show_all || self.probabilities.configured(&self.owner(r)))
                        })
                        .map(|r| {
                            simple(
                                format!("reform:{}", r.id),
                                format!(
                                    "{} → {}",
                                    r.group
                                        .as_deref()
                                        .map(|g| self.name_code(g))
                                        .unwrap_or_else(|| format!("ID {}", r.id)),
                                    self.name_code(&r.result)
                                ),
                            )
                        }),
                );
                result
            }
            QueryKind::Reform => self
                .reform_index
                .get(target)
                .into_iter()
                .flatten()
                .map(|&i| &self.reform[i])
                .map(|r| {
                    simple(
                        r.id.to_string(),
                        r.group
                            .as_deref()
                            .map(|g| self.name_code(g))
                            .unwrap_or_else(|| format!("ID {}", r.id)),
                    )
                })
                .collect(),
            QueryKind::Rune => self
                .rune
                .iter()
                .filter(|s| s.item_id.to_string() == target)
                .map(|s| simple(s.item_id.to_string(), s.name.clone()))
                .collect(),
        }
    }
    fn materials(&self, cost: &Cost) -> Vec<Material> {
        let mut result = vec![];
        if cost.zeny > 0 {
            result.push(Material {
                cells: vec!["Zeny".into(), cost.zeny.to_string()],
                item_id: None,
                quantity: cost.zeny,
            });
        }
        result.extend(cost.materials.iter().map(|m| Material {
            cells: vec![self.name_code(&m.code), m.quantity.to_string()],
            item_id: self.item_id(&m.code),
            quantity: m.quantity,
        }));
        result
    }
    fn rune_detail(&self, s: &Stone) -> Detail {
        let mut detail = Detail {
            title: s.name.clone(),
            title_item_id: Some(s.item_id),
            summary: format!("{}｜{}", s.item_id, s.tag_id),
            can_reload: true,
            ..Default::default()
        };
        let mut add = |category: String, materials: &[rune::RuneMaterial]| {
            for (i, m) in materials.iter().enumerate() {
                detail.rows.push(Row {
                    id: format!("{}:{i}", detail.rows.len()),
                    cells: vec![
                        category.clone(),
                        self.name(m.item_id),
                        m.item_id.to_string(),
                        m.quantity.to_string(),
                    ],
                    can_apply: false,
                    materials: vec![],
                    item_id: Some(m.item_id),
                    from_item: None,
                    output_item: None,
                    slot_id: None,
                });
            }
        };
        add("石碑啟用".into(), &s.activation);
        for r in &s.runes {
            add(format!("第 {} 格：{}", r.slot, r.name), &r.materials);
        }
        let mut upgrades = s.upgrades.iter().collect::<Vec<_>>();
        upgrades.sort_by_key(|u| (u.from_level, u.to_level));
        for u in upgrades {
            add(
                format!("強化 +{} → +{}", u.from_level, u.to_level),
                &u.materials,
            );
        }
        detail
    }
    pub fn detail(&self, kind: QueryKind, target: &str, route: &str) -> Result<Detail, String> {
        if !self
            .routes(kind, target, true)
            .iter()
            .any(|r| r.id == route)
        {
            return Err("unknown query target/route".into());
        }
        let mut d = Detail {
            title: self.name_key(target),
            title_item_id: target.parse::<u64>().ok(),
            ..Default::default()
        };
        let row = |id: String, cells: Vec<String>| Row {
            id,
            cells,
            can_apply: false,
            materials: vec![],
            item_id: None,
            from_item: None,
            output_item: None,
            slot_id: None,
        };
        match kind {
            QueryKind::Rune => {
                return Ok(self.rune_detail(
                    self.rune
                        .iter()
                        .find(|s| s.item_id.to_string() == target)
                        .unwrap(),
                ))
            }
            QueryKind::Enchant => {
                let (table, slot) = route.split_once(':').ok_or("invalid enchant route id")?;
                let table = self
                    .enchant
                    .iter()
                    .find(|t| t.id.to_string() == table)
                    .unwrap();
                let sid = slot.parse::<u8>().map_err(|_| "invalid enchant slot")?;
                let slot = &table.slots[&sid];
                d.summary = table.label.clone();
                d.materials = self.materials(&slot.require);
                if let Some(reset) = &table.reset {
                    if reset.enabled {
                        d.reset_materials = self.materials(&reset.cost)
                    } else {
                        d.description = "無法重置附魔".into()
                    }
                }
                d.can_random = !enchant::candidates(slot, None).is_empty();
                if slot.rows.iter().any(|row| row.kind == EnchantKind::Listed) {
                    d.description =
                        "僅列可成立的附魔結果；未完整確認的機率與升階流程不提供模擬。".into();
                }
                for (i, e) in enchant::display_rows(slot).into_iter().enumerate() {
                    let label = match e.kind {
                        EnchantKind::Random => "機率附魔",
                        EnchantKind::Perfect => "指定附魔",
                        EnchantKind::Upgrade | EnchantKind::PerfectUpgrade => "指定升階",
                        EnchantKind::RandomUpgrade => "機率升階",
                        EnchantKind::Listed => "可用附魔",
                    };
                    let name = e.from.as_deref().map_or_else(
                        || self.name_code(&e.output),
                        |from| format!("{} → {}", self.name_code(from), self.name_code(&e.output)),
                    );
                    let rate = e.rate.map_or(
                        if e.kind == EnchantKind::Listed {
                            "—".into()
                        } else {
                            "100%".into()
                        },
                        |r| {
                            format!(
                                "{}%",
                                format!("{:.3}", r as f64 / 1000.0)
                                    .trim_end_matches('0')
                                    .trim_end_matches('.')
                            )
                        },
                    );
                    let mut r = row(i.to_string(), vec![label.into(), name, rate]);
                    r.item_id = self.item_id(&e.output);
                    let reference = |code: &str| Target {
                        id: self
                            .item_id(code)
                            .map(|id| id.to_string())
                            .unwrap_or_default(),
                        label: self.name_code(code),
                    };
                    r.from_item = e.from.as_deref().map(reference);
                    r.output_item = Some(reference(&e.output));
                    r.slot_id = Some(sid);
                    r.can_apply = r.item_id.is_some();
                    r.materials = self.materials(&e.cost);
                    d.rows.push(r);
                }
            }
            QueryKind::Reform => {
                let r = self
                    .reform
                    .iter()
                    .find(|r| r.id.to_string() == route)
                    .unwrap();
                d.title = format!("改造成 ➜ {}", self.name_code(&r.result));
                d.title_item_id = self.item_id(&r.result);
                d.rows = vec![
                    row(
                        "refine".into(),
                        vec![
                            "精煉範圍".into(),
                            format!("{} ~ {}", r.min_refine, r.max_refine),
                        ],
                    ),
                    row(
                        "change_refine".into(),
                        vec!["改變精煉值".into(), r.change_refine.to_string()],
                    ),
                ];
                d.materials = self.materials(&Cost {
                    zeny: 0,
                    materials: r.materials.clone(),
                });
                d.description = r.information.join("\n");
            }
            QueryKind::Lapine => {
                let key = if let Some(key) = route.strip_prefix("lapine:") {
                    let b = self.lapine.iter().find(|b| b.key == key).unwrap();
                    d.title = self.names.display_name(b.item_id).unwrap_or(&b.key).into();
                    d.title_item_id = Some(b.item_id);
                    d.description = format!(
                        "精煉範圍：{} ~ {}\n附加能力數量：{}\n不可有卡片／附魔：{}\n{}",
                        b.min_refine,
                        b.max_refine,
                        b.option_min,
                        if b.not_socket_enchant { "是" } else { "否" },
                        b.source
                    );
                    key.to_owned()
                } else {
                    let id = route.strip_prefix("reform:").unwrap();
                    let r = self.reform.iter().find(|r| r.id.to_string() == id).unwrap();
                    d.title = format!("改造成 ➜ {}", self.name_code(&r.result));
                    d.title_item_id = self.item_id(&r.result);
                    d.description = r.information.join("\n");
                    d.materials = self.materials(&Cost {
                        zeny: 0,
                        materials: r.materials.clone(),
                    });
                    self.owner(r)
                };
                d.probability_key = Some(key.clone());
                d.can_edit_probability = true;
                d.can_reload = true;
                if let Some(p) = self.probabilities.tables.get(&key) {
                    let groups = p.groups();
                    d.can_random = p.can_roll(&self.effect_names);
                    d.summary = format!("{}｜{} 組／{} 列", p.title, groups.len(), p.rows.len());
                    for (i, r) in p.rows.iter().enumerate() {
                        let probability = groups
                            .iter()
                            .find(|(g, _)| g == r.group())
                            .map_or(100.0, |(_, p)| *p);
                        d.rows.push(row(
                            i.to_string(),
                            vec![
                                r.group().into(),
                                format!("{probability:.3}%"),
                                r.preview(&self.option_names),
                                format!("{:.3}%", r.probability),
                            ],
                        ));
                    }
                } else {
                    d.summary = "尚未建立機率表。".into()
                }
            }
        }
        Ok(d)
    }
    /// Resolve a stable output item and physical slot, leaving write/apply to host.
    pub fn enchant_output(
        &self,
        target: &str,
        route: &str,
        row: &str,
    ) -> Result<(u64, u8), String> {
        let detail = self.detail(QueryKind::Enchant, target, route)?;
        let r = detail
            .rows
            .iter()
            .find(|r| r.id == row)
            .ok_or("unknown enchant row")?;
        Ok((
            r.item_id.ok_or("unresolved enchant ID")?,
            r.slot_id.ok_or("missing slot")?,
        ))
    }
}
