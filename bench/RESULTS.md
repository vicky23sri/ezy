# Results so far (29 December 2026)

All nine apps are built and render in headless Chromium. Interaction checks were run on the Framly apps only: to-do add and tick, dashboard load and toggle, and landing hide (after forcing the animations to finish).

| App | Lines: Framly / React | Gzipped download: Framly / React / Next.js |
|---|---|---|
| landing | 16 / 22 | 5.9 / 120.8 / 176.3 KB |
| todo | 23 / 42 | 6.2 / 120.9 / 176.4 KB |
| dashboard | 21 / 28 | 6.1 / 66.6 / 136.2 KB |

Downloads count HTML, JavaScript and CSS. The landing and to-do apps in React and Next.js include the `motion` animation library. Lines are non-blank app code and CSS. Load time and update speed are not measured.

## Gaps found and fixed
The first dashboard could not show a load failure, tell loading from empty, or count a list, and needed `{#if}` for a button label. Framly now has `failed()`, `loading()`, `count()` and `{if x: a else b}`. The dashboard shows both the loaded orders and the failure message in headless Chromium.
