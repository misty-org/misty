import { beforeEach, expect, it, vi } from "vitest";

const answer = vi.hoisted(() => vi.fn());
vi.mock("./server", () => ({
  server: answer,
  signHostProof: vi.fn(),
  ServerError: class ServerError extends Error {
    constructor(readonly status: number, message: string) {
      super(message);
    }
  },
}));
vi.mock("./device_trust_store", () => ({ useDeviceTrust: { getState: () => ({}) } }));
vi.mock("./kept", () => ({ keptOnPhone: () => undefined }));

import { ServerError } from "./server";
import { blankConversation, useStore } from "./store";

const missing = () => new (ServerError as unknown as new (status: number, message: string) => Error)(404, "not_found");
const refused = { id: "req_1", session_id: "sess_1", target_device_id: "dev_1", op: "bot.message", args: { text: "Hi" }, state: "refused", refusal: "No memory.", position: 1 };
const conversation = () => useStore.getState().conversations[0];

beforeEach(() => {
  answer.mockReset();
  useStore.setState({ conversations: [blankConversation("sess_1", "bot:bot_1", "dev_1", "claude", "Kettle")] });
});

it("shows a Bot that hasn't worked yet as empty, with what became of its first message", async () => {
  answer.mockImplementation(async (path: string) => {
    if (path.includes("/turns")) throw missing();
    return { messages: [refused] };
  });
  await useStore.getState().load("sess_1");
  expect(conversation()).toMatchObject({ loaded: true, problem: undefined, turns: [], queued: [{ state: "refused", refusal: "No memory." }] });
});

it("says so when a conversation the server had is gone", async () => {
  useStore.setState({ conversations: [{ ...conversation()!, revision: 3 }] });
  answer.mockImplementation(async (path: string) => {
    if (path.includes("/turns")) throw missing();
    return { messages: [] };
  });
  await useStore.getState().load("sess_1");
  expect(conversation()?.problem).toBe("not_found");
});
