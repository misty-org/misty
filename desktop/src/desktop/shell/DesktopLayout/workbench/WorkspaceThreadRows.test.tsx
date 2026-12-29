import { beforeEach, expect, it, vi } from "vitest";
import type { MouseEvent } from "react";
import type { ResourceSession } from "@misty/ui";
import type { AgentSession } from "@/features/sessions";
import { buildWorkspaceThreadRows } from "./WorkspaceThreadRows";

const f = vi.hoisted(() => ({ chat: vi.fn(), terminal: vi.fn() }));
vi.mock("./open_listed_agent", () => ({
  openListedChat: f.chat,
  openListedTerminal: f.terminal,
}));
vi.mock("./workspaces/session_saving", () => ({ forgetSavedConversation: vi.fn() }));

const chat = (sessionId: string, agentName: string, terminal?: string): AgentSession => ({
  sessionId,
  account: "me",
  workspaceId: "ws",
  workspaceName: "Misty",
  checkoutId: "main",
  activeDeviceId: "local",
  ownerLeaseEpoch: 1,
  agentName,
  provider: "claude",
  model: "",
  status: "idle",
  statusDetail: "",
  archived: false,
  createdAt: 1,
  lastActivityAt: 1,
  bindings: terminal
    ? [
        {
          bindingId: terminal,
          sessionId,
          deviceId: "local",
          kind: "terminal_pty",
          ptyId: terminal,
          alive: true,
          updatedAt: 1,
        },
      ]
    : [],
});
const shell = (id: string, agent: string | null): ResourceSession => ({
  id,
  folder: "/repo",
  workspace: "repo",
  label: "Fix the build",
  agent,
  state: "working",
  binding: "bound",
});
const thread = { workspaceId: "ws", revision: 1, createdAt: "", updatedAt: "" };
const card = (sessions: ResourceSession[]) => ({ sessions, reveal: vi.fn() });
const rowsWith = (live: ReturnType<typeof card>) =>
  buildWorkspaceThreadRows({
    scope: "mine",
    workspaceId: "ws",
    workspaceName: "Misty",
    isGit: true,
    threads: [
      { ...thread, id: "main", name: "Main", isDefault: true },
      { ...thread, id: "other", name: "Other", isDefault: false },
    ],
    activeThreadId: "main",
    sessions: [chat("sess_1", "Chat"), chat("sess_2", "Older chat", "mode-terminal-agent-1")],
    card: live,
    threadBySession: {},
    elsewhere: new Map(),
    onOpen: vi.fn(),
    callbacks: { onNewThread: vi.fn(), onRenameThread: vi.fn(), onConfirmDelete: vi.fn() },
  });

beforeEach(() => vi.clearAllMocks());

it("lists an agent in a terminal once, for as long as it works there", () => {
  const titles = (sessions: ResourceSession[]) =>
    rowsWith(card(sessions)).flatMap((row) => (row.depth === 2 ? [row.title] : []));
  const chats = ["Chat", "Older chat"];
  expect(titles([shell("mode-terminal-1", "claude")])).toEqual([...chats, "Fix the build"]);
  // Its agent ended, a chat is held with it, and its terminal closed.
  expect(titles([shell("mode-terminal-1", null)])).toEqual(chats);
  expect(titles([shell("mode-terminal-agent-1", "claude")])).toEqual(chats);
  expect(titles([])).toEqual(chats);
});

it("opens that terminal, counts it in its thread, and offers nothing meant for a conversation", () => {
  const live = card([shell("mode-terminal-1", "claude")]);
  const rows = rowsWith(live);
  expect(rows[0]).toMatchObject({ title: "Main", count: 3, statusDot: "running" });
  const row = rows.find((item) => item.title === "Fix the build")!;
  expect(row.actions).toBeUndefined();
  row.onOpen({} as MouseEvent<HTMLButtonElement>);
  expect(f.terminal).toHaveBeenCalledExactlyOnceWith(live.sessions[0], live, expect.anything());
  expect(f.chat).not.toHaveBeenCalled();
});
