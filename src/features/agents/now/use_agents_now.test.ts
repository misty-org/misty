import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  activity: vi.fn(),
  load: vi.fn(async () => undefined),
  runEvents: [] as Array<() => void>,
  folders: { c1: { path: "/repo", kind: "chat" } } as Record<
    string,
    { path: string; kind: string }
  >,
}));

vi.mock("@/features/agents/agents_runtime", () => ({ runtimeAiAPI: { activity: mocks.activity } }));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "acc" }));
vi.mock("@/features/agents/personal/personal_agents_store", async () => {
  const { create } = await import("zustand");
  return {
    usePersonalAgentsStore: create(() => ({
      agents: [] as unknown[],
      loading: false,
      load: mocks.load,
    })),
  };
});
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: (listener: () => void) => {
    mocks.runEvents.push(listener);
    return () => undefined;
  },
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolders: (select: (state: { byConversation: typeof mocks.folders }) => unknown) =>
    select({ byConversation: mocks.folders }),
}));

import { clearCachedResources } from "@/api/cache/cached_resource";
import type { AgentProfile } from "@/shared/schemas";
const { usePersonalAgentsStore } = await import("@/features/agents/personal/personal_agents_store");
const { useRunWork } = await import("./run_work");
const { useAgentsNow } = await import("./use_agents_now");

const profile = (id: string, over: Partial<AgentProfile> = {}): AgentProfile => ({
  id,
  owner_user_id: "acc",
  name: id,
  role: "",
  description: "",
  instructions: "",
  icon: "",
  avatar: {},
  reasoning_effort: "",
  enabled: true,
  system_managed: false,
  space_id: "",
  version: 1,
  created_at: "2026-11-30T00:00:00Z",
  updated_at: "2026-11-30T00:00:00Z",
  ...over,
});
const entry = (over: Record<string, unknown>) => ({
  agent_id: "scout",
  run_id: "r1",
  conversation_id: "c1",
  title: "Fix prices",
  state: "running",
  delegation_depth: 0,
  updated_at: "2026-11-30T10:00:00Z",
  events: [{ toolName: "Bash" }],
  ...over,
});

beforeEach(() => {
  mocks.runEvents.length = 0;
  mocks.folders = { c1: { path: "/repo", kind: "chat" } };
  mocks.activity.mockReset();
  useRunWork.setState({ runs: {} });
  usePersonalAgentsStore.setState({
    agents: [
      profile("misty", { system_managed: true }),
      profile("scout"),
      profile("writer"),
      profile("off", { enabled: false }),
    ],
    loading: false,
  });
});
afterEach(() => clearCachedResources());

describe("useAgentsNow", () => {
  it("places each enabled agent by its newest top-level run", async () => {
    mocks.activity.mockResolvedValue({
      entries: [
        entry({ updated_at: "2026-11-30T09:00:00Z", state: "completed" }),
        entry({}),
        entry({
          agent_id: "scout",
          delegation_depth: 1,
          updated_at: "2026-11-30T11:00:00Z",
          state: "failed",
        }),
        entry({
          agent_id: "writer",
          run_id: "r2",
          state: "completed",
          result: "Wrote it",
          events: [],
        }),
        entry({
          agent_id: "",
          run_id: "r3",
          state: "awaiting_approval",
          updated_at: "2026-11-30T12:00:00Z",
        }),
      ],
    });
    useRunWork.setState({
      runs: { r1: { tool: "Edit", at: Date.now(), writes: { "/repo/src/a.ts": 1 } } },
    });
    const { result } = renderHook(() => useAgentsNow());
    await waitFor(() => expect(result.current.loading).toBe(false));
    const byId = Object.fromEntries(result.current.agents.map((one) => [one.agent.id, one]));
    expect(Object.keys(byId)).toEqual(["misty", "scout", "writer"]);
    expect(byId.scout).toMatchObject({
      state: "working",
      doing: "Working with files",
      doingCode: "files",
      task: "Fix prices",
      files: ["src/a.ts"],
      outcome: "",
    });
    expect(byId.writer).toMatchObject({
      state: "resting",
      outcome: "done",
      result: "Wrote it",
      files: [],
    });
    expect(byId.misty).toMatchObject({ state: "needs-you", doing: "Needs you" });
    expect(result.current.entries).toHaveLength(5);
    expect(mocks.load).toHaveBeenCalledWith("acc");
  });

  it("says what a working agent does from its last step when no tool is tracked", async () => {
    mocks.activity.mockResolvedValue({ entries: [entry({ state: "queued" })] });
    const { result } = renderHook(() => useAgentsNow());
    await waitFor(() =>
      expect(result.current.agents.find((one) => one.agent.id === "scout")?.doing).toBe(
        "Running a command",
      ),
    );
  });

  it("marks a failed run and leaves out the default agent while it rests", async () => {
    mocks.activity.mockResolvedValue({ entries: [entry({ state: "failed" })] });
    const { result } = renderHook(() => useAgentsNow());
    await waitFor(() => expect(result.current.loading).toBe(false));
    expect(result.current.agents.map((one) => one.agent.id)).toEqual(["scout", "writer"]);
    expect(result.current.agents[0]).toMatchObject({ outcome: "failed", result: "" });
  });

  it("reads the activity again shortly after a run event", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      mocks.activity.mockResolvedValue({ entries: [] });
      const { result } = renderHook(() => useAgentsNow());
      await waitFor(() => expect(result.current.loading).toBe(false));
      mocks.activity.mockResolvedValue({ entries: [entry({})] });
      act(() => mocks.runEvents.forEach((listener) => listener()));
      await act(async () => vi.advanceTimersByTimeAsync(500));
      await waitFor(() =>
        expect(result.current.agents.find((one) => one.agent.id === "scout")?.state).toBe(
          "working",
        ),
      );
    } finally {
      vi.useRealTimers();
    }
  });
});
