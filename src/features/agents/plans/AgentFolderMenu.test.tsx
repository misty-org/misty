import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  tauri: true,
  confirm: vi.fn(),
  snapshot: vi.fn(),
  share: vi.fn(),
  allow: vi.fn(),
  stop: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => m.tauri }));
vi.mock("@/shared/lib/confirm_action", () => ({ confirmAction: m.confirm }));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  agentsDeviceSnapshot: m.snapshot,
  shareFolder: m.share,
  allowFolderChanges: m.allow,
  stopFolderChanges: m.stop,
}));
vi.mock("@/features/agents/shared-folders/use_conversation_folder", async () => {
  const { create } = await import("zustand");
  type State = {
    byConversation: Record<string, string | null>;
    draft: string | null;
    writes: Record<string, string>;
    draftWrites: string | null;
    chooseFolder(id: string | undefined, scope: string | null): void;
    setWritable(id: string | undefined, scope: string, on: boolean): void;
  };
  return {
    useConversationFolder: create<State>((set) => ({
      byConversation: {},
      draft: null,
      writes: {},
      draftWrites: null,
      chooseFolder: (id, scope) =>
        set((state) =>
          id ? { byConversation: { ...state.byConversation, [id]: scope } } : { draft: scope },
        ),
      setWritable: (id, scope, on) =>
        set((state) =>
          id
            ? { writes: on ? { ...state.writes, [id]: scope } : {} }
            : { draftWrites: on ? scope : null },
        ),
    })),
  };
});

import { NoticeViewport } from "@misty/ui";
import { ChatFolderMenu, shareFolderWarning } from "./AgentFolderMenu";
import { useConversationFolder } from "@/features/agents/shared-folders/use_conversation_folder";

const scopes = [
  { id: "s1", displayName: "Notes", available: true },
  { id: "s2", displayName: "Old drive", available: false },
];

function view(conversationId?: string) {
  return render(
    <>
      <ChatFolderMenu conversationId={conversationId} />
      <NoticeViewport />
    </>,
  );
}

async function openMenu() {
  const trigger = await screen.findByRole("button", { name: /Chat folder/ });
  fireEvent.pointerDown(trigger, { button: 0, pointerType: "mouse" });
}

beforeEach(() => {
  m.tauri = true;
  m.confirm.mockReset().mockResolvedValue(true);
  m.snapshot.mockReset().mockResolvedValue({ scopes });
  m.share.mockReset();
  m.allow.mockReset().mockResolvedValue(true);
  m.stop.mockReset().mockResolvedValue(undefined);
  useConversationFolder.setState({
    byConversation: {},
    draft: null,
    writes: {},
    draftWrites: null,
  });
});
afterEach(cleanup);

describe("ChatFolderMenu", () => {
  it("shows nothing outside the desktop app", () => {
    m.tauri = false;
    const { container } = render(<ChatFolderMenu conversationId="c1" />);
    expect(container.textContent).toBe("");
  });

  it("gives the chat a shared folder, with a folder that is away left unpickable", async () => {
    view("c1");
    expect(await screen.findByText("No folder")).toBeTruthy();
    await openMenu();
    const away = await screen.findByRole("menuitemradio", { name: /Old drive/ });
    expect(away.getAttribute("aria-disabled") ?? away.getAttribute("data-disabled")).not.toBeNull();
    fireEvent.click(screen.getByRole("menuitemradio", { name: "Notes" }));
    expect(useConversationFolder.getState().byConversation.c1).toBe("s1");
    expect(await screen.findByText("Notes")).toBeTruthy();
  });

  it("lets the agent change the folder, then stops it", async () => {
    useConversationFolder.setState({ byConversation: { c1: "s1" } });
    view("c1");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: /Allow changes/ }));
    await vi.waitFor(() => expect(useConversationFolder.getState().writes.c1).toBe("s1"));
    expect(m.allow).toHaveBeenCalledWith("c1", "s1");
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: /Allow changes/ }));
    await vi.waitFor(() => expect(m.stop).toHaveBeenCalledWith("c1", "s1"));
    await vi.waitFor(() => expect(useConversationFolder.getState().writes.c1).toBeUndefined());
  });

  it("says so when changes can't be allowed or stopped", async () => {
    useConversationFolder.setState({ draft: "s1", draftWrites: null });
    m.allow.mockRejectedValue(new Error("no"));
    view();
    await screen.findByText("Notes");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: /Allow changes/ }));
    expect(await screen.findByText("Couldn't let the agent change this folder.")).toBeTruthy();
    useConversationFolder.setState({ draftWrites: "s1" });
    m.stop.mockRejectedValue(new Error("no"));
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: /Allow changes/ }));
    expect(await screen.findByText(/Couldn't turn off changes/)).toBeTruthy();
  });

  it("shares a new folder after the warning and picks it", async () => {
    m.share.mockResolvedValue({ id: "s3" });
    view("c1");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitem", { name: /Share a folder/ }));
    expect(m.confirm).toHaveBeenCalledWith(shareFolderWarning, "Share a folder");
    await vi.waitFor(() => expect(useConversationFolder.getState().byConversation.c1).toBe("s3"));
    expect(m.snapshot).toHaveBeenCalledTimes(2);
  });

  it("shares nothing when the warning is declined, and explains a failed share", async () => {
    m.confirm.mockResolvedValueOnce(false);
    view("c1");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitem", { name: /Share a folder/ }));
    await vi.waitFor(() => expect(m.confirm).toHaveBeenCalled());
    expect(m.share).not.toHaveBeenCalled();
    m.share.mockRejectedValue("FOLDER_GONE");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitem", { name: /Share a folder/ }));
    expect(await screen.findByText("That folder couldn’t be added.")).toBeTruthy();
  });

  it("shows the native reason for a failed share when it reads as words", async () => {
    m.share.mockRejectedValue(new Error("That folder is inside Misty's data"));
    view("c1");
    await openMenu();
    fireEvent.click(await screen.findByRole("menuitem", { name: /Share a folder/ }));
    expect(await screen.findByText("That folder is inside Misty's data")).toBeTruthy();
  });
});
