import { afterEach, expect, it, vi } from "vitest";
import { runPrompt, type RunnableSession } from "./run_prompt";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

const mocks = vi.hoisted(() => ({ sendToEngine: vi.fn() }));
vi.mock("@/features/agents", () => ({
  engineRunId: async (key: string) => key,
  sendToEngine: mocks.sendToEngine,
  watchTurnItems: vi.fn(),
}));

const session: RunnableSession = {
  conversationId: "s1",
  workspaceId: "w1",
  title: "Misty",
  folder: "/code/misty",
  account: "me",
  agentId: "workspace:w1",
  engine: "claude",
};
const store = () => useWorkspaceStructuredSessionStore.getState();

afterEach(() => {
  store().resetAll();
  vi.resetAllMocks();
});

it("hands a message to this computer's host, and leaves the turn to it", async () => {
  expect(await runPrompt(session, "Reports", { turn: "wake-1" })).toEqual({ ok: true });
  expect(mocks.sendToEngine.mock.calls[0]![0]).toMatchObject({
    key: "workspace-w1-wake-1",
    prompt: "Reports",
    workspaceFolder: "/code/misty",
  });
  expect(store().sessions.s1).toMatchObject({ activeRunId: "workspace-w1-wake-1" });
  expect(store().sessions.s1?.runs[0]?.status).not.toBe("completed");
});

it("puts a message behind the turn that runs in the host's queue at once", async () => {
  store().startRun("s1", { id: "busy", owner_user_id: "me", session_id: "s1", prompt: "Typed" });
  expect((await runPrompt(session, "Next")).ok).toBe(true);
  expect(mocks.sendToEngine).toHaveBeenCalledOnce();
  const [item] = store().sessions.s1!.queue;
  expect(item).toMatchObject({ text: "Next", deliveryState: "queued" });
  expect(item!.position).toBeDefined();
  expect(mocks.sendToEngine.mock.calls[0]![0].key).toBe(item!.id);
});

it("takes a message out of the queue again when the host didn't get it", async () => {
  store().startRun("s1", { id: "busy", owner_user_id: "me", session_id: "s1", prompt: "Typed" });
  mocks.sendToEngine.mockRejectedValueOnce(new Error("Sign in first."));
  expect(await runPrompt(session, "Next")).toEqual({ ok: false, error: "Sign in first." });
  expect(store().sessions.s1?.queue).toEqual([]);
});
