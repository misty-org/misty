import { afterEach, expect, it, vi } from "vitest";
import { runPrompt, type RunnableSession } from "./run_prompt";
import { useWorkspaceStructuredSessionStore } from "./workspace_structured_session_store";

const mocks = vi.hoisted(() => ({ runOnEngine: vi.fn() }));
vi.mock("@/features/agents", () => ({
  engineRunId: async (key: string) => key,
  runOnEngine: mocks.runOnEngine,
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

it("marks a turn nobody typed, and keeps the mark when its run gets its name", async () => {
  mocks.runOnEngine.mockImplementation(async ({ key, onStarted }) => {
    onStarted(key);
    return { text: "Done." };
  });
  await runPrompt(session, "Reports", { turn: "wake-1", byItself: true });
  await runPrompt(session, "Thanks");
  expect(store().sessions.s1?.runs.map(({ run }) => [run.prompt, run.by_itself])).toEqual([
    ["Reports", true],
    ["Thanks", undefined],
  ]);
  expect(store().sessions.s1?.runs[0]?.run.id).toBe("workspace-w1-wake-1");
});

it("never lines a turn nobody typed up as the owner's next message", async () => {
  store().startRun("s1", { id: "busy", owner_user_id: "me", session_id: "s1", prompt: "Typed" });
  expect((await runPrompt(session, "Reports", { byItself: true })).ok).toBe(false);
  expect(store().sessions.s1?.queue).toEqual([]);
});
