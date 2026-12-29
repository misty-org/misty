import { beforeEach, describe, expect, it, vi } from "vitest";

const saved = vi.hoisted(() => ({
  state: null as unknown,
  revision: 0,
  configured: null as string | null,
  native: false,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => saved.native }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async (command: string, args: { revision?: number; document?: unknown }) => {
    if (command === "server_configured_url") return saved.configured;
    if (command === "settings_session_state")
      return { revision: saved.revision, state: saved.state };
    if (command === "settings_session_commit") {
      if (args.revision !== saved.revision) throw new Error("SETTINGS_REVISION_CONFLICT");
      saved.state = args.document;
      saved.revision += 1;
      return { revision: saved.revision, state: saved.state };
    }
    throw new Error(`unexpected ${command}`);
  }),
}));

const deployment = await import("@/api/deployment/api");
const choice = await import("@/api/deployment/server_choice");

describe("hosted deployment routing", () => {
  beforeEach(() => localStorage.clear());

  it("uses Misty Cloud when this device names no server of its own, and remembers it", async () => {
    expect(await deployment.resolveAPIBase()).toBe("https://dev-api.mistysys.com/v1");
    expect(choice.useServerChoice.getState()).toMatchObject({
      loaded: true,
      choice: { mode: "server", url: "https://dev-api.mistysys.com/v1" },
    });
    expect(saved.state).toEqual({
      version: 1,
      choice: { mode: "server", url: "https://dev-api.mistysys.com/v1" },
    });
  });

  it("uses the server this device is configured for", async () => {
    saved.native = true;
    saved.configured = "misty.example.org";
    vi.resetModules();
    try {
      const fresh = await import("@/api/deployment/server_choice");
      expect(await fresh.loadServerChoice()).toEqual({
        mode: "server",
        url: "https://misty.example.org/v1",
      });
      expect(fresh.currentAPIBase()).toBe("https://misty.example.org/v1");
    } finally {
      saved.native = false;
      saved.configured = null;
    }
  });

  it("moves to the server the person chose, and still uses it after a restart", async () => {
    await choice.chooseServer("https://misty.example.org/v1");
    expect(choice.currentAPIBase()).toBe("https://misty.example.org/v1");
    vi.resetModules();
    const fresh = await import("@/api/deployment/server_choice");
    expect(await fresh.loadServerChoice()).toEqual({
      mode: "server",
      url: "https://misty.example.org/v1",
    });
    await choice.chooseServer(null);
    expect(choice.currentAPIBase()).toBe("https://dev-api.mistysys.com/v1");
    expect(saved.state).toEqual({
      version: 1,
      choice: { mode: "server", url: "https://dev-api.mistysys.com/v1" },
    });
  });

  it("says why another server can't be chosen while misty.conf names one", async () => {
    saved.native = true;
    saved.configured = "misty.example.org";
    try {
      const before = saved.state;
      await expect(choice.chooseServer("https://other.example.org/v1")).rejects.toThrow(
        "~/.misty/misty.conf",
      );
      expect(saved.state).toBe(before);
    } finally {
      saved.native = false;
      saved.configured = null;
    }
  });

  it("reads a configured address as a server's API base", () => {
    expect(choice.configuredServerBase("misty.example.org")).toBe("https://misty.example.org/v1");
    expect(choice.configuredServerBase("localhost:8081")).toBe("http://localhost:8081/v1");
    expect(choice.configuredServerBase("")).toBe("");
    expect(choice.configuredServerBase(null)).toBe("");
  });

  it("namespaces local state under the Hosted scope", () => {
    expect(deployment.readDeploymentScope()).toBe("hosted");
    expect(deployment.deploymentStorageKey("misty:example")).toBe("misty:example:hosted");
  });

  it("falls back to state written before namespacing", () => {
    localStorage.setItem("misty:example", "legacy");
    expect(deployment.readDeploymentStorageItem("misty:example")).toBe("legacy");
    localStorage.setItem("misty:example:hosted", "current");
    expect(deployment.readDeploymentStorageItem("misty:example")).toBe("current");
  });
});
