# Portable desktop host

Application-layer services for selected-file persistence, opaque project
sessions, editor interaction, source display, typed calculation snapshots,
replay, scoped catalog queries and validated skill-rule overlays. This
crate does not depend on Tauri or implement a parallel gameplay calculator.

Native dialogs supply selected absolute paths; the renderer never supplies
arbitrary filesystem paths. The shared Core owns domain calculation and
format translation; immutable resolved inputs allow independent numerical
evaluation outside the mutable desktop session state.

See [Desktop IPC contract](../IPC_CONTRACT.md),
[Core calculation contract](../../CORE_CALCULATION_CONTRACT.md), and
[verification](../../VALIDATION.md). Run
`cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml` for
the portable host regressions; native Windows acceptance is separate.
