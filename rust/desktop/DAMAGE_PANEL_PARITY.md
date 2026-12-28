# Damage / reduction editor parity

Source: original frozen `ItemSearchApp.py`, particularly 16647–17370
(editor construction), 8880–8937 (conditional Betelgeuse), 9838–9950
(damage-type-dependent inputs), and 14542–14782 (project state).

| Original control | Rust desktop presentation / state |
| --- | --- |
| Skill filter, clear, profession max and selected learned variant, editable level | Existing approved source-driven skill list; aligned responsive row. |
| Attack element | Source SkillStore metadata when a new skill is selected and element is a concrete 0–9 value. Manual selection persists `attack_element` / `attack_element_auto`. Dynamic element resolution remains pending Core. |
| Skill formula | Shows actual effective SkillStore source unless user has a project override; override editable, persisted separately. Selecting another skill resets its previous override; changing only level preserves it. |
| Hit count / skill percent | Literal source hit count displayed read-only, dynamic hit expressions and evaluated percentage explicitly pending; no frontend formula engine. |
| Weapon / shield / cart weight | Original conditional variable detection and 0–1,000,000 inputs; persisted `skill_weights`. |
| Multi-equipment comparison, baseline, continuous, manual compare, skill table | Original buttons and order. Existing multi-compare and skill-table interfaces; captures one project-local draft baseline and continuous checkbox state. Numerical comparison is pending. |
| Ten special damage modifiers | Original labels and stable `special` keys, persisted; no effect/damage computation in UI. |
| Size, element, element level, race, class | Shared project target controls. Reads old flat values and known raw API aliases; explicit changes update editable target fields without erasing source snapshot. |
| DEF / MDEF / RES / MRES / LUK | Relevant damage type's fields; all values available if source skill metadata not available. LUK reads original raw 10× scale without mutating it. |
| Betelgeuse stars/souls/reduction | Original exact target preset condition, 0–5 and 0–10 fields; original reduction setting arithmetic (not damage evaluation), persisted. |
| Monster lookup | Existing bounded native monster-ID search, current target name on the button. Unfinished monster stat application is not fabricated. |
| Multi-skill rotation and calculate | Existing rotation editor, original action row; calculate explicitly reports pending. |
| Damage reduction tab | Original separate view with shared target attributes and incoming attack element selection; reduction output pending. |
| Global damage multiplier | Original 100/10/1/0.1% selection in footer, persisted. |
| Numerical output | Explicit not implemented. No fabricated damage, reduction, dynamic hits, skill percent or numerical comparison. |

The real host persistence interface accepts these keys unchanged. No Core
calculation source was modified. Windows WebView2 acceptance remains separate
from the portable Chromium/native host integration script.

## Core integration contract (post-f7a8f6b)
The remaining numerical UI rows above are still unwired in Desktop. The Core
already exposes `RuntimeCatalog::calculate_project` (including typed defense),
`calculate_project_with_skills`, `compare_projects`, and
`calculate_project_rotation`. The latter two use the same calculation,
return typed independent column results or a timeline/summary, and isolate
unavailable data. See `../CONTINUATION.md` for the verified fixture coverage.
Do not implement formulas or a second scheduler in the UI.
