---
name: cdp
description: Drive a web page through the Chrome DevTools Protocol with typed JavaScript calls. Use for clicking, typing, reading, screenshots, downloads and network checks in Misty's browser.
---

# Browser control over CDP

Every protocol method is a typed call on a `Session`: `session.<Domain>.<method>(params)`. There are no click or goto helpers.

## Connect

```ts
import { connectMistyBrowser, listPageTargets } from "@misty/browser-harness";

const session = await connectMistyBrowser(); // uses MISTY_CDP_WS_URL and picks the first page
const tabs = await listPageTargets(session);
await session.use(tabs[0].targetId); // later calls go to this page
```

`Browser.*` and `Target.*` calls go to the browser. Everything else goes to the page chosen with `session.use`.

The order of targets is not the order of tabs on screen. Use a title, an address or a screenshot to find the page the user means.

## Call a method

```ts
await session.Page.enable();
await session.Page.navigate({ url: "https://example.com" });
const { result } = await session.Runtime.evaluate({
  expression: "document.title",
  returnByValue: true,
});
```

To find a method, search `sdk/generated.ts`. It is large, so never read all of it.

## Wait for an event

```ts
await session.Network.enable();
const event = await session.waitFor(
  "Page.frameNavigated",
  (params) => params.frame.url.includes("example.com"),
  10_000,
);
const stop = session.onEvent((method, params, sessionId) => {});
```

## Recipes

In `interaction-skills/`: `cookies`, `cross-origin-iframes`, `dialogs`, `downloads`, `drag-and-drop`, `dropdowns`, `iframes`, `network-requests`, `print-as-pdf`, `screenshots`, `scrolling`, `shadow-dom`, `tabs`, `uploads` and `viewport`.
