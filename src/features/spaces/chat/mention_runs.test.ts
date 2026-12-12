import { beforeEach, describe, expect, it, vi } from "vitest";
import type * as Definition from "@/features/agents/personal/agent_definition";
import type * as ReplySteps from "@/features/agents/turns/reply_steps";

const mocks = vi.hoisted(() => ({
  createInvocation: vi.fn(),
  subscribe: vi.fn(),
  listPersonalAgents: vi.fn(),
  agentReply: vi.fn(),
  messages: vi.fn(async () => ({ messages: [] as unknown[] })),
  conversationMessages: vi.fn(async () => ({ messages: [] as unknown[] })),
  threadReplies: vi.fn(async () => ({ messages: [] as unknown[] })),
  messagesAround: vi.fn(async () => ({ messages: [] as unknown[] })),
  spaceAgents: vi.fn(async () => ({ agents: [] as unknown[] })),
  notify: vi.fn(),
  missing: [] as { kind: string; id: string }[],
}));

vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@misty/ui", () => ({ notify: mocks.notify }));
vi.mock("@/api/client", () => ({ apiRequest: vi.fn(async () => null) }));
vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: {
    agentReply: mocks.agentReply,
    messages: mocks.messages,
    conversationMessages: mocks.conversationMessages,
    threadReplies: mocks.threadReplies,
    messagesAround: mocks.messagesAround,
  },
}));
vi.mock("@/features/spaces/api/artifacts", () => ({ readDeviceHeaders: async () => ({}) }));
vi.mock("@/features/agents", async () => {
  const definition = await vi.importActual<typeof Definition>(
    "@/features/agents/personal/agent_definition",
  );
  const replySteps = await vi.importActual<typeof ReplySteps>(
    "@/features/agents/turns/reply_steps",
  );
  return {
    desktopDeviceGrants: async () => [],
    listPersonalAgents: mocks.listPersonalAgents,
    agentAccountId: () => "acct",
    spaceAgentsAPI: { list: mocks.spaceAgents },
    aiSurfaceAPI: { createInvocation: mocks.createInvocation },
    subscribeToAiInvocation: mocks.subscribe,
    followAddress: (id: string) => id,
    getReady: vi.fn(),
    computerKit: async () => ({ mcp_servers: [], connectors: [] }),
    kitOf: () => ({ mcp_servers: [], connectors: [] }),
    missingKit: () => mocks.missing,
    missingKitLine: () => "Needs Linear on this computer",
    fromSpace: definition.fromSpace,
    replyStepsOf: replySteps.replyStepsOf,
    watchTurnItems: vi.fn(),
  };
});

import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { mentionedAgents, runOwnMentions } from "./mention_runs";
import { useMentionRuns } from "./mention_run_store";

type Handlers = {
  onEvent: (event: Record<string, unknown>) => void;
  onError: (error: Error) => void;
};

const scout = { agent_id: "scout", agent_name: "Scout", owner_user_id: "bo" };
let ids = 0;

function message(extra: Partial<SpaceMessage> = {}): SpaceMessage {
  ids += 1;
  return {
    id: `m${ids}`,
    seq: ids,
    space_id: "s1",
    sender_user_id: "me",
    sender_name: "Ana",
    sender_kind: "person",
    created_at: "now",
    content: [
      { type: "text", text: "look into " },
      { type: "mention", agent_id: "scout", label: "Scout" },
    ],
    ...extra,
  } as SpaceMessage;
}

const settle = () => new Promise((done) => setTimeout(done, 0));

function answerWith(events: Record<string, unknown>[]) {
  mocks.subscribe.mockImplementation((_address: string, handlers: Handlers) => {
    queueMicrotask(() => events.forEach((event) => handlers.onEvent(event)));
    return vi.fn();
  });
}

beforeEach(() => {
  Object.values(mocks).forEach((mock) => typeof mock === "function" && mock.mockClear());
  mocks.missing = [];
  mocks.listPersonalAgents.mockResolvedValue([
    { id: "scout", name: "Scout", enabled: true, owner_user_id: "bo", engine: "claude" },
  ]);
  mocks.createInvocation.mockResolvedValue({ invocationId: "run-1" });
  mocks.agentReply.mockResolvedValue({
    message: message({ content: [{ type: "text", text: "ok" }] }),
  });
});

describe("which agents a message asks", () => {
  it("is any agent in the Space it names, each once, at most three", () => {
    const many = ["a", "b", "c", "d"].map((id) => ({ agent_id: id, agent_name: id }));
    const spans = [...many, many[0]].map((agent) => ({
      type: "mention" as const,
      agent_id: agent.agent_id,
      label: agent.agent_name,
    }));
    expect(mentionedAgents(spans, many).map((agent) => agent.agent_id)).toEqual(["a", "b", "c"]);
    expect(mentionedAgents(message().content, [scout])).toEqual([scout]);
  });
});

describe("a mention runs on the writer's computer", () => {
  it("runs a teammate's agent and posts its answer as the agent, with its steps", async () => {
    answerWith([
      { type: "engine.items", output: { type: "session_updated", data: { model: "sonnet" } } },
      {
        type: "engine.items",
        output: {
          type: "item_upserted",
          data: {
            id: "item:run-1:file_read:t1",
            threadId: "run-1",
            turnId: "run-1",
            ordinal: 0,
            status: "completed",
            type: "file_read",
            path: "/w/plan.md",
          },
        },
      },
      { type: "assistant.message", text: "Found it." },
      { type: "invocation.completed" },
    ]);
    runOwnMentions(message(), [scout], "me");
    await vi.waitFor(() => expect(mocks.agentReply).toHaveBeenCalled());
    const [spaceId, conversationId, reply] = mocks.agentReply.mock.calls[0]!;
    expect(spaceId).toBe("s1");
    expect(conversationId).toBe("");
    expect(reply).toMatchObject({
      agent_id: "scout",
      reply_to_message_id: expect.stringMatching(/^m/),
      content: [{ type: "text", text: "Found it." }],
      model: "sonnet",
    });
    expect(reply.steps).toEqual(["Read plan.md"]);
    expect(mocks.createInvocation.mock.calls[0]![0]).toMatchObject({
      agentId: "scout",
      spaceId: "s1",
    });
  });

  it("keeps the run where its asks can be answered until it ends", async () => {
    let finish: (() => void) | undefined;
    mocks.subscribe.mockImplementation((_address: string, handlers: Handlers) => {
      finish = () => {
        handlers.onEvent({ type: "assistant.message", text: "Done." });
        handlers.onEvent({ type: "invocation.completed" });
      };
      return vi.fn();
    });
    const asked = message();
    runOwnMentions(asked, [scout], "me");
    await vi.waitFor(() =>
      expect(useMentionRuns.getState().runs["run-1"]).toEqual({
        runId: "run-1",
        spaceId: "s1",
        agentId: "scout",
        agentName: "Scout",
        messageId: asked.id,
      }),
    );
    finish?.();
    await vi.waitFor(() => expect(useMentionRuns.getState().runs["run-1"]).toBeUndefined());
    await vi.waitFor(() => expect(mocks.agentReply).toHaveBeenCalled());
  });

  it("runs nothing for someone else's message, or twice for one message", async () => {
    answerWith([{ type: "assistant.message", text: "hi" }, { type: "invocation.completed" }]);
    runOwnMentions(message({ sender_user_id: "bo" }), [scout], "me");
    const once = message();
    runOwnMentions(once, [scout], "me");
    runOwnMentions(once, [scout], "me");
    await settle();
    await settle();
    expect(mocks.createInvocation).toHaveBeenCalledTimes(1);
  });

  it("says the agent isn't ready here instead of running it", async () => {
    mocks.missing = [{ kind: "connectors", id: "linear" }];
    runOwnMentions(message(), [scout], "me");
    await vi.waitFor(() => expect(mocks.notify).toHaveBeenCalled());
    expect(mocks.createInvocation).not.toHaveBeenCalled();
    expect(mocks.notify.mock.calls[0]![0].message).toContain("Needs Linear");
  });

  it("runs nothing for an agent whose Project the writer isn't in, and says why", async () => {
    mocks.spaceAgents.mockResolvedValueOnce({
      agents: [{ agent_id: "scout", agent_name: "Scout", project_member: false }],
    });
    runOwnMentions(message(), [scout], "me");
    await vi.waitFor(() => expect(mocks.notify).toHaveBeenCalled());
    expect(mocks.createInvocation).not.toHaveBeenCalled();
    expect(mocks.notify.mock.calls[0]![0].message).toBe(
      "You need to be added to Scout's Project to run it.",
    );
  });

  it("posts nothing when the run fails, and tells the writer", async () => {
    answerWith([{ type: "invocation.failed", error: "No engine" }]);
    runOwnMentions(message(), [scout], "me");
    await vi.waitFor(() => expect(mocks.notify).toHaveBeenCalled());
    expect(mocks.agentReply).not.toHaveBeenCalled();
  });
});
