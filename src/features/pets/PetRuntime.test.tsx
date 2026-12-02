import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => {
  const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();
  return {
    native: true,
    listeners,
    entries: [] as unknown[],
    runListeners: new Set<() => void>(),
    settings: { enabled: true, petId: "cat", scale: 1, position: null } as Record<string, unknown>,
    emit(name: string, payload: unknown) {
      for (const listener of listeners.get(name) ?? []) listener({ payload });
    },
    add(name: string, listener: (event: { payload: unknown }) => void) {
      const set = listeners.get(name) ?? new Set();
      set.add(listener);
      listeners.set(name, set);
      return Promise.resolve(() => void set.delete(listener));
    },
  };
});

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => host.native,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(host.add) }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ listen: host.add }) }));
vi.mock("@/features/settings", () => ({ openSettings: vi.fn() }));
vi.mock("./pets_api", async (original) => ({
  ...(await original<object>()),
  petsAPI: {
    settings: vi.fn(async () => ({ ...host.settings })),
    setState: vi.fn(async () => undefined),
  },
}));
vi.mock("@/features/agents", async () => {
  const { create: make } = await import("zustand");
  const store = make<{ agents: unknown[]; load: (id: string) => Promise<void> }>(() => ({
    agents: [
      { id: "a1", name: "Scout" },
      { id: "a2", name: "Quill" },
    ],
    load: vi.fn(async () => undefined),
  }));
  return {
    usePersonalAgentsStore: store,
    useAgentAccountId: () => "acct",
    runtimeAiAPI: { activity: vi.fn(async () => ({ entries: host.entries })) },
    watchAllRunEvents: (listener: () => void) => {
      host.runListeners.add(listener);
      return () => host.runListeners.delete(listener);
    },
  };
});

import { openSettings } from "@/features/settings";
import { usePersonalAgentsStore } from "@/features/agents";
import { PetRuntime } from "./PetRuntime";
import { petsAPI } from "./pets_api";
import type { AgentProfile } from "@/shared/schemas";

function agent(id: string, name: string): AgentProfile {
  return {
    id,
    name,
    role: "",
    description: "",
    instructions: "",
    icon: "",
    avatar: {},
    reasoning_effort: "",
    enabled: true,
    owner_user_id: "me",
    system_managed: false,
    space_id: "",
    version: 1,
    created_at: "2026-11-30T12:00:00Z",
    updated_at: "2026-11-30T12:00:00Z",
  };
}

const published = () =>
  vi
    .mocked(petsAPI.setState)
    .mock.calls.map(([next]) => [next.sessionName, next.status, next.activity]);

function running(agent: string, tool?: string) {
  return {
    run_id: `run-${agent}`,
    agent_id: agent,
    state: "running",
    updated_at: new Date().toISOString(),
    delegation_depth: 0,
    events: tool ? [{ toolName: tool }] : [],
  };
}

async function tick(ms = 0) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

async function runEvent() {
  for (const listener of host.runListeners) listener();
  await tick(400);
}

beforeEach(() => {
  vi.useFakeTimers();
  host.native = true;
  host.listeners.clear();
  host.runListeners.clear();
  host.entries = [];
  host.settings = { enabled: true, petId: "cat", scale: 1, position: null };
  vi.mocked(petsAPI.setState).mockClear();
  vi.mocked(petsAPI.settings).mockClear();
  vi.mocked(openSettings).mockClear();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the pet's view of agents at work", () => {
  it("does nothing outside the app", async () => {
    host.native = false;
    render(<PetRuntime />);
    await tick();
    expect(petsAPI.settings).not.toHaveBeenCalled();
    expect(host.runListeners.size).toBe(0);
  });

  it("shows an agent working, then done, then idle again", async () => {
    host.entries = [running("a1", "Bash")];
    render(<PetRuntime />);
    await tick();
    expect(published()).toEqual([["Scout", "running", "command"]]);
    host.entries = [];
    await runEvent();
    expect(published().at(-1)).toEqual(["Scout", "idle", "completed"]);
    await tick(5400);
    await tick(1800);
    expect(published().at(-1)).toEqual([null, "idle", "idle"]);
  });

  it("takes turns showing several agents", async () => {
    host.entries = [running("a1"), running("a2", "web.search")];
    render(<PetRuntime />);
    await tick();
    expect(published()).toHaveLength(1);
    const first = published()[0]![0];
    await tick(1800);
    expect(published().at(-1)![0]).not.toBe(first);
    await tick(1800);
    expect(published().at(-1)![0]).toBe(first);
    expect(
      published()
        .map(([name, , activity]) => `${name}:${activity}`)
        .sort(),
    ).toContain("Quill:tool");
  });

  it("focuses on the agent whose work just changed", async () => {
    host.entries = [running("a1")];
    render(<PetRuntime />);
    await tick();
    host.entries = [running("a1"), { ...running("a2"), state: "awaiting_approval" }];
    await runEvent();
    expect(published().at(-1)).toEqual(["Quill", "waiting", "waiting"]);
  });

  it("stays quiet while the pet is hidden, and catches up when it is shown", async () => {
    host.settings = { enabled: false, petId: "cat" };
    host.entries = [running("a1")];
    render(<PetRuntime />);
    await tick();
    await runEvent();
    act(() => usePersonalAgentsStore.setState({ agents: [agent("a1", "Scout")] }));
    expect(published()).toEqual([]);
    host.settings = { enabled: true, petId: "cat" };
    host.emit("misty://pet-settings-changed", {});
    await tick();
    expect(published()).toEqual([["Scout", "running", "thinking"]]);
    act(() => usePersonalAgentsStore.setState({ agents: [agent("a1", "Scout")] }));
    expect(published()).toHaveLength(1);
  });

  it("opens the pets settings from the tray", async () => {
    const { unmount } = render(<PetRuntime />);
    await tick();
    host.emit("misty://tray-pet-settings", {});
    expect(openSettings).toHaveBeenCalledWith("pets");
    unmount();
    await tick();
    expect(host.runListeners.size).toBe(0);
    expect(host.listeners.get("misty://pet-settings-changed")?.size).toBe(0);
  });
});
