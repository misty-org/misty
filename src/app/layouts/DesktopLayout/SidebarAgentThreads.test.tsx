import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import type { SidebarChat } from "./sidebar_types";

const agentsAPI = vi.hoisted(() => ({
  forkChat: vi.fn((): string | null => "forked"),
  setChatsArchived: vi.fn(),
  setChatsPinned: vi.fn(),
  renameConversation: vi.fn(),
  deleteConversation: vi.fn(async () => undefined),
  others: [] as { id: string; title: string; owner_name: string; state?: string }[],
  projectChats: null as Record<string, string> | null,
  loadProjectChats: vi.fn(async () => undefined),
}));

vi.mock("@/features/agents", () => ({
  AgentAvatar: () => <span />,
  forkChat: agentsAPI.forkChat,
  isChatUnread: (chat: { markedUnread?: boolean }) => Boolean(chat.markedUnread),
  setChatsArchived: agentsAPI.setChatsArchived,
  setChatsPinned: agentsAPI.setChatsPinned,
  useChatFolders: Object.assign(
    (select: (state: { projectChats: Record<string, string> | null }) => unknown) =>
      select({ projectChats: agentsAPI.projectChats }),
    { getState: () => ({ loadProjectChats: agentsAPI.loadProjectChats }) },
  ),
  useMistyStore: (select: (state: Record<string, unknown>) => unknown) =>
    select({
      renameConversation: agentsAPI.renameConversation,
      deleteConversation: agentsAPI.deleteConversation,
    }),
  useOthersThreads: () => ({ others: agentsAPI.others }),
}));

const { SidebarAgentThreads } = await import("./SidebarAgentThreads");

const scout = { id: "scout", name: "Scout", enabled: true };
const quill = { id: "quill", name: "Quill", enabled: true };
const hidden = { id: "sys", name: "System", enabled: true, system_managed: true };

function chat(id: string, extra: Partial<SidebarChat> = {}): SidebarChat {
  return { id, title: `Thread ${id}`, updatedAt: "2026-11-30", agentId: "scout", ...extra };
}

function show(
  props: Partial<{
    chats: SidebarChat[];
    statuses: Record<string, string>;
    here: { agent: string | null; conversation: string | null; thread: string | null };
    tabbed: string[];
    close: boolean;
    children: string;
  }> = {},
) {
  const handlers = {
    onOpen: vi.fn(),
    onNewThread: vi.fn(),
    onOpenThread: vi.fn(),
    onOpenShared: vi.fn(),
    onClose: vi.fn(),
  };
  render(
    <TooltipProvider>
      <SidebarAgentThreads
        agents={[scout, quill, hidden] as never}
        chats={props.chats ?? []}
        statuses={(props.statuses ?? {}) as never}
        here={props.here ?? { agent: null, conversation: null, thread: null }}
        tabbed={props.tabbed}
        spaceId="space-1"
        accountId="me"
        onOpen={handlers.onOpen}
        onNewThread={handlers.onNewThread}
        onOpenThread={handlers.onOpenThread}
        onOpenShared={handlers.onOpenShared}
        onClose={props.close ? handlers.onClose : undefined}
      >
        {props.children}
      </SidebarAgentThreads>
    </TooltipProvider>,
  );
  return handlers;
}

const row = (name: string | RegExp) => screen.getByRole("button", { name });

function openActions(threadName: string | RegExp) {
  const container = screen.getAllByRole("button", { name: threadName })[0]!.parentElement!;
  const trigger = within(container).getByRole("button", { name: "Thread actions" });
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
  return screen.getByRole("menu");
}

beforeEach(() => {
  for (const fn of Object.values(agentsAPI)) if (typeof fn === "function") fn.mockClear?.();
  agentsAPI.forkChat.mockReturnValue("forked");
  agentsAPI.others = [];
  agentsAPI.projectChats = {};
});
afterEach(cleanup);

describe("agents in the sidebar", () => {
  it("lists the person's agents, leaving out system ones", () => {
    show();
    expect(row(/Scout/)).toBeTruthy();
    expect(row(/Quill/)).toBeTruthy();
    expect(screen.queryByText("System")).toBeNull();
  });

  it("shows what the sidebar's children say instead, when given", () => {
    show({ children: "Nothing here" });
    expect(screen.getByText("Nothing here")).toBeTruthy();
    expect(screen.queryByText("Scout")).toBeNull();
  });

  it("marks an agent waiting on the person, or working", () => {
    show({
      chats: [chat("a"), chat("b", { agentId: "quill" })],
      statuses: { a: "needs-you", b: "working" },
    });
    expect(screen.getAllByLabelText("Needs you").length).toBe(1);
    expect(screen.getAllByLabelText("Working").length).toBe(1);
  });

  it("opens an agent, starts a new thread and closes its conversation", () => {
    const handlers = show({ close: true });
    fireEvent.click(row(/Scout/));
    expect(handlers.onOpen).toHaveBeenCalledWith(scout);
    fireEvent.click(screen.getAllByRole("button", { name: "New thread" })[0]!);
    expect(handlers.onNewThread).toHaveBeenCalledWith(scout);
    fireEvent.click(screen.getAllByRole("button", { name: "Close conversation" })[1]!);
    expect(handlers.onClose).toHaveBeenCalledWith(quill);
  });

  it("closes a conversation from the agent's right-click menu", async () => {
    const handlers = show({ close: true });
    fireEvent.contextMenu(row(/Scout/));
    const item = await screen.findByRole("menuitem", { name: /Close conversation/ });
    fireEvent.click(item);
    expect(handlers.onClose).toHaveBeenCalledWith(scout);
  });
});

describe("an agent's threads", () => {
  const here = { agent: "scout", conversation: "a", thread: null };

  it("lists the open agent's threads, pinned first, and opens one", () => {
    const handlers = show({
      here,
      chats: [chat("a"), chat("b", { pinnedAt: "2026-11-29" }), chat("c", { markedUnread: true })],
    });
    expect(screen.getByText("Pinned")).toBeTruthy();
    fireEvent.click(row("Thread b"));
    expect(handlers.onOpenThread).toHaveBeenCalledWith(scout, "b");
  });

  it("groups threads by their project's folder and loads which chats are in projects", () => {
    agentsAPI.projectChats = null;
    show({ here, chats: [chat("a")] });
    expect(agentsAPI.loadProjectChats).toHaveBeenCalled();
    cleanup();
    agentsAPI.projectChats = { b: "/Users/me/code/harbor/" };
    show({ here, chats: [chat("a"), chat("b")] });
    expect(screen.getByText("harbor")).toBeTruthy();
  });

  it("shows five threads, then all of them", () => {
    show({ here, chats: ["a", "b", "c", "d", "e", "f", "g"].map((id) => chat(id)) });
    expect(screen.queryByText("Thread g")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Show all/ }));
    expect(screen.getByText("Thread g")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Show fewer/ }));
    expect(screen.queryByText("Thread g")).toBeNull();
  });

  it("lists other people's threads with this agent and opens them", () => {
    agentsAPI.others = [
      { id: "t1", title: "Their plan", owner_name: "Ana", state: "working" },
      { id: "t2", title: "", owner_name: "Bo", state: "needs-you" },
    ];
    const handlers = show({ here: { agent: "scout", conversation: null, thread: "t1" } });
    fireEvent.click(row(/Their plan/));
    expect(handlers.onOpenShared).toHaveBeenCalledWith(scout, "t1");
    expect(screen.getByText("Thread")).toBeTruthy();
  });

  it("folds archived threads away until asked and unarchives one", () => {
    show({ here, chats: [chat("a"), chat("old", { archivedAt: "2026-11-01" })] });
    expect(screen.queryByText("Thread old")).toBeNull();
    fireEvent.click(screen.getByText("1 archived"));
    const menu = openActions("Thread old");
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Unarchive/ }));
    expect(agentsAPI.setChatsArchived).toHaveBeenCalledWith(["old"], false);
  });

  it("pins, forks, archives and renames a thread from its menu", async () => {
    const handlers = show({ here, chats: [chat("a"), chat("b")] });
    fireEvent.click(within(openActions("Thread b")).getByRole("menuitem", { name: /^Pin/ }));
    expect(agentsAPI.setChatsPinned).toHaveBeenCalledWith(["b"], true);
    fireEvent.click(within(openActions("Thread b")).getByRole("menuitem", { name: /Fork/ }));
    expect(handlers.onOpenThread).toHaveBeenCalledWith(scout, "forked");
    fireEvent.click(within(openActions("Thread b")).getByRole("menuitem", { name: /^Archive/ }));
    expect(agentsAPI.setChatsArchived).toHaveBeenCalledWith(["b"], true);
    fireEvent.click(within(openActions("Thread b")).getByRole("menuitem", { name: /Rename/ }));
    const dialog = await screen.findByRole("dialog");
    const field = within(dialog).getByRole("textbox");
    fireEvent.change(field, { target: { value: "Better name" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await act(async () => undefined);
    expect(agentsAPI.renameConversation).toHaveBeenCalledWith("b", "Better name");
  });

  it("unpins a pinned thread", () => {
    show({ here, chats: [chat("a", { pinnedAt: "2026-11-29" })] });
    fireEvent.click(within(openActions("Thread a")).getByRole("menuitem", { name: /Unpin/ }));
    expect(agentsAPI.setChatsPinned).toHaveBeenCalledWith(["a"], false);
  });

  it("asks before deleting the open thread, then goes back to the agent", async () => {
    const handlers = show({ here, chats: [chat("a"), chat("b")] });
    fireEvent.click(within(openActions("Thread a")).getByRole("menuitem", { name: /Delete/ }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.textContent).toContain('Delete "Thread a"?');
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await act(async () => undefined);
    expect(agentsAPI.deleteConversation).toHaveBeenCalledWith("a");
    expect(handlers.onOpen).toHaveBeenCalledWith(scout);
  });

  it("picks several threads with the keyboard's modifiers and acts on them together", async () => {
    show({
      here: { agent: "scout", conversation: null, thread: null },
      chats: [chat("a"), chat("b"), chat("c")],
    });
    fireEvent.click(row("Thread a"), { metaKey: true });
    fireEvent.click(row("Thread c"), { shiftKey: true });
    const menu = openActions("Thread b");
    expect(within(menu).getByRole("menuitem", { name: /Pin 3 threads/ })).toBeTruthy();
    expect(within(menu).queryByRole("menuitem", { name: /Fork/ })).toBeNull();
    fireEvent.click(within(menu).getByRole("menuitem", { name: /Delete 3 threads/ }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.textContent).toContain("Delete 3 threads?");
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await act(async () => undefined);
    expect(agentsAPI.deleteConversation).toHaveBeenCalledTimes(3);
  });

  it("drops a pick when pressed again and clears picks on Escape", () => {
    show({
      here: { agent: "scout", conversation: "a", thread: null },
      chats: [chat("a"), chat("b")],
      tabbed: ["quill"],
    });
    fireEvent.click(row("Thread b"), { ctrlKey: true });
    fireEvent.click(row("Thread b"), { ctrlKey: true });
    fireEvent.keyDown(row("Thread a"), { key: "Escape" });
    const menu = openActions("Thread b");
    expect(within(menu).getByRole("menuitem", { name: /^Pin$/ })).toBeTruthy();
  });

  it("keeps a working thread from being forked, archived or deleted", () => {
    show({ here, chats: [chat("a")], statuses: { a: "working" } });
    const menu = openActions(/^Thread a/);
    for (const name of [/Fork/, /^Archive/, /Delete/])
      expect(within(menu).getByRole("menuitem", { name }).getAttribute("aria-disabled")).toBe(
        "true",
      );
  });
});
