> **READ ONLY — do not edit unless explicitly asked.**

# Design

Build all UI in Misty from `../misty-ui` — `@misty-ui/desktop` on desktop and `@misty-ui/mobile` on mobile. Never invent one-off controls, styles, colors, or layout ideas here.

- If a primitive or variant is missing, add it to `../misty-ui` first (and run `npm run catalog`), then consume it here.
- Learn patterns directly from `../misty-ui` ([misty-ui/DESIGN.md](https://github.com/misty-org/misty-ui/blob/main/DESIGN.md)).
- Never add extra text, point out the obvious, or use your own / common AI UI patterns.
- Keep sentence case, use semantic tokens from `misty-ui`, confirm destructive actions, and surface real Tauri errors.
