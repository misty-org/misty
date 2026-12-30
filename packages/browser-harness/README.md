# `@misty/browser-harness`

A typed client for Chromium's debugging protocol (CDP), based on browser-use's `browser-harness-js` (MIT, see [LICENSE](LICENSE)).

**Agents do not use this yet.** `connectMistyBrowser()` connects to the address in `MISTY_CDP_WS_URL`. Nothing in Misty serves or sets one yet. Until it does, agents use the page runtime in `harness/`.

| Path | Holds |
| --- | --- |
| `src/index.ts` | `connectMistyBrowser()` |
| `sdk/session.ts` | `Session`: connecting, choosing a tab, events |
| `sdk/generated.ts` | Every protocol method, typed. Made by `sdk/gen.ts` from the two protocol files beside it |
| `SKILL.md`, `interaction-skills/` | How an agent uses it |
