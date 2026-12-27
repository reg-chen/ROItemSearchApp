import {createNativeHost} from './adapters/native-host.js';
import {setNativeHost} from './app.js';

// A static file server is still supported. Only the bundled Tauri main webview
// has the native IPC bridge; no network or fallback endpoints are inferred.
const invoke=globalThis.__TAURI__?.core?.invoke;
if(typeof invoke==='function')setNativeHost(createNativeHost(invoke));
