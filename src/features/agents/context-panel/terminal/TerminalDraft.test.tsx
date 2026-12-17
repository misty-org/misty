import type { Terminal } from "@xterm/xterm";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import {
  SideChatAccess,
  type SideChatTarget,
} from "@/features/agents/conversations/view/side_chat_drafts";
import {
  readMistyDraftAttachments,
  resetMistyDraftAttachments,
  updateMistyDraftAttachments,
} from "@/features/agents/conversations/composer/draft_attachments";
import { maxMistyTextBytes } from "@/features/agents/conversations/composer/misty_image_values";
import { TerminalContextMenu } from "./TerminalContextMenu";
import { TerminalDraft } from "./TerminalDraft";

const host = vi.hoisted(() => ({
  account: "owner",
  session: 1,
  space: "space",
  profile: "profile",
  shown: true,
  save: vi.fn(async (_owner: string, _type: string, _id: string, _old: null, _data: string) => {}),
}));
vi.mock("@/api/client/session", () => ({
  isAPISessionTransitioning: () => false,
  readAPISessionGeneration: () => host.session,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: host.profile }),
  currentWindowId: () => "window",
  spaceWindow: () => ({ spaceId: host.space }),
  useWorkspaceViewShown: () => host.shown,
  useProfileWindowStore: (select: (v: unknown) => unknown) =>
    select({ windowId: "window", profile: { id: host.profile } }),
  useSpaceWindowStore: (select: (v: unknown) => unknown) =>
    select({ identity: { spaceId: host.space } }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  useAgentAccountId: () => host.account,
  agentAccountId: () => host.account,
}));
vi.mock("@/features/agents/conversations/state/local_chats", () => ({
  localDocuments: { swap: host.save },
}));
vi.mock("@/features/agents/context-panel/files/files_api", () => ({ filesAPI: {} }));
vi.mock("./open_target", () => ({ resolveTerminalPath: () => null }));

const target: SideChatTarget = {
  account: "owner",
  single: true,
  writable: true,
  origin: {
    spaceId: "space",
    projectId: "project",
    agentId: "agent",
    channelId: "channel",
    threadId: "thread",
  },
};
const read = () => readMistyDraftAttachments("owner", "thread");
const initial = "\r\n  step\r\nsecret\r\n";

function mount(access: SideChatTarget | null = target, selection = initial) {
  const shell = {
    getSelection: vi.fn(() => selection),
    getSelectionPosition: vi.fn(() => ({ start: { x: 1, y: 11 }, end: { x: 0, y: 15 } })),
    clearSelection: vi.fn(),
    paste: vi.fn(),
    element: undefined as HTMLElement | undefined,
    focus: vi.fn(),
  };
  let current = shell;
  const tree = (destination: SideChatTarget | null) => (
    <SideChatAccess.Provider value={destination}>
      <TerminalDraft conversationId={destination?.origin.threadId ?? "thread"}>
        <TerminalContextMenu
          getTerminal={() => current as unknown as Terminal}
          cwd=""
          onCloseTab={vi.fn()}
        >
          <div>Shell</div>
        </TerminalContextMenu>
      </TerminalDraft>
    </SideChatAccess.Provider>
  );
  const view = render(tree(access));
  shell.element = screen.getByText("Shell");
  return {
    shell,
    update: (next: SideChatTarget | null) => view.rerender(tree(next)),
    replace: () => {
      current = { ...shell };
    },
  };
}
async function openMenu() {
  fireEvent.contextMenu(screen.getByText("Shell"));
  await screen.findByRole("menu");
  return screen.queryByRole("menuitem", { name: "Add to chat" });
}
async function preview() {
  fireEvent.click((await openMenu())!);
  return screen.findByRole("dialog", { name: "Add terminal selection to chat" });
}
const attach = () => fireEvent.click(screen.getByRole("button", { name: "Attach to draft" }));
beforeEach(() => {
  Object.assign(host, {
    account: "owner",
    session: 1,
    space: "space",
    profile: "profile",
    shown: true,
  });
  vi.clearAllMocks();
  vi.stubGlobal("URL", { createObjectURL: () => "blob:draft", revokeObjectURL: vi.fn() });
  vi.stubGlobal("fetch", vi.fn());
  resetMistyDraftAttachments("owner");
});
afterEach(() => {
  cleanup();
  resetMistyDraftAttachments("");
  vi.unstubAllGlobals();
});

it("previews physical row numbers, lets the person redact text, and attaches only the confirmed file locally", async () => {
  const { shell } = mount();
  await preview();
  const field = screen.getByRole("textbox", { name: "Terminal lines 13-15" });
  expect((field as HTMLTextAreaElement).value).toBe("  step\nsecret");
  expect(host.save).not.toHaveBeenCalled();
  expect(read()).toEqual([]);
  fireEvent.change(field, { target: { value: "  step\n<redacted>" } });
  fireEvent.keyDown(field, { key: "Enter", metaKey: true });
  expect(host.save).not.toHaveBeenCalled();
  attach();
  await waitFor(() => expect(read()[0]?.state).toBe("ready"));
  expect(read()[0]).toMatchObject({ name: "terminal-lines-13-15.txt", mimeType: "text/plain" });
  expect(host.save).toHaveBeenCalledTimes(1);
  const [owner, kind, id, , row] = host.save.mock.calls[0]!;
  expect([owner, kind, id]).toEqual(["owner", "attachment", read()[0]!.id]);
  const expected = "data:text/plain;base64," + btoa("  step\n<redacted>");
  expect(JSON.parse(row)).toMatchObject({ original_data_url: expected, data_url: expected });
  expect(shell.clearSelection).toHaveBeenCalledOnce();
  expect(shell.paste).not.toHaveBeenCalled();
  expect(fetch).not.toHaveBeenCalled();
  expect(readMistyDraftAttachments("owner", "other")).toEqual([]);
  await preview();
  attach();
  await waitFor(() => expect(read()[1]?.state).toBe("ready"));
  expect(read()[0]!.id).toBe(id);
  expect(read()[1]!.id).not.toBe(id);
});

it("returns focus to the original pane on cancel and keeps the selection and draft intact", async () => {
  const { shell } = mount();
  const dialog = await preview();
  fireEvent.keyDown(dialog, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(shell.focus).toHaveBeenCalledOnce());
  await preview();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  await waitFor(() => expect(shell.focus).toHaveBeenCalledTimes(2));
  expect(read()).toEqual([]);
  expect(host.save).not.toHaveBeenCalled();
  expect(shell.clearSelection).not.toHaveBeenCalled();
});

it.each([
  ["unbound shell", null],
  ["shared agent chat", { ...target, single: false }],
  ["read-only chat", { ...target, writable: false }],
  ["different account", { ...target, account: "someone" }],
  ["different Space", { ...target, origin: { ...target.origin, spaceId: "other" } }],
  ["missing thread", { ...target, origin: { ...target.origin, threadId: "" } }],
] as const)("offers no destination in a %s", async (_, access) => {
  mount(access);
  expect(await openMenu()).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Copy" })).toBeTruthy();
});

it("rejects a changed selection while the menu is open", async () => {
  const { shell } = mount();
  const add = await openMenu();
  shell.getSelection.mockReturnValue("different");
  fireEvent.click(add!);
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(host.save).not.toHaveBeenCalled();
});

it("excludes the next soft-wrapped row when the selection ends at column zero", async () => {
  const { shell } = mount(target, "one line");
  shell.getSelectionPosition.mockReturnValue({ start: { x: 0, y: 4 }, end: { x: 0, y: 5 } });
  await preview();
  expect(screen.getByRole("textbox", { name: "Terminal line 5" })).toBeTruthy();
});

it("keeps the reviewed snapshot and leaves a newer selection untouched", async () => {
  const { shell } = mount();
  await preview();
  shell.getSelection.mockReturnValue("new output");
  attach();
  await waitFor(() => expect(read()[0]?.state).toBe("ready"));
  const saved = JSON.parse(host.save.mock.calls[0]![4]);
  expect(saved.original_data_url).toBe("data:text/plain;base64," + btoa("  step\nsecret"));
  expect(shell.clearSelection).not.toHaveBeenCalled();
});

it("never rebinds a menu to a new destination and drops a hidden preview", async () => {
  const view = mount();
  await openMenu();
  view.update({ ...target, origin: { ...target.origin, threadId: "other" } });
  expect(screen.queryByRole("menuitem", { name: "Add to chat" })).toBeNull();
  fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
  view.update(target);
  await preview();
  host.shown = false;
  view.update(target);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(host.save).not.toHaveBeenCalled();
});

it("clears an open preview when changing thread or losing write permission", async () => {
  const view = mount();
  await preview();
  view.update({ ...target, origin: { ...target.origin, threadId: "other" } });
  expect(screen.queryByRole("dialog")).toBeNull();
  view.update(target);
  expect(screen.queryByRole("dialog")).toBeNull();
  await preview();
  view.update({ ...target, writable: false });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(host.save).not.toHaveBeenCalled();
});

it.each(["profile", "space", "account", "session", "terminal"])(
  "rejects confirmation after a %s switch",
  async (change) => {
    const view = mount();
    await preview();
    if (change === "terminal") view.replace();
    else if (change === "session") host.session++;
    else Object.assign(host, { [change]: "other" });
    attach();
    expect(read()).toEqual([]);
    expect(host.save).not.toHaveBeenCalled();
    expect(view.shell.clearSelection).not.toHaveBeenCalled();
  },
);

it("cancels a pending conversion before local persistence if the session changes", async () => {
  mount();
  await preview();
  attach();
  expect(read()[0]?.state).toBe("uploading");
  host.session++;
  await waitFor(() => expect(read()).toEqual([]));
  expect(host.save).not.toHaveBeenCalled();
});

it("keeps a full draft intact and refuses oversized or blank edits", async () => {
  mount();
  await preview();
  const field = screen.getByRole("textbox");
  const disabled = () =>
    (screen.getByRole("button", { name: "Attach to draft" }) as HTMLButtonElement).disabled;
  fireEvent.change(field, { target: { value: "  " } });
  expect(disabled()).toBe(true);
  fireEvent.change(field, { target: { value: "ø".repeat(maxMistyTextBytes / 2 + 1) } });
  expect(disabled()).toBe(true);
  fireEvent.change(field, { target: { value: "ok" } });
  expect(disabled()).toBe(false);
  act(() =>
    updateMistyDraftAttachments("owner", "thread", () =>
      Array(4).fill({ previewUrl: "blob:existing" }),
    ),
  );
  expect(disabled()).toBe(true);
  expect(host.save).not.toHaveBeenCalled();
});
