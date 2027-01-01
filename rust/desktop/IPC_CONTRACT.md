# Native desktop IPC and service boundaries

The desktop uses a scoped Tauri 2 shell, framework-free renderer, and portable
`host-core` services over the same Rust Core. Native commands only expose
controlled domain operations and opaque session or tool IDs. The renderer has
no generic file, shell/process, arbitrary window, or plugin dialog capability.
Inspect `src-tauri/capabilities/`, `src-tauri/build.rs` and
`ui/adapters/native-host.js` for the registered commands and individual window
permission sets.

## Application state and files

- A native file chooser selects absolute bounded regular files; the shell
  supplies selected paths to host services. A renderer cannot provide an
  arbitrary server or local filesystem path. Selected directories for batch
  conversion, presets or source data remain scoped to those operations.
- Opaque workspace sessions preserve the original project and unknown
  compatible fields; the renderer receives only the editor-projected draft.
  Save validates, merges changes with the source snapshot and uses a safe file
  commit. Check the originally opened bytes before replacement. Do not modify
  a source merely by reading, closing or previewing it. Explicit Save As
  uses an explicitly selected path. PNG export leaves the active source and dirty
  state intact; Ctrl+S continues to save the original JSON. PNG export may replace its own writable
  source after native overwrite confirmation, in which case the host marks
  `replacedSource` and the editor refreshes the source snapshot. PNG export / Save Current uses the same immutable
  calculation snapshot; a one-use native token retains destination and V3 data
  while the local renderer paints a bounded PNG raster. Native checks its
  container and embeds canonical metadata, then atomically saves. Incomplete
  damage is identified as incomplete in the report. See [native project compatibility](../COMPATIBILITY.md)
  and [equipment presets](../EQUIPMENT_PRESETS.md).
- Preserve requested refine/grade independently of effective equipment stats
  to avoid forcing users to refill controls on every equipment swap. Exact
  socket position and physical multi-slot ownership determine active effects.
  Contextual search and candidate preview use Core placement policy:
  `search_choices` receives `placementMode: "strict" | "forced"` and
  `eligibleOnly: true` for a selected slot. The persisted
  `editor_force_search` controls the same policy in live computation,
  native project/preset validation and enhancement tools. Returned `forced`
  and `placementIssues` distinguish eligible simulations from legal placement;
  forced mode does not waive identity, structural or non-placement requirements.
  Hostless forced cards/enchantments remain in the draft's typed socket arrays
  and persist as `details.detached_attachments`, separate from legal
  `slot_enchants`. Removing the body does not execute its refine/grade or
  equipment effects. Re-equipping transfers the sockets atomically; strict
  mode does not calculate detached effects. JSON/PNG preserve the IDs and kind.
  ROC exports numeric socket positions with body ID zero and a receiver warning.
  `occupiesOffhand` in search/preview/preset results is computed by Core;
  the renderer performs the explicit undoable offhand clear and hides the empty
  occupied slot. Standalone reference lookups remain unrestricted.
  Active set effect groups carry stable set IDs, source names and member IDs
  from the actual Core report indexes, independently of the aggregate effect total.
- The workspace recovery session contains the unsaved editor state, not a
  silent overwrite of the user's original file. Native windows persist
  geometry separately from projects and share theme/locale presentation. The optional
  per-tab cover snapshot retains the bounded original image MIME/base64 (including GIF)
  or explicit removal, atomically with recovery; it never alters the V3 Build. Older
  recovery files without this optional field still inherit the source PNG cover.

- Skill icons and packaged third-party notices resolve via host-core `io_paths`
  and `local_assets`; they use the existing bounded regular-file reader. Window
  geometry remains a separate desktop presentation concern. The original paths
  and size limits remain unchanged.
- Project/skill PNG metadata and raster/icon inputs share Core IO's structural
  chunk walker and CRC validation, while each caller retains its own dimensions,
  metadata, and format policy. A bad CRC is rejected, including for local icons.
- All renderer entry points share one DOM element factory and locale preference
  adapter; locale keys and project state format are unchanged.

## Calculations, rules and tools

- Live stat/damage/defense projection uses the canonical Core request. If a
  selected damage skill is rejected, a status-only canonical request can
  return independent valid character/defense results while the damage
  diagnostic remains visible. No alternate preview calculator is allowed.
- Each expensive calculation works on an immutable runtime, skill overlay,
  resolved validated project or projects and request-local Context. Session
  and skill store locks protect snapshot creation, not the whole numerical
  calculation. Calculation admission is bounded; mutation or baseline write
  operations use their own appropriate lock. In-flight calculations cannot
  see partially changed catalogs or rules.
- Related analysis commands use stable project IDs and typed comparison/
  rotation requests. Baseline stores the evaluated worksheet, not just
  formatted text. Synchronized skill comparison can recompute both saved
  and current equipment for the selected skill; normal comparison preserves
  the baseline skill. Exact integer values travel as decimal strings. The typed
  skill input projection is shared by live, multicolumn and synchronized
  damage comparison; a stored legacy integral input is normalized only in
  memory. Damage and defense benchmark files share bounded JSON read/write,
  but retain independent schemas, validation and locks. Live defense,
  defense baselines and defense worksheets share one typed `DefenseView` field
  definition (i64 as decimal strings, f64 as numbers). The native stored `exact_profile`
  schema is unchanged. Damage comparison restoration is exclusively native; old
  browser-only reports do not contain a `NativeProject` and cannot be safely restored
  as a usable baseline. They are not deleted.
- The skill formula editor uses typed field controls. Only the Core compiles
  formula source, and the host atomically replaces a validated separate
  overlay. The official rule and raw source remain immutable. Conditional
  skill choices may reference official non-damage skill IDs as well.
- Independent tools (enchant, additional ability, reform, rune, monster,
  replay, comparison, rotation, skill tree, batch, Log, About, diagnostic,
  preference) operate in scoped native windows. The originating project,
  equipment slot/socket and context are verified before an explicit apply.
  The renderer sends one undoable editor patch; a tool must not write other
  projects or apply a stale selection. Exact lookup results come from the
  loaded shared source capture. Query tools return ID-bearing rows, not
  name-based game rules. The renderer caches only unnamed item/monster identities in its main
  workspace; named DTOs use the common formatter without a second resolver.
  Native identity parsing and formatting are shared, with existing legacy
  syntax policies kept at their adapters. SkillIndex returns an indexed
  identity object; ambiguous name and code fields are resolved independently.
- Monster exact-ID names, search, presets and spawn lists share the native
  name priority. Only verified local/provider cache candidates outrank
  navigation-only presets; high IDs are not lost behind low-ID navigation
  names. Missing IDs may read only their exact bounded local cache file;
  no startup scan or new network query. Navi_Mob is parsed once for names
  and locations; buff map groups are display metadata only, not conditions.
- Draft `selectedBuffLevels` is an optional map from stable Buff ID to an explicit caster/observed level; it round-trips through V3 `details.selected_buff_levels`. An absent entry means automatic Core resolution. The preference does not activate an unselected Buff or change learned skills. `buffOrder` rows expose `levelPolicy` and the evaluated `resolvedLevel`; they share the Core resolver with damage and movement.
- `calculation.energyCoat` exposes `reduction_percent` and `sp_cost_tenths_percent` from the current SP snapshot. Its SP cost is per received hit, not the general skill SP consumption modifier.
- Buff tooltips use typed instruction descriptions and existing effect metadata,
  with symbolic conditions when values are not yet known. Selected rows use
  evaluated Core reports, with passive effects separately attributed. Tooltip
  display does not execute Lua or change calculation inputs.
- Monster lookup uses one native provider selected in Preferences: Divine Pride
  (default, existing credential remains compatible) or RagnaPlace (fixed
  `twro` renewal gateway). Both keys may be independently remembered in Windows
  Credential Manager; the renderer receives only configuration status and never
  existing keys. Provider selection is stored separately as a non-secret setting.
  Requests use fixed HTTPS endpoints, bounded response parsing, separate
  per-provider cache and rate limiting, no redirects, no cross-provider fallback.
  RagnaPlace sends the key only in the documented `x-api-key` header. Its scalar
  attack and magicAttack fields are preserved as base values, not fabricated
  upper bounds or attack distances. Missing maximum attack fields remain null
  and do not enter outgoing damage / reduction calculations. A missing class
  can be resolved only by explicit MVP evidence or matching local Taiwan
  statistics; the source is shown. Required calculation fields, other
  gateways and unknown categories are rejected. The prior RagnaPlace cache
  format is invalidated; there is no silent network provider fallback. The
  response's database link remains tied to its source. RagnaPlace lookup is
  opt-in/BYOK for non-commercial use; cache expires after 24 hours. See the
  [RagnaPlace API reference](https://ragnaplace.com/en/api/reference),
  [OpenAPI](https://api.ragnaplace.com/v1/openapi.json), and
  [terms](https://ragnaplace.com/en/terms).
  Query result cells can be edited in place and are validated using the same
  manual target contract as the editor. Complete snapshots remain untouched;
  manual overrides are applied to the project only, and incomplete snapshots
  become a manual target only after the required fields have been supplied.
  The editor and lookup tabs use separate native geometry profiles with
  remembered dimensions, not renderer-supplied window sizes.


## Replay transport

The replay host exposes one bounded opaque file session, whose query API
provides paginated display rows and chart geometry calculated from typed
Core observations. A null cursor selects the full requested interval; missing
observations remain unknown, not zero. The optional latest-file refresh
scans only the chooser-selected immediate directory, replacing the session
only on a successful bounded decode. Unknown packet payloads remain
available for inspection. No parser or game simulation executes in JS.

Replay project import is independent from replay damage analysis. It uses the
reusable Core IO adaptation and a native new-editing-session wrapper;
the compact themed modal in the originating window acknowledges omissions while raw warnings stay in Log, but never manufactures missing equipment or
skill observations. When the shared stat allocation budget grants trait points (currently BaseLv >= 200), missing trait observations are returned
separately as `unobservedTraits` (one nonblocking localized import notice). They
remain in raw evidence as `unobserved_traits`, not warnings; BaseLv < 200 emits
no trait notice. Other missing inputs retain their existing review contract. HP/SP percentage controls
are directly editable on the pool bars; HPSP only toggles maximum-pool
overrides. Replay ingestion never needs to enable the optional UI panel.
The native file service remains responsible for privacy,
size bounds, selection and saving.

## Development and acceptance

The portable harness drives these same host services from fixture-owned
paths via a test-only JSON transport. That transport is not reachable
through desktop IPC. Mock platform events and a browser preview are not
proof of native Windows file chooser, focus, WebView2 or lifecycle behavior.
Use the [desktop checklist](PARITY_CHECKLIST.md) and the release artifact to
verify on Windows. Tauri installer bundling is disabled; no HTTP API or native
data updater is implemented yet.


### Optional project image cover

- Main-window `project_custom_cover(id)` returns the bounded raster from the exact open PNG session when the version-1 envelope has `cover: "custom"` or `cover: "combined"`. The v3 object is unchanged.
- `project_save` / `project_save_current` accept an optional `customCover` flag. PNG Save As displays the content/layout chooser before the native destination dialog; explicit native overwrite confirmation may save to the same writable PNG, guarded by original bytes as in Save Current. A missing recovered source can be explicitly recreated without overwriting a destination that appears during save. PNG destinations offer report-only, combined report and custom-only when a local image is present; JSON does not request raster conversion. `project_finish_png` accepts the normalized PNG, optional `customOnly` or `originalCover`, and commits against the same canonical snapshot and source guard. Combined exports retain the original normalized image in bounded private PNG ancillary chunk `roCV`, outside V3, so reopening cannot recursively embed the report. Report modes use the actual projection (or existing incomplete-result summary), and custom-only stays available if projection fails.
- The original local PNG/JPEG/GIF/BMP/WebP stays in renderer presentation state; the original is neither written into the draft nor sent to Core. Modeless project preview may receive a bounded `coverPreview` MIME/base64 object; the host verifies the image signature and size. PNG conversion takes place only for a selected PNG save.

- `skill_tree_window_export` provides native JSON and PNG file filters. JSON saves the existing allocation schema directly. PNG returns a one-use, scope-bound token; `skill_tree_window_finish_export` accepts only its bounded local raster and embeds the exact same authoritative `ROItemSearchApp.SkillAllocation` JSON under the separate `ROItemSearchSkillAllocation` iTXt keyword. The renderer draws all occupation stages and their actual levels; no screenshot of only the active tab or second allocation engine. PNG and JSON import both use the existing Core occupation, stable-ID, level and planning validation, never replace the user’s outside-tree observations. Full project PNG and allocation PNG are mutually exclusive schemas.
- The optional wide project PNG layout distributes intact report cards into four columns and places the selected portrait beside the report, preserving report height and canonical V3 metadata.

- Main character status includes the aggregate skill-point budget from the same Core allocation report used by the skill tree; it does not count outside observations or implement allocation mathematics in JS. HP/SP gauges display exact native current/max values with only a bounded visual ratio and shared theme colors. Attribute-name hints describe effects rather than repeating visible point values. Trait descriptions align with the Core calculations and the [publisher mechanics note](https://ro.gnjoy.com/news/devnote/View.asp?category=1&seq=4064142).

### Enemy editor and provider snapshots

Damage and survival use the same existing modeless monster window. Its editor
submits only validated target fields through a one-use project/target token,
with a single undoable main-project edit. A partial API response is a separate
view: unknown fields are absent, editing it creates a manual target without
reusing a previous official monster identity. Only native verified complete
snapshots can be attached as official targets.

A successful complete Divine Pride lookup writes the selected data root's
`monster/<id>.json` in the existing source field format, excluding credentials
and unrelated response fields. RagnaPlace snapshots remain in the provider's
separate 24-hour cache. An existing destination requires themed confirmation;
the native staged write checks its original bytes, refuses links or a changed
destination, and performs atomic replacement. Partial/incomplete responses are
not stored as complete monster JSON. Newly saved snapshots join the preset/name
search without reloading the calculation catalog. ID 22371 (被侵蝕的坦)
is a name-only preset verified against
https://ragnaplace.com/zh-t/ro/tw/mob/22371/22371; no combat values or class are inferred.

Ordinary character stat rows additionally expose `nextCost` as a decimal
string from the existing Core cumulative allocation rule, independent of
equipment, job bonus and other buffs. Trait rows have no next cost. The UI
uses the same aligned columns and displays no stale cost for an earlier base
stat snapshot.

The selected skill's `timing.frequency` reports the repeated-skill interval
and casts per second from the existing rotation scheduler (cast duration plus
the maximum of global delay, skill cooldown and the capped ASPD interval;
same millisecond truncation). No timing data means no frequency. ASPD exposes
both original reduction/flat modifier categories separately for tooltip
presentation; the UI does not combine unlike modifiers.
