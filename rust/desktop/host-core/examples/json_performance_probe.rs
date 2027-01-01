// Native project benchmark; anonymous fixtures only, no external APIs.
use ro_core::core::io::{
    project_json::{BuildDetails, Metadata, NativeProject, StoredEquipment, StoredId},
    runtime_catalog::RuntimeCatalog,
};
use ro_core::{Id, SkillId};
use ro_host_core::{persistence::Persistence, startup::LoadedData, status_projection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufRead, Write},
    num::NonZeroU32,
    path::Path,
    time::Instant,
};

const TARGETS: [u32; 10] = [
    21064, 20381, 21955, 21379, 22155, 22144, 22146, 22148, 21981, 22178,
];
const STAT_KEYS: [&str; 12] = [
    "str", "agi", "vit", "int", "dex", "luk", "pow", "sta", "wis", "spl", "con", "crt",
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
    fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            let j = self.next(i + 1);
            x.swap(i, j)
        }
    }
}
#[derive(Deserialize)]
struct Case {
    index: u64,
    job_id: u32,
    equipment: Vec<StoredEquipment>,
    get_values: BTreeMap<u32, i64>,
    targeted_combo: Option<u64>,
}
#[derive(Deserialize)]
struct Directed {
    case: Case,
    learned: BTreeMap<u32, u16>,
}
fn sid(id: u32) -> SkillId {
    SkillId(Id::Official(NonZeroU32::new(id).unwrap()))
}
fn generate(rt: &RuntimeCatalog) -> Result<(), Box<dyn std::error::Error>> {
    let stdin = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut accepted = 0;
    let mut rejected = 0;
    let mut combos = 0;
    let mut jobs = BTreeSet::new();
    let mut skills = BTreeSet::new();
    let mut buff_ids = BTreeSet::new();
    for (ordinal, line) in stdin.lock().lines().enumerate() {
        let d: Directed = serde_json::from_str(&line?)?;
        let c = d.case;
        let learned = d
            .learned
            .into_iter()
            .map(|(id, l)| ro_core::skill_allocation::LearnedSkill { id, level: l })
            .collect::<Vec<_>>();
        if rt.skill_allocation(c.job_id)?.validate(&learned).is_err() {
            rejected += 1;
            continue;
        }
        let mut rng =
            Rng(0x20261230215931 ^ c.index.wrapping_mul(0x9e3779b97f4a7c15) ^ u64::from(c.job_id));
        let mut possible = learned
            .iter()
            .filter(|s| {
                rt.skill_rules
                    .get(&sid(s.id))
                    .is_some_and(|rule| s.level > 0 && s.level <= rule.spec().max_level)
            })
            .collect::<Vec<_>>();
        if possible.is_empty() {
            rejected += 1;
            continue;
        }
        rng.shuffle(&mut possible);
        let attack = possible[0];
        let mut available = rt.buffs.selected_ids().collect::<Vec<_>>();
        available.sort_by_key(|id| String::from(*id));
        rng.shuffle(&mut available);
        let mut buffs = Vec::new();
        let desired = 4 + rng.next(9);
        for b in available {
            buffs.push(b);
            if rt.buffs.validate_selection(&buffs).is_err() {
                buffs.pop();
            }
            if buffs.len() >= desired {
                break;
            }
        }
        let mut stats = BTreeMap::from([
            ("base_level".to_string(), 275),
            ("job_level".to_string(), 60),
        ]);
        for (i, k) in STAT_KEYS.iter().enumerate() {
            stats.insert(
                k.to_string(),
                *c.get_values
                    .get(&(if i < 6 { 32 + i as u32 } else { 249 + i as u32 }))
                    .unwrap_or(&(if i < 6 { 1 } else { 0 })),
            );
        }
        let mut p = NativeProject {
            metadata: Metadata::default(),
            region: "TWRO".into(),
            job_id: c.job_id,
            stats,
            equipment: c.equipment,
            skills: learned
                .iter()
                .map(|s| (StoredId::Official(u64::from(s.id)), s.level))
                .collect(),
            target: None,
            details: BuildDetails {
                selected_buffs: buffs.clone(),
                attack_skill: Some(StoredId::Official(u64::from(attack.id))),
                attack_level: Some(attack.level),
                ..Default::default()
            },
            combat: Default::default(),
        };
        let mut projects = Vec::new();
        let mut valid = true;
        // A rejected case is counted, never patched or forced into the corpus.
        for target in TARGETS {
            p.target = Some(StoredId::Official(u64::from(target)));
            if p.validate().is_err()
                || !rt
                    .calculate_project(
                        &p,
                        Some(rt.monster_snapshot(target)?),
                        &rt.skill_rules,
                        true,
                    )
                    .is_ok_and(|x| x.calculation.complete() && !x.calculation.skills.is_empty())
            {
                valid = false;
                break;
            }
            projects.push(json!({"case":ordinal,"target":target,"project":p,"monster":rt.monster_snapshot(target)?}));
        }
        if !valid {
            rejected += 1;
            continue;
        }
        accepted += 1;
        if c.targeted_combo.is_some() {
            combos += 1
        }
        jobs.insert(c.job_id);
        skills.insert(attack.id);
        buff_ids.extend(buffs.into_iter().map(String::from));
        for p in projects {
            writeln!(out, "{}", serde_json::to_string(&p)?)?;
        }
    }
    eprintln!(
        "{}",
        json!({"accepted_builds":accepted,"rejected_builds":rejected,"targeted_combos":combos,"jobs":jobs.len(),"damage_skills":skills.len(),"buff_ids":buff_ids.len(),"targets_per_build":TARGETS.len()})
    );
    Ok(())
}
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}
fn run(root: &Path, work: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let loaded = LoadedData::load(root, work.join("none.json"))?;
    let rt = loaded.runtime;
    let skills = loaded.skills;
    let mut host = Persistence::new(loaded.persistence_catalogs);
    host.replace_runtime(Some(rt.clone()));
    let input = std::io::stdin();
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for line in input.lock().lines() {
        let row: Value = serde_json::from_str(&line?)?;
        let bytes = serde_json::to_vec(&row["project"])?;
        let t = Instant::now();
        let native = NativeProject::decode(&bytes)?;
        let decode = ms(t);
        std::fs::write(work.join("case.json"), &bytes)?;
        let session = host.open_project(&work.join("case.json"), None)?;
        let target = u32::try_from(row["target"].as_u64().unwrap())?;
        let monster = rt.monster_snapshot(target)?;
        let t = Instant::now();
        let core = rt.calculate_project(&native, Some(monster), skills.rules(), true)?;
        let core_ms = ms(t);
        let core_value = json!({"complete":core.calculation.complete(),"stats":core.calculation.character.effects.character.final_stats.total.0.map(|v|v.to_string()),"damage":core.calculation.skills.iter().map(|s|json!([s.damage.total_damage_min.to_string(),s.damage.total_damage.to_string()])).collect::<Vec<_>>()});
        let t = Instant::now();
        let mut projection = status_projection::project_live(
            &host,
            Some(&session.id),
            &session.draft,
            skills.rules(),
        )?;
        skills.annotate_damage_choices(&mut projection.damage_skills);
        let host_ms = ms(t);
        let t = Instant::now();
        let payload = serde_json::to_vec(&projection)?;
        let serialize = ms(t);
        let complete = projection.complete;
        writeln!(
            out,
            "{}",
            json!({"case":row["case"],"target":row["target"],"complete":complete,"core":core_value,"projection":serde_json::from_slice::<Value>(&payload)?,"bytes":payload.len(),"timing":{"json_decode_ms":decode,"core_ms":core_ms,"host_projection_ms":host_ms,"wire_serialize_ms":serialize}})
        )?;
        out.flush()?;
        host.release(&session.id);
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [mode, data] if mode == "generate" => generate(
            &RuntimeCatalog::load_with_embedded_profiles(Path::new(data))?,
        ),
        [mode, data, work] if mode == "run" => run(Path::new(data), Path::new(work)),
        _ => Err(
            "usage: generate <absolute data dir> | run <absolute data dir> <private temp work dir>"
                .into(),
        ),
    }
}
