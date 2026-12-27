# IO and replay boundaries

This branch merges the complete independently tested legacy/ROC and RRF
branches. The previous branches can be removed after the merge is verified;
the new merge commit has both branch tips as parents. It does not include
the desktop UI branch or change the updater.

## Modules (under rust/src/core)

- io/lua.rs: existing Lua AST and syntax parser moved byte-for-byte from
  script.rs (the script re-export is temporarily retained for the active
  Core branch's imports and existing tests). Effect lowering, opcode
  semantics, execution and aggregation stay in Core.
- io/legacy_json.rs: read v0-v2 project JSON without dropping unknown data.
- io/project_json.rs: typed v3 persistence DTO and codec. The full native
  Build schema is still to be finalized by the Core facade; IO must not
  become a second calculation model.
- io/png.rs: original project-image container and integrity checks.
- io/roc.rs: separate third-party template output; accepts typed projection,
  not file formats or formula execution inside Core.
- io/adapters/: old name/index, host/socket evidence, candidate decisions,
  and strict legacy-to-v3 mapping. These are format-boundary adapters, not
  equipment legality or formula engines.
- io/rrf.rs and io/rrf/: RRF v5 transport, raw packets, typed actor/party,
  hit, source, HP and status frame decoding. Observation transforms
  preserve the existing packet conditions and validation.
- replay/: source attribution and HP/status timeline analysis. Consumes
  typed IO observations; no raw binary-offset decoding or game simulation.
  This is the replay domain, not a desktop viewer. Desktop viewer/UI lives
  on refactor/rust-ui and must consume this domain rather than duplicate it.

The older entry modules legacy and rrf are removed. The short crate-level io/replay paths are temporary re-exports. Canonical paths are core::io and core::replay. Project dispatch is
io::read_project; individual codecs live under io directly. The old script
name is just a re-export of io::lua, not a second parser. When finalizing the
Core branch, move the remaining raw data loaders/AST parsing call sites into
the appropriate IO boundary without touching evaluation semantics. Keep
the existing Core typed formula APIs, shared read-only catalogs and
per-request state. This merge is not a claim of complete real-file parity:
see LEGACY_MIGRATION.md and RRF_MIGRATION.md for pending frontend/facade,
actual recording and full-character verification.

Data assets follow rust/data/json, rust/data/lua and rust/data/binary; see DATA_MIGRATION.md. The original client sources are single-source at the old root until the data updater/loader can switch paths together.
