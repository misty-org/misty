import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  entry: null as Record<string, unknown> | null,
  target: { opaqueRef: "session-ref", deviceId: "dev-1" } as Record<string, unknown> | undefined,
  outcome: { ok: true, output: { tabs: [{ id: "t" }] } } as {
    ok: boolean;
    output?: Record<string, unknown>;
  },
  opened: [{ scopeId: "x" }] as unknown[] | undefined,
  jobs: [] as Record<string, unknown>[],
  joined: [] as unknown[][],
}));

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
import { joinAppPage } from "./app_page_join";

const started = { runId: "run-1" } as never;
const request = (input: Record<string, unknown> = {}) =>
  ({ callId: "call-1", input, signal: new AbortController().signal }) as never;

beforeEach(() => {
  host.entry = { runId: "run-1", agentId: "ada", conversationId: "c1", contexts: [] };
  host.target = { opaqueRef: "session-ref", deviceId: "dev-1" };
  host.outcome = { ok: true, output: { tabs: [{ id: "t" }] } };
  host.opened = [{ scopeId: "x" }];
  host.jobs = [];
  host.joined = [];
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
