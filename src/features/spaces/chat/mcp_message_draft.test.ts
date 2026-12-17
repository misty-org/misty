import { createMistyToolRouter } from "@misty/sdk";
import { beforeEach, expect, it, vi } from "vitest";
import { draftForRun } from "./mcp_message_draft";
import { usePrivateRequests } from "./mention_runs";

const host = vi.hoisted(() => ({
  session: 1,
  user: "person",
  space: "team",
  window: "first",
  profile: "work",
  conversations: vi.fn(),
  entry: vi.fn(),
  open: vi.fn(),
  send: vi.fn(),
}));
vi.mock("@misty/ui", () => ({ notify: vi.fn() }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: host.open }));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => host.session,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: host.space }),
  useProfileWindowStore: {
    getState: () => ({ windowId: host.window, profile: { id: host.profile } }),
  },
}));
vi.mock("@/features/agents", () => ({
  agentAccountId: () => host.user,
  loadRunEntry: host.entry,
  usePersonalAgentsStore: {
    getState: () => ({ accountId: host.user, agents: [{ id: "a", name: "Scout" }] }),
  },
}));
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: { getState: () => ({ spaces: [{ id: "team" }] }) },
}));
vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: { conversations: host.conversations, sendMessage: host.send },
}));
vi.mock("@/features/spaces/roles/use_space_roles", () => ({ spaceCan: () => false }));

const run = {
  runId: "r",
  account: "person",
  spaceId: "team",
  agentId: "a",
  collaborationMode: "act",
};
const chat = {
  id: "c",
  space_id: "team",
  kind: "text",
  title: "General",
  permissions: ["messages.write"],
};
const tool = (signal = new AbortController().signal) =>
  draftForRun("r", "team", signal, new AbortController().signal);
beforeEach(() => {
  vi.clearAllMocks();
  host.session = 1;
  host.space = "team";
  host.entry.mockResolvedValue(run);
  host.conversations.mockResolvedValue({ conversations: [chat] });
  usePrivateRequests.setState({ entries: {} });
});

it("carries an SDK request only as far as a private Workbench review", async () => {
  const result = await createMistyToolRouter().call(
    "spaces",
    { action: "message_send", channelId: "c", body: "Private proposal" },
    {
      spaceId: "team",
      agent: { id: "a", name: "Scout" },
      draftMessage: tool(),
    },
  );
  expect(result.isError).toBeUndefined();
  expect(result.content[0]).toMatchObject({
    type: "text",
    text: expect.stringContaining('"sent": false'),
  });
  const [request] = Object.values(usePrivateRequests.getState().entries);
  expect(request).toMatchObject({
    status: "review",
    text: "",
    result: "Private proposal",
    conversationId: "c",
    spaceId: "team",
    agent: { agent_name: "Scout" },
  });
  expect(host.open).toHaveBeenCalledWith("/spaces/team/workbench?handoff=" + request.id, true);
  expect(host.send).not.toHaveBeenCalled();
});
it.each([
  { account: "other" },
  { spaceId: "another" },
  { collaborationMode: "plan" },
  { runId: "unknown" },
])("refuses mismatched runs %o", async (patch) => {
  host.entry.mockResolvedValue({ ...run, ...patch });
  await expect(tool()("c", "draft")).rejects.toThrow();
  expect(host.conversations).not.toHaveBeenCalled();
  expect(host.open).not.toHaveBeenCalled();
});
it.each([
  { kind: "agent" },
  { readable: false },
  { permissions: [] },
  { space_id: "another" },
  { archived_at: "today" },
  { left_at: "today" },
])("rejects invalid channels %o", async (patch) => {
  host.conversations.mockResolvedValue({ conversations: [{ ...chat, ...patch }] });
  await expect(tool()("c", "draft")).rejects.toThrow();
  expect(host.open).not.toHaveBeenCalled();
});
it("drops proposals after cancellation or session replacement during a lookup", async () => {
  const ctl = new AbortController();
  host.conversations.mockImplementationOnce(async () => {
    ctl.abort();
    return { conversations: [chat] };
  });
  await expect(tool(ctl.signal)("c", "draft")).rejects.toThrow();
  host.conversations.mockImplementationOnce(async () => {
    host.session++;
    return { conversations: [chat] };
  });
  await expect(tool()("c", "draft")).rejects.toThrow();
  expect(host.open).not.toHaveBeenCalled();
  expect(host.send).not.toHaveBeenCalled();
});
