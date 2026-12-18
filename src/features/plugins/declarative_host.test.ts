import { describe, expect, it } from "vitest";
import { createComponentsHost } from "./components_host";
import { buildIframeDeclarativeHtml, createDeclarativeHydrateContext } from "./declarative_host";

describe("declarative_host & components_host", () => {
  it("handles Orca wire envelopes for ui.ready, ui.render, invalid trees, and ui.error", () => {
    const host = createComponentsHost("doc:demo");

    const ready = host.handleGuestMessage({
      orca: 1,
      kind: "evt",
      event: "ui.ready",
      payload: { document: "doc:demo" },
    });
    expect(ready.hydrateNeeded).toBe(true);

    const rendered = host.handleGuestMessage({
      orca: 1,
      kind: "evt",
      event: "ui.render",
      payload: {
        document: "doc:demo",
        revision: 1,
        tree: { type: "Text", children: ["Hello from guest"] },
      },
    });
    expect(rendered.ack).toEqual({
      evt: "ui.ack",
      document: "doc:demo",
      revision: 1,
      accepted: true,
    });
    expect(rendered.state.tree).toEqual({ type: "Text", children: ["Hello from guest"] });

    // Invalid tree retains last good tree and reports error
    const bad = host.handleGuestMessage({
      orca: 1,
      kind: "evt",
      event: "ui.render",
      payload: {
        document: "doc:demo",
        revision: 2,
        tree: { type: "RawScript", children: ["nope"] },
      },
    });
    expect(bad.ack?.accepted).toBe(false);
    expect(bad.state.tree).toEqual({ type: "Text", children: ["Hello from guest"] });
    expect(bad.state.error).toContain("Unsupported UI component");

    // Visibility message matches protocol
    expect(host.createVisibilityMessage(false)).toEqual({
      evt: "ui.visibility",
      document: "doc:demo",
      visible: false,
    });
  });

  it("builds iframe declarative host HTML with orca importmap and escaped documentId", () => {
    const html = buildIframeDeclarativeHtml(
      "doc</script><img src=x>",
      "import { Text } from 'orca'; export default () => ({ type: Text, children: ['ok'] });",
    );
    expect(html).toContain('<script type="importmap">');
    expect(html).toContain('"orca":"data:text/javascript;base64,');
    expect(html).not.toContain("doc</script>");
    expect(html).toContain("doc\\u003c/script>");

    const ctx = createDeclarativeHydrateContext({
      pluginKey: "file.demo",
      pluginName: "Demo",
      id: "summary",
      title: "Summary",
    });
    expect(ctx).toEqual({
      visible: true,
      plugin: { id: "file.demo", name: "Demo" },
      panel: { id: "summary", title: "Summary" },
    });
  });
});
