import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  createInvocation: vi.fn(),
  subscribe: vi.fn(),
  listPersonalAgents: vi.fn(),
  sendMessage: vi.fn(async (..._args: unknown[]) => ({})),
  sendConversationMessage: vi.fn(async () => ({})),
  notice: vi.fn(async () => undefined),
}));

vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: {
    sendMessage: mocks.sendMessage,
    sendConversationMessage: mocks.sendConversationMessage,
  },
}));
vi.mock("@/features/agents/personal/device_grants", () => ({
  desktopDeviceGrants: async () => {
    throw new Error("no grants");
  },
}));
vi.mock("@/features/agents/personal/personal_agents_api", () => ({
  listPersonalAgents: mocks.listPersonalAgents,
}));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { createInvocation: mocks.createInvocation },
  subscribeToAiInvocation: mocks.subscribe,
}));
vi.mock("./agent_memory_notice", () => ({ noticeAgentMemoryOnce: mocks.notice }));

import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { expectOwnMentions, runOwnMentions } from "./mention_runs";

type Handlers = {
  onEvent: (event: { type: string; text?: string; error?: string }) => void;
  onError: (error: Error) => void;
};

const builder = { agent_id: "builder", agent_name: "Builder", owner_user_id: "me" };
let ids = 0;

function message(extra: Partial<SpaceMessage> = {}): SpaceMessage {
  ids += 1;
  return {
    id: `m${ids}`,
    seq: ids,
    space_id: "s1",
    sender_user_id: "me",
    sender_name: "Me",
    sender_kind: "person",
    created_at: "now",
    content: [
      { type: "text", text: "ask " },
      { type: "mention", agent_id: "builder", label: "Builder" },
      { type: "mention", user_id: "u", label: "" },
    ],
    ...extra,
  } as SpaceMessage;
}

const settle = () => new Promise((done) => setTimeout(done, 0));

function answerWith(play: (handlers: Handlers) => void) {
  mocks.subscribe.mockImplementation((_address: string, handlers: Handlers) => {
    queueMicrotask(() => play(handlers));
    return vi.fn();
  });
}

beforeEach(() => {
  Object.values(mocks).forEach((mock) => mock.mockClear());
  mocks.listPersonalAgents.mockResolvedValue([{ id: "builder", name: "Builder", enabled: true }]);
  mocks.createInvocation.mockResolvedValue({ invocationId: "run-1" });
});

describe("an agent answering its person's mention", () => {
  it("posts the agent's answer as a reply in the Space chat", async () => {
    answerWith((handlers) => {
      handlers.onEvent({ type: "assistant.message", text: " Done. " });
      handlers.onEvent({ type: "invocation.completed" });
    });
    const sent = message({ thread_root_id: "root" });
    runOwnMentions(sent, [builder], "me");
    await settle();
    await settle();
    expect(mocks.createInvocation).toHaveBeenCalledWith(
      expect.objectContaining({
        prompt: "ask @Builder",
        deviceContexts: [],
        idempotencyKey: `mention:${sent.id}:builder`,
      }),
    );
    expect(mocks.notice).toHaveBeenCalledWith("s1");
    expect(mocks.sendMessage).toHaveBeenCalledWith(
      "s1",
      [{ type: "text", text: "Builder: Done." }],
      [],
      [],
      sent.id,
      expect.stringMatching(/^mention_/),
      "root",
    );
  });

  it("answers in the conversation it was asked in, and only once", async () => {
    answerWith((handlers) => {
      handlers.onEvent({ type: "invocation.failed", error: "Engine crashed" });
    });
    const sent = message({ conversation_id: "c1" });
    runOwnMentions(sent, [builder], "me");
    runOwnMentions(sent, [builder], "me");
    await settle();
    await settle();
    expect(mocks.createInvocation).toHaveBeenCalledTimes(1);
    expect(mocks.sendConversationMessage).toHaveBeenCalledWith(
      "s1",
      "c1",
      [{ type: "text", text: "Builder: Engine crashed" }],
      [],
      [],
      sent.id,
      expect.any(String),
      "text",
      "",
    );
  });

  it("posts nothing for an empty answer or a canceled run, and the error when the stream fails", async () => {
    answerWith((handlers) => handlers.onEvent({ type: "invocation.canceled" }));
    runOwnMentions(message(), [builder], "me");
    await settle();
    await settle();
    expect(mocks.sendMessage).not.toHaveBeenCalled();
    answerWith((handlers) => handlers.onError(new Error("Lost the run")));
    runOwnMentions(message(), [builder], "me");
    await settle();
    await settle();
    expect(mocks.sendMessage).toHaveBeenCalledWith(
      "s1",
      [{ type: "text", text: "Builder: Lost the run" }],
      [],
      [],
      expect.any(String),
      expect.any(String),
      "",
    );
  });

  it("says the agent couldn't start when the run can't be made", async () => {
    mocks.createInvocation.mockRejectedValue(new Error("no engine"));
    runOwnMentions(message(), [builder], "me");
    await settle();
    await settle();
    expect(mocks.sendMessage.mock.calls[0][1]).toEqual([
      {
        type: "text",
        text: "Builder couldn't start this. Check its engine in Settings › Agents and ask again.",
      },
    ]);
  });

  it("leaves a turned-off agent alone", async () => {
    mocks.listPersonalAgents.mockResolvedValue([{ id: "builder", enabled: false }]);
    runOwnMentions(message(), [builder], "me");
    await settle();
    expect(mocks.createInvocation).not.toHaveBeenCalled();
  });

  it("runs nothing without agents or a sender", async () => {
    runOwnMentions(message(), [], "me");
    runOwnMentions(message(), [builder], undefined);
    await settle();
    expect(mocks.listPersonalAgents).not.toHaveBeenCalled();
  });
});

describe("waiting for a sent message to come back", () => {
  function echo(sent: SpaceMessage, type = "message.created") {
    window.dispatchEvent(
      new CustomEvent("misty:space-message-event", {
        detail: { event: { type, payload: { ...sent } } },
      }),
    );
  }

  it("runs the mention once the server echoes the message", async () => {
    answerWith((handlers) => handlers.onEvent({ type: "invocation.completed" }));
    const sent = message({ client_nonce: "n1" });
    expectOwnMentions("n1", [builder], "me");
    echo(sent, "message.updated");
    echo({ ...sent, client_nonce: "other" });
    await settle();
    expect(mocks.createInvocation).not.toHaveBeenCalled();
    echo(sent);
    await settle();
    await settle();
    expect(mocks.createInvocation).toHaveBeenCalledTimes(1);
    echo({ ...sent, id: "again" });
    await settle();
    expect(mocks.createInvocation).toHaveBeenCalledTimes(1);
  });

  it("waits for nothing without a nonce, sender or agents", async () => {
    expectOwnMentions(undefined, [builder], "me");
    expectOwnMentions("n2", [], "me");
    expectOwnMentions("n3", [builder], undefined);
    echo(message({ client_nonce: "n2" }));
    echo(message({ client_nonce: "n3" }));
    await settle();
    expect(mocks.createInvocation).not.toHaveBeenCalled();
  });
});
