import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  misty: {} as Record<string, unknown>,
  agents: [] as { id: string; name: string; engine?: string }[],
  picked: undefined as { id: string; name: string } | undefined,
  handOffs: [] as Record<string, unknown>[],
  opened: [] as unknown[][],
  hub: [] as string[],
  notices: [] as Record<string, unknown>[],
  modes: {} as Record<string, string>,
}));

vi.mock("@misty/ui", () => ({
  notify: (notice: Record<string, unknown>) => host.notices.push(notice),
}));
vi.mock("@/features/agents/hub/agents_hub_store", () => ({
  openAgentsHub: (tab: string) => host.hub.push(tab),
}));
vi.mock("@/features/agents/plans/store", () => ({
  useCollaborationStore: { getState: () => ({ modeFor: (id: string) => host.modes[id] }) },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: {
    getState: () => host.misty,
    setState: (patch: Record<string, unknown>) => Object.assign(host.misty, patch),
  },
}));
vi.mock("./tutor_handoff", () => {
  class NoAgentError extends Error {
    constructor() {
      super("You have no agents yet. Make one to hand work to.");
    }
  }
  return {
    NoAgentError,
    handoffAgents: () => host.agents,
    pickAgent: () => host.picked,
    agentNamed: (name: string) =>
      host.agents.find((a) => a.name.toLowerCase() === name?.toLowerCase()),
    openAgentThread: (...args: unknown[]) => host.opened.push(args),
    handOff: vi.fn(async (input: Record<string, unknown>) => {
      host.handOffs.push(input);
      return { invocationId: `inv-${host.handOffs.length}`, conversationId: "thread-1" };
    }),
  };
});

import { CursorCompanionTasks, taskReply } from "./cursor_companion_tasks";

const ada = { id: "ada", name: "Ada", engine: "claude" };
const alan = { id: "alan", name: "Alan" };

function fakeSession(patch: Record<string, unknown> = {}) {
  const changes: Record<string, unknown>[] = [];
  const followed: string[] = [];
  const session = {
    turn: 4,
    nativeReady: true,
    captures: [] as unknown[],
    state: { mode: "team", teach: false } as Record<string, unknown>,
    delegatedTask: undefined as Record<string, unknown> | undefined,
    conversationScope: undefined,
    capture: vi.fn(async () => [{ id: "shot" }]),
    withFocusCapture: vi.fn(async (shots: unknown[]) => [...shots, { id: "focus" }]),
    originIsCurrent: vi.fn(() => true),
    active: vi.fn(() => true),
    sketch: { follow: (id: string) => followed.push(id) },
    change: (next: Record<string, unknown>) => {
      changes.push(next);
      Object.assign(session.state, next);
    },
    ...patch,
  };
  return { session, changes, followed };
}

const tool = (patch: Record<string, unknown> = {}) => ({
  callId: "c",
  name: "start_task" as const,
  instruction: "Write the report",
  key: "voice-task:t1",
  invocationId: "",
  ...patch,
});

const origin = { conversationId: "", tutor: true };

beforeEach(() => {
  host.misty = {
    working: false,
    conversations: [],
    activeConversationId: undefined,
  };
  host.agents = [ada, alan];
  host.picked = ada;
  host.handOffs = [];
  host.opened = [];
  host.hub = [];
  host.notices = [];
  host.modes = {};
});

describe("taskReply", () => {
  it("finds the task's reply in the handed-off thread first, then anywhere", () => {
    const { session } = fakeSession({ delegatedTask: { id: "inv", conversationId: "b" } });
    host.misty.conversations = [
      { id: "a", messages: [{ role: "assistant", invocationId: "inv", content: "from a" }] },
      { id: "b", messages: [{ role: "assistant", invocationId: "inv", content: "from b" }] },
    ];
    expect(taskReply(session as never, "inv")?.content).toBe("from b");
    expect(taskReply(session as never, "other")).toBeUndefined();
    const { session: plain } = fakeSession();
    expect(taskReply(plain as never, "inv")?.content).toBe("from a");
  });
});

describe("CursorCompanionTasks.handOff", () => {
  it("hands the work to the picked agent with the screens and shows it", async () => {
    const { session, changes, followed } = fakeSession();
    const settle = vi.fn();
    const tasks = new CursorCompanionTasks(session as never, settle);
    const id = await tasks.handOff(tool(), origin);
    expect(id).toBe("inv-1");
    expect(host.handOffs[0]).toMatchObject({
      agent: ada,
      instruction: "Write the report",
      key: "tutor-task:t1",
      turn: 4,
      interactionMode: "team",
      screens: [{ id: "shot" }, { id: "focus" }],
    });
    expect(followed).toEqual(["inv-1"]);
    expect(changes.at(-1)).toEqual({
      handoff: {
        task: "inv-1",
        conversationId: "thread-1",
        agent: { id: "ada", name: "Ada", engine: "claude", avatar: undefined },
        state: "working",
      },
    });
    expect(tasks.handoffFor("t1")).toEqual({ agentId: "ada", conversationId: "thread-1" });
    await Promise.resolve();
    expect(settle).toHaveBeenCalled();
    tasks.openHandoff();
    expect(host.opened).toEqual([["ada", "thread-1"]]);
  });

  it("offers to make an agent when there is none", async () => {
    host.picked = undefined;
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    await expect(tasks.handOff(tool(), origin)).rejects.toThrow(/no agents yet/);
    expect(host.notices[0]).toMatchObject({ id: "tutor-no-agent" });
    (host.notices[0]!.action as { onSelect: () => void }).onSelect();
    expect(host.hub).toEqual(["agents"]);
  });

  it("steers the agent's running turn instead of starting another", async () => {
    const steer = vi.fn(async () => undefined);
    host.misty = {
      working: true,
      invocationId: "running",
      invocationConversationId: "t",
      conversations: [{ id: "t", agentId: "ada", messages: [] }],
      steerResponse: steer,
    };
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    expect(await tasks.handOff(tool(), origin)).toBe("running");
    expect(steer).toHaveBeenCalledWith("Write the report", "t");
  });

  it("says another agent is busy", async () => {
    host.misty = {
      working: true,
      invocationConversationId: "t",
      conversations: [{ id: "t", agentId: "alan", messages: [] }],
    };
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    await expect(tasks.handOff(tool(), origin)).rejects.toThrow(
      "Alan is working on something. Try again when it finishes.",
    );
  });

  it("drops the hand-off when the turn moved on while capturing", async () => {
    const { session } = fakeSession({ nativeReady: false, active: () => false });
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    expect(await tasks.handOff(tool(), origin)).toBeUndefined();
    expect(host.handOffs).toHaveLength(0);
  });
});

describe("CursorCompanionTasks.reassign", () => {
  it("gives handed-off work to another agent, stopping the first one's run", async () => {
    const cancel = vi.fn(async () => {
      host.misty.working = false;
    });
    host.misty = {
      working: true,
      invocationId: "inv-0",
      conversations: [],
      cancelResponse: cancel,
    };
    const { session } = fakeSession({
      delegatedTask: {
        id: "inv-0",
        conversationId: "t",
        handoff: { agentId: "ada", instruction: "Write it", key: "voice-task:t1" },
      },
    });
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    host.picked = alan;
    const id = await tasks.reassign(tool({ name: "reassign_task", agent: "Alan" }), "conv");
    expect(cancel).toHaveBeenCalled();
    expect(id).toBe("inv-1");
    expect(host.handOffs[0]).toMatchObject({ instruction: "Write it", key: "tutor-task:t1:alan" });
  });

  it("keeps work with the agent that already has it", async () => {
    const { session } = fakeSession({
      delegatedTask: {
        id: "inv-0",
        conversationId: "t",
        handoff: { agentId: "ada", instruction: "x", key: "k" },
      },
    });
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    expect(await tasks.reassign(tool({ agent: "Ada" }), "conv")).toBe("inv-0");
  });

  it("refuses an unknown agent or when nothing was handed off", async () => {
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    await expect(tasks.reassign(tool({ agent: "Zed" }), "c")).rejects.toThrow(
      "None of your agents is called Zed.",
    );
    await expect(tasks.reassign(tool({ agent: "Alan" }), "c")).rejects.toThrow(
      "There's nothing handed off to give to another agent.",
    );
  });
});

describe("CursorCompanionTasks.showHandoff", () => {
  it("clears the shown hand-off when there is none, and follows its reply's state", () => {
    const { session, changes } = fakeSession();
    session.state.handoff = { agent: { id: "x" } };
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    tasks.showHandoff();
    expect(changes).toEqual([{ handoff: undefined }]);
    session.delegatedTask = {
      id: "inv",
      conversationId: "t",
      handoff: { agentId: "ada", instruction: "x", key: "k" },
    };
    host.misty.conversations = [
      { id: "t", messages: [{ role: "assistant", invocationId: "inv", state: "completed" }] },
    ];
    tasks.showHandoff();
    expect((changes.at(-1)!.handoff as { state: string }).state).toBe("done");
    tasks.showHandoff();
    expect(changes).toHaveLength(2);
    tasks.openHandoff();
    expect(host.opened).toEqual([]);
  });
});

describe("CursorCompanionTasks.lesson", () => {
  it("reports the task's status", async () => {
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    expect(await tasks.lesson(tool({ name: "get_task_status" }), "c", origin)).toBe(
      JSON.stringify({ state: "none" }),
    );
    host.misty = {
      working: true,
      invocationId: "inv",
      invocationConversationId: "c",
      conversations: [
        { id: "c", messages: [{ role: "assistant", invocationId: "inv", content: "half" }] },
      ],
      activeConversationId: "c",
    };
    expect(
      JSON.parse((await tasks.lesson(tool({ name: "get_task_status" }), "c", origin))!),
    ).toEqual({
      invocation_id: "inv",
      state: "running",
      reply: "half",
    });
  });

  it("starts a lesson task in the conversation in teaching mode", async () => {
    host.modes = { c: "teach" };
    const submit = vi.fn(async () => {
      host.misty.invocationId = "inv-9";
    });
    host.misty.submitAnswer = submit;
    const { session, followed } = fakeSession();
    session.state.teach = true;
    const settle = vi.fn();
    const tasks = new CursorCompanionTasks(session as never, settle);
    expect(await tasks.lesson(tool(), "c", origin)).toBe("inv-9");
    expect((submit.mock.calls[0] as unknown[])[5]).toMatchObject({
      turn: 4,
      idempotencyKey: "voice-task:t1",
      collaborationMode: "teach",
      displayCaptures: [{ id: "shot" }, { id: "focus" }],
    });
    expect(followed).toEqual(["inv-9"]);
    expect(session.delegatedTask).toEqual({ id: "inv-9", conversationId: "c" });
  });

  it("refuses a second task and reports a failed start", async () => {
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    host.misty.working = true;
    await expect(tasks.lesson(tool(), "c", origin)).rejects.toThrow("A task is already running");
    host.misty.working = false;
    host.misty.submitAnswer = vi.fn(async () => {
      host.misty.error = "Engine missing";
    });
    await expect(tasks.lesson(tool(), "c", origin)).rejects.toThrow("Engine missing");
  });

  it("steers or cancels the matching task, and refuses others", async () => {
    const steer = vi.fn(async () => undefined);
    const cancel = vi.fn(async () => undefined);
    host.misty = {
      working: true,
      invocationId: "inv",
      invocationConversationId: "c",
      conversations: [],
      steerResponse: steer,
      cancelResponse: cancel,
    };
    const { session } = fakeSession();
    const tasks = new CursorCompanionTasks(session as never, () => undefined);
    expect(await tasks.lesson(tool({ name: "steer_task", invocationId: "inv" }), "c", origin)).toBe(
      "inv",
    );
    expect(steer).toHaveBeenCalledWith("Write the report", "c");
    await tasks.lesson(tool({ name: "cancel_task", invocationId: "inv" }), "c", origin);
    expect(cancel).toHaveBeenCalled();
    await expect(
      tasks.lesson(tool({ name: "steer_task", invocationId: "other" }), "c", origin),
    ).rejects.toThrow("No matching active task.");
    await expect(
      tasks.lesson(tool({ name: "reassign_task", invocationId: "inv" }), "c", origin),
    ).rejects.toThrow("Unknown companion tool.");
  });
});
