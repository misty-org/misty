import { createRef } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { AgentProfile } from "@/shared/schemas";
import {
  SideChatAccess,
  sideScope,
  stageSideQuote,
  useSideDrafts,
} from "@/features/agents/conversations/view/side_chat_drafts";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";
import SideChatPane from "./SideChatPane";

const world = vi.hoisted(() => ({
  session: 1,
  prompt: "active",
  local: "",
  owner: "me",
  open: vi.fn(),
  tasks: vi.fn(),
  stop: vi.fn(),
  account: "me",
  create: vi.fn(),
  send: vi.fn(),
  channels: vi.fn(),
  origin: {
    spaceId: "space",
    channelId: "channel",
    projectId: "",
    agentId: "agent",
    threadId: "original",
  },
}));
vi.mock("@/features/agents/context-panel/side_panel_store", () => ({
  useSidePanel: { getState: () => ({ open: world.tasks }) },
}));
vi.mock("@/api/client/session", () => ({
  readAPISessionGeneration: () => world.session,
  readAPIAccountId: () => world.account,
  isAPISessionTransitioning: () => false,
  isAPISignedOut: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewShown: () => true,
  currentProfile: () => ({ id: "profile" }),
  currentWindowId: () => "window",
  spaceWindow: () => ({ spaceId: "space" }),
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: world.open }));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => world.account,
  useAgentAccountId: () => world.account,
}));
vi.mock("@/features/agents/conversations/view/AgentComposeNotices", () => ({
  AgentReplyTarget: ({ reply, cancel }: { reply: string; cancel(): void }) => (
    <button onClick={cancel} type="button">
      {reply}
    </button>
  ),
}));
vi.mock("@/features/agents/channel-threads/AgentThreadConversation", () => ({
  AgentThreadConversation: ({ composer }: { composer(): React.ReactNode }) => <>{composer()}</>,
}));
vi.mock("@/features/agents/channel-threads/thread_actions", () => ({ createThread: world.create }));
vi.mock("@/features/agents/channel-threads/thread_runner", () => ({
  sendThreadMessage: world.send,
  runningPromptId: () => world.local || undefined,
  stopThreadTurn: world.stop,
}));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  useThreadStore: Object.assign(() => ({ loaded: true }), {
    getState: () => ({
      threads: {},
      channels: {
        channel: {
          loaded: true,
          place: world.origin,
          referenceSession: { accountId: "me", generation: 1 },
          threads: ["original", "previous", "new"].map((id) => ({
            id,
            main: false,
            maker_user_id: "me",
            space_id: "space",
            conversation_id: "channel",
            lease_user_id: world.owner,
            run_sender_user_id: world.owner,
            run_message_id: id === "original" ? "parent" : world.prompt,
          })),
        },
      },
    }),
  }),
  findThreadPlace: (threadId: string) => ({ ...world.origin, threadId }),
}));
vi.mock("@/features/agents/channel-threads/channel_hosting", () => ({
  useChannelDevicesStore: {
    getState: () => ({ pickedByChannel: { channel: "local-mac" }, byChannel: {} }),
  },
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      conversations: world.channels,
      chatPath: (space: string, params: URLSearchParams) => space + "?" + params,
    }),
  },
}));
const target = { origin: world.origin, account: "me", single: true, writable: true };
const channel = {
  space_id: "space",
  id: "channel",
  kind: "agent",
  agent_id: "agent",
  created_by_user_id: "me",
  audience: "single",
  permissions: ["messages.write"],
  participants: [{ user_id: "me" }],
  readable: true,
};
const draft = () => useSideDrafts.getState().drafts[sideScope(target)];
function panel(access = target) {
  return (
    <SideChatAccess.Provider value={access}>
      <SideChatPane
        conversationId="original"
        agent={{ id: "agent", name: "Guide", enabled: true } as AgentProfile}
      />
    </SideChatAccess.Provider>
  );
}
const input = () => screen.getByRole("textbox", { name: "Message" }) as HTMLTextAreaElement;
const type = (value: string) => fireEvent.change(input(), { target: { value } });
const submit = () => fireEvent.keyDown(input(), { key: "Enter" });
beforeEach(() => {
  vi.resetAllMocks();
  world.session = 1;
  world.prompt = "active";
  world.local = "";
  world.owner = "me";
  world.account = "me";
  useSideDrafts.setState({ drafts: {} });
  useSideThread.getState().close();
  world.create.mockResolvedValue({
    id: "new",
    space_id: "space",
    conversation_id: "channel",
    main: false,
    open: true,
  });
  world.channels.mockResolvedValue({ conversations: [channel] });
  world.send.mockResolvedValue({});
});
afterEach(cleanup);
it("stages the excerpt without a request, focuses the question, and preserves the earlier side conversation", () => {
  useSideThread
    .getState()
    .show({ kind: "thread", conversationId: "original", threadId: "previous" });
  render(panel());
  type("previous draft");
  act(() => {
    stageSideQuote(target, "selected words");
  });
  expect(screen.getByText("selected words")).toBeTruthy();
  expect(document.activeElement).toBe(input());
  expect(input().value).toBe("");
  submit();
  expect(world.create).not.toHaveBeenCalled();
  expect(world.send).not.toHaveBeenCalled();
  expect(world.channels).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Back to previous side chat" }));
  expect(input().value).toBe("previous draft");
});
it("keeps a failed question and retries against the original side thread and nonce", async () => {
  stageSideQuote(target, "selected words");
  render(panel());
  type("explain");
  world.send.mockRejectedValueOnce(new Error("Offline"));
  submit();
  await waitFor(() => expect(draft()?.pending).toBe(false));
  expect(input().value).toBe("explain");
  expect(world.create).toHaveBeenCalledExactlyOnceWith(world.origin, {
    title: "Side chat",
    members: ["me"],
    open: false,
  });
  const nonce = world.send.mock.calls[0][3].nonce;
  submit();
  await waitFor(() => expect(world.send).toHaveBeenCalledTimes(2));
  expect(world.create).toHaveBeenCalledTimes(1);
  expect(world.send).toHaveBeenLastCalledWith(
    { ...world.origin, threadId: "new" },
    "agent",
    "> selected words\n\nexplain",
    { targetDeviceId: "local-mac", nonce },
  );
  expect(useSideThread.getState().open).toMatchObject({ kind: "thread", threadId: "new" });
  expect(draft()).toBeUndefined();
});
it("rechecks privacy before creation and before sending after creation", async () => {
  stageSideQuote(target, "private excerpt");
  render(panel());
  type("ask");
  const shared = { conversations: [{ ...channel, audience: "space" }] };
  world.channels.mockResolvedValueOnce(shared);
  submit();
  await waitFor(() => expect(draft()?.pending).toBe(false));
  expect(world.create).not.toHaveBeenCalled();
  world.channels.mockResolvedValueOnce({ conversations: [channel] }).mockResolvedValueOnce(shared);
  submit();
  await waitFor(() => expect(draft()?.pending).toBe(false));
  expect(world.create).toHaveBeenCalledTimes(1);
  expect(world.send).not.toHaveBeenCalled();
  expect(draft()?.quotes).toEqual(["private excerpt"]);
});
it("blocks submission after account change, and never carries the draft into a shared channel", async () => {
  stageSideQuote(target, "private excerpt");
  const { rerender } = render(panel());
  type("ask");
  world.channels.mockImplementationOnce(async () => {
    world.session++;
    return { conversations: [channel] };
  });
  submit();
  await waitFor(() => expect(draft()).toBeUndefined());
  expect(world.send).not.toHaveBeenCalled();
  expect(world.create).not.toHaveBeenCalled();
  const shared = { ...target, single: false };
  rerender(panel(shared));
  expect(screen.getByText(/People who can read/)).toBeTruthy();
  expect(input().value).toBe("");
  expect(stageSideQuote(shared, "no")).toBe(false);
  expect(stageSideQuote({ ...target, writable: false }, "no")).toBe(false);
});

function openSide() {
  useSideThread
    .getState()
    .show({ kind: "thread", conversationId: "original", threadId: "previous" });
  render(panel());
}

it.each(["local", "paired"])(
  "opens the sibling in main view and confirms the exact %s side turn",
  async (kind) => {
    if (kind === "local") {
      world.local = "local-active";
      world.prompt = "";
    }
    openSide();
    fireEvent.click(screen.getByRole("button", { name: "Open in main view" }));
    expect(world.open).toHaveBeenCalledExactlyOnceWith(
      "space?conversation=channel&thread=previous",
      true,
    );
    fireEvent.click(screen.getByRole("button", { name: "Stop side chat turn" }));
    expect(world.stop).not.toHaveBeenCalled();
    fireEvent.click(await screen.findByRole("button", { name: "Stop turn" }));
    await waitFor(() =>
      expect(world.stop).toHaveBeenCalledExactlyOnceWith(
        { ...world.origin, threadId: "previous" },
        kind === "local" ? "local-active" : "active",
      ),
    );
    expect(world.send).not.toHaveBeenCalled();
  },
);

it.each(["session", "prompt", "owner"])(
  "refuses a changed %s while confirming a side stop",
  async (reason) => {
    openSide();
    fireEvent.click(screen.getByRole("button", { name: "Stop side chat turn" }));
    const button = await screen.findByRole("button", { name: "Stop turn" });
    if (reason === "session") world.session++;
    if (reason === "prompt") world.prompt = "next";
    if (reason === "owner") world.owner = "someone";
    fireEvent.click(button);
    expect(await screen.findByText(/This turn changed/)).toBeTruthy();
    expect(world.stop).not.toHaveBeenCalled();
  },
);

it("never offers a stop on a foreign lease or a branch in another split", () => {
  world.owner = "someone";
  openSide();
  expect(screen.queryByRole("button", { name: "Stop side chat turn" })).toBeNull();
  act(() =>
    useSideThread
      .getState()
      .show({ kind: "thread", conversationId: "original", threadId: "previous", frame: "other" }),
  );
  expect(screen.queryByRole("button", { name: "Open in main view" })).toBeNull();
  expect(screen.queryByRole("textbox")).toBeNull();
});
it.each(["owner", "prompt"])("refuses conflicting local %s metadata", (reason) => {
  world.local = reason === "owner" ? "active" : "earlier";
  if (reason === "owner") world.owner = "other";
  openSide();
  expect(screen.queryByRole("button", { name: "Stop side chat turn" })).toBeNull();
});

it("retains the workflow frame after staging an unrelated excerpt and returning", () => {
  const branch = {
    kind: "thread",
    conversationId: "original",
    threadId: "previous",
    frame: "split",
  } as const;
  useSideThread.getState().show(branch);
  const parent = {
    conversationId: "original",
    scope: "split",
    transcript: createRef<HTMLDivElement>(),
  };
  render(<TaskParentContext.Provider value={parent}>{panel()}</TaskParentContext.Provider>);
  expect(screen.getByRole("button", { name: "Open in main view" })).toBeTruthy();
  act(() => {
    stageSideQuote(target, "A new question");
  });
  fireEvent.click(screen.getByRole("button", { name: "Back to previous side chat" }));
  expect(useSideThread.getState().open).toEqual(branch);
  expect(screen.getByText("Messages go to this private workflow branch.")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Back to tasks" }));
  expect(useSideThread.getState().open).toBeNull();
  expect(world.tasks).toHaveBeenCalledExactlyOnceWith("tasks");
  expect(world.send).not.toHaveBeenCalled();
});
