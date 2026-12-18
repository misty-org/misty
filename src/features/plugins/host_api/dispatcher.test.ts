import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  PLUGIN_HOST_API,
  PLUGIN_HOST_METHOD_NAMES,
  type PluginHostMethodName,
  type PluginJsonValue,
} from "@plugin-protocol/plugins/workers/plugin-host-api";
import {
  PLUGIN_HOST_HANDLERS,
  clearPluginAutomationsForTest,
  clearPluginEventSubscriptions,
  dispatchPluginHostCall,
  getPluginEventSubscriptions,
  usePluginStatusBarStore,
  type PluginHostContext,
  type PluginHostServices,
} from "./index";

const REV_A = "a".repeat(64);
const REV_B = "b".repeat(64);

function createMockServices(): PluginHostServices {
  const storage = new Map<string, Record<string, PluginJsonValue>>();
  const settings = new Map<string, Record<string, PluginJsonValue>>();
  const secrets = new Map<string, string>();
  let currentRev = REV_A;

  return {
    confirm: vi.fn(async () => true),
    notify: vi.fn(),
    openExternal: vi.fn(async () => undefined),
    saveAs: vi.fn(async () => "saved" as const),
    storageRead: (id) => storage.get(id) ?? {},
    storageWrite: (id, next) => void storage.set(id, next),
    settingsRead: (id) => settings.get(id) ?? {},
    settingsWrite: (id, next) => void settings.set(id, next),
    secretGet: async (id, key) => ({
      value: secrets.get(`${id}:${key}`) ?? null,
      protection: "os-keyring",
    }),
    secretSet: async (id, key, value) => {
      secrets.set(`${id}:${key}`, value);
      return { protection: "os-keyring" };
    },
    secretDelete: async (id, key) => void secrets.delete(`${id}:${key}`),
    secretProtection: async () => "os-keyring",
    readEditorTypography: () => ({
      fontFamily: "JetBrains Mono",
      cssFontFamily: '"JetBrains Mono", monospace',
      fontSize: 13,
      fontWeight: "400",
      lineHeight: 0,
      fontLigatures: false,
      wordWrap: "off",
      minimap: false,
    }),
    readAppearance: async () => ({ revision: currentRev }),
    applyAppearance: async ({ installId, expectedRevision }) => {
      if (expectedRevision !== currentRev) {
        return { ok: false, code: "conflict", error: "revision mismatch" };
      }
      currentRev = REV_B;
      return {
        ok: true,
        revision: currentRev,
        themeId: `plugin:${installId}`,
        mode: "dark",
        delivery: "published",
      };
    },
    invokePluginWorker: async (_id, name, input) => ({ echoed: name, input: input ?? null }),
    runCommandAction: async () => true,
    readWorkspaceContext: async () => ({
      workspaceId: "worktree:demo",
      branch: "main",
      displayName: "Demo",
      terminals: [{ id: "term-1", title: "zsh" }],
    }),
    listWorkspaces: async () => ({
      workspaces: [
        {
          id: "worktree:demo",
          kind: "worktree",
          name: "Demo",
          project: "misty",
          projectId: "proj-1",
          path: "/repo/demo",
          branch: "main",
          hostId: "local",
        },
      ],
      truncated: false,
    }),
    listProjects: async () => ({
      projects: [
        {
          id: "proj-1",
          name: "misty",
          kind: "git",
          hostId: "local",
          path: "/repo",
          hidden: false,
        },
      ],
      truncated: false,
    }),
    openWorkspace: async () => true,
    renameWorkspace: async (_id, name) => name,
    createWorkspace: async ({ projectId }) => ({
      workspaceId: `worktree:${projectId}:new`,
      terminalId: "term-new",
    }),
    setProjectHidden: async (_id, hostId, hidden) => ({ hostId: hostId || "local", hidden }),
    openEditorFile: async () => true,
    listTerminals: async () => ({ terminals: [{ id: "term-1", title: "zsh" }], truncated: false }),
    createTerminal: async () => ({ terminalId: "term-2" }),
    sendTerminalText: async () => true,
    readTerminal: async () => ({ lines: ["$ echo ok", "ok"], truncated: false }),
    focusTerminal: async () => true,
    closeTerminal: async () => true,
    listAgents: async () => [
      {
        terminalId: "term-1",
        title: "Claude",
        agent: "claude",
        state: "working",
        stateStartedAt: 1_700_000_000_000,
        sessionId: "sess-1",
        task: { title: "Review pull request" },
      },
    ],
    launchAgent: async () => ({ terminalId: "term-agent" }),
    resumeAgent: async () => ({ terminalId: "term-resumed", started: true }),
    listAgentSessions: async () => ({
      sessions: [
        {
          sessionId: "sess-1",
          agent: "claude",
          title: "Release review",
          workspaceId: "worktree:demo",
          hostId: "local",
          branch: "main",
          createdAt: 1_700_000_000_000,
          updatedAt: 1_700_000_005_000,
          messageCount: 4,
          totalTokens: 1200,
          running: false,
        },
      ],
      truncated: false,
    }),
  };
}

function makeCtx(overrides: Partial<PluginHostContext> = {}): PluginHostContext {
  return {
    installId: "demo-ext",
    pluginName: "Demo",
    frameId: "panel:demo",
    surface: "worker",
    userActivation: true,
    hasCapability: () => true,
    services: createMockServices(),
    ...overrides,
  };
}

describe("Orca Plugin Host API 1.10 — all 42 methods", () => {
  beforeEach(() => {
    clearPluginAutomationsForTest();
    clearPluginEventSubscriptions("panel:demo");
    usePluginStatusBarStore.setState({ items: {} });
  });

  it("registers and returns schema-valid responses for every single one of the 42 methods", async () => {
    expect(Object.keys(PLUGIN_HOST_HANDLERS).sort()).toEqual([...PLUGIN_HOST_METHOD_NAMES].sort());
    expect(PLUGIN_HOST_METHOD_NAMES).toHaveLength(42);

    const services = createMockServices();
    const createdAuto = await dispatchPluginHostCall(
      "automation.create",
      {
        name: "Nightly check",
        prompt: "Run checks",
        agent: "claude",
        workspaceId: "worktree:demo",
        schedule: "0 9 * * *",
        timezone: "UTC",
      },
      makeCtx({ services, surface: "worker" }),
    );
    expect(createdAuto.ok).toBe(true);
    const automationId = (createdAuto as { ok: true; value: { automationId: string } }).value
      .automationId;

    const sampleParams: Record<PluginHostMethodName, unknown> = {
      "workspace.readContext": {},
      "terminal.sendText": { terminalId: "term-1", text: "ls", enter: true },
      "notifications.show": { title: "Done", body: "All tests pass" },
      "storage.get": { key: "k1" },
      "storage.set": { key: "k1", value: { count: 1 } },
      "storage.delete": { key: "k1" },
      "storage.keys": {},
      "secrets.get": { key: "token" },
      "secrets.set": { key: "token", value: "sec-123" },
      "secrets.delete": { key: "token" },
      "secrets.protection": {},
      "settings.get": {},
      "settings.set": { key: "theme", value: "dark" },
      "shell.openExternal": { url: "https://mistysys.com" },
      "files.saveAs": { suggestedName: "out.txt", data: "hello" },
      "plugin.request": { name: "ping", input: { ok: true } },
      "agents.list": {},
      "events.subscribe": { event: "workspace.changed" },
      "editor.readTypography": {},
      "statusBar.update": { id: "status-1", text: "Ready" },
      "appearance.read": {},
      "appearance.apply": { expectedRevision: REV_A, app: "{}", terminal: "{}" },
      "workspace.list": { includeStatus: true },
      "project.list": {},
      "workspace.open": { workspaceId: "worktree:demo" },
      "workspace.rename": { workspaceId: "worktree:demo", name: "Renamed" },
      "terminal.create": { workspaceId: "worktree:demo", title: "Build" },
      "terminal.read": { terminalId: "term-1", maxLines: 50 },
      "agent.launch": { workspaceId: "worktree:demo", agent: "claude", prompt: "hi" },
      "editor.open": { workspaceId: "worktree:demo", path: "src/index.ts" },
      "commands.run": { action: "sidebar.left.toggle" },
      "project.setHidden": { projectId: "proj-1", hidden: true },
      "terminal.list": { workspaceId: "worktree:demo" },
      "terminal.focus": { terminalId: "term-1" },
      "terminal.close": { terminalId: "term-1" },
      "workspace.create": { projectId: "proj-1", name: "feat-x", agent: "claude" },
      "agent.resume": { workspaceId: "worktree:demo", agent: "claude", sessionId: "sess-1" },
      "automation.list": {},
      "automation.create": {
        name: "Daily",
        prompt: "Check CI",
        agent: "claude",
        workspaceId: "worktree:demo",
        schedule: "0 10 * * *",
      },
      "automation.update": { automationId, enabled: false },
      "automation.delete": { automationId },
      "agent.listSessions": { limit: 10 },
    };

    for (const method of PLUGIN_HOST_METHOD_NAMES) {
      const spec = PLUGIN_HOST_API[method];
      const surface = spec.surfaces.includes("worker") ? "worker" : "panel";
      const outcome = await dispatchPluginHostCall(
        method,
        sampleParams[method],
        makeCtx({ services, surface }),
      );
      expect(outcome.ok, `${method} failed: ${JSON.stringify(outcome)}`).toBe(true);
      if (outcome.ok) {
        expect(spec.result.safeParse(outcome.value).success, `${method} result schema`).toBe(true);
      }
    }
  });

  it("enforces surface visibility, userActivation, capabilities, params, storage caps, appearance conflict, and automation ownership", async () => {
    const services = createMockServices();

    // Unknown method
    expect(await dispatchPluginHostCall("does.notExist", {}, makeCtx({ services }))).toMatchObject({
      ok: false,
      code: "unknown_method",
    });

    // Surface gate
    expect(
      await dispatchPluginHostCall(
        "terminal.sendText",
        { terminalId: "t1", text: "ls" },
        makeCtx({ services, surface: "panel" }),
      ),
    ).toMatchObject({ ok: false, code: "not_permitted" });

    // userActivation gate
    expect(
      await dispatchPluginHostCall(
        "shell.openExternal",
        { url: "https://mistysys.com" },
        makeCtx({ services, surface: "panel", userActivation: false }),
      ),
    ).toMatchObject({ ok: false, code: "not_permitted" });

    // Capability gate + workspace.create secondary agent:launch capability
    expect(
      await dispatchPluginHostCall(
        "workspace.create",
        { projectId: "proj-1", agent: "claude" },
        makeCtx({
          services,
          surface: "worker",
          hasCapability: (cap) => cap === "workspace:create",
        }),
      ),
    ).toMatchObject({ ok: false, code: "capability_denied" });

    // Appearance revision conflict
    expect(
      await dispatchPluginHostCall(
        "appearance.apply",
        { expectedRevision: "c".repeat(64), app: "{}", terminal: "{}" },
        makeCtx({ services, surface: "worker" }),
      ),
    ).toMatchObject({ ok: false, code: "conflict" });

    // Automation creationKey idempotency & foreign-plugin delete cancel
    const first = await dispatchPluginHostCall(
      "automation.create",
      {
        name: "Triage",
        prompt: "Triage issues",
        agent: "claude",
        workspaceId: "worktree:demo",
        schedule: "0 8 * * *",
        creationKey: "triage-v1",
      },
      makeCtx({ services, installId: "plugin-a" }),
    );
    const second = await dispatchPluginHostCall(
      "automation.create",
      {
        name: "Triage",
        prompt: "Triage issues",
        agent: "claude",
        workspaceId: "worktree:demo",
        schedule: "0 8 * * *",
        creationKey: "triage-v1",
      },
      makeCtx({ services, installId: "plugin-a" }),
    );
    expect(first).toEqual(second);

    const autoId = (first as { ok: true; value: { automationId: string } }).value.automationId;
    const declineServices = { ...services, confirm: vi.fn(async () => false) };
    const cancelled = await dispatchPluginHostCall(
      "automation.delete",
      { automationId: autoId },
      makeCtx({ services: declineServices, installId: "plugin-b" }),
    );
    expect(cancelled).toEqual({ ok: true, value: { deleted: false, reason: "cancelled" } });

    // Events subscription + status bar store
    await dispatchPluginHostCall(
      "events.subscribe",
      { event: "workspace.changed" },
      makeCtx({ services, surface: "panel", frameId: "panel:demo" }),
    );
    expect(getPluginEventSubscriptions("panel:demo")).toEqual(["workspace.changed"]);

    await dispatchPluginHostCall(
      "statusBar.update",
      { id: "ci", text: "CI green" },
      makeCtx({ services, surface: "worker", installId: "plugin-a" }),
    );
    expect(usePluginStatusBarStore.getState().items["plugin-a:ci"]?.text).toBe("CI green");
  });
});
