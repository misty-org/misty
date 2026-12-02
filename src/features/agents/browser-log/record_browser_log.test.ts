import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const native = vi.hoisted(() => ({
  recorded: [] as Array<Record<string, unknown>>,
  picture: "data:image/jpeg;base64,AAA" as string | undefined,
}));

vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown> = {}) => {
    if (command === "agent_browser_log_record")
      native.recorded.push(args.entry as Record<string, unknown>);
    if (command === "browser_webview_picture") return { dataUrl: native.picture };
    return undefined;
  }),
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: (scopeId: string) =>
    scopeId === "tab-1"
      ? { viewId: "view-1", url: "https://shop.example/cart", title: "Cart" }
      : undefined,
}));

import { BROWSER_LOG_EVENT, entriesOf, recordBrowserLog } from "./record_browser_log";

const job = (operation: string, input: Record<string, unknown> = {}, scopeId = "tab-1") =>
  ({ runId: "run-1", callId: "call-1", nodeId: "node-1", scopeId, operation, input }) as never;

beforeEach(() => {
  native.recorded.length = 0;
  native.picture = "data:image/jpeg;base64,AAA";
});

afterEach(() => vi.useRealTimers());

describe("the browser log of an agent's tab", () => {
  it("records a page opened, with where it landed", () => {
    const [row] = entriesOf(
      job("browser.navigate", { url: "https://shop.example" }),
      { output: { page: { url: "https://shop.example/", title: "Shop" } } },
      800,
    );
    expect(row).toMatchObject({
      operation: "browser.navigate",
      target: "https://shop.example",
      url: "https://shop.example/",
      title: "Shop",
      verdict: "navigated",
      state: "completed",
      callId: "call-1",
      durationMs: 800,
    });
  });

  it("records a failed step with the tab's page and why", () => {
    const [row] = entriesOf(
      job("browser.find", { query: "Checkout" }),
      { error: { message: "Timed out" } },
      50,
    );
    expect(row).toMatchObject({
      target: "Checkout",
      url: "https://shop.example/cart",
      title: "Cart",
      state: "failed",
      error: "Timed out",
    });
  });

  it("gives each action of a multi-step act a row of its own", () => {
    const rows = entriesOf(
      job("browser.act", { goal: "Add the blue shirt" }),
      {
        output: {
          url: "https://shop.example/shirt",
          stopped: "Reached the cart",
          steps: [
            { action: "click", ref: "e12", effect: "page changed", ok: true, opensNewTab: true },
            { action: "type", target: "Size", effect: "no change", ok: false, error: "Disabled" },
          ],
        },
      },
      1000,
    );
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatchObject({
      operation: "browser.click",
      target: "element e12",
      verdict: "changed",
      note: "opened a new tab",
      durationMs: 500,
    });
    expect(rows[1]).toMatchObject({
      operation: "browser.type",
      verdict: "unchanged",
      state: "failed",
      note: "Reached the cart",
    });
  });

  it("names what each kind of step acted on", () => {
    const target = (operation: string, input: Record<string, unknown>) =>
      entriesOf(job(operation, input), { output: {} }, 0)[0]!.target;
    expect(target("browser.storage", { store: "local", action: "get", name: "token" })).toBe(
      "local get token",
    );
    expect(target("browser.storage", {})).toBe("cookies list");
    expect(target("browser.skill", { skill: "github", action: "open_pr" })).toBe("github.open_pr");
    expect(target("browser.wait_for", { textGone: "Loading" })).toBe("Loading");
    expect(target("browser.network", { filter: "/api" })).toBe("/api");
    expect(target("browser.extract", { instruction: "x".repeat(300) })).toHaveLength(160);
    expect(target("browser.click", {})).toBe("");
  });

  it("marks a step the page reported as failing", () => {
    const [row] = entriesOf(
      job("browser.navigate", { url: "u" }),
      { output: { ok: false, error: "DNS" } },
      0,
    );
    expect(row).toMatchObject({ state: "failed", error: "DNS", verdict: "" });
  });

  it("saves the rows with a picture of the page on the last, then says the log changed", async () => {
    const changed = vi.fn();
    window.addEventListener(BROWSER_LOG_EVENT, changed);
    recordBrowserLog(job("browser.navigate", { url: "https://a.example" }), { output: {} }, 10);
    await vi.waitFor(() => expect(changed).toHaveBeenCalled());
    expect(native.recorded).toHaveLength(1);
    expect(native.recorded[0]!.picture).toBe("data:image/jpeg;base64,AAA");
    window.removeEventListener(BROWSER_LOG_EVENT, changed);
  });

  it("leaves housekeeping out of the log", async () => {
    recordBrowserLog(job("browser.session"), { output: {} }, 1);
    recordBrowserLog(job("browser.workspace.list"), { output: {} }, 1);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(native.recorded).toHaveLength(0);
  });

  it("takes no picture of a tab it can't see", async () => {
    const changed = vi.fn();
    window.addEventListener(BROWSER_LOG_EVENT, changed);
    recordBrowserLog(job("browser.navigate", { url: "u" }, "gone"), { output: {} }, 10);
    await vi.waitFor(() => expect(changed).toHaveBeenCalled());
    expect(native.recorded[0]).not.toHaveProperty("picture");
    window.removeEventListener(BROWSER_LOG_EVENT, changed);
  });
});
