# Portable desktop host services

Persistence is separated from the frontend and Core. The native shell owns
file dialogs and passes selected absolute paths to this crate, not arbitrary
frontend-supplied paths. The filesystem boundary validates the allowed
extension, selected regular file (not symlink), and size (project 32 MiB,
standalone equipment 256 KiB). Saving uses an exclusively created temporary
file in the selected directory, flush/sync, and atomic replacement. Cancelled
native dialogs do not call the service.

## Project sessions

`Persistence::open_project` opens native v3 JSON and the existing PNG reader.
It can migrate legacy JSON/PNG only when the established migration adapter,
catalog, and actual scoped eligibility gate can represent the complete source;
unsupported fields or unresolved identities are errors. Native v3 is a
persistence format, not calculation verification.

Opaque immutable session IDs retain the original project's region, skills,
target, combat state, unknown stat keys, and unrepresented equipment. The
frontend only receives a projected draft; IDs are decimal strings, so u64
identities survive JavaScript. `duplicate` creates another snapshot, `release`
closes one. `save_project` merges only changes represented by the draft into
the exact original session and emits a new session after successful atomic
save. Unchanged missing properties, equipment position arrays and unknown
slots stay unchanged. A new project uses the existing TWRO v3 default.
Nonrepresentable edits (e.g. note, job-bonus, HP/SP percentages, force action,
special pseudo-slots) reject before save rather than erase values.

The catalog can be replaced without closing sessions; use
`PersistenceCatalogs::load_embedded_jobs(data_dir)` to use the frozen official
job names already staged in the Rust migration. Existing v3 persistence is
available even without a legacy catalog if nothing requiring new identity
validation is changed. Standalone equipment import/export and changed project
equipment require the complete caller-provided scoped eligibility policy; that
Core gate is not implemented by this host. Do not pass a permissive predicate
just to allow the operation. An absent gate explicitly returns unsupported.

Tests exercise the actual supplied legacy equipment sample using a bounded
fixture gate, complete standalone JSON import/export, native v3 roundtrip
and preservation of uneditable state, exact u64 IDs, invalid changes and
atomic/path/size guards. Native Windows dialogs, target-specific file
replacement behavior, live Core calculation, and generic placement policy
are not simulated by these Linux host-core tests.

## Other host services

`catalog` loads a bounded snapshot of fixed source names and provides read-only targets/routes/detail through Core. `replay` owns a single bounded RRF session with stale-handle rejection. Neither service exposes a renderer path API or computes domain formulas. The Tauri entry in `../src-tauri` owns native dialogs and IPC capabilities; see `../NATIVE_HOST.md`.
