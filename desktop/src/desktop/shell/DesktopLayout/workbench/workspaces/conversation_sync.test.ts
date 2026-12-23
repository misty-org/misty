import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ServerConversation } from "@misty/work/conversation/conversations_api";
import {
  useSessionRegistry,
  useWorkspaceThreadsStore,
  type AgentSession,
} from "@/features/sessions";
import { applyServerConversations } from "./conversation_sync";

const mocks = vi.hoisted(() => ({ request: vi.fn(), forget: vi.fn() }));
vi.mock("@/api/client/request", () => ({ apiRequest: mocks.request, apiResponse: vi.fn() }));
vi.mock("./session_saving", () => ({
  forgetSavedConversation: mocks.forget,
  settleOpenTurns: vi.fn(),
}));

const row = (id: string, more: Partial<ServerConversation> = {}): ServerConversation => ({
  id,
  workspace_id: "w1",
  thread_id: "t1",
  device_id: "mac",
  engine_id: "claude",
  title: "Old name",
  status: "idle",
  revision: 2,
  created_at: "",
  updated_at: "",
  ...more,
});
const names = () =>
  Object.fromEntries(
    Object.values(useSessionRegistry.getState().sessionsById).map((session) => [
      session.sessionId,
      session.archived ? "archived" : session.agentName,
    ]),
  );

beforeEach(() => {
  mocks.request.mockResolvedValue({});
  useWorkspaceThreadsStore.setState({ threadBySession: {} });
  useSessionRegistry.setState({ account: "me", sessionsById: {}, hydrated: true });
  for (const sessionId of ["renamed", "archived", "deleted", "unsent"])
    useSessionRegistry.getState().upsertSession({
      sessionId,
      account: "me",
      workspaceId: "w1",
      agentName: "Old name",
      provider: "claude",
      status: "idle",
    } as AgentSession);
});
afterEach(() => vi.clearAllMocks());

it("applies what other devices did, and leaves what was never sent alone", () => {
  applyServerConversations(
    "me",
    [
      row("renamed", { title: "New name" }),
      row("archived", { archived_at: "2026-12-22T10:00:00Z" }),
      row("forgotten"),
    ],
    [
      { id: "renamed", forgotten: false },
      { id: "archived", forgotten: false },
      { id: "deleted", forgotten: false },
      { id: "forgotten", forgotten: true },
    ],
  );
  expect(names()).toEqual({
    renamed: "New name",
    archived: "archived",
    deleted: "archived",
    unsent: "Old name",
  });
  expect(mocks.forget).toHaveBeenCalledExactlyOnceWith("me", "deleted");
  // It was deleted here while the server couldn't be reached.
  expect(mocks.request).toHaveBeenCalledExactlyOnceWith("/me/agent-sessions/forgotten", {
    method: "DELETE",
  });
  expect(useWorkspaceThreadsStore.getState().threadBySession.renamed).toBe("t1");
});
