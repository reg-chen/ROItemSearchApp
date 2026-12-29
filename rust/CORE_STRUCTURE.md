# Core module structure

The mechanical relocation from functional handoff commit `40834c90ff0ff1d8f1e1d30348552408d280356c` (tree `46fe8f7cbf098e77db7480040969c02b91758269`) separates existing modules according to their responsibilities. It changes no calculation, source data, validation rules, fixtures, or oracle.

- `src/core/calculation/`: attack, damage, combat tables, skill rules/formula, stats, status, timing, refinement.
- `src/core/entities/`: stable IDs and Build, equipment, metadata, legality, monsters, rune rules, skill tree, skill index and trigger linking.
- `src/core/effects/`: semantic lowering, evaluator, execution, aggregation, buffs, trigger rules and typed trigger records.
- `src/core/io/`: readers, formats, Lua, item and enchant sources, source placements, runtime catalog, search, rulesets and compatibility adapters.
- `src/core/loadout.rs`: existing loadout orchestration.
- `src/core/tools/`: query and replay application tools; raw RRF decoding stays within IO.
- `data/{lua,json,binary}`: unchanged data assets; desktop shell/host/UI live in `desktop/` (inside `rust/`), separate from Core.

Mixed-responsibility modules move intact to preserve current behavior. The crate-root paths and exported types remain explicit reexports, preserving existing consumers. All 28 moved/split payloads matched the original SHA-256 after normalizing only relative compile-time include paths (which resolve to the same files) and split-root wrapper lines; `cargo fmt --check` passed. The one-time preparation scripts remain in history (`dd05c5619cd77a1373f9426a6311d19073eff72c`), not in the post-migration runtime tree.

## Desktop integration boundary

`io::source_snapshot::SourceSnapshot` captures the fixed official-input manifest
(`data/official-inputs.txt` relative to the Rust crate) and bounded numeric monster
snapshots once. Its fingerprint identifies the captured official inputs, not the
separate ruleset identity. Runtime, lookup tools, skill store and legacy adapter
are assembled from that same capture; the raw snapshot is dropped after parsing.
Optional sources remain explicitly unavailable. Loader failure does not replace an
already-loaded catalog. Names and enchant occurrences are projected from the
shared parsed catalogs, rather than reopening the files for each host service.

Desktop host persistence is composed of separate project, draft, legacy,
equipment/preset, replay-import and tool adapters. Tauri command dispatch is
split by application surface; workspace JS controllers separate projects,
equipment, projection, damage, tools and workspace lifecycle. The native/UI
shell does not own gameplay formulas; Core supplies evaluated results. Existing
calculation contracts and frozen oracle expectations are unchanged.

The source-capture fingerprint and separate ruleset validation permit atomic
catalog replacement; this is not yet a data updater or an API server. Future
API callers can hold an immutable runtime per data version, independent of the
native workspace and its session ownership.

### Future HTTP API boundary (Linux and Windows)

An HTTP adapter must use the shared Core and immutable runtime snapshots, not
Tauri desktop IPC or browser-side gameplay calculations. Default to loopback
binding; non-loopback exposure is an explicit deployment choice. Before public
use require a documented TLS/reverse-proxy/authentication configuration. Keep
server keys on the server (never in a public frontend bundle), specify trusted
proxy boundaries and configurable CORS origin allowlists, and reject unexpected
methods/content types. Enforce body and structural limits, per-client and global
rate limits, bounded queues/concurrent calculations, deadlines, and caps on
comparison/rotation sizes; no arbitrary server paths, remote Lua execution or
unbounded file uploads. Error responses must not leak server paths, credentials,
raw files or sensitive logs. Operational logs and health/readiness information
must not expose private request data. Treat API versions, schema validation,
ruleset/source identities and calculation completeness as explicit contracts.

Deliver a separate API integration/deployment Markdown document with actual
endpoint schemas and examples, status/error codes, authentication and frontend
integration pattern, TLS/reverse proxy, resource limits and Linux/Windows startup
instructions when the HTTP adapter is implemented. These requirements are not a
claim that an HTTP server has been implemented in this change.
