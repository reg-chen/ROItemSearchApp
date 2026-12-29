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
  uses a selected new path. PNG Save As / Save Current uses the same immutable
  calculation snapshot; a one-use native token retains destination and V3 data
  while the local renderer paints a bounded PNG raster. Native checks its
  container and embeds canonical metadata, then atomically saves. Incomplete
  damage cannot produce an image. See [native project compatibility](../COMPATIBILITY.md)
  and [equipment presets](../EQUIPMENT_PRESETS.md).
- Preserve requested refine/grade independently of effective equipment stats
  to avoid forcing users to refill controls on every equipment swap. Exact
  socket position and physical multi-slot ownership determine active effects.
  Contextual search and candidate preview never bypass Core placement rules.
- The workspace recovery session contains the unsaved editor state, not a
  silent overwrite of the user's original file. Native windows persist
  geometry separately from projects and share theme/locale presentation.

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
  the baseline skill. Exact integer values travel as decimal strings.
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
  name-based game rules.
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
skill observations. The native file service remains responsible for privacy,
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

- Main-window `project_custom_cover(id)` returns the bounded raster from the exact open PNG session only when the version-1 envelope has `cover: "custom"`. The v3 object is unchanged.
- `project_save` / `project_save_current` accept an optional `customCover` flag. Only a native-selected PNG destination returns a custom-cover token; JSON saving does not request raster conversion. `project_finish_png` commits the normalized PNG against the same canonical snapshot and source guard. Report mode continues to require successful calculation.
- The original local PNG/JPEG/GIF/BMP/WebP stays in renderer presentation state; the original is neither written into the draft nor sent to Core. Modeless project preview may receive a bounded `coverPreview` MIME/base64 object; the host verifies the image signature and size. PNG conversion takes place only for a selected PNG save.
