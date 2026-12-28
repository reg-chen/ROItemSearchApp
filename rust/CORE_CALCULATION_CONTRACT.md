# Core calculation contract — second-stage handoff

Baseline before this stage: `864528d5311ca474d67e8b9fc1d853700d10262c`,
Actions 52392893280 succeeded. Frozen reference remains
`699d06cb35eac5f1b1651f56493b8877d01a3273`. No Python oracle, fixture or
gap-ledger change; no desktop UI, host production code, loader, or CI edit.

## Immutable source boundary

`core::calculation::catalog::CalculationCatalog<'a>` is a borrowed,
read-only coherent ruleset view. It holds already-loaded programs, positive
placement/requirements, jobs, status, runes, buffs, trigger catalogs, default
skill rules and combat tables. `LoadedCalculationSources: Sync` provides
read-only ID lookup of allocation, timing and exact attachment evidence;
implementations must not load files, perform network requests, use localized
names, or modify shared user state on a calculation request. The
`io::adapters::calculation_facade` bridge is the only new RuntimeCatalog
adapter. The loader's layout and loading methods are unchanged. Dot can
change the loader implementation behind this bridge without changing the
calculation modules.

Existing RuntimeCatalog character/combat/project/compare/rotation/ROC APIs
continue to delegate to the same numerical pipeline. New clients can obtain
`runtime.calculation_catalog()` or supply their own trusted previously
loaded snapshot. `CalculationCatalog::calculate_resolved_combat` accepts
`ResolvedCombatRequest` (typed CharacterRequest, ResolvedBattleTarget,
ordered SkillUse list and DamageModifiers), CharacterExtras and an immutable
SkillRuleCatalog reference. A resolved target's optional stable ID must
match Build.target, and CharacterRequest.target must be absent in this
explicitly resolved path. An empty selection is status-only, not synthetic
damage. Existing calculate_combat still validates a supplied official/custom
target and requires at least one skill.

The saved V3 combat map remains the persistence adapter's concern; it parses
the existing controls and provenance before constructing the typed request.
There is no V3 roundtrip to call the calculation engine. Each request creates
its own Context. A user-specific SkillRuleCatalog overlay is supplied by
reference and is not assigned into the shared default rules. The concurrent
overlay test verifies two request-local contexts and independent skill
results. This is an in-process contract, not a new HTTP API or a loader.

## Comparison DTO (Dot's report adapter)

`core::calculation::comparison::CombatComparison::between` compares two
already evaluated typed CombatCalculation values. It rejects incomplete
effect results (IncompleteComparison); the project batch adapter additionally
checks adapter/provenance diagnostics. The former ColumnDelta is a public
alias of CombatComparison. Existing compare_projects still accepts independent
projects/targets, or one explicit ordered selection list for cross-job sync
comparison. Pair selections by request index and retain both Skill IDs and
levels (different skills are valid); `unpaired_damage` explicitly retains
unmatched identities, not zeros.

- `NumericDelta.absolute` is now `DeltaAmount::Integer(i128)` for
  original integer outcomes, `Decimal(f64)` for original decimal quantities,
  or `Unavailable` for nonfinite decimal subtraction. Never calculate damage
  difference by converting i64 operands to f64. Integer subtraction is exact
  even for opposite signed i64 extremes.
- Relative percent is independent: `relative_percent: Option<f64>`,
  `relative_status: RelativeStatus` (available / zero_baseline /
  not_applicable). Zero baseline is unavailable, never 0%. Percentage
  magnitudes are approximate, intentionally separate from the exact integer.
- `DamageDelta` includes original minimum/maximum total ranges, both skill
  identities, attack-base and skill-timing snapshots. It includes all **raw**
  segments (not collapsed display_indices) keyed by SegmentLabel / round /
  occurrence. Both sides hold the original segment inputs, selected formula
  source, evaluated skill multiplier, per-hit range, total range and hit
  count. Exact deltas are provided for paired integer fields.
- Each stage row is keyed by AttackKind / Stage / Operation / occurrence.
  The original max/min lanes retain before, bonus, unrounded and after
  values, with decimal deltas only for corresponding stages/lanes. Unmatched
  segments, stages and missing min lanes retain None. Physical and magical
  same-name stages are not matched. No formula is re-evaluated for comparison.
- Stats use Stat::ALL order, checked i128 subtraction; HP/SP likewise.
  ASPD and optional timing retain their source numeric semantics.
- EffectComparison exposes serializable typed EffectKey and exact_deltas
  (Exact numerator/divisor), with the existing deltas as a display-only
  decimal projection of the exact result. Absent or unrepresentable effect
  difference remains None. Percent effects are percentage points.

CombatComparison / DamageDelta / EffectComparison and their nested fields
have output-only serde projections. Comparison-owned full-width integer outputs are decimal strings
in JSON (including absolute damage, ranges, skill_result, stats and exact
effect numerators); never pass them through JavaScript Number. Use BigInt or
a decimal-string formatter. The embedded pre-existing AttackBase and skill
input snapshots retain their original serializers; consume their native typed
values for future exact wire projection if needed. Stage lane values remain
f64 because those are the original calculation trace values. Skill IDs are canonical official decimal
strings or custom:<32 lowercase hex>. Enum and field identity is independent
of labels. No persistence schema was changed.

The existing host helper accepting NumericDelta still compiles. Its
absolute damage JSON value is now a decimal string; Dot should replace the
old flat comparison report projection with the full typed DTO and carry the
relative_status, segments, typed effect keys and exact values. No host/UI
production files changed in this stage. Keep comparisons of different jobs
and skills, as well as explicit same-skill/level sync; never derive skill
bonus eligibility from a display name.

## Machine-readable diagnostics

`core::calculation::diagnostics::Issue` carries a stable code, Severity
(info/warning/error), Impact (none/unavailable/incomplete/rejected),
Location (field, slot, socket, canonical item/skill ID, job/entry ID),
typed Facts and optional human text. Impact::blocks_completion distinguishes
blocking from factual information and unavailable optional features.
ProjectDiagnostic::impact and blocks_completion use one classification.

- `ProjectCalculation::issues()`, `ProjectCalculationError::issues()`,
  `ProjectRotationError::issues()`, `ComparisonError::issue()`,
  `RocProjectionError::issue()`.
- `CombatCalculation::complete()/issues()`,
  `CharacterCalculation::complete()/issues()`,
  `CombatError::issue()`, `CharacterError::issue()` and legality/special/
  timing issue methods. Pure and project computation share the original
  executed-effect diagnostic count. Missing optional timing is unavailable,
  not an incomplete damage result.
- CharacterError::InvalidInput and CombatError::Input now carry InputFault
  (code/field/message). CombatError::Skill carries SkillFailure (unknown
  rule, invalid level/element, attack base, formula, plan, damage); selected
  skill ID is preserved. ProjectCalculationError adds InvalidField and
  InvalidScenario for typed field/target validation. Existing Display
  messages are retained. Exhaustive consumers must handle new variants.
- Legal placement issues preserve slot/socket/item and typed constraint facts;
  SkillAllocationReport retains structured violations. Historical observations,
  owner-confirmed inactive projectile, visual-only attachments and migration
  corrections remain facts/warnings, not artificial numerical effects.

Dot: pass these DTOs directly to clients rather than matching Debug strings.
Fine-grained VM/parser/loader diagnostics still retain original source text
and are not individually assigned stable subcodes in this stage; typed outer
code and original diagnostic count are preserved. Some deep numerical faults
are classified at their calculation-stage boundary, not specific operand.
ROC template/encoding and runtime loader errors still use their existing
format-specific error types; no persistence or UI redesign was attempted.

## Verification contract

No reference regeneration or gap-ledger edits in this stage. Existing
anonymized real-build audit re-executes actual Rust outcomes against cached
frozen JSON and fixed defense/ROC/rotation expectations; the first
investigated 55-case audit preserved 35 calculated matches, 5 recorded
differences, 14 frozen slot rejections, one blank, 40 matching defense and
37 matching ROC. New regressions cover exact differences above JS safe
integer range, opposite i64 extremes, zero baseline, repeated/unmatched
stage keys and physical-vs-magic stage separation; concurrent per-request
skill overlays, status-only, mismatched resolved identity and stable
diagnostics. The final run and commit status are recorded in the handoff.

Final local verification: Core fmt and Clippy all-targets passed; 61 Core
unit/integration/fixed-reference tests passed including the two cached
real-damage tests explicitly replayed; Host analysis_integration 1/1 passed.
The full formal legacy-to-V3 calculation_audit --check passed unchanged,
including shared selection across two different professions, raw damage
segments, exact deltas, diagnostics, six fixed rotations and 40 ROC
projections. Two frozen synthetic damage tests requiring the CI-produced
damage.json are left to existing CI (not regenerated locally).

## Desktop integration of this contract

The desktop branch consumes the immutable loaded data bundle through
`RuntimeCatalog::calculation_catalog()`. Live projection and native tools pass
machine-readable issues while retaining existing display messages and localized
Log text. RRF omissions have a stable issue code and impact; an unreviewed
capture may show a partial calculation, but incomplete results cannot be
exported as complete. Original evidence remains accessible after review.

The normal comparison benchmark is an immutable saved evaluated worksheet.
It cannot be re-evaluated behind the user's back after a formula or catalog
change. Its native presentation adapter selects numeric fields from the
structured saved/current reports by value identity and delegates subtraction to
Core NumericDelta; the WebView receives decimal-string integer amounts and the
relative status. Synchronized comparison also carries the complete typed
CombatComparison, including raw segments and stages. The frozen worksheet
uses the original display-segment label/occurrence (earlier saved format had
no raw round index); stage identity includes the attack kind and operation.
Display formatting is not a source for computation. The full multi-project
comparison uses the Core DTO independently of the worksheet's collapsed rows.

The existing older noncanonical editor-preview helpers are still exercised by
their original regression tests. Production live requests use the canonical
project calculation, not those hypothetical preview-only paths. Migrating
those tests to valid, complete skill allocations is a distinct cleanup; the
legacy test path is not a fallback when the actual facade rejects inputs.
