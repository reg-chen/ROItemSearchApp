# Damage / reduction editor parity

Source: original frozen `ItemSearchApp.py`, particularly 16647–17370
(editor construction), 8880–8937 (conditional Betelgeuse), 9838–9950
(damage-type-dependent inputs), and 14542–14782 (project state).

| Original control | Rust desktop presentation / state |
| --- | --- |
| Skill filter, clear, profession max and selected learned variant, editable level | Existing approved source-driven skill list; aligned responsive row. |
| Attack element | Source SkillStore metadata when a new skill is selected and element is a concrete 0–9 value. Manual selection persists `attack_element` / `attack_element_auto`. Dynamic element resolution comes from the selected Core plan. |
| Skill formula | Shows actual effective SkillStore source unless user has a project override; override editable, persisted separately. Selecting another skill resets its previous override; changing only level preserves it. |
| Hit count / skill percent | Literal source hit count displayed read-only, evaluated hits and formula result come from the selected Core plan; no frontend formula engine. |
| Weapon / shield / cart weight | Original conditional variable detection and 0–1,000,000 inputs; persisted `skill_weights`. |
| Multi-equipment comparison, baseline, continuous, manual compare, skill table | Original buttons and order. Existing multi-compare and skill-table interfaces; captures one project-local draft baseline and continuous checkbox state. Numerical comparison uses the canonical Core compare interface. |
| Ten special damage modifiers | Original labels and stable `special` keys, persisted; no effect/damage computation in UI. |
| Size, element, element level, race, class | Shared project target controls. Reads old flat values and known raw API aliases; explicit changes update editable target fields without erasing source snapshot. |
| DEF / MDEF / RES / MRES / LUK | Relevant damage type's fields; all values available if source skill metadata not available. LUK reads original raw 10× scale without mutating it. |
| Betelgeuse stars/souls/reduction | Original exact target preset condition, 0–5 and 0–10 fields; Core validates and projects reduction from the two editor controls; persisted legacy values are retained until an explicit edit. |
| Monster lookup | Existing bounded native monster-ID search, current target name on the button. A complete frozen TWRO snapshot supplies all target inputs; missing data is explicit, not fabricated. |
| Multi-skill rotation and calculate | Existing rotation editor, original action row; calculate uses the shared Core facade, with actual damage and timing. |
| Damage reduction tab | Original separate view with shared target attributes and incoming attack element selection; reduction output comes from the same canonical result. |
| Global damage multiplier | Original 100/10/1/0.1% selection in footer, persisted. |
| Numerical output | Actual canonical Core damage and defense, per-segment stages, HP/SP, timing, comparison and rotation. Incomplete results carry diagnostics; missing inputs never become zero-valued fabricated results. |

The real host persistence interface accepts these keys unchanged. No Core
calculation source was modified. Windows WebView2 acceptance remains separate
from the portable Chromium/native host integration script.

## Core integration contract
The desktop calls one normalized native project calculation with the current
SkillStore overlay and preserves hidden native source information. A separate
status-only calculation is attempted only if the selected damage skill is
rejected; the damage error remains visible. Comparison/rotation use the same
Core, never a frontend damage engine or scheduler. ROC uses the typed Core
projection, with an explicit warning that formula overrides cannot be
encoded. Manual ACT12 motion may be entered; automatic motion sources are separate from manual overrides. RRF-to-project import retains observed state and explicit review evidence. Windows release
build/portable artifact is a CI gate; actual local WebView2/OS chooser
acceptance is not established by the portable browser harness.
