import { act, fireEvent, render, screen } from "@testing-library/react";
import { NoticeViewport, TooltipProvider } from "@misty-ui/desktop";
import type { FileEntry } from "@/features/file-access";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { FilesPage } from "@/features/file-manager/FilesPage";
import { setCut } from "@/features/file-manager/store/cutStore";
import { useSavedTabs } from "@/features/file-manager/store/savedTabs";
import { useTransfers } from "@/features/file-manager/transfers/transfers";
import { useAlbums } from "@/features/file-manager/views/useAlbums";
import { useGrantStore } from "@/features/file-manager/settings/useDiskGrant";
import { answer, resetNative } from "./native";

export const when = Date.UTC(2026, 3, 1);
export const entry = (path: string, more: Partial<FileEntry> = {}): FileEntry => ({
  name: path.split("/").pop() ?? path,
  path,
  kind: "file",
  size: 1200,
  modifiedMs: when,
  createdMs: when,
  hidden: false,
  ...more,
});

export const folders: Record<string, FileEntry[]> = {
  "/Users/me": [
    entry("/Users/me/Projects", { kind: "folder" }),
    entry("/Users/me/todo.txt"),
    entry("/Users/me/photo.png"),
  ],
  "/Users/me/Projects": [entry("/Users/me/Projects/readme.md")],
  "/Users/me/Downloads": [],
};

/** A Mac with a home folder, one tag and nothing else; each test answers what differs. */
export function readyFiles() {
  resetNative();
  useAlbums.setState({ albums: null });
  setCut([]);
  useSavedTabs.setState({ value: null, loaded: true });
  useTransfers.setState({ byId: {}, order: [], paused: false });
  useGrantStore.setState({ grant: { status: "checking" } });
  answer("files_grant_status", "on");
  answer("files_places", { home: "/Users/me", downloads: "/Users/me/Downloads", drives: [] });
  answer("files_tags", [{ name: "Red", color: 6 }]);
  answer("sources_tag_names", []);
  answer("op:files.starred", []);
  answer("sources_places", { sources: [], volumes: [] });
  answer("files_index_status", { state: "ready", files: 10 });
  answer("op:files.undo_state", { undo: "Move" });
  answer("op:files.recent", [entry("/Users/me/notes.txt"), entry("/Users/me/plan.pdf")]);
  answer("files_watch_open", (args: Record<string, unknown>) => ({
    id: `w${args.path}`,
    path: args.path,
    entries: folders[String(args.path)] ?? [],
  }));
  answer("op:files.list", (input: Record<string, unknown>) => ({
    path: input.path,
    entries: folders[String(input.path)] ?? [],
  }));
  answer("op:files.info", (input: Record<string, unknown>) => ({
    entry: entry(String(input.path)),
    kindLabel: "Plain text",
    parent: "/Users/me",
    permissions: "rw-r--r--",
    owner: "me",
    ownedByYou: true,
  }));
  answer("op:files.read_head", { text: "hello", truncated: false, binary: false });
  answer("op:files.free_space", { free: 1e9, total: 2e9 });
  answer("jobs_list", []);
  answer("sources_copies_of", []);
  answer("files_versions", []);
  answer("files_agent_changes", []);
  answer("files_apps_for", [{ name: "TextEdit", path: "/Apps/TextEdit.app", isDefault: true }]);
}

export const page = () =>
  render(
    <TooltipProvider>
      <FilesPage />
      <NoticeViewport />
    </TooltipProvider>,
  );

export const row = (name: string) => {
  const label = screen.getAllByText(name)[0];
  return (label.closest("tr, [role='row']") ??
    label.closest("[data-item-id]") ??
    label) as HTMLElement;
};

export async function openHome() {
  page();
  await screen.findAllByText("notes.txt");
  fireEvent.click(screen.getByRole("button", { name: "Home" }));
  await screen.findAllByText("todo.txt");
}

/** Presses one of Misty's own shortcuts, as the window hears it. */
export function shortcut(
  key: string,
  code: string,
  {
    shift = false,
    ctrl = false,
    alt = false,
  }: { shift?: boolean; ctrl?: boolean; alt?: boolean } = {},
) {
  const event = new KeyboardEvent("keydown", {
    key,
    code,
    metaKey: !ctrl && !alt,
    ctrlKey: ctrl,
    altKey: alt,
    shiftKey: shift,
    bubbles: true,
    cancelable: true,
  });
  let handled = false;
  act(() => {
    handled = dispatchShortcutEvent(event);
  });
  return handled;
}

export const tabNames = () => screen.queryAllByRole("tab").map((tab) => tab.textContent);
export const openTabName = () =>
  screen.queryAllByRole("tab", { selected: true }).map((tab) => tab.textContent);

export const auxClick = (element: Element, button = 1) =>
  fireEvent(element, new MouseEvent("auxclick", { bubbles: true, cancelable: true, button }));

/** A pointer event with the fields a drag reads, which jsdom leaves out. */
export function pointer(target: EventTarget, type: string, x: number, y: number, alt = false) {
  const event = new MouseEvent(type, {
    bubbles: true,
    cancelable: true,
    clientX: x,
    clientY: y,
    button: 0,
    buttons: type === "pointerup" ? 0 : 1,
    altKey: alt,
  });
  Object.defineProperties(event, { pointerId: { value: 1 }, isPrimary: { value: true } });
  act(() => {
    target.dispatchEvent(event);
  });
}
