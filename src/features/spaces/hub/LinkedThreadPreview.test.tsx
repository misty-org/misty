import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  linkedThreadFor,
  linkedThreadLink,
  linkedThreadPath,
} from "@/shared/lib/linked_thread_route";
import { openRouteEvent } from "@/shared/lib/open_route";
import { detectShortcutPlatform, dispatchShortcutEvent } from "@/features/shortcuts";
import { WorkbenchThreadsPage } from "./WorkbenchThreadsPage";

const host = vi.hoisted(() => ({
  request: vi.fn(),
  index: vi.fn(),
  navigate: vi.fn(),
  copy: vi.fn(),
  opened: vi.fn(),
  account: "alice",
  profile: "desktop",
  space: "Team",
  generation: 1,
  transitioning: false,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  isAPISessionTransitioning: () => host.transitioning,
  isAPISignedOut: () => false,
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  currentProfile: () => ({ id: host.profile }),
  spaceWindow: () => ({ spaceId: host.space }),
}));
vi.mock("./thread_archive", () => ({
  useArchiveScope: () => ({
    account: host.account,
    spaceId: host.space,
    key: JSON.stringify([host.account, host.profile, host.space]),
    personal: false,
  }),
  usePersonalArchive: () => ({}),
  useArchiveActions: () => ({ busy: () => false }),
  archiveUnavailable: () => undefined,
}));
vi.mock("./share_links", () => ({ copyShareLink: host.copy }));
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: host.index }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      spaceRequest: host.request,
      chatPath: (space: string, query: URLSearchParams) => `/spaces/${space}/social/misty?${query}`,
    }),
  },
}));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/channel-threads/thread_api")),
  ...(await import("@/features/agents/channel-threads/thread_route")),
  ...(await import("@/features/agents/channel-threads/thread_moves")),
  ...(await import("@/features/agents/channel-threads/thread_events")),
  ...(await import("@/features/agents/conversations/view/conversation_turns")),
  AgentAvatar: () => null,
  useAgentAccountId: () => host.account,
  useSpaceAgents: () => [],
  usePersonalAgentsStore: (pick: (s: { accountId: string }) => unknown) =>
    pick({ accountId: host.account }),
}));

const ids = { spaceId: "Team", channelId: "Agent:channel", threadId: "agent_thread_A" };
const thread = {
  space_id: ids.spaceId,
  conversation_id: ids.channelId,
  id: ids.threadId,
  title: "Sample thread",
  last_activity_at: "2026-12-15T08:00:00Z",
};
const list = { threads: [thread] };
const path = "/spaces/Team/conversations/Agent%3Achannel/agent-threads";
const messagesPath = path + "/agent_thread_A/messages?limit=50";
const index = "/spaces/Team/agent-threads";
const message = (seq: number, kind = "person", body: unknown = { text: "Message " + seq }) => ({
  id: "m" + seq,
  seq,
  kind,
  body,
  thread_id: ids.threadId,
  sender_user_id: "alice",
  created_at: "2026-12-15T08:00:00Z",
});
const page = { messages: [message(1)] };
const view = (route: string) => (
  <WorkbenchThreadsPage spaceId={ids.spaceId} route={route} onNavigate={host.navigate} />
);
const button = (name: string) => screen.getByRole("button", { name });
let route: string;
beforeEach(async () => {
  vi.resetAllMocks();
  Object.assign(host, {
    account: "alice",
    profile: "desktop",
    space: ids.spaceId,
    generation: 1,
    transitioning: false,
  });
  route = linkedThreadPath(await linkedThreadFor("alice", ids));
  window.addEventListener(openRouteEvent, host.opened);
});
afterEach(() => {
  cleanup();
  window.removeEventListener(openRouteEvent, host.opened);
});

it("previews an explicit selection without navigating to the active conversation or sending anything", async () => {
  host.index.mockResolvedValue(list);
  const { rerender } = render(view(index));
  const menu = await screen.findByRole("button", { name: "Actions for Sample thread" });
  fireEvent.keyDown(menu, { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Preview thread" }));
  await waitFor(() => expect(host.navigate).toHaveBeenCalledWith(route));
  expect(host.request).not.toHaveBeenCalled();
  host.request.mockResolvedValueOnce(list).mockResolvedValueOnce(page);
  rerender(view(route));
  await screen.findByText("Message 1");
  expect(screen.getByText("Read only")).toBeTruthy();
  expect(screen.queryByRole("textbox")).toBeNull();
  expect(host.opened).not.toHaveBeenCalled();
  const preview = linkedThreadLink(await linkedThreadFor("alice", ids));
  fireEvent.click(button("Copy preview link for this account"));
  expect(host.copy).toHaveBeenCalledWith(preview, "Preview link");
  expect(preview).not.toContain("alice");
  expect(host.request.mock.calls.map(([url]) => url)).toEqual([path, messagesPath]);
  for (const [, init] of host.request.mock.calls) {
    expect(init).toMatchObject({
      signal: expect.any(AbortSignal),
      method: "GET",
      cache: "no-store",
    });
    expect(init.onCached).toBeUndefined();
    expect(init.body).toBeUndefined();
  }
  fireEvent.click(button("Back to threads"));
  expect(host.navigate).toHaveBeenLastCalledWith(index);
});

it("projects text only, hiding tools, ledgers, trusted context, discarded branches and all actions", async () => {
  host.request.mockResolvedValueOnce(list).mockResolvedValueOnce({
    messages: [
      message(7, "comment", { text: "Guest note", guest_link_id: "secret" }),
      message(6, "comment", { text: "MCP note", via_mcp_client: "secret" }),
      message(5, "agent", {
        v: 2,
        message: { content: "Answer<!--misty-ledger:secret-->", reasoning: "secret" },
        items: [{ body: "secret" }],
      }),
      { ...message(4, "move", { text: "secret" }), to_turn_nonce: "a" },
      { ...message(3, "agent", { message: { content: "secret" } }), turn_nonce: "b" },
      { ...message(2, "agent", { message: { content: "First reply" } }), turn_nonce: "a" },
      message(1, "person", {
        text: "User request:\nhttps://invalid.test\n\nTrusted context envelope.\nsecret",
      }),
    ],
  });
  render(view(route));
  await screen.findByText("Answer");
  expect(screen.getByText("First reply")).toBeTruthy();
  expect(screen.getByText("https://invalid.test")).toBeTruthy();
  expect(screen.getByText("Connected agent")).toBeTruthy();
  expect(screen.getByText("Guest")).toBeTruthy();
  expect(screen.getAllByText("You")).toHaveLength(1);
  expect(screen.queryByText(/secret/)).toBeNull();
  expect(screen.queryByRole("link")).toBeNull();
  expect(host.index).not.toHaveBeenCalled();
  expect(host.opened).not.toHaveBeenCalled();
});

it("loads earlier history in order, handles duplicates, then rechecks access before opening the exact original", async () => {
  host.request
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce({ messages: Array.from({ length: 50 }, (_, i) => message(52 - i)) })
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce({ messages: [message(2), message(2), message(1)] })
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce({ messages: [message(52)] });
  render(view(route));
  fireEvent.click(await screen.findByRole("button", { name: "Load earlier messages" }));
  await screen.findByText("Message 1");
  expect(screen.getAllByText(/^Message \d+$/).map((el) => el.textContent)).toEqual(
    Array.from({ length: 52 }, (_, i) => "Message " + (i + 1)),
  );
  expect(screen.queryByRole("button", { name: "Load earlier messages" })).toBeNull();
  expect(host.request.mock.calls[3][0]).toBe(messagesPath + "&before=3");
  fireEvent.click(button("Open original thread"));
  await waitFor(() => expect(host.opened).toHaveBeenCalledOnce());
  expect(host.opened.mock.calls[0][0].detail).toEqual({
    route: "/spaces/Team/social/misty?conversation=Agent%3Achannel&thread=agent_thread_A",
    newTab: true,
  });
  expect(host.request.mock.calls.slice(4).map(([url]) => url)).toEqual([path, messagesPath]);
});

it("rejects cross-account, cross-Space, replaced thread and connect parameters before network access", async () => {
  const wrong = linkedThreadPath(await linkedThreadFor("bob", ids));
  const { rerender } = render(view(wrong));
  await screen.findByText("Preview unavailable");
  for (const invalid of [
    route.replace("Team", "Elsewhere"),
    route + "&connect=1",
    route.replace("agent_thread_A", "agent_thread_B"),
    route + "&linked=other",
  ]) {
    rerender(view(invalid));
    await screen.findByText("Preview unavailable");
  }
  expect(host.index).not.toHaveBeenCalled();
  expect(host.request).not.toHaveBeenCalled();
});

it.each([{ space_id: "another" }, { conversation_id: "other" }, { id: "another" }])(
  "requires an exact authorized thread %o",
  async (mismatch) => {
    host.request.mockResolvedValueOnce({ threads: [{ ...thread, ...mismatch }] });
    render(view(route));
    await screen.findByText("Preview unavailable");
    expect(host.request).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Sample thread")).toBeNull();
  },
);

it("rejects mixed history and discards the authorized title, supports retry and fails closed on revoked open", async () => {
  host.request
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce({ messages: [message(1), { ...message(2), thread_id: "other" }] })
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce(page)
    .mockResolvedValueOnce(list)
    .mockRejectedValueOnce({ status: 403 });
  render(view(route));
  await screen.findByText("Preview unavailable");
  expect(screen.queryByText("Message 1")).toBeNull();
  expect(screen.queryByText("Sample thread")).toBeNull();
  fireEvent.click(button("Retry"));
  await screen.findByText("Message 1");
  fireEvent.click(button("Open original thread"));
  await screen.findByText("Preview unavailable");
  expect(screen.queryByText("Message 1")).toBeNull();
  expect(host.opened).not.toHaveBeenCalled();
});

it("drops the display and aborts an in-flight open when access is revoked, ignoring a late server reply", async () => {
  let finish!: (value: unknown) => void;
  host.request
    .mockResolvedValueOnce(list)
    .mockResolvedValueOnce(page)
    .mockResolvedValueOnce(list)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
  render(view(route));
  await screen.findByText("Message 1");
  fireEvent.click(button("Open original thread"));
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(4));
  const signal = host.request.mock.calls[3][1].signal;
  const remove = (space_id: string) =>
    window.dispatchEvent(
      new CustomEvent("misty:agent-thread-event", {
        detail: {
          type: "agent_thread.updated",
          space_id,
          payload: {
            conversation_id: ids.channelId,
            thread_id: ids.threadId,
            removed_user_ids: ["alice"],
          },
        },
      }),
    );
  act(() => {
    remove("Elsewhere");
  });
  expect(signal.aborted).toBe(false);
  act(() => {
    remove(ids.spaceId);
  });
  expect(signal.aborted).toBe(true);
  expect(screen.queryByText("Message 1")).toBeNull();
  await act(async () => {
    finish(page);
  });
  expect(host.opened).not.toHaveBeenCalled();
  expect(screen.queryByText("Message 1")).toBeNull();
});

it.each([
  { profile: "new" },
  { generation: 2 },
  { account: "bob" },
  { space: "elsewhere" },
  { transitioning: true },
])("checks the original identity again after the final read %o", async (change) => {
  let finish!: (value: unknown) => void;
  host.request.mockResolvedValueOnce(list).mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  render(view(route));
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(2));
  Object.assign(host, change);
  await act(async () => {
    finish(page);
  });
  expect(screen.queryByText("Message 1")).toBeNull();
  expect(screen.queryByText("Sample thread")).toBeNull();
});

it("aborts the original request as soon as the account changes and never reopens it on the new account", async () => {
  host.request.mockImplementationOnce(() => new Promise(() => {}));
  const { rerender } = render(view(route));
  await waitFor(() => expect(host.request).toHaveBeenCalledTimes(1));
  const signal = host.request.mock.calls[0][1].signal;
  host.account = "bob";
  rerender(view(route));
  expect(signal.aborted).toBe(true);
  await screen.findByText("Preview unavailable");
  expect(host.request).toHaveBeenCalledOnce();
});

it("reviews only loaded attention items, reauthorizes each step, and never submits an answer", async () => {
  const ask = { ...thread, agent_id: "bot", run_state: "input", title: "Explain the chart" };
  const approval = {
    ...thread,
    agent_id: "bot",
    id: "agent_B",
    run_state: "approval",
    title: "Review access",
  };
  const hidden = { ...approval, id: "other-space", space_id: "elsewhere", title: "Do not show" };
  host.index.mockResolvedValue({ threads: [ask, approval, hidden] });
  host.request.mockImplementation(async (url: string) => {
    if (url === path) return { threads: [ask, approval] };
    if (url === messagesPath) return page;
    if (url === path + "/agent_B/messages?limit=50")
      return { messages: [{ ...message(2), thread_id: "agent_B" }] };
    throw Error("Unexpected request");
  });
  const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
  window.addEventListener("keydown", dispatch, true);
  try {
    render(view(index));
    fireEvent.click(await screen.findByRole("button", { name: /Review agent items/ }));
    expect(screen.queryByText("Do not show")).toBeNull();
    fireEvent.click(await screen.findByRole("button", { name: /Review access.*Approval/ }));
    await screen.findByText("Message 2");
    expect(screen.getByRole("group", { name: "Item 1 of 2" })).toBeDefined();
    const mac = detectShortcutPlatform() === "macos";
    const arrow = (key: string, extra: KeyboardEventInit = {}) =>
      fireEvent.keyDown(document.activeElement!, {
        key,
        code: key,
        metaKey: mac,
        ctrlKey: !mac,
        altKey: true,
        ...extra,
      });
    arrow("ArrowDown", { repeat: true });
    arrow("ArrowDown", { isComposing: true });
    expect(screen.getByText("Message 2")).toBeDefined();
    arrow("ArrowDown");
    await screen.findByText("Message 1");
    expect(screen.getByRole("group", { name: "Item 2 of 2" })).toBeDefined();
    arrow("ArrowUp");
    await screen.findByText("Message 2");
    if (mac) arrow("[", { altKey: false, code: "BracketLeft" });
    else arrow("ArrowLeft", { ctrlKey: false });
    await screen.findByLabelText("Search agent items");
    expect(host.opened).not.toHaveBeenCalled();
    expect(
      host.request.mock.calls.every(([, input]) => !input?.method || input.method === "GET"),
    ).toBe(true);
  } finally {
    window.removeEventListener("keydown", dispatch, true);
  }
});
