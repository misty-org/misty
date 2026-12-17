import { afterEach, expect, it, vi } from "vitest";
import type { AgentSent } from "@/features/agents";
import { answerAfter, askHub, voiceThreadPort } from "./voice_thread";

const routing = vi.hoisted(() => ({
  devices: vi.fn(),
  resolve: vi.fn(),
}));
vi.mock("@/features/agents", () => ({
  channelHostingAPI: { devices: routing.devices },
  resolveChannelDevice: routing.resolve,
}));

afterEach(() => vi.resetAllMocks());

const hub = { conversation_id: "channel", agent_id: "agent" };
const sent = { lease: false, message: { id: "request" } } as AgentSent;
function reply(id: string, content: string, done = true, threadId = "thread") {
  return {
    row: { thread_id: threadId, id: "reply", kind: "agent", reply_to: id },
    turn: { done, message: { content } },
  };
}

function makeClient() {
  let update = () => {};
  const unsubscribe = vi.fn();
  const messages: ReturnType<Parameters<typeof answerAfter>[0]["messages"]>[number][] = [];
  const client = {
    send: vi.fn().mockResolvedValue(sent),
    open: vi.fn().mockResolvedValue("thread"),
    messages: () => messages,
    subscribe(listener: () => void) {
      update = listener;
      return unsubscribe;
    },
  };
  return { client, unsubscribe, messages, update: () => update() };
}

it("pins a mobile request to the selected computer and reads a reply already in the store", async () => {
  const { client, messages, unsubscribe } = makeClient();
  voiceThreadPort.provide({ ...client, selectedHost: () => "my-host" });
  messages.push(reply("other", "Other answer"), reply("request", " My answer "));
  await expect(askHub("space", hub, "Hello", new AbortController().signal)).resolves.toBe(
    "My answer",
  );
  expect(routing.devices).not.toHaveBeenCalled();
  expect(client.send).toHaveBeenCalledExactlyOnceWith(
    { spaceId: "space", agentId: "agent", channelId: "channel", threadId: "thread", projectId: "" },
    "Hello",
    "my-host",
  );
  expect(unsubscribe).toHaveBeenCalledOnce();
});

it("keeps desktop device selection and cancels the send when the call ends during lookup", async () => {
  const { client } = makeClient();
  const call = new AbortController();
  voiceThreadPort.provide({ ...client, ownDeviceId: async () => "computer" });
  routing.devices.mockImplementation(async () => {
    call.abort();
    return { devices: [] };
  });
  routing.resolve.mockReturnValue({ status: "none" });
  await expect(askHub("space", hub, "Hello", call.signal)).resolves.toBe("");
  expect(client.send).not.toHaveBeenCalled();
});

it("waits for a queued request's own final turn without reading other callers' replies", async () => {
  const { client, update, messages, unsubscribe } = makeClient();
  const queued = { lease: false, queued: { client_nonce: "ours" } } as AgentSent;
  const answer = answerAfter(client, "thread", queued, new AbortController().signal);
  messages.push(reply("previous", "Someone else's reply"));
  update();
  messages.push(
    {
      row: {
        thread_id: "thread",
        id: "queued",
        kind: "person",
        reply_to: null,
        client_nonce: "ours",
      },
    },
    reply("queued", "Different thread", true, "elsewhere"),
    reply("queued", "Partial", false),
  );
  update();
  expect(unsubscribe).not.toHaveBeenCalled();
  messages.push(reply("queued", "Finished"));
  update();
  await expect(answer).resolves.toBe("Finished");
  expect(unsubscribe).toHaveBeenCalledOnce();
});

it("releases the listener on hangup even when no new messages arrive", async () => {
  const { client, unsubscribe } = makeClient();
  const call = new AbortController();
  const answer = answerAfter(client, "thread", sent, call.signal);
  call.abort();
  await expect(answer).resolves.toBe("");
  expect(unsubscribe).toHaveBeenCalledOnce();
});
