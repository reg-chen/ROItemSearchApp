# Native desktop entry and IPC boundary

Tauri 2 is the native shell; the existing framework-free `ui/` remains the renderer. The host uses the independent `host-core/` services and the existing `rust/` Core. Core remains usable without Tauri. No updater, shell/process, remote network, generic filesystem, or frontend plugin-dialog permissions are added.

## Run

On Windows with Rust, the MSVC C++ build tools/Windows SDK and WebView2 Runtime installed:

```sh
cargo run --locked --manifest-path desktop/src-tauri/Cargo.toml
```

On Linux the Tauri GTK 3 and WebKitGTK 4.1 development dependencies are required. This is a development native host; installer bundling is intentionally disabled. The previous static preview remains available:

```sh
python -m http.server 8765 --bind 127.0.0.1 --directory desktop/ui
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
cargo test --locked --manifest-path desktop/host-core/Cargo.toml
cargo clippy --locked --manifest-path desktop/host-core/Cargo.toml --all-targets -- -D warnings
npm --prefix desktop test
cargo check --locked --manifest-path desktop/src-tauri/Cargo.toml
```

Portable service tests use actual catalog data and synthetic RRF, selected-path/size guards, exact large ID projections, old/native equipment fixtures, immutable session round trips and safe write failures. UI tests verify the command map, chooser cancellation and project isolation. These do not substitute for a real Windows WebView2 launch and file-chooser acceptance test.
