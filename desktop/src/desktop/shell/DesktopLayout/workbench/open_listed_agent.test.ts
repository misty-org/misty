import { beforeEach, expect, it, vi } from "vitest";
import type { ResourceSession } from "@misty/ui";
import { openListedChat, openListedTerminal } from "./open_listed_agent";

const f = vi.hoisted(() => ({ visit: vi.fn(), chat: vi.fn(), reveal: vi.fn() }));
vi.mock("@/desktop/shell/DesktopLayout/space_navigation", () => ({ openWorkPage: f.visit }));
vi.mock("./workspaces/catalog", () => ({ workspacePath: (_space: null, id: string) => "/" + id }));
vi.mock("./workspaces/workspace_session_view", () => ({ showWorkspaceSession: f.chat }));

const place = { scope: "mine", workspaceId: "ws", onOpen: vi.fn() };
const terminal = { id: "mode-terminal-1", agent: "claude" } as ResourceSession;

beforeEach(() => {
  vi.resetAllMocks();
});

it("opens the terminal an agent works in, and no chat", async () => {
  f.reveal.mockResolvedValue(true);
  await openListedTerminal(terminal, { reveal: f.reveal }, place);
  expect(f.reveal).toHaveBeenCalledExactlyOnceWith(terminal);
  expect(f.visit).toHaveBeenCalledExactlyOnceWith("/ws", place.onOpen);
  expect(f.chat).not.toHaveBeenCalled();
});

it("stays where it is when that terminal can't be shown", async () => {
  f.reveal.mockResolvedValue(false);
  await openListedTerminal(terminal, { reveal: f.reveal }, place);
  await openListedTerminal(terminal, undefined, place);
  expect(f.visit).not.toHaveBeenCalled();
});

it("opens a chat in its workspace", () => {
  const chat = { target: "sess_1", title: "Claude Code", provider: "claude" };
  openListedChat(chat, place);
  expect(f.chat).toHaveBeenCalledExactlyOnceWith("mine", "ws", chat);
  expect(f.visit).toHaveBeenCalledExactlyOnceWith("/ws", place.onOpen);
});
