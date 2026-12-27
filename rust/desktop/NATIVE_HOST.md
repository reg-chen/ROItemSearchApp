# Native desktop entry and IPC boundary

Tauri 2 is the native shell; the existing framework-free `ui/` remains the renderer. The host uses the independent `host-core/` services and the existing `rust/` Core. Core remains usable without Tauri. No updater, shell/process, remote network, generic filesystem, or frontend plugin-dialog permissions are added.

## Run

On Windows with Rust, the MSVC C++ build tools/Windows SDK and WebView2 Runtime installed:

```sh
cargo run --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
```

On Linux the Tauri GTK 3 and WebKitGTK 4.1 development dependencies are required. This is a development native host; installer bundling is intentionally disabled. The previous static preview remains available:

```sh
python -m http.server 8765 --bind 127.0.0.1 --directory rust/desktop/ui
```

The local bootstrap detects only Tauri's actual IPC bridge. Static preview does not simulate a backend. No npm bundle or downloaded browser script is needed.

## Connected workflows

- Select the **game data directory** through a native folder chooser. The read-only catalog service allows only fixed input names, bounds each file and total snapshot size, and drops temporary staging after Core loads. Four query tools call the real Core targets/routes/detail APIs. Optional legacy name migration uses bounded inputs from the same selected directory and bundled frozen job-name identifiers. A missing legacy catalog does not hide a valid read-only query catalog.
- **Open project:** native JSON/PNG chooser; Rust determines the actual format. Native v3 is projected to editable UI fields while a bounded opaque Rust session retains hidden original fields; safe supported edits merge into the original on Save. Opening creates a separate UI project, not an overwrite of a current one. Save always selects the destination through a native JSON chooser, exclusively stages then replaces the selected file. Cancellation returns null, not success. Duplicate/release preserve or discard the entire opaque session intentionally. The renderer never receives the selected full path. Existing project equipment can be retained verbatim; a modification requiring placement legality is rejected until the Core policy exists. Some UI fields have no native v3 representation and edits are rejected rather than silently lost.
- **Replay:** native RRF chooser, one bounded local session, real Core ReplayViewer queries, pagination/packet details and explicit partial/unsupported output. An invalid open retains the previous session. Auxiliary controls such as mini-map, HUD, refresh and screenshot remain disabled until actual services are provided.
- **Single equipment:** the native dialog/codec commands are wired and require a real Core placement provider, with the same policy applied for read and write. Current Core has no authoritative provider for general item/card/attachment placement; the shell therefore advertises equipment unavailable and rejects those commands before file selection. Legacy migration needing unresolved placement, arbitrary equipment modifications, random enchantment actions, comparison/rotation calculation and main calculation execution are similarly not fabricated. The fixture-scoped IO tests are not general eligibility.

Only selected native dialog paths enter the host services. Native sessions are bounded and stale handles fail; an immutable saved session replaces its old handle on the frontend and the old handle is released. Catalog and replay services are state-owned; renderer arguments are typed DTOs, not native paths. All IPC is restricted to the bundled `main` webview with an explicit application command ACL; no remote capability. CSP permits only local assets and the Tauri IPC origin.

## Local checks

```sh
cargo test --locked --manifest-path rust/desktop/host-core/Cargo.toml
cargo clippy --locked --manifest-path rust/desktop/host-core/Cargo.toml --all-targets -- -D warnings
npm --prefix rust/desktop test
cargo check --locked --manifest-path rust/desktop/src-tauri/Cargo.toml
```

Portable service tests use actual catalog data and synthetic RRF, selected-path/size guards, exact large ID projections, old/native equipment fixtures, immutable session round trips and safe write failures. UI tests verify the command map, chooser cancellation and project isolation. These do not substitute for a real Windows WebView2 launch and file-chooser acceptance test.

## Runtime catalog and editable skills

The combined host loads the selected official source directory plus the embedded, versioned TWRO profiles. The same runtime catalog supplies item placement, rune rules, scripts, skill tree and job/skill IDs. Query tools reuse the canonical enchant parser. Missing or unresolved domain data is not treated as unrestricted legality.

The Skills formula editor lists official rules and user overrides, can disable and restore official entries, and creates new skills in `custom:<32 hex digits>`. The UI edits the complete versioned Core rule JSON; Rust's `SkillRuleCatalog::with_rule`/Core compilation validates each change. The fixed `skill-rules.json` in AppLocalData stores only a versioned overlay and is atomically replaced after full validation. Official CSV is not modified. Custom formula snapshots are not yet consumed by the unified evaluation facade.

Damage skill choices combine the selected profession's official maximum levels with the actual learned skill profile of the active project; identical ID+level pairs merge source badges, different levels remain distinct. Unresolved skill codes are excluded and reported. Selection persists as an ID+level pair; comparison/rotation execution remains unavailable until the shared verified calculation facade exists.

Legacy diagnostic census (55 frozen anonymous cases): 1 migrated, saved and reopened; 54 blocked. Categories overlap by case: verified known restriction 12 cases / 12 blockers; source-data gap 44 / 191; dependent host unresolved 45 / 206; ambiguous identity 4 / 4; missing identity 2 / 2. The native diagnostic report retains the original legacy input in a separate read-only opaque session; it exposes field, category, candidate IDs and reason, never silently resolves unknown data or applies an invalid project. Run the anonymous census with the `migration_audit` portable example. This is not a claim of full old-format parity.

## Legacy migration preservation boundary

The host returns an immutable native project session and a separate editable
renderer draft. The session's `preservedSlotEnchants` snapshot mirror,
`preservedEmptySlotMetadata`, `dormantAttachments`,
`confirmedLegacyAttachments`, `occupiedSlots`, `unverifiedEquipment`, and
`migrationCorrections` are read-only projections, not draft equipment.
Official and candidate item IDs cross IPC as decimal strings. The equipment
panel shows these records per slot and in a consolidated diagnostic view;
migration corrections are also displayed in the read-only diagnosis dialog.
The `requiresReview` flag prevents an opened/saved preservation snapshot from
being presented as a fully validated calculation project. A blank project
(`playerConfigured=false`) is distinct from an unresolved migration.

Ordinary dormant preconfiguration is preserved separately from active
equipment, and does not itself imply an illegal active attachment.
User-confirmed legacy compatibility evidence is scoped and inert; presence
of an executable item program is not a proof of active host/socket eligibility.
Changing an active item never automatically activates a dormant/confirmed
record. Those records are retained in the native project session rather than
silently discarded or sent through the editable draft; explicit activation
requires future Core validation, not renderer-side inference. Actual learned
skill IDs/levels are maintained independently of the selected attack ID/level.

The renderer refreshes its canonical projection after Save, retains the
host's preservation metadata for duplicates, and marks the displayed
metadata stale until edits are validated again. While native open/save is
awaiting a platform chooser or validation, the project panels are inert.

The strict migration adapter remains intact for callers supplying explicit
fixture gates. Actual runtime import calls
`compatibility::prepare_with_confirmations` using the selected source data:
an accessory side moves only when its identity and target eligibility are
unique and the entire row can move safely without overwriting another row;
a same-name skill resolves only through a unique actual selected-job skill
tree node (an explicit valid ID still takes precedence).
Confirmed attachment provenance is rechecked against the exact embedded
legacy tuple registry during native decoding; the current executable program
is checked during migration and a missing program remains inactive.
The registry does not expand the ordinary equipment placement rules or
substitute for Core formula evaluation.

## Requested versus effective enhancement

Refinement and grade in the editor and standalone equipment presets are
**requested preferences**. Selecting another item (including a lower-level
armor) does not clear these inputs. The native project stores the legal
effective equipment values for Core and separate enhancement preferences
when they differ. The portable Rust host computes both through the same
placement rule boundary; it continues to validate the actual equipment slot
and attachments. A scoped read-only `equipment_enhancement_preview` command
accepts a selected item ID, slot, requested values and player context. It
cannot read files or execute calculation programs. The UI displays validated effective values in a compact status line,
showing requested/effective together when they differ. Out-of-order preview responses cannot update another item,
project or player context. Unsupported requests are retained and restored
when selecting a compatible item; no warning modal or repeated re-entry.

A multi-slot costume is a single physical equipment occurrence. The host's
secondary occupancy projection is not a second editable item. The equipment
panel shows the primary slot/ID and separate independent secondary slot
enchantments. The authoritative editable `Draft.slotEnchants` list is
validated by Core, and a new explicit selection replaces only the same
physical socket. Dormant and confirmed legacy evidence remain read-only. Replacing the primary item invalidates the old occupancy display
until native validation; no renderer-side slot rules or duplicate item effects
are introduced.

## Main catalog search

The main catalog panel uses the narrowly scoped `catalog_search` command
over the selected RuntimeCatalog, not raw file scanning in JavaScript. Search
is bounded to 100 rows (the renderer requests 80 per page); it uses stable
decimal string IDs, actual name/resource/code match and Core's exact
equipment/card/enchant/slot-only predicates and program availability.
Configured slot searches show applicable records by default, with an
explicit read-only option to include rejected or unverified records.
Selections retain requested refine/grade and are scoped to the current
project, slot and socket. Async results are discarded when context changes.

Skill searches expose verified official profession maximum levels, and
separately offer already learned levels; selecting either changes only the
damage skill choice. Monster preset search selects an actual known ID and
persists it as a target without constructing monster stats. Rune and pet
identity lookup is available for inspection, but their complete typed
editing flow is not yet connected. Independent slot-only enchantments have
separate add/remove controls; they never become fake equipment or duplicate
ordinary attachments. The full damage/evaluation facade and live monster
stats are still unconnected. The existing comparison and rotation tool
results remain explicitly unavailable until that facade is ready.

## Legacy fixture census

The fixed 55 anonymous original projects all open, save as native v3 and
reopen with preserved selections: 23 configured with no pending migration
review, 31 with unresolved/confirmed compatibility evidence requiring review,
and 1 blank editor project. This is a persistence result, not damage parity.
The census retains 118 scoped confirmed legacy attachments, 15 dormant
records, 1 unverified equipment record, 14 correction events, 4
requested/effective enhancement mismatches and the proven shared costume
secondary position. No hard migration blocker remains in this fixed corpus.

The exact owner-confirmed 24753 shadow glove mistakenly present in the
shield position is identified through the positive glove placement rule.
When the actual glove row already contains the same item and both source
rows are consistent with empty notes and attachments, only the duplicate
physical occurrence is removed; the shield row's requested empty-slot
controls and correction provenance are preserved. A pristine empty glove
row can receive the full wrong-slot row, while incompatible occupied rows
or distinct content remain reviewable rather than being overwritten.
