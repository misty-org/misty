import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ConversationCollaboration } from "@misty/agent-kit/plans/planTypes";

const api = vi.hoisted(() => ({
  get: vi.fn(),
  setMode: vi.fn(),
}));
vi.mock("./api", () => ({ collaborationAPI: api }));

import { useCollaborationStore } from "./store";

const loaded = (overrides: Partial<ConversationCollaboration> = {}): ConversationCollaboration => ({
  mode: "act",
  permissionMode: "",
  ...overrides,
});

beforeEach(() => {
  vi.useFakeTimers();
  Object.values(api).forEach((fn) => fn.mockReset());
  useCollaborationStore.getState().setAccount("");
  useCollaborationStore.getState().setAccount("account");
});
afterEach(() => vi.useRealTimers());

it("keeps a new conversation's mode in the draft until it exists, then starts the next draft in act", async () => {
  const store = useCollaborationStore.getState();
  expect(useCollaborationStore.getState().draftMode).toBe("act");
  await store.setMode(undefined, "plan");
  expect(useCollaborationStore.getState().modeFor()).toBe("plan");
  store.adoptDraftMode("c1");
  expect(useCollaborationStore.getState().modeFor("c1")).toBe("plan");
  expect(useCollaborationStore.getState().draftMode).toBe("act");
});

it("rolls a mode change back when the server refuses it", async () => {
  api.get.mockResolvedValue(loaded());
  await useCollaborationStore.getState().load("c1");
  api.setMode.mockRejectedValue(new Error("Conversation not found"));
  await useCollaborationStore.getState().setMode("c1", "plan");
  expect(useCollaborationStore.getState().modeFor("c1")).toBe("act");
  expect(useCollaborationStore.getState().error).toBe("Conversation not found");
});

it("drops another account's state", () => {
  useCollaborationStore.getState().adoptDraftMode("c1");
  useCollaborationStore.getState().setAccount("other");
  expect(useCollaborationStore.getState().byConversation).toEqual({});
});
