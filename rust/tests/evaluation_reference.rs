use ro_core::effects::{lower_equipment, Instruction, Metric, Unit};
use ro_core::equipment::{equip_script, twro_blocks};
use ro_core::eval::{Context, GradeInput, Value};
use ro_core::execute::{execute_equipment_traced, EvaluatedAction, ResolvedTarget, TraceValue};
use serde::Deserialize;
use serde_json::{json, Value as Json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::num::NonZeroU64;

#[derive(Deserialize)]
struct Profile {
    name: String,
    current_slot: u32,
    get_values: HashMap<u32, i128>,
    refine: HashMap<u32, i128>,
    grade: HashMap<u32, i128>,
    slot_grades: HashMap<u32, i128>,
    weapon_levels: HashMap<u32, i128>,
    armor_levels: HashMap<u32, i128>,
    weapon_classes: HashMap<u32, i128>,
    slot_items: HashMap<u32, u64>,
    enabled_skills: HashMap<u32, i128>,
    used_skills: HashSet<u32>,
    pure_jobs: HashSet<u32>,
    variables: HashMap<String, i128>,
}

impl Profile {
    fn context(&self) -> Context {
        Context {
            current_slot: Some(self.current_slot),
            get_values: self
                .get_values
                .iter()
                .map(|(&key, &value)| (key, Value::Int(value)))
                .collect(),
            refine: self.refine.clone(),
            grade: GradeInput::Slots(self.grade.clone()),
            slot_grades: self.slot_grades.clone(),
            weapon_levels: self.weapon_levels.clone(),
            armor_levels: self.armor_levels.clone(),
            weapon_classes: self.weapon_classes.clone(),
            slot_items: self.slot_items.clone(),
            enabled_skills: self.enabled_skills.clone(),
            used_skills: self.used_skills.clone(),
            pure_jobs: self.pure_jobs.clone(),
            premium_pc_cafe: self.variables.get("premium_pc_cafe").copied().unwrap_or(0),
            job_group2: self.variables.get("job_group2").copied(),
            variables: self
                .variables
                .iter()
                .map(|(key, &value)| (key.clone(), Value::Int(value)))
                .collect(),
            ..Context::default()
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum PatchField {
    GetValues,
    Refine,
    Grade,
    SlotGrades,
    WeaponLevels,
    ArmorLevels,
    WeaponClasses,
    SlotItems,
    EnabledSkills,
    UsedSkills,
    PureJobs,
    Variables,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PatchKey {
    Id(u32),
    Name(String),
}

#[derive(Deserialize)]
struct Patch(PatchField, PatchKey, i64);

impl Patch {
    fn apply(&self, context: &mut Context) {
        let value = i128::from(self.2);
        if let PatchField::Variables = self.0 {
            let PatchKey::Name(name) = &self.1 else {
                panic!("variable patch requires name");
            };
            match name.as_str() {
                "premium_pc_cafe" => context.premium_pc_cafe = value,
                "job_group2" => context.job_group2 = Some(value),
                _ => {}
            }
            context.variables.insert(name.clone(), Value::Int(value));
            return;
        }
        let PatchKey::Id(id) = self.1 else {
            panic!("ID patch requires numeric key");
        };
        match self.0 {
            PatchField::GetValues => {
                context.get_values.insert(id, Value::Int(value));
            }
            PatchField::Refine => {
                context.refine.insert(id, value);
            }
            PatchField::Grade => {
                let GradeInput::Slots(grades) = &mut context.grade else {
                    panic!("reference patch requires slot grades");
                };
                grades.insert(id, value);
            }
            PatchField::SlotGrades => {
                context.slot_grades.insert(id, value);
            }
            PatchField::WeaponLevels => {
                context.weapon_levels.insert(id, value);
            }
            PatchField::ArmorLevels => {
                context.armor_levels.insert(id, value);
            }
            PatchField::WeaponClasses => {
                context.weapon_classes.insert(id, value);
            }
            PatchField::SlotItems => {
                context.slot_items.insert(id, u64::try_from(value).unwrap());
            }
            PatchField::EnabledSkills => {
                context.enabled_skills.insert(id, value);
            }
            PatchField::UsedSkills => {
                if value == 0 {
                    context.used_skills.remove(&id);
                } else {
                    context.used_skills.insert(id);
                }
            }
            PatchField::PureJobs => {
                if value == 0 {
                    context.pure_jobs.remove(&id);
                } else {
                    context.pure_jobs.insert(id);
                }
            }
            PatchField::Variables => unreachable!(),
        }
    }
}

#[test]
fn targeted_patch_replay() {
    let patches: Vec<Patch> = serde_json::from_str(
        r#"[["grade",4,3],["slot_grades",4,4],["pure_jobs",4307,1],["used_skills",5227,1],["variables","job_group2",29],["slot_items",10,9999999999]]"#,
    )
    .unwrap();
    let mut context = Context::default();
    for patch in patches {
        patch.apply(&mut context);
    }
    assert!(matches!(context.grade, GradeInput::Slots(ref grades) if grades[&4] == 3));
    assert_eq!(context.slot_grades[&4], 4);
    assert!(context.pure_jobs.contains(&4307));
    assert!(context.used_skills.contains(&5227));
    assert_eq!(context.job_group2, Some(29));
    assert_eq!(context.slot_items[&10], 9_999_999_999);
}

#[derive(Deserialize)]
struct Reference {
    item: u64,
    profile: String,
    #[serde(default)]
    base_profile: Option<String>,
    #[serde(default)]
    patch: Vec<Patch>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    line: usize,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Kind {
    Condition {
        value: Option<bool>,
    },
    Assignment {
        value: Option<i64>,
    },
    Call {
        opcode: String,
        value: Vec<Option<i64>>,
        output: Vec<String>,
        state: Vec<Json>,
        scalars: Vec<(String, i64)>,
    },
}

impl Kind {
    fn trace(&self) -> TraceValue {
        match self {
            Self::Condition { value } => TraceValue::Condition(*value),
            Self::Assignment { value } => TraceValue::Assignment(value.map(i128::from)),
            Self::Call { value, .. } => {
                TraceValue::Call(value.iter().map(|v| v.map(i128::from)).collect())
            }
        }
    }
}

struct Differences {
    file: BufWriter<File>,
    counts: BTreeMap<String, usize>,
    total: usize,
}

impl Differences {
    fn add(&mut self, category: &str, record: Json) {
        self.total += 1;
        *self.counts.entry(category.to_owned()).or_default() += 1;
        serde_json::to_writer(&mut self.file, &record).unwrap();
        self.file.write_all(b"\n").unwrap();
        if self.total <= 10 {
            println!("Evaluation difference {record}");
        }
    }
}

fn scalar(unit: Unit, numerator: i128, divisor: u32) -> (String, i128) {
    // The oracle emitted decimals are stored in exact thousandths of their
    // display unit. Conversion is test-only; core values remain unrounded.
    let (suffix, scale) = match unit {
        Unit::Milliseconds => ("秒", 1),
        Unit::Permille => ("%", 100),
        Unit::Percent => ("%", 1000),
        _ => ("", 1000),
    };
    (suffix.to_owned(), numerator * scale / i128::from(divisor))
}

#[test]
#[ignore = "requires the frozen Python execution trace export"]
fn compare_frozen_execution() {
    let directory = std::path::Path::new("target/reference");
    let profiles: Vec<Profile> = serde_json::from_reader(BufReader::new(
        File::open(directory.join("evaluation_profiles.json")).unwrap(),
    ))
    .unwrap();
    assert_eq!(profiles.len(), 4);
    let profiles: HashMap<_, _> = profiles
        .iter()
        .map(|profile| (profile.name.as_str(), profile))
        .collect();
    let blocks = twro_blocks(
        include_str!("../../data/EquipmentProperties.lua"),
        include_str!("../../data/USER_EquipmentProperties.lua"),
    )
    .unwrap();
    let mut differences = Differences {
        file: BufWriter::new(File::create(directory.join("evaluation_differences.jsonl")).unwrap()),
        counts: BTreeMap::new(),
        total: 0,
    };
    let stream = BufReader::new(File::open(directory.join("evaluation_trace.jsonl")).unwrap());
    let mut seen = HashSet::new();
    let mut last = 0;
    let mut program = Vec::new();
    let mut traces = 0;
    let mut operands = 0;
    let mut scalar_checks = 0;
    let mut state_checks = 0;
    let mut matching_errors = 0;
    let mut active_opcodes = BTreeMap::<String, usize>::new();
    let mut all_opcodes = BTreeMap::<String, usize>::new();
    let mut all_calls = BTreeMap::new();
    let mut active_calls = HashSet::new();
    let mut base_active_calls = HashSet::new();
    let mut targeted_contexts = 0;
    let mut condition_checks = 0;
    let mut condition_errors = 0;
    let mut assignment_checks = 0;
    for row in stream.lines() {
        let row: Reference = serde_json::from_str(&row.unwrap()).unwrap();
        assert!(
            seen.insert((row.item, row.profile.clone())),
            "duplicate trace"
        );
        if last != row.item {
            last = row.item;
            program = lower_equipment(
                NonZeroU64::new(last).unwrap(),
                equip_script(&blocks[&last]).unwrap(),
            );
            assert!(!program.is_empty(), "empty Rust script for item {last}");
            for line in &program {
                if let Instruction::Mapped(mapped) = line.instruction.as_ref() {
                    let opcode = &mapped.call.opcode;
                    *all_opcodes.entry(opcode.clone()).or_default() += 1;
                    all_calls.insert((last, line.line), (opcode.clone(), line.source.clone()));
                }
            }
        }
        let source: HashMap<_, _> = program
            .iter()
            .map(|line| (line.line, line.source.as_str()))
            .collect();
        let base = row.base_profile.as_deref().unwrap_or(&row.profile);
        let mut context = profiles[base].context();
        if row.base_profile.is_some() {
            targeted_contexts += 1;
            assert!(!row.patch.is_empty(), "empty targeted patch");
            for patch in &row.patch {
                patch.apply(&mut context);
            }
        } else {
            assert!(row.patch.is_empty());
        }
        let report = execute_equipment_traced(&program, &mut context);
        let actual: HashMap<_, _> = report
            .trace
            .iter()
            .map(|step| (step.line, &step.value))
            .collect();
        assert_eq!(
            actual.len(),
            report.trace.len(),
            "duplicate Rust trace line"
        );
        assert!(row.steps.windows(2).all(|pair| pair[0].line < pair[1].line));
        assert!(report
            .trace
            .windows(2)
            .all(|pair| pair[0].line < pair[1].line));
        let expected: HashSet<_> = row.steps.iter().map(|step| step.line).collect();
        assert_eq!(
            expected.len(),
            row.steps.len(),
            "duplicate Python trace line"
        );
        for step in &report.trace {
            if !expected.contains(&step.line) {
                differences.add("extra-rust-step", json!({"item":row.item,"profile":row.profile,"line":step.line,"source":source.get(&step.line),"actual":format!("{:?}",step.value)}));
            }
        }
        for step in &row.steps {
            traces += 1;
            match &step.kind {
                Kind::Condition { value } => {
                    condition_checks += 1;
                    if value.is_none() {
                        condition_errors += 1;
                    }
                }
                Kind::Assignment { .. } => assignment_checks += 1,
                Kind::Call { .. } => {
                    active_calls.insert((row.item, step.line));
                    if row.base_profile.is_none() {
                        base_active_calls.insert((row.item, step.line));
                    }
                }
            }
            let reference = step.kind.trace();
            let mut check = |category: &str, expected: Json, actual: Json| {
                if expected != actual {
                    differences.add(category, json!({"category":category,"item":row.item,"profile":row.profile,"line":step.line,"source":source.get(&step.line),"expected":expected,"actual":actual}));
                }
            };
            let got = actual.get(&step.line).copied();
            if got != Some(&reference) {
                check(
                    "trace",
                    json!(format!("{reference:?}")),
                    json!(format!("{got:?}")),
                );
            }
            let Kind::Call {
                opcode,
                value,
                output,
                state,
                scalars,
            } = &step.kind
            else {
                continue;
            };
            operands += value.len();
            *active_opcodes.entry(opcode.clone()).or_default() += 1;
            let errors: Vec<_> = report
                .diagnostics
                .iter()
                .filter(|d| d.source.line == step.line)
                .collect();
            let oracle_error = output.iter().any(|line| {
                ["無法解析", "無法計算", "無法辨識", "已跳過"]
                    .iter()
                    .any(|word| line.contains(word))
            });
            check(
                "call-diagnostic",
                json!(oracle_error),
                json!(!errors.is_empty()),
            );
            if oracle_error || !errors.is_empty() {
                if oracle_error && !errors.is_empty() {
                    matching_errors += 1;
                }
                continue;
            }
            let mut actual_scalars = Vec::new();
            let mut actual_state = Vec::new();
            let mut display_count = 0;
            let mut numeric = false;
            for event in report.events.iter().filter(|e| e.source.line == step.line) {
                match &event.action {
                    EvaluatedAction::Modify(m) if m.metric == Metric::SkillCooldown => {
                        if let ResolvedTarget::Selected(_, skill) = m.target {
                            actual_state.push(json!(["cooldown", skill, m.numerator]));
                        }
                    }
                    EvaluatedAction::Modify(m) => {
                        numeric = true;
                        display_count += 1;
                        actual_scalars.push(scalar(m.unit, m.numerator, m.divisor));
                    }
                    EvaluatedAction::GrantSkill { skill, level } => {
                        actual_state.push(json!(["grant", skill, level]))
                    }
                    EvaluatedAction::UseSkill(skill) => {
                        display_count += 1;
                        actual_state.push(json!(["use", skill]));
                    }
                    EvaluatedAction::SetTemporary { index, value } => {
                        actual_state.push(json!(["temporary", index, value]))
                    }
                    EvaluatedAction::Drain { sign, chance, .. } => {
                        display_count += 1;
                        numeric = true;
                        let value = if *sign == ro_core::effects::Sign::Add {
                            *chance
                        } else {
                            -*chance
                        };
                        actual_scalars.push(scalar(Unit::Percent, value, 1));
                    }
                    EvaluatedAction::Status { .. } | EvaluatedAction::Flag(_) => display_count += 1,
                }
            }
            check("output-count", json!(output.len()), json!(display_count));
            state_checks += state.len();
            check("state", json!(state), json!(actual_state));
            if numeric {
                scalar_checks += scalars.len();
                check("scalar", json!(scalars), json!(actual_scalars));
            }
        }
    }
    assert_eq!(seen.len(), 14_274 * 4 + targeted_contexts);
    assert_eq!(base_active_calls.len(), 67_865);
    let search: Json = serde_json::from_reader(BufReader::new(
        File::open(directory.join("evaluation_search.json")).unwrap(),
    ))
    .unwrap();
    assert_eq!(
        search["summary"]["targeted_contexts"].as_u64(),
        Some(targeted_contexts as u64)
    );
    for name in profiles.keys() {
        assert_eq!(
            seen.iter()
                .filter(|(_, profile)| profile.as_str() == *name)
                .count(),
            14_274
        );
    }
    differences.file.flush().unwrap();
    assert_eq!(all_calls.len(), 72_048);
    assert_eq!(all_opcodes.len(), 89);
    assert!(active_calls.iter().all(|key| all_calls.contains_key(key)));
    let uncovered: Vec<_> = all_calls
        .iter()
        .filter(|(key, _)| !active_calls.contains(*key))
        .map(|((item, line), (opcode, source))| {
            json!({"item":item,"line":line,"opcode":opcode,"source":source})
        })
        .collect();
    assert_eq!(
        search["summary"]["remaining"].as_u64(),
        Some(uncovered.len() as u64)
    );
    let uncovered_opcodes: Vec<_> = all_opcodes
        .keys()
        .filter(|opcode| !active_opcodes.contains_key(*opcode))
        .collect();
    std::fs::write(
        directory.join("evaluation_uncovered.json"),
        serde_json::to_vec(&uncovered).unwrap(),
    )
    .unwrap();
    let summary = json!({
        "program_contexts": seen.len(), "trace_steps": traces, "operand_checks": operands,
        "scalar_checks": scalar_checks, "state_checks": state_checks, "matching_call_errors": matching_errors,
        "condition_checks": condition_checks, "condition_errors": condition_errors, "assignment_checks": assignment_checks,
        "base_active_calls": base_active_calls.len(), "targeted_contexts": targeted_contexts,
        "active_calls": active_calls.len(), "all_calls": all_calls.len(), "uncovered_calls": uncovered.len(),
        "uncovered_opcodes": uncovered_opcodes, "active_opcodes": active_opcodes,
        "differences": differences.counts, "total_differences": differences.total,
    });
    std::fs::write(
        directory.join("evaluation_summary.json"),
        serde_json::to_vec_pretty(&summary).unwrap(),
    )
    .unwrap();
    println!("Execution census: {summary}");
    assert_eq!(differences.total, 0, "see evaluation_differences.jsonl");
}
