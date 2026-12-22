import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  clearPluginAutomationsForTest,
  clearPluginEventSubscriptions,
  computeNextCronRun,
  createDefaultHostServices,
  dispatchPluginHostCall,
  emitPluginHostEvent,
  registerPluginEventSink,
  registerPluginWorkspaceBridge,
  setPluginAutomationRunner,
  tickDuePluginAutomations,
  usePluginAppearanceStore,
  usePluginStatusBarStore,
} from "./index";

const mocks = vi.hoisted(() => ({
  tauri: true,
  open: vi.fn(async () => undefined),
  label: vi.fn(async () => undefined),
  write: vi.fn(async () => undefined),
  scrollback: vi.fn(async () => "line1\nline2"),
  close: vi.fn(async () => undefined),
  startAgent: vi.fn(async () => undefined),
  list: vi.fn(async () => [
    {
      id: "mode-terminal-agent-1",
      folder: "/repo/app",
      title: "Claude",
      running: true,
      shown: true,
    },
  ]),
  liveById: {
    "mode-terminal-agent-1": {
      id: "mode-terminal-agent-1",
      agent: "claude",
      state: "working" as const,
      title: "Fixing tests",
      customLabel: null,
    },
  },
  personalAgents: [{ id: "a1", name: "Helper", engine: "codex" }],
}));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => mocks.tauri,
}));

vi.mock("@/features/agents", () => ({
  terminalAPI: {
    open: mocks.open,
    label: mocks.label,
    write: mocks.write,
    scrollback: mocks.scrollback,
    close: mocks.close,
    startAgent: mocks.startAgent,
    list: mocks.list,
  },
  useTerminalLive: {
    getState: () => ({ byId: mocks.liveById }),
  },
  usePersonalAgentsStore: {
    getState: () => ({ agents: mocks.personalAgents }),
  },
}));

describe("computeNextCronRun & plugin automations runner", () => {
  beforeEach(() => {
    clearPluginAutomationsForTest();
  });

  it("evaluates standard 5-field cron expressions and presets", () => {
    const base = Date.UTC(2026, 5, 1, 8, 10, 0); // Monday June 1, 2026 08:10 UTC
    expect(computeNextCronRun("* * * * *", base)).toBe(Date.UTC(2026, 5, 1, 8, 11, 0));
    expect(computeNextCronRun("*/15 * * * *", base)).toBe(Date.UTC(2026, 5, 1, 8, 15, 0));
    expect(computeNextCronRun("0 9 * * 1-5", base)).toBe(Date.UTC(2026, 5, 1, 9, 0, 0));
    expect(computeNextCronRun("@hourly", base)).toBe(Date.UTC(2026, 5, 1, 9, 0, 0));
    expect(computeNextCronRun("@daily", base)).toBe(Date.UTC(2026, 5, 2, 0, 0, 0));
    expect(computeNextCronRun("invalid cron", base)).toBeNull();
    expect(computeNextCronRun("", base)).toBeNull();
  });

  it("computes nextRunAt on create/update and executes due automations via runner", async () => {
    const services = createDefaultHostServices({ scope: "test-scope" });
    const ctx = {
      installId: "plugin.auto",
      pluginName: "Auto Plugin",
      frameId: "frame-1",
      surface: "worker" as const,
      userActivation: true,
      hasCapability: () => true,
      services,
    };

    const created = await dispatchPluginHostCall(
      "automation.create",
      {
        name: "Daily check",
        agent: "claude",
        prompt: "Run checks",
        workspaceId: "worktree:demo",
        schedule: "* * * * *",
        enabled: true,
      },
      ctx,
    );
    expect(created.ok).toBe(true);
    const listed = await dispatchPluginHostCall("automation.list", {}, ctx);
    expect(listed.ok).toBe(true);
    const items = (
      listed as {
        ok: true;
        value: {
          automations: Array<{ id: string; nextRunAt: number | null; lastRunAt: number | null }>;
        };
      }
    ).value.automations;
    expect(items).toHaveLength(1);
    expect(items[0]?.nextRunAt).toBeTypeOf("number");
    expect(items[0]?.lastRunAt).toBeNull();

    const ran: string[] = [];
    setPluginAutomationRunner((rec) => {
      ran.push(rec.id);
    });
    const dueNow = (items[0]!.nextRunAt ?? Date.now()) + 1000;
    const count = await tickDuePluginAutomations(dueNow);
    expect(count).toBe(1);
    expect(ran).toEqual([items[0]!.id]);

    const afterTick = await dispatchPluginHostCall("automation.list", {}, ctx);
    const updatedItem = (
      afterTick as {
        ok: true;
        value: { automations: Array<{ nextRunAt: number | null; lastRunAt: number | null }> };
      }
    ).value.automations[0]!;
    expect(updatedItem.lastRunAt).toBe(dueNow);
    expect(updatedItem.nextRunAt).toBeGreaterThan(dueNow);

    await dispatchPluginHostCall(
      "automation.update",
      { automationId: items[0]!.id, enabled: false },
      ctx,
    );
    const disabledList = await dispatchPluginHostCall("automation.list", {}, ctx);
    expect(
      (disabledList as { ok: true; value: { automations: Array<{ nextRunAt: number | null }> } })
        .value.automations[0]?.nextRunAt,
    ).toBeNull();
  });
});

describe("plugin event bus", () => {
  it("delivers emitted events only to subscribed frames and cleans up on clear", async () => {
    const services = createDefaultHostServices();
    const receivedA: Array<[string, unknown]> = [];
    const receivedB: Array<[string, unknown]> = [];
    const disposeA = registerPluginEventSink("frame-a", (evt, payload) =>
      receivedA.push([evt, payload]),
    );
    const disposeB = registerPluginEventSink("frame-b", (evt, payload) =>
      receivedB.push([evt, payload]),
    );

    await dispatchPluginHostCall(
      "events.subscribe",
      { event: "workspace.changed" },
      {
        installId: "p1",
        pluginName: "P1",
        frameId: "frame-a",
        surface: "panel",
        userActivation: false,
        hasCapability: () => true,
        services,
      },
    );

    expect(emitPluginHostEvent("workspace.changed", { id: "t1" })).toBe(1);
    expect(receivedA).toEqual([["workspace.changed", { id: "t1" }]]);
    expect(receivedB).toEqual([]);

    clearPluginEventSubscriptions("frame-a");
    expect(emitPluginHostEvent("workspace.changed", { id: "t2" })).toBe(0);
    disposeA();
    disposeB();
  });
});

describe("createDefaultHostServices real wiring", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    usePluginAppearanceStore.getState().reset();
    usePluginStatusBarStore.getState().clearPlugin("plugin.demo");
  });

  it("delegates workspace calls to registered bridge and passes scope to terminalAPI", async () => {
    const unregister = registerPluginWorkspaceBridge({
      readWorkspaceContext: async () => ({
        workspaceId: "local-1",
        branch: "feat/a3",
        displayName: "Misty",
        terminals: [{ id: "mode-terminal-agent-1", title: "Claude" }],
      }),
      listWorkspaces: async () => ({
        workspaces: [
          {
            id: "local-1",
            kind: "worktree",
            name: "Misty",
            path: "local-1",
            branch: "feat/a3",
            hostId: "local",
          },
        ],
        truncated: false,
      }),
      listProjects: async () => ({ projects: [], truncated: false }),
      openWorkspace: async () => true,
      renameWorkspace: async (_id, name) => name,
      createWorkspace: async () => ({ workspaceId: "local-2" }),
      openEditorFile: async () => true,
      focusTerminal: async () => true,
    });

    const services = createDefaultHostServices({ scope: "scope-live", workspaceId: "local-1" });
    const ctx = await services.readWorkspaceContext();
    expect(ctx?.workspaceId).toBe("local-1");
    expect(ctx?.displayName).toBe("Misty");

    const { terminalId } = await services.createTerminal({
      workspaceId: "/repo/app",
      title: "Runner",
      command: "npm test",
    });
    expect(terminalId.startsWith("mode-terminal-plugin-")).toBe(true);
    expect(mocks.open).toHaveBeenCalledWith(
      terminalId,
      "/repo/app",
      120,
      36,
      false,
      false,
      "scope-live",
    );
    expect(mocks.label).toHaveBeenCalledWith("scope-live", terminalId, "Runner");

    const agents = await services.listAgents();
    expect(agents.find((a) => a.terminalId === "mode-terminal-agent-1")?.state).toBe("working");
    expect(agents.find((a) => a.agent === "codex")?.title).toBe("Helper");

    const sessions = await services.listAgentSessions("/repo/app", 10);
    expect(sessions.sessions).toHaveLength(1);
    expect(sessions.sessions[0]?.running).toBe(true);

    unregister();
  });

  it("validates appearance revisions and updates usePluginAppearanceStore", async () => {
    const services = createDefaultHostServices();
    const { revision } = await services.readAppearance();

    const conflict = await services.applyAppearance({
      installId: "plugin.theme",
      expectedRevision: "wrong-revision",
      app: "",
      terminal: "",
    });
    expect(conflict).toMatchObject({ ok: false, code: "conflict" });

    const ok = await services.applyAppearance({
      installId: "plugin.theme",
      expectedRevision: revision,
      app: "",
      terminal: "",
    });
    expect(ok).toMatchObject({ ok: true, themeId: "plugin:plugin.theme", delivery: "published" });
    expect(usePluginAppearanceStore.getState().themeId).toBe("plugin:plugin.theme");
  });

  it("tracks and clears dynamic status bar items in usePluginStatusBarStore", () => {
    usePluginStatusBarStore.getState().upsert({
      installId: "plugin.demo",
      id: "build",
      text: "Passing",
      tone: "success",
      visible: true,
    });
    expect(Object.keys(usePluginStatusBarStore.getState().items)).toContain("plugin.demo:build");
    usePluginStatusBarStore.getState().clearPlugin("plugin.demo");
    expect(Object.keys(usePluginStatusBarStore.getState().items)).not.toContain(
      "plugin.demo:build",
    );
  });
});
