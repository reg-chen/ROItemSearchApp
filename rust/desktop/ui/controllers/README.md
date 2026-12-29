# Desktop workspace controllers

`app.js` is the composition root. It creates one workspace state, creates the
controllers, then mounts the workspace. Exported host/adapter entrypoints remain
in `app.js`; the native IPC adapter and its contracts are unchanged.

| Controller | Responsibility |
| --- | --- |
| `project-controller.js` | Native session lifecycle, project tabs and file operations, confirmation flows |
| `workspace-controller.js` | Menus, layout, tab/splitter input, edit dispatch and panel rendering |
| `equipment-controller.js` | Equipment rows, linked catalog search, presets/names, note editor |
| `damage-controller.js` | Damage/defense inputs and presentation, skill choices, comparison workflow |
| `projection-controller.js` | Live calculation projection, character and buff panels, effect and cast displays |
| `tools-controller.js` | Auxiliary windows, scoped requests/results, native query events, log and rotation synchronization |

`workspace-ui.js` provides common DOM and translation helpers.
`workspace-state.js` owns state shared by more than one controller. Timers,
flags and scratch values specific to one controller stay private to that
controller. Controllers expose only methods called by another controller or by
the existing application entrypoints; the registry is composed before mount so
cyclic interactions do not create circular imports or early IPC.

For future calculation contract changes, adapt the result inputs in
`damage-controller.js` and the corresponding presentation/state modules. Keep
domain calculations in the Rust Core; controllers only coordinate user actions,
native requests, and rendering.
