import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { resetAgentBrowser, useAgentBrowser } from "./agent_browser_store";
import { addPersonTab } from "@/features/agents/tabs/agent_person_tabs";
import { switchNamedProfile, wakeAgentTab } from "@/features/agents/tabs/agent_tabs";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@/features/app-windows", () => ({
  browserHomeUrl: () => "https://example.com",
  setBrowserRuntimeKeepLive: vi.fn(),
}));

vi.mock("@/features/browser", () => ({
  prewarmTurn: vi.fn(),
  shownPageBox: () => ({ x: 0, y: 0, width: 800, height: 600, parked: false }),
  whenPageHostShown: () => ({ shown: Promise.resolve(), stop: vi.fn() }),
}));

vi.mock("@/features/agents/tabs/agent_tab_pressure", () => ({
  livePagesAllowed: async () => 8,
  pressureLevel: async () => "normal",
  resetMemoryPressure: vi.fn(),
}));

describe("named persistent browser profiles on tabs", () => {
  beforeEach(() => {
    invokeMock.mockReset().mockResolvedValue(undefined);
    resetAgentBrowser();
  });

  afterEach(() => {
    resetAgentBrowser();
  });

  it("opens person-profile-* tabs with storeId and without agentRunId or scope binding", async () => {
    const view = { id: "person-view-1", label: "Personal browser", taskId: "" };
    const scopeId = addPersonTab("conv-1", view, "https://example.com");
    const storeId = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    await switchNamedProfile(
      scopeId,
      { id: "bp-1", name: "Work", storeId },
      () => true,
    );
    expect(useAgentBrowser.getState().tabs[scopeId]?.namedProfile?.name).toBe("Work");

    const ok = await wakeAgentTab(scopeId);
    expect(ok).toBe(true);

    const createCall = invokeMock.mock.calls.find(([cmd]) => cmd === "browser_webview_create");
    expect(createCall).toBeDefined();
    const req = (createCall![1] as { request: Record<string, unknown> }).request;
    expect(String(req.id)).toMatch(/^person-profile-/);
    expect(req.storeId).toBe(storeId);
    expect(req.agentRunId).toBeUndefined();
    expect(req.privateProfile).toBeUndefined();
    expect(invokeMock.mock.calls.some(([cmd]) => cmd === "agent_workspace_bind_scope")).toBe(false);
  });
});
