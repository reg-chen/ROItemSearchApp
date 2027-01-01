//! Source-to-domain normalization for TWRO placement evidence. Localized
//! iteminfo fields and the original policy JSON are consumed only at load
//! time; PlacementCatalog never looks at descriptions or names.
use crate::enchant_source::EnchantTable;
use crate::item_info::{ItemInfo, ItemInfoCatalog};
use crate::item_metadata::{ItemField, ItemKind, ItemMetadata};
use crate::legality::{
    CardRule, EnchantRule, EquipmentRule, Jobs, Placement, PlacementCatalog, Requirements,
    SlotEnchantRule, PHYSICAL_SOCKETS,
};
use crate::loadout::LoadoutCatalog;
use crate::stats::JobCatalog;
use crate::{skill_allocation::SkillAllocationTree, skill_rules::SkillRuleCatalog, SkillId};
use crate::{Id, ItemId};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::num::{NonZeroU32, NonZeroU64};
use std::sync::LazyLock;

static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\^[0-9a-fA-F]{6}").unwrap());
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(系列|位置|裝備|裝置|계열|위치|장착|防[禦御衛具]|攻擊力?|重量|要求等級|裝備等級|방어|공격|무게)\s*[:：]").unwrap()
});
static COSTUME_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[（(]\s*服飾\s*[）)]").unwrap());
static JOB: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(裝備職業|可裝備職業|適用職業|裝備|職業)\s*[:：]\s*(.*?)\s*$").unwrap()
});
static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:要求等級|需求等級|限制等級|裝備等級|BaseLv)\s*[:：]\s*(.*?)\s*$")
        .unwrap()
});
static JOB_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[/／、,，]").unwrap());

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema_version: u32,
    slot_ids: HashMap<String, u16>,
    job_families: HashMap<String, HashSet<u32>>,
    disabled_jobs: HashSet<u32>,
    #[serde(default)]
    occupation_aliases: HashMap<String, HashSet<u32>>,
    #[serde(default)]
    refinable_accessories: HashSet<u64>,
    #[serde(default)]
    explicit_gradable_weapons: HashSet<u64>,
    #[serde(default)]
    supplemental_costume_targets: HashMap<u64, HashSet<u16>>,
    #[serde(default)]
    supplemental_enchant_routes: Vec<SupplementalEnchantRoute>,
    two_handed_weapon_classes: HashSet<u32>,
    one_handed_weapon_classes: HashSet<u32>,
    dual_wield_classes: HashMap<u32, HashSet<u32>>,
}

/// Versioned positive source evidence for enchant routes not shipped in the
/// regular client table. Sockets are zero-based, scoped to exact hosts.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SupplementalEnchantRoute {
    hosts: BTreeSet<u64>,
    socket: u8,
    items: BTreeSet<u64>,
    evidence: String,
}
#[derive(Deserialize)]
struct SlotPolicy {
    schema_version: u32,
    enabled: bool,
    head_parts: Vec<String>,
    accessory_parts: Vec<String>,
    part_aliases: HashMap<String, String>,
    weapon_series: HashSet<String>,
    costume_mapping: HashMap<String, String>,
    shadow_mapping: HashMap<String, String>,
    pet_egg: PetPolicy,
    costume_cards: CostumePolicy,
    field_policies: FieldPolicies,
}
#[derive(Deserialize)]
struct PetPolicy {
    part: String,
    pattern: String,
    block_other_fields: bool,
}
#[derive(Deserialize)]
struct CostumePolicy {
    keywords: Vec<String>,
    slots: HashMap<String, NameRule>,
}
#[derive(Deserialize)]
struct NameRule {
    pattern: String,
    exact_names: HashSet<String>,
}
#[derive(Deserialize)]
struct FieldPolicies {
    cards: CardPolicy,
}
#[derive(Deserialize)]
struct CardPolicy {
    exclude_costume_names: Exclusion,
}
#[derive(Deserialize)]
struct Exclusion {
    enabled: bool,
    patterns: Vec<String>,
    exact_names: HashSet<String>,
}

struct NameMatch {
    pattern: Regex,
    exact: HashSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SourceKind {
    Equipment,
    Card,
    Enchant,
    Unknown,
    Pet,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ItemFacts {
    pub kind: SourceKind,
    pub slots: HashSet<u16>,
    /// Empty set denotes explicit restrictions that cannot be positively
    /// resolved; None means no occupation declaration.
    pub jobs: Option<HashSet<u32>>,
    /// None denotes a present but unrecognized requirement, not level zero.
    pub minimum_level: Option<u16>,
    pub costume_targets: HashSet<u16>,
    pub excluded_ordinary_card: bool,
    pub pet: bool,
    pub consumable_reference: bool,
}

pub struct SourceRules {
    profile: Profile,
    policy: SlotPolicy,
    jobs: HashSet<u32>,
    aliases: HashMap<String, HashSet<u32>>,
    pet_pattern: Regex,
    costume: HashMap<u16, NameMatch>,
    exclude: Vec<Regex>,
}

fn clean(value: &str) -> String {
    COLOR.replace_all(value, "").trim().to_owned()
}
fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace('（', "(")
        .replace('）', ")")
}
fn official(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}

impl SourceRules {
    pub fn read(
        profile: &[u8],
        slot_policy: &[u8],
        job_names: &[u8],
        jobs: &JobCatalog,
    ) -> Result<Self, String> {
        let profile: Profile = serde_json::from_slice(profile).map_err(|e| e.to_string())?;
        let policy: SlotPolicy = serde_json::from_slice(slot_policy).map_err(|e| e.to_string())?;
        let names: Vec<(u32, String)> =
            serde_json::from_slice(job_names).map_err(|e| e.to_string())?;
        if profile.schema_version != 1 || policy.schema_version != 1 || !policy.enabled {
            return Err("unsupported or disabled official placement source policy".into());
        }
        let ids: HashSet<_> = profile.slot_ids.values().copied().collect();
        if ids.len() != profile.slot_ids.len()
            || ids.contains(&0)
            || !profile
                .one_handed_weapon_classes
                .is_disjoint(&profile.two_handed_weapon_classes)
            || profile
                .dual_wield_classes
                .values()
                .any(|classes| !classes.is_subset(&profile.one_handed_weapon_classes))
        {
            return Err("invalid placement profile IDs or weapon hand rules".into());
        }
        for label in [
            "頭上",
            "頭中",
            "頭下",
            "飾品左",
            "飾品右",
            "右手(武器)",
            "左手(盾牌)",
            "投擲物品",
            "披肩",
            "服飾斗篷",
        ] {
            if !profile.slot_ids.contains_key(label) {
                return Err(format!("missing placement slot {label}"));
            }
        }
        let jobs: HashSet<_> = jobs
            .ids()
            .filter(|id| !profile.disabled_jobs.contains(id))
            .collect();
        if jobs.is_empty() {
            return Err("no supported occupations".into());
        }
        let mut aliases = HashMap::new();
        for (id, name) in names {
            if jobs.contains(&id) {
                aliases.entry(name).or_insert_with(HashSet::new).insert(id);
            }
        }
        if !jobs
            .iter()
            .all(|id| aliases.values().any(|set| set.contains(id)))
        {
            return Err("missing occupation label in placement source".into());
        }
        for name in ["全職業", "所有職業"] {
            aliases.insert(name.into(), jobs.clone());
        }
        for name in ["初學者以外的全職業", "除了初學者之外,全職業"] {
            let mut subset = jobs.clone();
            subset.remove(&4307);
            aliases.insert(name.into(), subset);
        }
        for (name, family) in &profile.job_families {
            // Explicit original class-family tokens may be slash-separated
            // with the series suffix on only the final token.
            aliases
                .entry(name.clone())
                .or_insert_with(|| family.intersection(&jobs).copied().collect());
            for suffix in ["系", "系列"] {
                aliases.insert(
                    format!("{name}{suffix}"),
                    family.intersection(&jobs).copied().collect(),
                );
            }
        }
        for (name, ids) in &profile.occupation_aliases {
            aliases.insert(name.clone(), ids.intersection(&jobs).copied().collect());
        }
        let slot = |name: &str| {
            profile
                .slot_ids
                .get(name)
                .copied()
                .ok_or_else(|| format!("unknown slot label {name}"))
        };
        for value in policy
            .head_parts
            .iter()
            .chain(&policy.accessory_parts)
            .chain(policy.part_aliases.values())
            .chain(policy.costume_mapping.keys())
            .chain(policy.costume_mapping.values())
            .chain(policy.shadow_mapping.keys())
            .chain(policy.shadow_mapping.values())
            .chain(std::iter::once(&policy.pet_egg.part))
        {
            slot(value)?;
        }
        if !policy.pet_egg.block_other_fields {
            return Err("pet policy must not grant ordinary placement".into());
        }
        let pet_pattern = Regex::new(&policy.pet_egg.pattern).map_err(|e| e.to_string())?;
        let regex_ci = |s: &str| {
            RegexBuilder::new(s)
                .case_insensitive(true)
                .build()
                .map_err(|e| e.to_string())
        };
        let mut costume = HashMap::new();
        for (label, rule) in &policy.costume_cards.slots {
            costume.insert(
                slot(label)?,
                NameMatch {
                    pattern: regex_ci(&rule.pattern)?,
                    exact: rule.exact_names.clone(),
                },
            );
        }
        if profile
            .supplemental_costume_targets
            .iter()
            .any(|(id, slots)| {
                *id == 0 || slots.is_empty() || slots.iter().any(|s| !costume.contains_key(s))
            })
        {
            return Err("invalid supplemental costume attachment target".into());
        }
        if profile.supplemental_enchant_routes.iter().any(|r| {
            r.hosts.is_empty()
                || r.items.is_empty()
                || r.hosts.contains(&0)
                || r.items.contains(&0)
                || usize::from(r.socket) >= PHYSICAL_SOCKETS
                || r.evidence.trim().is_empty()
        }) {
            return Err("invalid supplemental enchant route".into());
        }
        let exclude = policy
            .field_policies
            .cards
            .exclude_costume_names
            .patterns
            .iter()
            .map(|p| regex_ci(p))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            profile,
            policy,
            jobs,
            aliases,
            pet_pattern,
            costume,
            exclude,
        })
    }

    fn slot(&self, name: &str) -> u16 {
        self.profile.slot_ids[name]
    }
    fn slots<'a>(&self, names: impl IntoIterator<Item = &'a String>) -> HashSet<u16> {
        names.into_iter().map(|name| self.slot(name)).collect()
    }
    fn parts(&self, value: &str, headgear: bool) -> HashSet<u16> {
        let v = compact(value);
        let one = |label: &str| HashSet::from([self.slot(label)]);
        if ["飾品", "액세서리", "액세사리", "악세사리", "裝飾品"]
            .iter()
            .any(|p| v.starts_with(p))
        {
            let left = v.contains(['左', '왼']);
            let right = v.contains("右") || v.contains("오른");
            return if left != right {
                one(if left { "飾品左" } else { "飾品右" })
            } else {
                self.slots(&self.policy.accessory_parts)
            };
        }
        if ["頭具", "頭盔", "투구"].contains(&v.as_str()) {
            return if headgear {
                self.slots(&self.policy.head_parts)
            } else {
                HashSet::new()
            };
        }
        if v.contains('頭') || v.starts_with(['上', '中', '下', '상', '중', '하']) {
            let result: HashSet<_> = [
                ('上', '상', "頭上"),
                ('中', '중', "頭中"),
                ('下', '하', "頭下"),
            ]
            .iter()
            .filter(|(zh, ko, _)| v.contains([*zh, *ko]))
            .map(|(_, _, label)| self.slot(label))
            .collect();
            if !result.is_empty() {
                return result;
            }
        }
        if let Some(label) = self.policy.part_aliases.get(&v) {
            return one(label);
        }
        if self.policy.weapon_series.contains(&v) {
            return one("右手(武器)");
        }
        if [
            "投射物",
            "投擲武器",
            "箭矢",
            "箭",
            "子彈",
            "砲彈",
            "炮彈",
            "彈藥",
            "飛鏢",
            "苦無",
            "투사체",
            "던지는무기",
            "던지는단검",
            "수리검",
            "화살",
            "탄환",
            "총알",
            "포탄",
        ]
        .contains(&v.as_str())
        {
            return one("投擲物品");
        }
        HashSet::new()
    }
    fn mapped(&self, parts: &HashSet<u16>, mapping: &HashMap<String, String>) -> HashSet<u16> {
        mapping
            .iter()
            .filter(|(from, _)| parts.contains(&self.slot(from)))
            .map(|(_, to)| self.slot(to))
            .collect()
    }

    fn fields(&self, lines: &[String]) -> HashMap<String, String> {
        let mut fields = HashMap::new();
        for original in lines {
            let mut line = original.replace('︰', ":");
            for label in ["系列", "位置", "계열", "위치"] {
                if let Some(rest) = line.strip_prefix(label) {
                    if rest.starts_with(char::is_whitespace)
                        && !rest.trim_start().starts_with([':', '：'])
                    {
                        line = format!("{label}: {}", rest.trim_start());
                    }
                    break;
                }
            }
            let mut tokens = FIELD.captures_iter(&line).peekable();
            while let Some(token) = tokens.next() {
                let whole = token.get(0).unwrap();
                let start = whole.start();
                let end = tokens
                    .peek()
                    .map_or(line.len(), |next| next.get(0).unwrap().start());
                if start == 0 || line[..start].ends_with(char::is_whitespace) {
                    fields.insert(token[1].into(), line[whole.end()..end].trim().into());
                }
            }
        }
        fields
    }
    fn allowed_jobs(&self, lines: &[String], card: bool) -> Option<HashSet<u32>> {
        let mut found = false;
        let mut allowed = self.jobs.clone();
        for capture in lines.iter().filter_map(|line| JOB.captures(line)) {
            if card && &capture[1] == "裝備" {
                continue;
            }
            found = true;
            let field = capture[2].trim();
            if let Some(ids) = self.aliases.get(field) {
                allowed.retain(|id| ids.contains(id));
                continue;
            }
            let mut union = HashSet::new();
            for part in JOB_SPLIT.split(field) {
                let Some(ids) = self.aliases.get(part.trim()) else {
                    return Some(HashSet::new());
                };
                union.extend(ids.iter().copied());
            }
            allowed.retain(|id| union.contains(id));
        }
        found.then_some(allowed)
    }
    fn minimum_level(lines: &[String]) -> Option<u16> {
        let mut minimum = 1;
        for row in lines.iter().filter_map(|line| LEVEL.captures(line)) {
            let value = row[1].trim();
            // Official 無 is an explicit no-level restriction, not missing evidence.
            if value == "無" {
                continue;
            }
            if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            minimum = minimum.max(value.parse().ok()?);
        }
        Some(minimum)
    }

    /// Normalize only iteminfo facts; do not silently infer equipment
    /// capabilities from arbitrary effect prose or coincidental display names.
    pub fn facts(&self, item: &ItemInfo) -> ItemFacts {
        let lines: Vec<_> = item.description.iter().map(|line| clean(line)).collect();
        let name = clean(&item.base_name);
        let fields = self.fields(&lines);
        let field = |keys: &[&str]| -> &str {
            keys.iter()
                .find_map(|key| fields.get(*key).map(String::as_str))
                .unwrap_or("")
        };
        let series = compact(field(&["系列", "계열"]));
        let position = field(&["位置", "위치"]);
        let (kind, slots) = if ["卡片", "카드"].contains(&series.as_str()) {
            let target = field(&["裝備", "裝置", "장착", "位置", "위치"]);
            if target.contains("附魔") || target.contains("인챈트") {
                (SourceKind::Enchant, HashSet::new())
            } else {
                (SourceKind::Card, self.parts(target, true))
            }
        } else if COSTUME_NAME.is_match(&name)
            && (self.parts(&series, false).contains(&self.slot("披肩"))
                || self.parts(position, false).contains(&self.slot("披肩")))
        {
            (
                SourceKind::Equipment,
                HashSet::from([self.slot("服飾斗篷")]),
            )
        } else if ["服飾", "의상"].iter().any(|p| series.starts_with(p)) {
            (
                SourceKind::Equipment,
                self.mapped(&self.parts(position, false), &self.policy.costume_mapping),
            )
        } else if ["影子", "쉐도우", "섀도우"]
            .iter()
            .any(|p| series.starts_with(p))
        {
            let position = ["影子", "쉐도우", "섀도우"]
                .iter()
                .find_map(|p| position.strip_prefix(p))
                .unwrap_or(position);
            (
                SourceKind::Equipment,
                self.mapped(
                    &self.parts(position.trim(), false),
                    &self.policy.shadow_mapping,
                ),
            )
        } else if ["頭具", "頭盔", "투구"].contains(&series.as_str()) {
            (SourceKind::Equipment, self.parts(position, false))
        } else {
            let parts = self.parts(&series, false);
            if !parts.is_empty() {
                (SourceKind::Equipment, parts)
            } else if ["附魔", "特殊附魔", "特殊附魔石", "특수인챈트"].contains(&series.as_str())
            {
                (SourceKind::Enchant, HashSet::new())
            } else {
                (SourceKind::Unknown, HashSet::new())
            }
        };
        let exclusion = &self.policy.field_policies.cards.exclude_costume_names;
        let excluded_ordinary_card = exclusion.enabled
            && (exclusion.exact_names.contains(&name)
                || self.exclude.iter().any(|pattern| pattern.is_match(&name)));
        let mut costume_targets: HashSet<_> = self
            .costume
            .iter()
            .filter(|(_, rule)| {
                self.policy
                    .costume_cards
                    .keywords
                    .iter()
                    .any(|word| name.contains(word))
                    || rule.exact.contains(&name)
                    || rule.pattern.is_match(&name)
            })
            .map(|(&slot, _)| slot)
            .collect();
        if costume_targets.is_empty() {
            if let Some(targets) = self.profile.supplemental_costume_targets.get(&item.id) {
                costume_targets.extend(targets.iter().copied());
            }
        }
        let pet = self.pet_pattern.is_match(&name)
            && !(["服飾", "의상"].iter().any(|p| series.starts_with(p))
                && kind == SourceKind::Equipment
                && !slots.is_empty());
        // Iteminfo omits a universal consumable enum on TWRO. Only clear
        // description evidence is used for display-only categorization.
        let consumable_reference = kind == SourceKind::Unknown
            && !pet
            && lines.iter().any(|line| {
                let t = line.trim();
                (t.starts_with("使用後") || t.starts_with("使用時"))
                    && (t.contains("消耗")
                        || t.contains("消失")
                        || t.contains("恢復HP")
                        || t.contains("恢復SP")
                        || t.contains("HP恢復")
                        || t.contains("SP恢復"))
                    || t.starts_with("食用後")
                    || t.starts_with("飲用後")
                    || t.contains("體力恢復劑")
                    || t.contains("精神恢復劑")
                    || t.contains("治療劑") && t.contains("治療")
                    || t.contains("食用後") && (t.contains("HP") || t.contains("SP"))
            });
        ItemFacts {
            kind,
            slots,
            jobs: self.allowed_jobs(&lines, kind != SourceKind::Equipment),
            minimum_level: Self::minimum_level(&lines),
            excluded_ordinary_card,
            costume_targets,
            // The broad egg-name pattern must not override an explicit costume
            // equipment descriptor (e.g. 驚奇魔物蛋籃).
            pet,
            consumable_reference,
        }
    }

    fn requirements(
        &self,
        facts: &ItemFacts,
        equipment: bool,
    ) -> Result<Requirements, UnresolvedReason> {
        let minimum_base_level = facts.minimum_level.ok_or(UnresolvedReason::UnknownLevel)?;
        let jobs = match &facts.jobs {
            Some(set) if !set.is_empty() => Jobs::Only(set.clone().into()),
            Some(_) => return Err(UnresolvedReason::UnknownOccupation),
            None if equipment => return Err(UnresolvedReason::UnknownOccupation),
            None => Jobs::Any,
        };
        Ok(Requirements {
            jobs,
            minimum_base_level,
        })
    }

    /// A cannonball has exactly one projectile slot and no enhancement
    /// capabilities. Positive job evidence is independently derived from
    /// the validated allocation graph and cannon-flagged skill rules.
    fn cannonball_rule(
        &self,
        item: &ItemInfo,
        facts: &ItemFacts,
        meta: &ItemMetadata,
        cannon_jobs: &HashSet<u32>,
    ) -> Result<EquipmentRule, UnresolvedReason> {
        let slot = self.slot("投擲物品");
        let lines: Vec<_> = item.description.iter().map(|line| clean(line)).collect();
        let fields = self.fields(&lines);
        let series = fields.get("系列").or_else(|| fields.get("계열"));
        if meta.kind != ItemKind::Cannonball
            || facts.slots != HashSet::from([slot])
            || !series.is_some_and(|v| ["砲彈", "炮彈", "포탄"].contains(&compact(v).as_str()))
            || item.sockets != 0
            || !meta
                .value(ItemField::ProjectileElement)
                .is_some_and(|v| (0..10).contains(&v))
            || !meta.value(ItemField::CannonballAtk).is_some_and(|v| v > 0)
        {
            return Err(UnresolvedReason::ProjectileContext);
        }
        let mut jobs = cannon_jobs.clone();
        if let Some(explicit) = &facts.jobs {
            jobs.retain(|job| explicit.contains(job));
        }
        jobs.retain(|job| self.jobs.contains(job) && !self.profile.disabled_jobs.contains(job));
        if jobs.is_empty() {
            return Err(UnresolvedReason::ProjectileContext);
        }
        Ok(EquipmentRule {
            item: official(item.id),
            placements: vec![Placement {
                slot,
                requirements: Requirements {
                    jobs: Jobs::Only(jobs.into()),
                    minimum_base_level: facts
                        .minimum_level
                        .ok_or(UnresolvedReason::UnknownLevel)?,
                },
                card_target: slot,
                exclusive_slots: HashSet::new(),
                required_slots: HashSet::new(),
            }],
            card_sockets: 0,
            max_refine: 0,
            max_grade: 0,
        })
    }

    fn equipment_rule(
        &self,
        item: &ItemInfo,
        facts: &ItemFacts,
        meta: &ItemMetadata,
        cannon_jobs: &HashSet<u32>,
    ) -> Result<EquipmentRule, UnresolvedReason> {
        if facts.slots.is_empty() {
            return Err(UnresolvedReason::UnknownLocation);
        }
        if meta.kind == ItemKind::Cannonball || facts.slots.contains(&self.slot("投擲物品")) {
            return self.cannonball_rule(item, facts, meta, cannon_jobs);
        }
        let requirements = self.requirements(facts, true)?;
        if item.sockets as usize > PHYSICAL_SOCKETS {
            return Err(UnresolvedReason::SocketCount);
        }
        let mut placements = Vec::new();
        let right = self.slot("右手(武器)");
        let left = self.slot("左手(盾牌)");
        let weapon = facts.slots.contains(&right);
        let class = u32::try_from(meta.value_or_zero(ItemField::WeaponClass)).unwrap_or_default();
        if weapon
            && (!matches!(meta.kind, ItemKind::MeleeWeapon | ItemKind::RangedWeapon)
                || !(self.profile.one_handed_weapon_classes.contains(&class)
                    || self.profile.two_handed_weapon_classes.contains(&class)))
        {
            return Err(UnresolvedReason::UnknownWeaponClass);
        }
        let head = self.slots(&self.policy.head_parts);
        let costume_head = self.mapped(&head, &self.policy.costume_mapping);
        for &slot in &facts.slots {
            let mut exclusive_slots = HashSet::new();
            if slot == right && self.profile.two_handed_weapon_classes.contains(&class) {
                exclusive_slots.insert(left);
            }
            for head_slots in [&head, &costume_head] {
                if head_slots.contains(&slot) {
                    exclusive_slots.extend(
                        facts
                            .slots
                            .intersection(head_slots)
                            .copied()
                            .filter(|other| *other != slot),
                    );
                }
            }
            placements.push(Placement {
                slot,
                requirements: requirements.clone(),
                card_target: slot,
                exclusive_slots,
                required_slots: HashSet::new(),
            });
        }
        if weapon && self.profile.one_handed_weapon_classes.contains(&class) {
            let Jobs::Only(allowed) = &requirements.jobs else {
                unreachable!()
            };
            let dual: HashSet<_> = allowed
                .iter()
                .copied()
                .filter(|job| {
                    self.profile
                        .dual_wield_classes
                        .get(job)
                        .is_some_and(|classes| classes.contains(&class))
                })
                .collect();
            if !dual.is_empty() {
                placements.push(Placement {
                    slot: left,
                    card_target: right,
                    requirements: Requirements {
                        jobs: Jobs::Only(dual.into()),
                        ..requirements.clone()
                    },
                    exclusive_slots: HashSet::new(),
                    required_slots: HashSet::from([right]),
                });
            }
        }
        let level = if weapon {
            meta.value_or_zero(ItemField::WeaponLevel)
        } else {
            meta.value_or_zero(ItemField::ArmorLevel)
        };
        let lines = item
            .description
            .iter()
            .map(|line| clean(line))
            .collect::<Vec<_>>()
            .join(" ");
        let accessory = self.slots(&self.policy.accessory_parts);
        // Explicitly evidenced accessories with own refinement and grade
        // lines in the frozen official descriptions. Do not infer from a
        // partner item's refinement text or permit all accessories.
        let refinable =
            (!facts.slots.iter().any(|slot| accessory.contains(slot))
                || (self.profile.refinable_accessories.contains(&item.id)
                    && item.description.iter().map(|line| clean(line)).any(|line| {
                        line.starts_with("精煉+") || line.starts_with("[A階級] 精煉+")
                    })))
                && !facts
                    .slots
                    .iter()
                    .any(|slot| self.costume.contains_key(slot))
                && !["不可精煉", "無法精煉", "不能精煉"]
                    .iter()
                    .any(|s| lines.contains(s))
                && (lines.contains("精煉") || level >= 1);
        let gradable = refinable
            && !facts.slots.iter().any(|slot| (30..=35).contains(slot))
            && level == if weapon { 5 } else { 2 }
            && !["不可階級", "無法階級", "不可升階"]
                .iter()
                .any(|s| lines.contains(s))
            && (lines.contains("階級")
                // Exact official EP19 event identifies each eligible LV5 weapon.
                || (weapon && self.profile.explicit_gradable_weapons.contains(&item.id)));
        Ok(EquipmentRule {
            item: official(item.id),
            placements,
            card_sockets: item.sockets as u8,
            max_refine: if refinable { 20 } else { 0 },
            max_grade: if gradable { 4 } else { 0 },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnresolvedReason {
    MissingProgram,
    UnknownKind,
    UnknownOccupation,
    UnknownLocation,
    UnknownLevel,
    UnknownWeaponClass,
    SocketCount,
    ProjectileContext,
    SpecialPet,
    MissingEnchantRoute,
}
#[derive(Default)]
pub struct PlacementAudit {
    /// One item may carry multiple issues. Numeric IDs only; diagnostics are
    /// intended for the data maintainer, not a user-facing wall of text.
    pub unresolved: BTreeMap<UnresolvedReason, BTreeSet<u64>>,
    pub unresolved_enchant_codes: BTreeSet<String>,
    pub rejected_route_count: usize,
}
impl PlacementAudit {
    fn record(&mut self, reason: UnresolvedReason, id: u64) {
        self.unresolved.entry(reason).or_default().insert(id);
    }
}
pub struct OfficialPlacements {
    pub catalog: PlacementCatalog,
    pub audit: PlacementAudit,
    /// Pet eggs are a separate source category, not ordinary equipment.
    pub(crate) pets: BTreeMap<u64, Requirements>,
    /// Source categories captured during the same item classification pass.
    pub search_kinds: BTreeMap<u64, BTreeSet<SourceKind>>,
    /// One primary browse category per item, independent of the requested
    /// search facet. Keep compatibility attachment candidates separate.
    pub(crate) reference_kinds: BTreeMap<u64, SourceKind>,
    /// Read-only placement evidence, including items without executable effects.
    pub(crate) reference_slots: BTreeMap<u64, BTreeSet<u16>>,
    pub(crate) consumable_references: BTreeSet<u64>,
}

impl OfficialPlacements {
    /// Use a shared, previously loaded iteminfo and occurrence-level enchant
    /// parser. No per-request loading, no Python, and no duplicated scripts.
    pub fn register(
        items: &ItemInfoCatalog,
        programs: &LoadoutCatalog,
        rules: &SourceRules,
        codes: &BTreeMap<String, BTreeSet<u64>>,
        tables: &[EnchantTable],
        allocations: &BTreeMap<u32, Result<SkillAllocationTree, String>>,
        skill_rules: &SkillRuleCatalog,
    ) -> Result<Self, String> {
        let cannon_jobs = allocations
            .iter()
            .filter_map(|(&job, tree)| {
                tree.as_ref()
                    .ok()?
                    .nodes()
                    .any(|node| {
                        node.maximum > 0
                            && skill_rules
                                .get(&SkillId(Id::Official(
                                    NonZeroU32::new(node.id).expect("positive skill ID"),
                                )))
                                .is_some_and(|rule| rule.spec().skill_cannon)
                    })
                    .then_some(job)
            })
            .collect::<HashSet<_>>();
        let mut equipment = Vec::new();
        let mut cards = Vec::new();
        let mut slot_enchants = Vec::new();
        let mut audit = PlacementAudit::default();
        let mut pets = BTreeMap::new();
        let mut hosts = HashMap::new();
        let mut attachments = HashMap::new();
        let mut reference_slots = BTreeMap::new();
        let mut reference_kinds = BTreeMap::new();
        let mut consumable_references = BTreeSet::new();
        let mut search_kinds: BTreeMap<u64, BTreeSet<SourceKind>> = BTreeMap::new();
        for item in items.iter() {
            let facts = rules.facts(item);
            if !facts.slots.is_empty() {
                reference_slots.insert(item.id, facts.slots.iter().copied().collect());
            }
            if facts.consumable_reference {
                consumable_references.insert(item.id);
            }
            // Structured iteminfo kind is primary. The legacy costume keyword
            // policy describes possible attachments, not the kind of the item.
            // In particular, a wearable containing 貪婪 in its name is still
            // equipment, not an enchantment. Unknown rows need positive evidence.
            let reference_kind = if facts.pet {
                SourceKind::Pet
            } else if facts.kind == SourceKind::Card
                && facts.excluded_ordinary_card
                && !facts.costume_targets.is_empty()
            {
                SourceKind::Enchant
            } else if facts.kind != SourceKind::Unknown {
                facts.kind
            } else if !facts.costume_targets.is_empty()
                && item.description.iter().any(|line| {
                    let text = clean(line);
                    text.contains("服飾") && text.contains("欄位") && text.contains("賦予")
                })
            {
                SourceKind::Enchant
            } else {
                SourceKind::Unknown
            };
            if reference_kind != SourceKind::Unknown {
                reference_kinds.insert(item.id, reference_kind);
            }
            if facts.pet {
                search_kinds
                    .entry(item.id)
                    .or_default()
                    .insert(SourceKind::Pet);
            } else if facts.kind != SourceKind::Unknown {
                search_kinds.entry(item.id).or_default().insert(facts.kind);
            }
            if !facts.costume_targets.is_empty() {
                search_kinds
                    .entry(item.id)
                    .or_default()
                    .insert(SourceKind::Enchant);
            }
            let meta = match programs.item_metadata(item.id) {
                Ok(meta) => meta,
                Err(_) => {
                    if facts.kind != SourceKind::Unknown || facts.pet {
                        audit.record(UnresolvedReason::MissingProgram, item.id);
                    }
                    continue;
                }
            };
            if facts.kind == SourceKind::Unknown
                && !facts.costume_targets.is_empty()
                && meta.kind == ItemKind::Card
            {
                // A typed executable attachment plus its compatible costume
                // target is positive evidence even without an iteminfo series.
                reference_kinds
                    .entry(item.id)
                    .or_insert(SourceKind::Enchant);
            }
            if facts.pet {
                // Preserve the ordinary-placement exclusion for existing
                // clients; separately register executable, typed pet inputs.
                if let Ok(requirements) = rules.requirements(&facts, false) {
                    pets.insert(item.id, requirements);
                }
                audit.record(UnresolvedReason::SpecialPet, item.id);
                continue;
            }
            if facts.kind == SourceKind::Equipment {
                match rules.equipment_rule(item, &facts, meta, &cannon_jobs) {
                    Ok(rule) => {
                        // Cannonballs cannot receive host-bound attachments.
                        if meta.kind != ItemKind::Cannonball {
                            hosts.insert(item.id, rule.card_sockets);
                        }
                        equipment.push(rule);
                    }
                    Err(reason) => audit.record(reason, item.id),
                }
                continue;
            }
            if matches!(
                meta.kind,
                ItemKind::Armor
                    | ItemKind::MeleeWeapon
                    | ItemKind::RangedWeapon
                    | ItemKind::Ammo
                    | ItemKind::Cannonball
            ) {
                audit.record(UnresolvedReason::UnknownLocation, item.id);
                continue;
            }
            let requirements = match rules.requirements(&facts, false) {
                Ok(req) => req,
                Err(reason) => {
                    audit.record(reason, item.id);
                    continue;
                }
            };
            // A known effect and exact official route can identify an
            // enchant even where iteminfo omits its series/target.
            attachments.insert(item.id, requirements.clone());
            if facts.kind == SourceKind::Card && !facts.excluded_ordinary_card {
                if facts.slots.is_empty() {
                    audit.record(UnresolvedReason::UnknownLocation, item.id);
                } else {
                    cards.push(CardRule {
                        item: official(item.id),
                        targets: facts.slots,
                        requirements: requirements.clone(),
                    });
                }
            }
            for slot in facts.costume_targets {
                slot_enchants.push(SlotEnchantRule {
                    slot,
                    item: official(item.id),
                    requirements: requirements.clone(),
                });
            }
            if facts.kind == SourceKind::Unknown {
                audit.record(UnresolvedReason::UnknownKind, item.id);
            }
            if facts.kind == SourceKind::Enchant {
                audit.record(UnresolvedReason::MissingEnchantRoute, item.id);
            }
        }
        // Browse the same official enchant result identities as the enchant
        // tool, including those whose program or host placement is unavailable.
        // Reference browsing alone does not authorize an executable placement.
        for id in crate::enchant_source::reference_enchantment_ids(
            tables,
            codes,
            items.legacy_name_index(),
        ) {
            if items.get(id).is_some() {
                reference_kinds.entry(id).or_insert(SourceKind::Enchant);
            }
        }
        // Resolve the official client table first, using exactly the same
        // unique item-code resolver as the reference tools. Supplementary
        // numeric routes then use the identical validation and registration.
        let mut source_routes = Vec::new();
        let mut table_hosts = HashSet::new();
        let unique = |code: &str| -> Option<u64> {
            crate::enchant_source::resolve_item_code(codes, items.legacy_name_index(), code)
        };
        for table in tables {
            for target in &table.targets {
                let Some(host) = unique(target) else {
                    audit.unresolved_enchant_codes.insert(target.clone());
                    // Ambiguous table targets do not prove an exact route,
                    // nor do they prove the absence of a dedicated table.
                    let candidates: Vec<_> = match codes.get(target) {
                        Some(ids) => ids.iter().copied().collect(),
                        None => items.legacy_name_index().resource_ids(target).collect(),
                    };
                    table_hosts.extend(
                        candidates
                            .into_iter()
                            .filter(|id| hosts.contains_key(id))
                            .map(official),
                    );
                    continue;
                };
                if !hosts.contains_key(&host) {
                    continue;
                }
                table_hosts.insert(official(host));
                for (&socket, slot) in &table.slots {
                    for code in slot
                        .rows
                        .iter()
                        .flat_map(|row| std::iter::once(&row.output).chain(row.from.iter()))
                    {
                        let Some(item) = unique(code) else {
                            audit.unresolved_enchant_codes.insert(code.clone());
                            continue;
                        };
                        source_routes.push((host, socket, item));
                    }
                }
            }
        }
        let official_pairs: HashSet<_> = source_routes
            .iter()
            .map(|&(host, _, item)| (host, item))
            .collect();
        for supplement in &rules.profile.supplemental_enchant_routes {
            for &host in &supplement.hosts {
                // Historical routes are positive evidence, not a complete
                // table. A supplement alone must not disable generic search.
                for &item in &supplement.items {
                    // A newly shipped client route takes precedence even if
                    // its physical socket differs from historical evidence.
                    if !official_pairs.contains(&(host, item)) {
                        source_routes.push((host, supplement.socket, item));
                    }
                }
            }
        }
        let mut routes = HashSet::new();
        let mut enchants = Vec::new();
        for (host, socket, item) in source_routes {
            let (Some(&holes), Some(requirements)) = (hosts.get(&host), attachments.get(&item))
            else {
                audit.rejected_route_count += 1;
                continue;
            };
            if socket < holes || usize::from(socket) >= PHYSICAL_SOCKETS {
                audit.rejected_route_count += 1;
                continue;
            }
            if routes.insert((host, socket, item)) {
                reference_kinds.entry(item).or_insert(SourceKind::Enchant);
                search_kinds
                    .entry(item)
                    .or_default()
                    .insert(SourceKind::Enchant);
                enchants.push(EnchantRule {
                    host: official(host),
                    socket,
                    item: official(item),
                    requirements: requirements.clone(),
                });
                for reason in [
                    UnresolvedReason::UnknownKind,
                    UnresolvedReason::MissingEnchantRoute,
                ] {
                    if let Some(ids) = audit.unresolved.get_mut(&reason) {
                        ids.remove(&item);
                    }
                }
            }
        }
        for rule in &slot_enchants {
            if let Id::Official(id) = rule.item.0 {
                for reason in [
                    UnresolvedReason::UnknownKind,
                    UnresolvedReason::MissingEnchantRoute,
                ] {
                    if let Some(ids) = audit.unresolved.get_mut(&reason) {
                        ids.remove(&id.get());
                    }
                }
            }
        }
        audit.unresolved.retain(|_, ids| !ids.is_empty());
        let catalog = PlacementCatalog::new(rules.jobs.clone(), equipment, cards, enchants)?
            .with_slot_enchants(slot_enchants)?
            .with_enchant_table_hosts(table_hosts);
        Ok(Self {
            catalog,
            audit,
            pets,
            search_kinds,
            reference_kinds,
            reference_slots,
            consumable_references,
        })
    }
}
