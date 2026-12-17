import { createRef } from "react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { workflowFamilyPort } from "@/shared/lib/workflow_family_port";
import { readWorkflowFamily } from "@/features/spaces/agent_workspace/workflow_family";
import { useWorkflowTasks } from "@/features/agents/context-panel/panes/WorkflowTasks";
import { SideChatAccess } from "@/features/agents/conversations/view/side_chat_drafts";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";

const host = vi.hoisted(() => ({
  generation: 1,
  shown: true,
  account: "me",
  profile: "profile",
  space: "space",
  main: false,
  store: {} as Record<string, unknown>,
  channels: vi.fn(),
  stop: vi.fn(),
  routes: vi.fn(),
  history: vi.fn(),
  list: vi.fn(),
  messages: vi.fn(),
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: host.profile }),
  currentWindowId: () => "window",
  spaceWindow: () => ({ spaceId: host.space }),
  useWorkspaceViewShown: () => host.shown,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => host.account }));
vi.mock("@/features/settings/chat_options", () => ({
  chatOptions: () => ({ sideThreadOpenTarget: host.main ? "main" : "panel" }),
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  useThreadStore: { getState: () => host.store },
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({
  threadAPI: { list: host.list, messages: host.messages },
}));
vi.mock("@/features/agents/channel-threads/thread_runner", () => ({ stopThreadTurn: host.stop }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      conversations: host.channels,
      chatPath: (space: string, p: URLSearchParams) => space + "?" + p,
    }),
  },
}));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.history }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: host.routes }));

const origin = {
  threadId: "one",
  channelId: "channel",
  projectId: "project",
  spaceId: "space",
  agentId: "ada",
};
const target = { origin, account: "me", single: true, writable: true };
const parent = { conversationId: "one", scope: "frame", transcript: createRef<HTMLDivElement>() };
const channel = {
  space_id: "space",
  id: "channel",
  kind: "agent",
  agent_id: "ada",
  project_id: "project",
  created_by_user_id: "me",
  audience: "single",
  permissions: ["messages.write"],
  participants: [{ user_id: "me" }],
  readable: true,
};
const rows = ["one", "two"].map((id) => ({
  id,
  main: false,
  space_id: "space",
  conversation_id: "channel",
  maker_user_id: "me",
  run_message_id: id === "one" ? "prompt" : null,
  lease_user_id: "me",
  run_sender_user_id: "me",
}));
const nonce = "auto_10000000-0000-4000-8000-000000000000";
const prompt = {
  kind: "person",
  sender_user_id: "me",
  thread_id: "one",
  id: "prompt",
  seq: 2,
  client_nonce: nonce,
  body: { v: 1, text: "Private instructions" },
};
const run = {
  id: "run",
  created_by: "me",
  channel_id: "channel",
  space_id: "space",
  target_device_id: "local",
  workflow_name: "Draft together",
  status: "waiting_approval",
  steps: [
    {
      id: "a",
      name: "Plan",
      message: prompt.body.text,
      branch: 1,
      thread_id: "one",
      queue_nonce: nonce,
      status: "queued",
    },
    {
      id: "b",
      name: "Write",
      message: "Private prompt",
      branch: 2,
      thread_id: "two",
      status: "waiting_approval",
    },
  ],
};
const pane = () => (
  <SideChatAccess.Provider value={target}>
    <TaskParentContext.Provider value={parent}>
      <Tasks />
    </TaskParentContext.Provider>
  </SideChatAccess.Provider>
);
function Tasks() {
  return useWorkflowTasks("one", false);
}
const find = () => fireEvent.click(screen.getByRole("button", { name: "Find workflow branches" }));
const show = async () => {
  render(pane());
  expect(host.history).not.toHaveBeenCalled();
  find();
  return screen.findByRole("button", { name: /Write/ });
};
beforeEach(() => {
  vi.resetAllMocks();
  workflowFamilyPort.provide(readWorkflowFamily);
  Object.assign(host, {
    profile: "profile",
    account: "me",
    generation: 1,
    shown: true,
    space: "space",
    main: false,
  });
  host.store = {
    channels: {
      channel: {
        place: origin,
        loaded: true,
        referenceSession: { accountId: "me", generation: 1 },
        threads: rows,
      },
    },
    threads: { one: { place: origin, loaded: true, messages: [{ row: prompt }] } },
  };
  host.channels.mockResolvedValue({ conversations: [channel] });
  host.history.mockResolvedValue({ runs: [run] });
  host.messages.mockResolvedValue({ messages: [prompt] });
  host.list.mockResolvedValue({ threads: rows });
});
afterEach(() => {
  cleanup();
  useSideThread.getState().close();
});

it.each([
  [false, false],
  [false, true],
  [true, false],
  [true, true],
])("opens a verified sibling, main %s and alternate %s", async (main, alternate) => {
  host.main = main;
  const open = await show();
  expect(screen.getByText(/Needs review/)).toBeTruthy();
  expect(screen.queryByText(/Private/)).toBeNull();
  fireEvent.click(open, { ctrlKey: alternate, metaKey: alternate });
  if (main !== alternate) {
    await waitFor(() =>
      expect(host.routes).toHaveBeenCalledExactlyOnceWith(
        "space?conversation=channel&thread=two",
        true,
      ),
    );
    expect(useSideThread.getState().open).toBeNull();
  } else {
    await waitFor(() =>
      expect(useSideThread.getState().open).toEqual({
        kind: "thread",
        conversationId: "one",
        threadId: "two",
        frame: "frame",
      }),
    );
    expect(host.routes).not.toHaveBeenCalled();
    expect(useSideThread.getState().alternate).toBe(alternate);
  }
  expect(host.stop).not.toHaveBeenCalled();
  expect(host.history).toHaveBeenCalledTimes(2);
  expect(host.messages.mock.calls.every(([, , id]) => id === "one")).toBe(true);
});

it("revalidates the exact workflow step, lease and prompt after confirmation", async () => {
  await show();
  fireEvent.click(screen.getByRole("button", { name: "Stop current turn" }));
  expect(host.stop).not.toHaveBeenCalled();
  expect(await screen.findByText(/Queued steps and other branches/)).toBeTruthy();
  fireEvent.click(await screen.findByRole("button", { name: "Stop turn" }));
  await waitFor(() => expect(host.stop).toHaveBeenCalledExactlyOnceWith(origin, "prompt"));
  expect(host.messages).toHaveBeenCalledTimes(2);
  expect(host.list).toHaveBeenCalledTimes(2);
  expect(host.channels).toHaveBeenCalledTimes(2);
});

it.each([
  "profile",
  "generation",
  "account",
  "space",
  "prompt",
  "lease",
  "step",
  "edited",
  "move",
  "privacy",
])("refuses a changed %s after review", async (reason) => {
  await show();
  fireEvent.click(screen.getByRole("button", { name: "Stop current turn" }));
  const confirm = await screen.findByRole("button", { name: "Stop turn" });
  switch (reason) {
    case "profile":
      host.profile = "other";
      break;
    case "generation":
      host.generation++;
      break;
    case "account":
      host.account = "other";
      break;
    case "space":
      host.space = "other";
      break;
    case "lease":
      host.list.mockResolvedValue({ threads: [{ ...rows[0], lease_user_id: "other" }, rows[1]] });
      break;
    case "prompt":
      host.list.mockResolvedValue({ threads: [{ ...rows[0], run_message_id: "next" }, rows[1]] });
      break;
    case "edited":
      host.messages.mockResolvedValue({ messages: [{ ...prompt, edited_at: "now" }] });
      break;
    case "move":
      host.messages.mockResolvedValue({ messages: [prompt, { kind: "move", seq: 3 }] });
      break;
    case "step":
      host.history.mockResolvedValue({
        runs: [{ ...run, steps: [{ ...run.steps[0], id: "other" }, run.steps[1]] }],
      });
      break;
    case "privacy":
      host.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
      break;
  }
  fireEvent.click(confirm);
  expect(await screen.findByText(/turn could not be verified/)).toBeTruthy();
  expect(host.stop).not.toHaveBeenCalled();
});

it.each(["owner", "thread", "ambiguous", "channel", "space"])(
  "ignores a mismatched %s in the Space history",
  async (reason) => {
    const wrong = { ...run };
    if (reason === "owner") wrong.created_by = "someone";
    if (reason === "channel") wrong.channel_id = "other";
    if (reason === "space") wrong.space_id = "other";
    if (reason === "thread")
      wrong.steps = [wrong.steps[0], { ...wrong.steps[1], thread_id: "one" }];
    host.history.mockResolvedValue({
      runs: reason === "ambiguous" ? [wrong, { ...wrong, id: "other" }] : [wrong],
    });
    render(pane());
    find();
    expect(await screen.findByText(/No match/)).toBeTruthy();
    expect(host.list).not.toHaveBeenCalled();
    expect(host.messages).not.toHaveBeenCalled();
  },
);

it("stops history pagination on an account switch and clears the stale response", async () => {
  host.history.mockImplementationOnce(async () => {
    host.generation++;
    return { runs: [run], before: "run" };
  });
  render(pane());
  find();
  expect(await screen.findByText(/Couldn’t verify/)).toBeTruthy();
  expect(host.history).toHaveBeenCalledTimes(1);
  expect(host.list).not.toHaveBeenCalled();
});

it("drops a sibling lookup when its frame disappears", async () => {
  const open = await show();
  let resolve!: (v: unknown) => void;
  host.history.mockImplementationOnce(
    () =>
      new Promise((done) => {
        resolve = done;
      }),
  );
  fireEvent.click(open);
  await waitFor(() => expect(host.history).toHaveBeenCalledTimes(2));
  cleanup();
  expect(host.history.mock.calls[1][1].signal.aborted).toBe(true);
  resolve({ runs: [run] });
  await Promise.resolve();
  expect(host.list).toHaveBeenCalledTimes(1);
  expect(host.routes).not.toHaveBeenCalled();
  expect(useSideThread.getState().open).toBeNull();
});
