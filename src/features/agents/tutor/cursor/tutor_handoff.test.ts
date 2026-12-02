import { beforeEach, describe, expect, it, vi } from "vitest";

type Chat = {
  id: string;
  agentId?: string;
  archivedAt?: string;
  place?: unknown;
  messages: unknown[];
  updatedAt: string;
};
type Misty = {
  accountId: string;
  conversations: Chat[];
  working: boolean;
  invocationConversationId?: string;
  invocationId?: string;
  selectedAgentId?: string;
  activeConversationId?: string;
  error?: string;
  submitAnswer: (...args: unknown[]) => Promise<void>;
};

const host = vi.hoisted(() => {
  const misty = { current: {} as Record<string, unknown> };
  return {
    misty,
    mistyStore: {
      getState: () => misty.current,
      setState: (next: unknown) => {
        const patch =
          typeof next === "function"
            ? (next as (s: Record<string, unknown>) => Record<string, unknown>)(misty.current)
            : next;
        misty.current = { ...misty.current, ...(patch as Record<string, unknown>) };
      },
    },
    agents: [] as Record<string, unknown>[],
    lessons: {} as Record<string, unknown>,
    execution: undefined as { agentId?: string } | undefined,
    newItems: { spaceId: undefined as string | undefined, personal: true },
    homes: {} as Record<string, string>,
    opened: [] as unknown[],
    routes: [] as unknown[],
    shown: 0,
    tauri: false,
  };
});

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    show: async () => {
      host.shown++;
    },
    setFocus: async () => undefined,
  }),
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.tauri }));
vi.mock("@/features/app-windows", () => ({
  spaceForNewItems: () => host.newItems,
  workspaceSurfaceFromRoute: (route: string) =>
    route.startsWith("/agents") ? { kind: "agents" } : undefined,
  useWorkspaceStore: {
    getState: () => ({
      openDestination: (surface: unknown) => {
        host.opened.push(surface);
        return { id: "view-1", route: "/agents" };
      },
      updateViewRoute: (...args: unknown[]) => host.routes.push(args),
    }),
  },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: host.mistyStore,
}));
vi.mock("@/features/agents/conversations/state/local_conversation", () => ({
  newLocalConversation: (title: string, _space: unknown, agentId: string) => ({
    id: "new-thread",
    title,
    agentId,
    messages: [],
    updatedAt: "",
  }),
}));
vi.mock("@/features/agents/personal/agent_home_space", () => ({
  ownSpaceOf: (account: string) => `own-${account}`,
  homeSpaceOf: (_account: string, agent: { id: string }) => host.homes[agent.id],
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ agents: host.agents }) },
}));
vi.mock("@/features/agents/runs/local-execution/local_execution_state", () => ({
  useLocalExecution: { getState: () => ({ execution: host.execution }) },
}));
vi.mock("@/features/agents/tutor/lessons/lesson_store", () => ({
  useLessonStore: { getState: () => ({ lessons: host.lessons }) },
}));

import type { AgentProfile } from "@/shared/schemas";
import {
  agentNamed,
  agentThreadId,
  handOff,
  handoffAgents,
  NoAgentError,
  openAgentThread,
  pickAgent,
  workingAgent,
} from "./tutor_handoff";

const agent = (id: string, name: string, extra: Record<string, unknown> = {}) => ({
  id,
  name,
  enabled: true,
  ...extra,
});

const misty = () => host.misty.current as unknown as Misty;
const setMisty = (patch: Partial<Misty>) => host.mistyStore.setState(patch);

beforeEach(() => {
  host.agents = [
    agent("ada", "Ada Lovelace"),
    agent("alan", "Alan"),
    agent("alana", "Alana"),
    agent("off", "Off", { enabled: false }),
    agent("sys", "System", { system_managed: true }),
  ];
  host.lessons = {};
  host.execution = undefined;
  host.newItems = { spaceId: undefined, personal: true };
  host.homes = {};
  host.opened = [];
  host.routes = [];
  host.shown = 0;
  host.tauri = false;
  host.misty.current = {
    accountId: "acct",
    conversations: [],
    working: false,
    submitAnswer: vi.fn(async () => undefined),
  };
});

describe("finding an agent", () => {
  it("lists enabled agents the person made", () => {
    expect(handoffAgents().map((a) => a.id)).toEqual(["ada", "alan", "alana"]);
  });

  it("finds an agent by its whole name, or a start only one name has", () => {
    expect(agentNamed("@ada lovelace")?.id).toBe("ada");
    expect(agentNamed("  ADA ")?.id).toBe("ada");
    expect(agentNamed("Alan")?.id).toBe("alan");
    expect(agentNamed("Ala")).toBeUndefined();
    expect(agentNamed("")).toBeUndefined();
    expect(agentNamed(undefined)).toBeUndefined();
    expect(agentNamed("Off")).toBeUndefined();
  });

  it("picks the agent's latest open thread, skipping archived, placed, empty and lesson ones", () => {
    host.lessons = { lesson: {} };
    setMisty({
      conversations: [
        { id: "old", agentId: "ada", messages: [1], updatedAt: "2026-01-01" },
        { id: "new", agentId: "ada", messages: [1], updatedAt: "2026-02-01" },
        { id: "archived", agentId: "ada", archivedAt: "x", messages: [1], updatedAt: "2026-03-01" },
        { id: "placed", agentId: "ada", place: {}, messages: [1], updatedAt: "2026-03-01" },
        { id: "empty", agentId: "ada", messages: [], updatedAt: "2026-03-01" },
        { id: "lesson", agentId: "ada", messages: [1], updatedAt: "2026-03-01" },
        { id: "other", agentId: "alan", messages: [1], updatedAt: "2026-04-01" },
      ],
    });
    expect(agentThreadId("ada")).toBe("new");
    expect(agentThreadId("nobody")).toBeUndefined();
  });

  it("knows which agent is working: the running chat's, else the one driving the computer", () => {
    expect(workingAgent()).toBeUndefined();
    host.execution = { agentId: "alan" };
    expect(workingAgent()?.id).toBe("alan");
    setMisty({
      working: true,
      invocationConversationId: "c1",
      conversations: [{ id: "c1", agentId: "ada", messages: [], updatedAt: "" }],
    });
    expect(workingAgent()?.id).toBe("ada");
  });

  it("picks the named agent, then the working one, then the most recent in this Space", () => {
    expect(pickAgent("Alana")?.id).toBe("alana");
    host.execution = { agentId: "alan" };
    expect(pickAgent()?.id).toBe("alan");
    host.execution = undefined;
    host.homes = { ada: "own-acct", alana: "own-acct", alan: "elsewhere" };
    setMisty({
      conversations: [
        { id: "a", agentId: "ada", messages: [1], updatedAt: "2026-01-01" },
        { id: "b", agentId: "alana", messages: [1], updatedAt: "2026-02-01" },
        { id: "c", agentId: "alan", messages: [1], updatedAt: "2026-09-01" },
      ],
    });
    expect(pickAgent()?.id).toBe("alana");
    host.newItems = { spaceId: "team", personal: false };
    expect(pickAgent()?.id).toBe("alan");
  });

  it("finds no agent when there are none", () => {
    host.agents = [];
    expect(pickAgent()).toBeUndefined();
    expect(new NoAgentError().message).toMatch(/no agents yet/);
  });
});

describe("openAgentThread", () => {
  it("opens the agent's chat in the window", () => {
    openAgentThread("ada", "c9");
    expect(host.opened).toEqual([{ kind: "agents" }]);
    expect(host.routes).toEqual([["view-1", "/agents?agent=ada&conversation=c9", true]]);
    expect(host.shown).toBe(0);
  });

  it("brings the window forward in the app", async () => {
    host.tauri = true;
    openAgentThread("ada");
    await vi.waitFor(() => expect(host.shown).toBe(1));
    expect(host.routes).toEqual([["view-1", "/agents?agent=ada", true]]);
  });
});

describe("handOff", () => {
  const input = {
    agent: agent("ada", "Ada") as unknown as AgentProfile,
    instruction: "Do it",
    shown: "Do it",
    key: "k1",
    turn: 7,
    interactionMode: "team" as const,
    screens: [],
  };

  it("starts a new thread when the agent has none, sends the turn and puts the selection back", async () => {
    setMisty({ selectedAgentId: "alan", activeConversationId: "prev" });
    misty().submitAnswer = vi.fn(async () => {
      setMisty({ invocationId: "inv", invocationConversationId: "new-thread" });
    });
    const result = await handOff({ ...input, permissionMode: "ask", attachments: [] });
    expect(result).toEqual({ invocationId: "inv", conversationId: "new-thread" });
    expect(misty().conversations.map((c) => c.id)).toEqual(["new-thread"]);
    const call = (misty().submitAnswer as ReturnType<typeof vi.fn>).mock.calls[0]!;
    expect(call[0]).toBe("Do it");
    expect(call[4]).toEqual({ conversationId: "new-thread", context: [] });
    expect(call[5]).toEqual({
      turn: 7,
      executionMode: "user",
      interactionMode: "team",
      permissionMode: "ask",
      idempotencyKey: "k1",
      shown: "Do it",
    });
    expect(misty().selectedAgentId).toBe("alan");
    expect(misty().activeConversationId).toBe("prev");
  });

  it("reports the store's error", async () => {
    misty().submitAnswer = vi.fn(async () => setMisty({ error: "Engine missing" }));
    await expect(handOff({ ...input, conversationId: "c1" })).rejects.toThrow("Engine missing");
  });

  it("says the agent couldn't start when no run began in that thread", async () => {
    misty().submitAnswer = vi.fn(async () =>
      setMisty({ invocationId: "inv", invocationConversationId: "elsewhere" }),
    );
    await expect(
      handOff({ ...input, conversationId: "c1", screens: [{} as never] }),
    ).rejects.toThrow("Ada couldn't start this.");
    expect((misty().submitAnswer as ReturnType<typeof vi.fn>).mock.calls[0]![5]).toHaveProperty(
      "displayCaptures",
    );
  });

  it("leaves the selection alone when the account changed meanwhile", async () => {
    setMisty({ selectedAgentId: "alan" });
    misty().submitAnswer = vi.fn(async () =>
      setMisty({ accountId: "other", invocationId: "i", invocationConversationId: "c1" }),
    );
    await handOff({ ...input, conversationId: "c1" });
    expect(misty().selectedAgentId).toBe("ada");
  });
});
