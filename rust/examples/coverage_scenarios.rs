use ro_core::attack::BattleTarget;
use ro_core::buffs::BuffId;
use ro_core::character::{CharacterCalculation, CharacterRequest};
use ro_core::combat::{CombatRequest, DamageModifiers, SkillUse, SkillWeights};
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use ro_core::defense::DefenseTarget;
use ro_core::legality::{Attachment, Player};
use ro_core::skill_allocation::{LearnedSkill, SkillAllocationTree};
use ro_core::stats::StatVector;
use ro_core::status::PoolInput;
use ro_core::{Build, Equipment, Id, ItemId, SkillId};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::{
    collections::BTreeMap,
    io::{self, BufRead, Write},
    num::{NonZeroU32, NonZeroU64},
    path::Path,
};
const TARGETS: [u32; 10] = [
    21064, 20381, 21955, 21379, 22155, 22144, 22146, 22148, 21981, 22178,
];
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % (n as u64)) as usize
    }
    fn shuffle<T>(&mut self, a: &mut [T]) {
        for i in (1..a.len()).rev() {
            let j = self.next(i + 1);
            a.swap(i, j)
        }
    }
}
#[derive(Deserialize)]
struct Gear {
    slot: u16,
    item: u64,
    refine: u8,
    grade: u8,
    cards: Vec<Option<u64>>,
    enchants: Vec<Option<u64>>,
}
#[derive(Deserialize)]
struct Case {
    index: u64,
    job_id: u32,
    equipment: Vec<Gear>,
    get_values: BTreeMap<u32, i128>,
}
fn iid(id: u64) -> ItemId {
    ItemId(Id::Official(NonZeroU64::new(id).unwrap()))
}
fn sid(id: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(id).unwrap()))
}
fn allocate(tree: &SkillAllocationTree, rng: &mut Rng) -> Vec<LearnedSkill> {
    let mut levels = Vec::new();
    let count = tree.inspect(&[]).points.len();
    for r in 0..count {
        let mut nodes: Vec<_> = tree.nodes().filter(|n| n.region == r && !n.quest).collect();
        rng.shuffle(&mut nodes);
        let max = tree.inspect(&levels).points[r].maximum;
        // Earlier stages fully funded; final stage varies from half to full.
        let target = if r + 1 == count {
            (max / 2).max(1) + rng.next((max - max / 2 + 1) as usize) as u32
        } else {
            max
        };
        for _ in 0..(nodes.len() * 3).max(1) {
            let used = tree.inspect(&levels).points[r].used;
            if used >= target {
                break;
            }
            let mut progressed = false;
            for n in &nodes {
                let old = levels
                    .iter()
                    .find(|v: &&LearnedSkill| v.id == n.id)
                    .map_or(0, |v| v.level);
                if old >= n.maximum {
                    continue;
                }
                let max_inc = u32::from(n.maximum - old).min(target - used).max(1);
                let desired = old + (1 + rng.next(max_inc as usize)) as u16;
                if let Ok(edit) = tree.edit(&levels, n.id, desired) {
                    if edit.report.is_valid() && edit.levels != levels {
                        levels = edit.levels;
                        progressed = true;
                        break;
                    }
                }
            }
            if !progressed {
                break;
            }
            rng.shuffle(&mut nodes);
        }
    }
    levels.retain(|v| v.level > 0);
    assert!(tree.validate(&levels).is_ok());
    levels
}
fn snapshot(c: &CharacterCalculation) -> Value {
    let mut totals: Vec<_> = c
        .effects
        .effects
        .totals
        .iter()
        .map(|x| {
            (
                format!("{:?}", x.key),
                x.exact.numerator().to_string(),
                x.exact.divisor(),
            )
        })
        .collect();
    totals.sort_unstable();
    let enabled: BTreeMap<_, _> = c.enabled_skills.iter().map(|(k, v)| (*k, *v)).collect();
    let mut used: Vec<_> = c.used_skills.iter().copied().collect();
    used.sort();
    json!([c.status, totals, enabled, used, c.effect_diagnostic_count()])
}
/// Source-resolved routes are only candidates. Each occurrence must pass
/// the real Core attachment and complete-piece validation for its job and slot.
#[derive(Default)]
struct EnchantPool {
    routes: BTreeMap<u64, BTreeMap<u8, BTreeSet<u64>>>,
    reachable: BTreeSet<u64>,
    selected: BTreeSet<u64>,
}
impl EnchantPool {
    fn new(rt: &RuntimeCatalog) -> Self {
        let mut p = Self::default();
        let unique = |code: &str| {
            rt.item_codes
                .get(code)
                .filter(|ids| ids.len() == 1)
                .and_then(|ids| ids.first().copied())
        };
        for t in &rt.enchant_occurrences {
            for target in &t.targets {
                let Some(host) = unique(target) else { continue };
                for (&socket, slot) in &t.slots {
                    for row in &slot.rows {
                        if let Some(id) =
                            unique(&row.output).filter(|&id| rt.programs.item_metadata(id).is_ok())
                        {
                            p.routes
                                .entry(host)
                                .or_default()
                                .entry(socket)
                                .or_default()
                                .insert(id);
                        }
                    }
                }
            }
        }
        p
    }
    fn sample(
        &mut self,
        rt: &RuntimeCatalog,
        job: u32,
        gear: &mut [Equipment],
        rng: &mut Rng,
    ) -> Vec<u64> {
        let player = Player {
            job_id: job,
            base_level: 275,
        };
        let mut chosen = Vec::new();
        for piece in gear {
            let Id::Official(host) = piece.item.0 else {
                continue;
            };
            let Some(slots) = self.routes.get(&host.get()) else {
                continue;
            };
            for (&socket, ids) in slots {
                let pos = usize::from(socket);
                if piece.cards.get(pos).is_some_and(Option::is_some)
                    || piece.enchants.get(pos).is_some_and(Option::is_some)
                {
                    continue;
                }
                let allowed: Vec<_> = ids
                    .iter()
                    .copied()
                    .filter(|id| {
                        rt.placements
                            .catalog
                            .attachment_candidate(
                                player,
                                piece.slot,
                                &piece.item,
                                socket,
                                Attachment::Enchant,
                                &iid(*id),
                            )
                            .is_ok()
                    })
                    .collect();
                self.reachable.extend(allowed.iter().copied());
                let unseen: Vec<_> = allowed
                    .iter()
                    .copied()
                    .filter(|id| !self.selected.contains(id))
                    .collect();
                let candidates = if unseen.is_empty() { &allowed } else { &unseen };
                if candidates.is_empty() {
                    continue;
                }
                let id = candidates[rng.next(candidates.len())];
                let previous = piece.enchants.clone();
                piece
                    .enchants
                    .resize(piece.enchants.len().max(pos + 1), None);
                piece.enchants[pos] = Some(iid(id));
                if rt
                    .placements
                    .catalog
                    .validate_piece(&rt.programs, player, piece)
                    .is_ok()
                {
                    self.selected.insert(id);
                    chosen.push(id);
                } else {
                    piece.enchants = previous;
                }
            }
        }
        chosen
    }
}
fn run(rt: &RuntimeCatalog, c: Case, enchants: &mut Option<EnchantPool>) -> Value {
    let mut rng =
        Rng(0x20261229080713 ^ c.index.wrapping_mul(0x9e3779b97f4a7c15) ^ u64::from(c.job_id));
    let tree = rt.skill_allocation(c.job_id).unwrap();
    let mut learned = allocate(tree, &mut rng);
    assert!(tree.validate(&learned).is_ok());
    // If initial random distribution has no damage-bearing learned skill, try
    // a different legal point allocation; never invent a learned level.
    let mut candidates: Vec<_> = learned
        .iter()
        .filter(|v| {
            rt.skill_rules
                .get(&sid(v.id))
                .is_some_and(|r| v.level <= r.spec().max_level)
        })
        .cloned()
        .collect();
    for _ in 0..4 {
        if !candidates.is_empty() {
            break;
        }
        learned = allocate(tree, &mut rng);
        candidates = learned
            .iter()
            .filter(|v| {
                rt.skill_rules
                    .get(&sid(v.id))
                    .is_some_and(|r| v.level <= r.spec().max_level)
            })
            .cloned()
            .collect();
    }
    let skill_json = json!(learned
        .iter()
        .map(|s| (s.id, s.level))
        .collect::<BTreeMap<_, _>>());
    if candidates.is_empty() {
        return json!({"index":c.index,"job":c.job_id,"learned":skill_json,"skipped":"no learned damage rule"});
    }
    rng.shuffle(&mut candidates);
    let selections: Vec<_> = candidates
        .iter()
        .take(2)
        .map(|s| SkillUse {
            id: sid(s.id),
            level: s.level,
            element_override: None,
            formula_override: None,
            weights: SkillWeights::default(),
        })
        .collect();
    let mut eligible: Vec<_> = rt.buffs.selected_ids().collect();
    rng.shuffle(&mut eligible);
    let desired = 4 + rng.next(9);
    let mut buffs: Vec<BuffId> = Vec::new();
    for b in eligible {
        buffs.push(b);
        if rt.buffs.validate_selection(&buffs).is_err() {
            buffs.pop();
        }
        if buffs.len() >= desired {
            break;
        }
    }
    assert!(rt.buffs.validate_selection(&buffs).is_ok());
    let mut gear: Vec<Equipment> = c
        .equipment
        .into_iter()
        .map(|p| Equipment {
            slot: p.slot,
            item: iid(p.item),
            refine: p.refine,
            grade: p.grade,
            cards: p.cards.into_iter().map(|v| v.map(iid)).collect(),
            enchants: p.enchants.into_iter().map(|v| v.map(iid)).collect(),
        })
        .collect();
    let sampled_enchants = enchants
        .as_mut()
        .map(|p| {
            p.sample(
                rt,
                c.job_id,
                &mut gear,
                &mut Rng(c.index ^ 0x20261229081555),
            )
        })
        .unwrap_or_default();
    let mut build = Build {
        job_id: c.job_id,
        equipment: gear,
        skills: learned.iter().map(|v| (sid(v.id), v.level)).collect(),
        target: None,
    };
    let stats = StatVector(std::array::from_fn(|i| {
        *c.get_values
            .get(&(if i < 6 { 32 + i as u32 } else { 249 + i as u32 }))
            .unwrap_or(&if i < 6 { 1 } else { 0 })
    }));
    // Strict Core placement and allocation checks before combat. Older frozen
    // generator's legal pool is not presumed equivalent to current Core.
    let mut results = Vec::new();
    for id in TARGETS {
        let m = rt
            .monster_snapshot(id)
            .expect("fixed target must be complete");
        build.target = m.id();
        let request = |selected| CharacterRequest {
            build: &build,
            base_level: 275,
            job_level: 60,
            base_stats: stats,
            include_job_bonus: true,
            hp: PoolInput {
                manual: 0,
                current_percent: 100,
            },
            sp: PoolInput {
                manual: 0,
                current_percent: 100,
            },
            use_logout_values: false,
            selected_buffs: selected,
            notes: &[],
            attack_selections: &[],
            dynamic_skills: &[],
            rune: None,
            target: Some(m),
            traced: false,
        };
        let base = match rt.calculate_character(request(&[])) {
            Ok(x) => x,
            Err(e) => {
                return json!({"index":c.index,"job":c.job_id,"learned":skill_json,"rejected":format!("{e:?}"),"buffs":buffs,"results":results})
            }
        };
        if !base.complete() {
            return json!({"index":c.index,"job":c.job_id,"learned":skill_json,"rejected":"baseline character incomplete","diagnostics":base.issues(),"buffs":buffs,"results":results});
        }
        let baseline = snapshot(&base);
        let calculate = |skills| {
            rt.calculate_combat(CombatRequest {
                character: request(&buffs),
                custom_target: None,
                skills,
                modifiers: DamageModifiers::default(),
            })
        };
        match calculate(&selections) {
            Err(e) => results.push(json!({"target":id,"error":format!("{e:?}")})),
            Ok(result) => {
                if !result.complete() {
                    results.push(
                        json!({"target":id,"error":"incomplete combat","issues":result.issues()}),
                    );
                    continue;
                }
                let buffed = snapshot(&result.character);
                let damage: Vec<_> = result
                    .skills
                    .iter()
                    .map(|x| {
                        json!([
                            match x.id.0 {
                                Id::Official(id) => id.get(),
                                Id::Custom(_) => unreachable!(),
                            },
                            x.level,
                            x.damage.total_damage_min,
                            x.damage.total_damage,
                            x.damage
                                .raw_segments
                                .iter()
                                .map(|s| (
                                    s.damage_by_hit_min,
                                    s.damage_by_hit,
                                    s.total_damage_min,
                                    s.total_damage,
                                    s.times
                                ))
                                .collect::<Vec<_>>()
                        ])
                    })
                    .collect();
                let mut valid = true;
                for (i, selected) in selections.iter().enumerate() {
                    match calculate(std::slice::from_ref(selected)) {
                        Ok(single) => {
                            let x = &single.skills[0];
                            let multi = &result.skills[i];
                            if !single.complete()
                                || snapshot(&single.character) != buffed
                                || x.damage.total_damage != multi.damage.total_damage
                                || x.damage.total_damage_min != multi.damage.total_damage_min
                                || x.damage
                                    .raw_segments
                                    .iter()
                                    .map(|s| {
                                        (
                                            s.damage_by_hit_min,
                                            s.damage_by_hit,
                                            s.total_damage_min,
                                            s.total_damage,
                                            s.times,
                                        )
                                    })
                                    .collect::<Vec<_>>()
                                    != multi
                                        .damage
                                        .raw_segments
                                        .iter()
                                        .map(|s| {
                                            (
                                                s.damage_by_hit_min,
                                                s.damage_by_hit,
                                                s.total_damage_min,
                                                s.total_damage,
                                                s.times,
                                            )
                                        })
                                        .collect::<Vec<_>>()
                            {
                                valid = false
                            }
                        }
                        Err(_) => valid = false,
                    }
                }
                let defense = result.character.defense_profile(
                    275,
                    DefenseTarget::from_battle(
                        BattleTarget::try_from(m).unwrap(),
                        Some(m.element_id as u32),
                    ),
                );
                if rt
                    .calculate_character(request(&[]))
                    .map(|x| snapshot(&x) != baseline)
                    .unwrap_or(true)
                {
                    valid = false
                }
                // Coverage distinguishes a visited multiplier stage from one
                // that actually changed a numerical lane; rounding alone is
                // separate from mathematical change before rounding.
                let mut stages: BTreeMap<String, [u64; 3]> = BTreeMap::new();
                let mut formulas = Vec::new();
                for skill in &result.skills {
                    let skill_id = match skill.id.0 {
                        Id::Official(id) => id.get(),
                        Id::Custom(_) => unreachable!(),
                    };
                    for plan in &skill.plan.segments {
                        formulas.push((skill_id, format!("{:?}", plan.source)));
                    }
                    for segment in &skill.damage.raw_segments {
                        for step in &segment.steps {
                            let entry = stages.entry(format!("{:?}", step.stage)).or_default();
                            entry[0] += 1;
                            let lanes = std::iter::once(&step.max).chain(step.min.as_ref());
                            if lanes.clone().any(|lane| lane.unrounded != lane.before) {
                                entry[1] += 1;
                            }
                            if lanes.clone().any(|lane| lane.after != lane.before) {
                                entry[2] += 1;
                            }
                        }
                    }
                }
                formulas.sort_unstable();
                formulas.dedup();
                results.push(json!({"target":id,"complete":true,"stage_coverage":stages,"formula_coverage":formulas,"single_multi_isolation":valid,"buff_changes_effects_or_status":baseline!=buffed,"damage":damage,"defense_ok":defense.is_ok(),"optional_timing_unavailable":result.skills.iter().filter(|s|s.timing.is_err()).count(),"timing_issues":result.skills.iter().filter_map(|s|s.timing.as_ref().err().map(|reason|json!([format!("{:?}",s.id),reason]))).collect::<Vec<_>>()}))
            }
        }
    }
    json!({"index":c.index,"job":c.job_id,"learned":skill_json,"buffs":buffs,"sampled_enchants":sampled_enchants,"results":results})
}
fn main() {
    let rt = RuntimeCatalog::load_with_embedded_profiles(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../data"),
    )
    .unwrap();
    let jobs = [
        4252, 4253, 4254, 4255, 4256, 4257, 4258, 4259, 4260, 4261, 4262, 4263, 4264, 4302, 4303,
        4304, 4305, 4306, 4307, 4308,
    ];
    let mut eligible = std::collections::BTreeSet::new();
    let mut configured: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for job in jobs {
        for node in rt.skill_allocation(job).unwrap().nodes() {
            if rt.skill_rules.get(&sid(node.id)).is_some() {
                eligible.insert(node.id);
            }
        }
    }
    for &id in &eligible {
        let spec = rt.skill_rules.get(&sid(id)).unwrap().spec();
        for (name, present) in [
            ("main_special", spec.special_formula.is_some()),
            ("combo", spec.combo.is_some()),
            (
                "special_combo",
                spec.combo
                    .as_ref()
                    .is_some_and(|s| s.special_formula.is_some()),
            ),
            ("critical", spec.critical_formula.is_some()),
            ("special_atk", spec.special_atk_formula.is_some()),
            (
                "round_bonus",
                !matches!(spec.round_bonus, ro_core::skill_rules::RoundBonus::None),
            ),
        ] {
            if present {
                configured.entry(name).or_default().push(id);
            }
        }
    }
    let mut enchant_ids = std::collections::BTreeSet::new();
    for table in &rt.enchant_occurrences {
        for slot in table.slots.values() {
            for row in &slot.rows {
                if let Some(ids) = rt
                    .item_codes
                    .get(&row.output.to_ascii_lowercase())
                    .or_else(|| rt.item_codes.get(&row.output))
                {
                    if ids.len() == 1 {
                        let id = *ids.iter().next().unwrap();
                        if rt.programs.item_metadata(id).is_ok() {
                            enchant_ids.insert(id);
                        }
                    }
                }
            }
        }
    }
    eprintln!(
        "COVERAGE_CATALOG {}",
        json!({"official_rule_count":rt.skill_rules.len(),"eligible_skill_ids":eligible,"configured":configured,"buff_catalog_count":rt.buffs.selected_ids().count(),"source_resolved_enchant_ids":enchant_ids.len(),"registered_host_socket_enchant_rules":rt.placements.catalog.enchant_count(),"registered_slot_enchant_rules":rt.placements.catalog.slot_enchant_count()})
    );
    for id in TARGETS {
        let m = rt.monster_snapshot(id).unwrap();
        eprintln!(
            "target {} {} element {} lv {} size {} race {} class {} DEF {} MDEF {} RES {} MRES {}",
            id,
            m.name,
            m.element_id,
            m.element_lv,
            m.size_id,
            m.race_id,
            m.class_id,
            m.def_after,
            m.mdef_after,
            m.res,
            m.mres
        );
    }
    let mut enchants = std::env::args()
        .any(|a| a == "--sample-enchants")
        .then(|| EnchantPool::new(&rt));
    let stdin = io::stdin();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in stdin.lock().lines() {
        let case: Case = serde_json::from_str(&line.unwrap()).unwrap();
        serde_json::to_writer(&mut out, &run(&rt, case, &mut enchants)).unwrap();
        writeln!(out).unwrap();
        out.flush().unwrap()
    }
    if let Some(p) = enchants {
        eprintln!(
            "ENCHANT_COVERAGE {}",
            json!({"reachable_ids":p.reachable,"selected_ids":p.selected})
        );
    }
}
