import { afterEach, describe, expect, it, vi } from "vitest";
import {
  MCP_APPS_PROTOCOL_VERSION,
  grantedPermissions,
  mcpAppAllow,
  mcpAppCsp,
  mountMcpApp,
} from "./mcpApps.js";
import type { McpAppOptions, McpAppResource, McpAppsServer } from "./mcpApps.js";

type Sent = { message: Record<string, unknown>; target: string };

interface FakeFrame {
  title: string;
  style: Record<string, string>;
  attributes: Record<string, string>;
  src: string;
  srcdoc: string;
  removed: boolean;
  sent: Sent[];
  contentWindow: { postMessage(message: unknown, target: string): void };
  setAttribute(name: string, value: string): void;
  remove(): void;
}

const tick = async (rounds = 3) => {
  for (let round = 0; round < rounds; round += 1)
    await new Promise((resolve) => setTimeout(resolve, 0));
};

function fakeDom(href = "https://app.example/index.html") {
  const listeners = new Set<(event: unknown) => void>();
  const frames: FakeFrame[] = [];
  const win = {
    location: { href },
    innerWidth: 800,
    innerHeight: 600,
    open: vi.fn(),
    addEventListener(type: string, listener: (event: unknown) => void) {
      if (type === "message") listeners.add(listener);
    },
    removeEventListener(type: string, listener: (event: unknown) => void) {
      if (type === "message") listeners.delete(listener);
    },
  };
  const makeFrame = (): FakeFrame => {
    const frame: FakeFrame = {
      title: "",
      style: {},
      attributes: {},
      src: "",
      srcdoc: "",
      removed: false,
      sent: [],
      contentWindow: {
        postMessage: (message, target) =>
          frame.sent.push({ message: message as Record<string, unknown>, target }),
      },
      setAttribute(name, value) {
        frame.attributes[name] = value;
      },
      remove() {
        frame.removed = true;
      },
    };
    frames.push(frame);
    return frame;
  };
  const doc = { defaultView: win, createElement: makeFrame };
  const children: unknown[] = [];
  const container = {
    ownerDocument: doc,
    clientWidth: 320,
    clientHeight: 240,
    appendChild: (child: unknown) => children.push(child),
  } as unknown as HTMLElement;
  const say = (
    frame: FakeFrame,
    data: unknown,
    origin = "null",
    source: unknown = frame.contentWindow,
  ) => {
    for (const listener of [...listeners]) listener({ source, origin, data });
  };
  return { win, doc, container, children, frames, listeners, say };
}

const resource = (over: Partial<McpAppResource> = {}): McpAppResource => ({
  uri: "ui://weather/view",
  html: "<html><head><title>W</title></head><body>Hi</body></html>",
  meta: {},
  ...over,
});

const server = (over: Partial<McpAppsServer> = {}): McpAppsServer => ({
  callTool: vi.fn(async (params) => ({ content: [{ type: "text", text: `ran ${params.name}` }] })),
  readResource: vi.fn(async ({ uri }) => ({ contents: [{ uri, text: "data" }] })),
  ...over,
});

function mount(over: Partial<McpAppOptions> = {}) {
  const dom = fakeDom();
  const view = mountMcpApp({
    container: dom.container,
    server: server(),
    resource: resource(),
    ...over,
  });
  const frame = dom.frames[0];
  let id = 100;
  const ask = async (method: string, params?: unknown) => {
    const asked = id++;
    dom.say(frame, { jsonrpc: "2.0", id: asked, method, params });
    await tick();
    return frame.sent.find((each) => each.message.id === asked)?.message;
  };
  const tell = (method: string, params?: unknown) =>
    dom.say(frame, { jsonrpc: "2.0", method, params });
  const methods = () => frame.sent.map((each) => each.message.method).filter(Boolean);
  return { dom, view, frame, ask, tell, methods };
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

describe("MCP Apps helpers", () => {
  it("writes the spec's strict policy, adding only well-formed declared origins", () => {
    const strict = mcpAppCsp();
    expect(strict).toContain("default-src 'none'");
    expect(strict).toContain("connect-src 'none'");
    expect(strict).toContain("frame-src 'none'");
    expect(strict).toContain("base-uri 'self'");
    expect(strict).toContain("script-src 'self' 'unsafe-inline';");
    const open = mcpAppCsp({
      resourceDomains: [
        "https://cdn.example",
        "javascript:alert(1)",
        "https://x; script-src *",
        5 as never,
      ],
      connectDomains: ["wss://live.example:443"],
      frameDomains: ["https://*.maps.example"],
      baseUriDomains: ["https://base.example/path"],
    });
    expect(open).toContain("script-src 'self' 'unsafe-inline' https://cdn.example;");
    expect(open).toContain("img-src 'self' data: https://cdn.example");
    expect(open).toContain("connect-src wss://live.example:443");
    expect(open).toContain("frame-src https://*.maps.example");
    expect(open).toContain("base-uri https://base.example/path");
    expect(open).not.toContain("javascript");
    expect(open).not.toContain("script-src *");
  });

  it("grants only permissions both declared and granted, as the frame's allow", () => {
    const granted = grantedPermissions(
      { camera: {}, microphone: {}, clipboardWrite: {} },
      { camera: {}, geolocation: {}, clipboardWrite: {} },
    );
    expect(granted).toEqual({ camera: {}, clipboardWrite: {} });
    expect(mcpAppAllow(granted)).toBe("camera; clipboard-write");
    expect(mcpAppAllow(undefined)).toBe("");
    expect(grantedPermissions(undefined, { camera: {} })).toEqual({});
  });
});

describe("mountMcpApp", () => {
  it("draws a sandboxed frame with the resource's policy at the top of its head", () => {
    const { dom, frame } = mount({
      resource: resource({ meta: { permissions: { camera: {} } } }),
      grant: { camera: {} },
    });
    expect(dom.children).toEqual([frame]);
    expect(frame.attributes.sandbox).toBe("allow-scripts allow-forms");
    expect(frame.attributes.allow).toBe("camera");
    expect(frame.title).toBe("ui://weather/view");
    expect(frame.srcdoc.startsWith('<html><head><meta http-equiv="Content-Security-Policy"')).toBe(
      true,
    );
    expect(frame.srcdoc).toContain("default-src 'none'");
    expect(frame.style.width).toBe("100%");
  });

  it("puts the policy in a head of its own when the page has none", () => {
    const withHtml = mount({ resource: resource({ html: "<html lang=en><body>x</body></html>" }) });
    expect(withHtml.frame.srcdoc).toMatch(
      /^<html lang=en><head><meta http-equiv="Content-Security-Policy"[^>]*><\/head><body>/,
    );
    const bare = mount({ resource: resource({ html: "<p>x</p>" }), title: "Weather" });
    expect(bare.frame.srcdoc).toMatch(
      /^<meta http-equiv="Content-Security-Policy"[^>]*><p>x<\/p>$/,
    );
    expect(bare.frame.title).toBe("Weather");
    expect(bare.frame.attributes.allow).toBeUndefined();
  });

  it("answers ui/initialize with its capabilities and context, then sends what waited once initialized", async () => {
    const tool = { name: "get_weather" };
    const { view, frame, ask, tell, methods } = mount({
      tool,
      toolInput: { location: "Lisbon" },
      toolResult: { content: [{ type: "text", text: "Sunny" }] },
      hostContext: { theme: "dark", containerDimensions: { maxHeight: 540 } },
      onOpenLink: () => undefined,
      resource: resource({ meta: { csp: { connectDomains: ["https://api.example"] } } }),
    });
    expect(frame.style.maxHeight).toBe("540px");
    const reply = await ask("ui/initialize", { protocolVersion: MCP_APPS_PROTOCOL_VERSION });
    expect(reply).toMatchObject({
      jsonrpc: "2.0",
      result: {
        protocolVersion: MCP_APPS_PROTOCOL_VERSION,
        hostInfo: { name: "Misty", version: "1" },
        hostCapabilities: {
          serverTools: {},
          serverResources: {},
          openLinks: {},
          sandbox: { permissions: {}, csp: { connectDomains: ["https://api.example"] } },
        },
        hostContext: {
          theme: "dark",
          displayMode: "inline",
          availableDisplayModes: ["inline"],
          toolInfo: { tool },
        },
      },
    });
    expect(methods()).toEqual([]);
    tell("ui/notifications/initialized");
    tell("ui/notifications/initialized");
    await view.ready;
    expect(methods()).toEqual(["ui/notifications/tool-input", "ui/notifications/tool-result"]);
    expect(frame.sent[1].message.params).toEqual({ arguments: { location: "Lisbon" } });
    expect(frame.sent[1].target).toBe("*");
    view.toolCancelled();
    view.toolCancelled("Stopped");
    expect(frame.sent.slice(-2).map((each) => each.message.params)).toEqual([
      { reason: "" },
      { reason: "Stopped" },
    ]);
  });

  it("sends a partial input only until the full one, and an empty input before a bare result", async () => {
    const { view, tell, methods, frame } = mount();
    tell("ui/notifications/initialized");
    await view.ready;
    view.toolInputPartial({ loc: "Lis" });
    view.toolResult({ content: [] });
    view.toolInputPartial({ loc: "Lisbon" });
    expect(methods()).toEqual([
      "ui/notifications/tool-input-partial",
      "ui/notifications/tool-input",
      "ui/notifications/tool-result",
    ]);
    expect(frame.sent[1].message.params).toEqual({ arguments: {} });
  });

  it("answers ping and passes tool calls and reads to the server", async () => {
    const calls = server();
    const { ask } = mount({ server: calls });
    expect(await ask("ping")).toMatchObject({ result: {} });
    expect(
      await ask("tools/call", { name: "get_weather", arguments: { location: "Porto" } }),
    ).toMatchObject({
      result: { content: [{ type: "text", text: "ran get_weather" }] },
    });
    expect(calls.callTool).toHaveBeenCalledWith({
      name: "get_weather",
      arguments: { location: "Porto" },
    });
    await ask("tools/call", { name: "refresh", arguments: [1] });
    expect(calls.callTool).toHaveBeenLastCalledWith({ name: "refresh", arguments: {} });
    expect(await ask("resources/read", { uri: "ui://weather/data" })).toMatchObject({
      result: { contents: [{ uri: "ui://weather/data", text: "data" }] },
    });
  });

  it("refuses malformed calls, tools the host keeps from the view, and unknown methods", async () => {
    const allowTool = vi.fn(async (name: string) => name !== "delete_all");
    const { ask } = mount({ allowTool });
    expect(await ask("tools/call", {})).toMatchObject({ error: { code: -32602 } });
    expect(await ask("tools/call", { name: "delete_all" })).toMatchObject({
      error: { code: -32000, message: "This view can't call delete_all." },
    });
    expect(await ask("resources/read", { uri: "" })).toMatchObject({ error: { code: -32602 } });
    expect(await ask("sampling/createMessage", {})).toMatchObject({
      error: { code: -32601, message: "sampling/createMessage isn't supported." },
    });
  });

  it("passes on the server's failures as JSON-RPC errors", async () => {
    const { ask } = mount({
      server: server({
        callTool: async () => {
          throw new Error("Weather service down");
        },
        readResource: async () => {
          throw "gone";
        },
      }),
    });
    expect(await ask("tools/call", { name: "get_weather" })).toMatchObject({
      error: { code: -32000, message: "Weather service down" },
    });
    expect(await ask("resources/read", { uri: "ui://x" })).toMatchObject({
      error: { code: -32000, message: "gone" },
    });
  });

  it("opens only web links, through the host, and says when the host offers none", async () => {
    const opened: string[] = [];
    const host = mount({ onOpenLink: (url) => void opened.push(url) });
    expect(await host.ask("ui/open-link", { url: "https://example.com/a" })).toMatchObject({
      result: {},
    });
    expect(await host.ask("ui/open-link", { url: "mailto:a@b.c" })).toMatchObject({ result: {} });
    expect(await host.ask("ui/open-link", { url: "javascript:alert(1)" })).toMatchObject({
      error: { code: -32602 },
    });
    expect(await host.ask("ui/open-link", { url: "not a url" })).toMatchObject({
      error: { code: -32602 },
    });
    expect(await host.ask("ui/open-link", { url: 5 })).toMatchObject({ error: { code: -32602 } });
    expect(opened).toEqual(["https://example.com/a", "mailto:a@b.c"]);
    const none = mount();
    expect(await none.ask("ui/open-link", { url: "https://example.com" })).toMatchObject({
      error: { code: -32601, message: "Misty doesn't offer this here." },
    });
    expect(await none.ask("ui/message", { content: [] })).toMatchObject({
      error: { code: -32601 },
    });
    expect(await none.ask("ui/update-model-context", {})).toMatchObject({
      error: { code: -32601 },
    });
  });

  it("hands messages and model context to the host", async () => {
    const onMessage = vi.fn();
    const onModelContext = vi.fn();
    const { ask } = mount({ onMessage, onModelContext });
    await ask("ui/message", { content: [{ type: "text", text: "Plan my trip" }] });
    await ask("ui/message", { role: "assistant", content: "x" });
    expect(onMessage.mock.calls.map(([message]) => message)).toEqual([
      { role: "user", content: [{ type: "text", text: "Plan my trip" }] },
      { role: "assistant", content: "x" },
    ]);
    expect(
      await ask("ui/update-model-context", { structuredContent: { city: "Lisbon" } }),
    ).toMatchObject({ result: {} });
    expect(onModelContext).toHaveBeenCalledWith({ structuredContent: { city: "Lisbon" } });
  });

  it("changes display mode as the host decides, telling the view of the change", async () => {
    const { ask, tell, view, frame } = mount({
      hostContext: { availableDisplayModes: ["inline", "fullscreen"] },
      onDisplayMode: async (mode) => (mode === "pip" ? "inline" : mode),
    });
    await ask("ui/initialize", {});
    tell("ui/notifications/initialized");
    await view.ready;
    expect(await ask("ui/request-display-mode", { mode: "fullscreen" })).toMatchObject({
      result: { mode: "fullscreen" },
    });
    expect(
      frame.sent.find((each) => each.message.method === "ui/notifications/host-context-changed")
        ?.message.params,
    ).toEqual({
      displayMode: "fullscreen",
    });
    expect(await ask("ui/request-display-mode", { mode: "pip" })).toMatchObject({
      result: { mode: "inline" },
    });
    expect(await ask("ui/request-display-mode", { mode: "huge" })).toMatchObject({
      error: { code: -32602 },
    });
    const fixed = mount();
    expect(await fixed.ask("ui/request-display-mode", { mode: "fullscreen" })).toMatchObject({
      result: { mode: "inline" },
    });
  });

  it("sizes the frame to the view, up to a fixed height the host sets", () => {
    const onSize = vi.fn();
    const { frame, tell, view } = mount({ onSize });
    tell("ui/notifications/size-changed", { height: 120.2, width: 300 });
    expect(frame.style.height).toBe("121px");
    expect(onSize).toHaveBeenLastCalledWith({ width: 300, height: 120.2 });
    tell("ui/notifications/size-changed", { height: -5 });
    expect(frame.style.height).toBe("0px");
    tell("ui/notifications/size-changed", { height: Number.NaN, width: "wide" });
    expect(onSize).toHaveBeenLastCalledWith({});
    view.setHostContext({ containerDimensions: { height: 400 } });
    expect(frame.style.height).toBe("400px");
    expect(frame.style.maxHeight).toBe("");
    tell("ui/notifications/size-changed", { height: 50 });
    expect(frame.style.height).toBe("400px");
  });

  it("logs the view's messages, and reports a host handler that throws", () => {
    const onLog = vi.fn();
    const onError = vi.fn();
    const { tell } = mount({
      onLog,
      onError,
      onSize: () => {
        throw "size broke";
      },
    });
    tell("notifications/message", { level: "info", data: "hello" });
    expect(onLog).toHaveBeenCalledWith({ level: "info", data: "hello" });
    tell("ui/notifications/size-changed", { height: 10 });
    expect(onError.mock.calls[0][0]).toBeInstanceOf(Error);
    expect(onError.mock.calls[0][0].message).toBe("size broke");
    tell("ui/notifications/something-new", {});
  });

  it("only tells the view of host context changes once it asked to initialize", async () => {
    const { view, ask, tell, methods } = mount();
    view.setHostContext({ theme: "light" });
    tell("ui/notifications/initialized");
    await view.ready;
    expect(methods()).toEqual([]);
    const reply = await ask("ui/initialize", {});
    expect(reply).toMatchObject({ result: { hostContext: { theme: "light" } } });
    view.setHostContext({ theme: "dark" });
    expect(methods()).toEqual(["ui/notifications/host-context-changed"]);
  });

  it("ignores messages from other windows, other protocols and stray answers", async () => {
    const onLog = vi.fn();
    const { dom, frame, tell } = mount({ onLog });
    dom.say(frame, { jsonrpc: "2.0", method: "notifications/message", params: {} }, "null", {});
    dom.say(frame, { method: "notifications/message", params: {} });
    dom.say(frame, "text");
    dom.say(frame, { jsonrpc: "2.0", id: 999, result: {} });
    dom.say(frame, { jsonrpc: "2.0", id: "x", result: {} });
    tell("ui/notifications/sandbox-proxy-ready");
    tell("ui/notifications/sandbox-anything");
    await tick();
    expect(onLog).not.toHaveBeenCalled();
    expect(frame.sent).toEqual([]);
  });

  it("asks the view to tear down on close, then removes the frame and stops listening", async () => {
    const { view, frame, tell, dom } = mount();
    tell("ui/notifications/initialized");
    await view.ready;
    const closing = view.close("Done");
    await tick(1);
    const teardown = frame.sent.find(
      (each) => each.message.method === "ui/resource-teardown",
    )!.message;
    expect(teardown.params).toEqual({ reason: "Done" });
    dom.say(frame, { jsonrpc: "2.0", id: teardown.id, result: {} });
    await closing;
    expect(frame.removed).toBe(true);
    expect(dom.listeners.size).toBe(0);
    view.toolInput({});
    view.setHostContext({ theme: "light" });
    expect(frame.sent).toHaveLength(1);
    await view.close();
  });

  it("closes after a moment when the view never answers its teardown, or refuses it", async () => {
    vi.useFakeTimers();
    const slow = mount();
    slow.tell("ui/notifications/initialized");
    await slow.view.ready;
    const closing = slow.view.close();
    await vi.advanceTimersByTimeAsync(3000);
    await closing;
    expect(slow.frame.removed).toBe(true);
    vi.useRealTimers();

    const refusing = mount();
    refusing.tell("ui/notifications/initialized");
    await refusing.view.ready;
    const ending = refusing.view.close();
    await tick(1);
    const asked = refusing.frame.sent.at(-1)!.message;
    refusing.dom.say(refusing.frame, {
      jsonrpc: "2.0",
      id: asked.id,
      error: { code: -1, message: "no" },
    });
    await ending;
    expect(refusing.frame.removed).toBe(true);
  });

  it("removes a view that never initialized at once", async () => {
    const { view, frame } = mount();
    await view.close();
    expect(frame.removed).toBe(true);
    expect(frame.sent).toEqual([]);
  });

  it("runs the page through a sandbox proxy on another origin, handing it the HTML once", async () => {
    const { dom, frame, view, ask } = mount({
      sandbox: { url: "https://sandbox.example/proxy.html" },
      resource: resource({
        meta: { csp: { connectDomains: ["https://api.example"] }, permissions: { camera: {} } },
      }),
      grant: { camera: {} },
    });
    expect(frame.src).toBe("https://sandbox.example/proxy.html");
    expect(frame.srcdoc).toBe("");
    expect(frame.attributes.sandbox).toBe("allow-scripts allow-same-origin allow-forms");
    expect(frame.attributes.allow).toBeUndefined();
    dom.say(
      frame,
      { jsonrpc: "2.0", method: "ui/notifications/sandbox-proxy-ready" },
      "https://elsewhere.example",
    );
    expect(frame.sent).toEqual([]);
    const ready = { jsonrpc: "2.0", method: "ui/notifications/sandbox-proxy-ready" };
    dom.say(frame, ready, "https://sandbox.example");
    dom.say(frame, ready, "https://sandbox.example");
    expect(frame.sent).toEqual([
      {
        target: "https://sandbox.example",
        message: {
          jsonrpc: "2.0",
          method: "ui/notifications/sandbox-resource-ready",
          params: {
            html: resource().html,
            csp: { connectDomains: ["https://api.example"] },
            permissions: { camera: {} },
          },
        },
      },
    ]);
    dom.say(
      frame,
      { jsonrpc: "2.0", method: "ui/notifications/initialized" },
      "https://sandbox.example",
    );
    await view.ready;
    expect(await ask("ping")).toBeUndefined();
  });
});
