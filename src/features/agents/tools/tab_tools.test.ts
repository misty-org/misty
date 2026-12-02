import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  tabs: [] as {
    id: string;
    scopeId: string;
    url: string;
    title: string;
    viewId?: string;
    spaceId?: string;
  }[],
  awake: true,
  entry: null as Record<string, unknown> | null,
  target: { opaqueRef: "session-ref", deviceId: "dev-1" } as Record<string, unknown> | undefined,
  outcome: { ok: true, output: { tabs: [{ id: "t" }] } } as {
    ok: boolean;
    output?: Record<string, unknown>;
  },
  opened: [{ scopeId: "x" }] as unknown[] | undefined,
  jobs: [] as Record<string, unknown>[],
  joined: [] as unknown[][],
  noted: [] as unknown[][],
}));

vi.mock("@/features/browser", () => ({
  openWebTabs: () => host.tabs,
  pageLabel: (url: string, title: string) => title || url,
  webTabOfScope: (scope: string) => host.tabs.find((tab) => tab.scopeId === scope),
  wakeWebTab: vi.fn(async () => host.awake),
}));
vi.mock("./tab_agents", () => ({ noteTabAgent: (...args: unknown[]) => host.noted.push(args) }));
vi.mock("./device_job", () => ({
  browserSessionMs: 30_000,
  buildDeviceJob: (args: Record<string, unknown>) => {
    host.jobs.push(args);
    return args;
  },
  settleDeviceJob: vi.fn(async () => host.outcome),
}));
vi.mock("./screen_tools", () => ({
  computerName: async () => "Studio Mac",
  requireDesktopRun: (entry: { desktop?: boolean }) => {
    if (entry.desktop === false) throw new Error("desktop only");
  },
}));
vi.mock("./run_contexts", () => ({
  loadRunEntry: vi.fn(async () => host.entry),
  sessionTarget: () => host.target,
  withRunLock: (_run: string, work: () => Promise<unknown>) => work(),
  openedTabs: () => host.opened,
  joinRunTabs: vi.fn(async (...args: unknown[]) => {
    host.joined.push(args);
    return { ...host.entry, joined: true };
  }),
}));

import { registerAppPage } from "@/features/agents/tabs/app_page_scopes";
import { joinAppPage, runTabList, runTabUse } from "./tab_tools";

const started = { runId: "run-1" } as never;
const request = (input: Record<string, unknown> = {}) =>
  ({ callId: "call-1", input, signal: new AbortController().signal }) as never;

beforeEach(() => {
  host.tabs = [
    { id: "tab-1", scopeId: "scope-1", url: "https://news.test", title: "News", viewId: "v1" },
    { id: "tab-2", scopeId: "scope-2", url: "https://mail.test", title: "", spaceId: "s" },
  ];
  host.awake = true;
  host.entry = { runId: "run-1", agentId: "ada", conversationId: "c1", contexts: [] };
  host.target = { opaqueRef: "session-ref", deviceId: "dev-1" };
  host.outcome = { ok: true, output: { tabs: [{ id: "t" }] } };
  host.opened = [{ scopeId: "x" }];
  host.jobs = [];
  host.joined = [];
  host.noted = [];
});

describe("runTabList", () => {
  it("lists the person's open tabs", async () => {
    const result = await runTabList(request(), started);
    expect(result.tabs).toEqual([
      { scopeId: "scope-1", title: "News", url: "https://news.test" },
      { scopeId: "scope-2", title: "https://mail.test", url: "https://mail.test" },
    ]);
    expect(result.message).toMatch(/browser_tab_use/);
    host.tabs = [];
    expect((await runTabList(request(), started)).message).toBe(
      "The person has no web pages open in Misty's browser.",
    );
  });
});

describe("runTabUse", () => {
  it("hands the agent one of the person's tabs and notes who is working in it", async () => {
    const result = await runTabUse(
      request({ scopeId: "scope-1", reason: " Check headlines " }),
      started,
    );
    expect(result).toMatchObject({ status: "open", scopeId: "scope-1", catalog_changed: true });
    expect(result.message).toContain('the person\'s tab "News"');
    expect(host.jobs[0]).toMatchObject({
      callId: "call-1",
      node: "browser_session",
      operation: "browser.session",
      input: {
        scopeId: "session-ref",
        reason: "Check headlines",
        conversationId: "c1",
        useScope: "scope-1",
      },
      config: { agentId: "ada" },
      waitMs: 30_000,
    });
    expect(host.joined[0]).toEqual(["run-1", [{ scopeId: "x" }], { person_tab: "true" }]);
    expect(host.noted).toEqual([["scope-1", { agentId: "ada", runId: "run-1" }]]);
  });

  it("says the agent already works in that tab", async () => {
    host.entry = { ...host.entry, contexts: [{ opaqueRef: "scope-1" }] };
    const result = await runTabUse(request({ scopeId: "scope-1" }), started);
    expect(result.message).toBe("You're already working in this tab (scopeId scope-1).");
    expect(host.jobs).toEqual([]);
  });

  it("wakes a sleeping tab first, and refuses one that won't open", async () => {
    await runTabUse(request({ scopeId: "scope-2" }), started);
    expect(host.jobs).toHaveLength(1);
    host.awake = false;
    await expect(runTabUse(request({ scopeId: "scope-2" }), started)).rejects.toThrow(
      "That tab couldn't open its page.",
    );
  });

  it("refuses a tab that isn't open", () => {
    expect(() => runTabUse(request({ scopeId: 4 }), started)).toThrow("That tab isn't open.");
  });

  it("refuses when the run can't take tabs", async () => {
    host.entry = null;
    await expect(runTabUse(request({ scopeId: "scope-1" }), started)).rejects.toThrow(
      "This tool call is not allowed",
    );
  });

  it("says the computer couldn't hand over the page", async () => {
    host.outcome = { ok: false };
    await expect(runTabUse(request({ scopeId: "scope-1" }), started)).rejects.toThrow(
      "Studio Mac couldn't hand over that page.",
    );
    host.outcome = { ok: true, output: {} };
    host.opened = undefined;
    await expect(runTabUse(request({ scopeId: "scope-1" }), started)).rejects.toThrow(
      "returned an invalid browser session.",
    );
  });

  it("works only on a desktop run", () => {
    expect(() => runTabUse(request({ scopeId: "scope-1" }), { desktop: false } as never)).toThrow(
      "desktop only",
    );
  });
});

describe("joinAppPage", () => {
  it("joins an app's page for the run", async () => {
    const stop = registerAppPage({
      scopeId: "app-scope-pad",
      appId: "pad",
      appName: "Pad",
      beforeCall: async () => undefined,
    });
    expect(await joinAppPage(request(), started, "app-scope-other")).toBeNull();
    const joined = await joinAppPage(request(), started, "app-scope-pad");
    expect(joined).toMatchObject({ joined: true });
    expect(host.jobs[0]!.input).toMatchObject({
      reason: "Working in Pad",
      useScope: "app-scope-pad",
    });
    expect(host.joined[0]![2]).toEqual({ app_page: "true" });
    host.entry = { ...host.entry, contexts: [{ opaqueRef: "app-scope-pad" }] };
    expect(await joinAppPage(request(), started, "app-scope-pad")).toBe(host.entry);
    host.target = undefined;
    await expect(joinAppPage(request(), started, "app-scope-pad")).rejects.toThrow("not allowed");
    stop();
  });
});
