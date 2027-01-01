import {installTitleTooltips} from './views/effect-tooltip.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import {createNativeHost} from './adapters/native-host.js';
import {setNativeHost} from './app.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
installTitleTooltips();
installScopedSelection();

// A static file server is still supported. Only the bundled Tauri main webview
// has the native IPC bridge; no network or fallback endpoints are inferred.
const invoke=globalThis.__TAURI__?.core?.invoke;
if(typeof invoke==='function'){
  const host=createNativeHost(invoke);
  // Host catalog loading may take time; reveal the already-themed loading
  // workspace rather than an empty native webview or a hidden application.
  setNativeHost(host);
  await afterFirstPaint();
  await host.mainWindowReady(windowBackground());
}
