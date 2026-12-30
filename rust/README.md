# ROItemSearchApp Rust

ROItemSearchApp's shared Rust calculation engine, data and format adapters, and
portable desktop application. Official item/skill identities are numeric; names
are for display, search and loss-aware migration.

- [重構技術與維護總說明（繁體中文）](TECHNICAL_OVERVIEW.md)
- [資料更新與原版資料對照（繁體中文）](UPDATER.md)
- [Reviewed combat rule evidence](COMBAT_COVERAGE.md)
- [Architecture and runtime data](ARCHITECTURE.md)
- [Public calculation contracts and diagnostics](CORE_CALCULATION_CONTRACT.md)
- [Project compatibility, RRF and ROC](COMPATIBILITY.md)
- [Standalone equipment preset schema](EQUIPMENT_PRESETS.md)
- [Source evidence for legacy differences](LEGACY_SOURCE_EVIDENCE.md)
- [Independent query tools](QUERY_TOOLS.md)
- [Verification and frozen reference](VALIDATION.md)
- [Desktop build and workflows](desktop/README.md)

## Build and test

```sh
cargo test --locked --manifest-path rust/Cargo.toml
cargo clippy --locked --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
npm --prefix rust/desktop test
```

The Core can be used without the desktop shell. On Windows, the desktop needs
the WebView2 Runtime and the executable-adjacent versioned data package; see
the desktop README. No Python runtime is required in the released application.
The original Python source is kept as verification material until archive/
migration decisions are made. [BASELINE](BASELINE) identifies the immutable
Python reference used in CI; no new upstream formulas are inferred.

The HTTP server and data updater are separate work from this calculation engine
and are not implemented by its reusable in-process facade. Domain logic should
not be duplicated when adding either adapter.
