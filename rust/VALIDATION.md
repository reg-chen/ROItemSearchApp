# Verification and frozen reference

The immutable Python reference is
[`699d06cb35eac5f1b1651f56493b8877d01a3273`](BASELINE).
CI checks out this exact revision; retain it even when grouping later commits.
The original JSON inputs and frozen oracle results are not edited to make a
Rust regression pass. Goal: the same valid inputs and correct domain semantics,
not reproduction of known Python errors.

## What is verified

- The bounded Lua parser and lowering preserve source identity, opcode
  operands, condition priority, control flow, intermediate values, effects and
  order. Character/skill/equipment tests compare individual effect and damage
  stages, not only the final damage.
- Fixed real anonymized projects validate original JSON import, V3 encoding
  and reopen, canonical calculation and recorded refusal/partial diagnostics.
  The checked-in [gap ledger](fixtures/real_build_calculation_gaps.json) records
  55/55 roundtrips with comparable results or rejection; 40 frozen-calculable
  cases include 35 equal and five reviewed differences, and defense/ROC
  projections match 40/40 and 37/40 respectively. Fourteen frozen placement
  rejections and one empty project remain distinct. Do not interpret the
  ledger as proof that every possible build or optional source is complete.
- Known reviewed differences: 002/035 avoid erroneous legacy skill-name
  substring collision; 018 excludes stale cannonball selection and the
  phantom Lv.0 skill 5312 effect; 042/054 preserve dormant editor settings
  but calculate only effective equipment. The original results and evidence
  remain unchanged. Source confirmations and unresolved IDs are documented
  in [LEGACY_SOURCE_EVIDENCE.md](LEGACY_SOURCE_EVIDENCE.md).
- Retain legal seeded loadout differentials and permanent minimized
  regressions. Equipment removal, job switching, trigger/skill overlays,
  concurrent calculation and fresh Context equivalence are required.
  Compare errors and diagnostics as well as successful values; incomplete
  results must not appear complete.
- RRF synthetic transport/analytics/viewer tests retain malformed/partial
  observations rather than invent values. Real private recordings are
  acceptance inputs only and are never committed. A reviewed capture is not
  proof that all game state was present in that capture.
- Desktop Node tests and portable native-host/renderer integration validate
  real Core and persistence contracts; native Windows WebView2, file dialogs,
  geometry, focus and visual acceptance remain separate.

## How to verify

Run the locked Core and desktop-host tests plus Clippy and fmt checks; run
`npm --prefix rust/desktop test` for the desktop renderer. The workflow
[`rust-baseline.yml`](../.github/workflows/rust-baseline.yml) is the complete
ordered reference/evaluation/desktop/fuzz verification recipe and builds the
portable Windows artifact.

The frozen checkout must match the BASELINE SHA:

```sh
python rust/prepare_data_profiles.py --source frozen --check
python rust/verify.py frozen
```

These are checks, not instructions to regenerate checked-in expected outputs.
The formal real-build calculation audit uses the cached original calculations
and checks the gap ledger rather than silently updating it. If a difference
is discovered, retain the source, first divergent stage, seed/minimal case,
reason and whether it is an original defect, a source ambiguity, or a new
Rust problem. Fix general rules and scope, not individual fixture exceptions.

Cache fixed Python oracle data and legal inputs once against their full
identity, source tree, dependencies and hashes; verify cache integrity
before use and rerun Rust against the cached inputs. Never cache a pass/fail
result, relax coverage, or repeatedly regenerate the same fixed Python
samples. Additional fresh fuzz seeds are an explicit verification operation.
Keep CI bounded, with all required tests, Windows build and artifacts. No
regeneration of original references or changes in formula semantics during
mechanical file moves or history cleanup.
