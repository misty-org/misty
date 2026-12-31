import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, refuse, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/native/invoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("@/features/file-manager/tests/native")).webview.getCurrentWebview().listen,
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { MemoryRouter } from "react-router-dom";
import {
  activeLayoutView,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  WorkspaceViewRouteScope,
} from "@/features/app-windows";
import { invokeShortcutCommand, registerShortcutHandler } from "@/features/shortcuts";
import { FilesPage } from "@/features/file-manager/FilesPage";
import type { SavedTabs } from "@/features/file-manager/store/savedTabs";
import { useSavedTabs } from "@/features/file-manager/store/savedTabs";
import { useAlbums } from "@/features/file-manager/views/useAlbums";
import {
  auxClick,
  openHome,
  openTabName,
  page,
  pointer,
  readyFiles,
  row,
  shortcut,
  tabNames,
} from "@/features/file-manager/tests/FilesPageSetup";

const originalElementsFromPoint = document.elementsFromPoint;

beforeEach(readyFiles);
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  document.elementsFromPoint = originalElementsFromPoint;
});

const items = () => screen.getByRole("group", { name: "Items" });
const inItems = (name: string) => within(items()).findByText(name);
const listed = (name: string) => within(items()).getByText(name);
const newTab = () => shortcut("t", "KeyT");
const tab = (name: string) => screen.getByRole("tab", { name });
const folder = (path: string) => ({ kind: "disk", path }) as const;
const watching = () => {
  const closed = sent("files_watch_close").map((args) => String(args.id));
  return sent("files_watch_open")
    .map((args) => String(args.path))
    .filter((path) => {
      const at = closed.indexOf(`w${path}`);
      if (at < 0) return true;
      closed.splice(at, 1);
      return false;
    });
};

describe("tabs in Files", () => {
  it("shows its one tab, and opens a folder in a new one from its menu", async () => {
    await openHome();
    expect(tabNames()).toEqual(["me"]);
    expect(screen.queryByRole("button", { name: "Close me" })).toBeNull();
    fireEvent.contextMenu(row("Projects"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Open in new tab" }));
    await inItems("readme.md");
    expect(tabNames()).toEqual(["me", "Projects"]);
    expect(openTabName()).toEqual(["Projects"]);
    fireEvent.contextMenu(row("readme.md"));
    await screen.findByRole("menuitem", { name: /Rename/ });
    expect(screen.queryByRole("menuitem", { name: "Open in new tab" })).toBeNull();
  });

  it("opens a new tab with the middle button and with ⌘ held", async () => {
    await openHome();
    auxClick(within(row("Projects")).getByText("Projects"));
    await inItems("readme.md");
    auxClick(within(items()).getByText("readme.md"));
    auxClick(screen.getByRole("button", { name: "Downloads" }));
    fireEvent.click(screen.getByRole("button", { name: "Home" }), { metaKey: true });
    await inItems("todo.txt");
    expect(tabNames()).toEqual(["me", "Projects", "Downloads", "me"]);
    fireEvent.click(listed("Projects"), { detail: 2, metaKey: true });
    await inItems("readme.md");
    const path = screen.getByRole("group", { name: "Path" });
    fireEvent.click(within(path).getByRole("button", { name: "Users" }), { metaKey: true });
    expect(tabNames()).toEqual(["me", "Projects", "Downloads", "me", "Projects", "Users"]);
  });

  it("still picks several items, folders too, with ⌘-click in the list", async () => {
    await openHome();
    fireEvent.click(listed("todo.txt"));
    fireEvent.click(listed("Projects"), { metaKey: true });
    expect(items().querySelectorAll("[aria-selected='true']")).toHaveLength(2);
    expect(tabNames()).toEqual(["me"]);
  });

  it("opens a new tab from columns with the middle button", async () => {
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Column view" }));
    const column = await screen.findByRole("listbox", { name: "Columns: column 1" });
    auxClick(within(column).getByRole("option", { name: "Projects" }));
    expect(tabNames()).toEqual(["me", "Projects"]);
    fireEvent.click(screen.getByRole("button", { name: "Close me" }));
    fireEvent.click(screen.getByRole("button", { name: "List view" }));
  });

  it("answers Misty's tab shortcuts", async () => {
    await openHome();
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Recent" }));
    expect(tabNames()).toEqual(["me", "Downloads", "Recent"]);
    shortcut("Tab", "Tab", { ctrl: true });
    expect(openTabName()).toEqual(["me"]);
    shortcut("Tab", "Tab", { ctrl: true, shift: true });
    expect(openTabName()).toEqual(["Recent"]);
    shortcut("w", "KeyW");
    expect(tabNames()).toEqual(["me", "Downloads"]);
    expect(openTabName()).toEqual(["Downloads"]);
    shortcut("t", "KeyT", { shift: true });
    expect(tabNames()).toEqual(["me", "Downloads", "Recent"]);
    expect(openTabName()).toEqual(["Recent"]);
    shortcut("w", "KeyW");
    shortcut("w", "KeyW");
    expect(tabNames()).toEqual(["me"]);
    expect(shortcut("w", "KeyW")).toBe(true);
    expect(await inItems("todo.txt")).toBeTruthy();
  });

  it("answers before a hidden Browser, and only while Files is the page in use", async () => {
    const browser = vi.fn();
    const stop = registerShortcutHandler("workspace.new_tab", browser, () => true, 100);
    await openHome();
    newTab();
    expect(browser).not.toHaveBeenCalled();
    cleanup();
    const surface = workspaceSurfaceFromRoute("/files");
    if (!surface) throw new Error("Files has no page");
    useWorkspaceStore.getState().openSurface(surface);
    const view = activeLayoutView(useWorkspaceStore.getState().layout);
    if (!view) throw new Error("Files didn't open");
    render(
      <MemoryRouter>
        <TooltipProvider>
          <WorkspaceViewRouteScope tab={{ ...view, id: "hidden-files" }}>
            <FilesPage />
          </WorkspaceViewRouteScope>
        </TooltipProvider>
      </MemoryRouter>,
    );
    await screen.findByRole("tablist");
    newTab();
    expect(browser).toHaveBeenCalledOnce();
    expect(tabNames()).toEqual(["me", "me"]);
    stop();
    useWorkspaceStore.getState().reset();
  });

  it("puts the keyboard in the files after a tab shortcut", async () => {
    await openHome();
    newTab();
    expect(document.activeElement).toBe(items());
    shortcut("Tab", "Tab", { ctrl: true });
    expect(document.activeElement).toBe(items());
  });

  it("puts the keyboard in the files after a press on a tab, but not after its arrow keys", async () => {
    await openHome();
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    const first = tab("/Users/me");
    fireEvent.pointerDown(first, { button: 0 });
    act(() => (document.activeElement as HTMLElement).blur());
    fireEvent.pointerUp(first, { button: 0 });
    expect(openTabName()).toEqual(["me"]);
    expect(document.activeElement).toBe(items());
    act(() => first.focus());
    fireEvent.keyDown(first, { key: "ArrowRight" });
    expect(openTabName()).toEqual(["Downloads"]);
    expect(document.activeElement).not.toBe(items());
  });

  it("keeps the tab behind a question when Close tab comes from the menu bar", async () => {
    await openHome();
    newTab();
    const closeTab = () => act(() => void invokeShortcutCommand("workspace.close_tab"));
    fireEvent.click(await inItems("todo.txt"));
    fireEvent.keyDown(items(), { key: "Backspace", metaKey: true, altKey: true });
    await screen.findByText(/immediately\?$/);
    closeTab();
    expect(document.querySelectorAll("[role='tab']")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByText(/immediately\?$/)).toBeNull());
    closeTab();
    expect(document.querySelectorAll("[role='tab']")).toHaveLength(1);
  });

  it("names an album's tab as the album is named now", async () => {
    const album = (name: string) => [{ id: "a1", name, count: 0, cover: null }];
    answer("albums_list", album("Trip"));
    answer("albums_items", []);
    await openHome();
    newTab();
    fireEvent.click(await screen.findByRole("button", { name: "Trip" }));
    expect(tabNames()).toEqual(["me", "Trip"]);
    act(() => useAlbums.setState({ albums: album("Holiday") }));
    expect(tabNames()).toEqual(["me", "Holiday"]);
  });

  it("keeps each tab's place, history, picks and search", async () => {
    await openHome();
    fireEvent.click(within(items()).getByText("todo.txt"));
    newTab();
    fireEvent.click(listed("Projects"), { detail: 2 });
    await inItems("readme.md");
    const find = () =>
      screen.getAllByRole("combobox").find((each) => each.tagName === "INPUT") as HTMLInputElement;
    fireEvent.change(find(), { target: { value: "read" } });
    fireEvent.pointerDown(tab("/Users/me"), { button: 0 });
    await inItems("todo.txt");
    expect(find().value).toBe("");
    expect(listed("todo.txt").closest("[aria-selected]")?.getAttribute("aria-selected")).toBe(
      "true",
    );
    expect(screen.getByRole("button", { name: "Forward" }).hasAttribute("disabled")).toBe(true);
    fireEvent.pointerDown(tab("/Users/me/Projects"), { button: 0 });
    expect(find().value).toBe("read");
    fireEvent.click(screen.getByRole("button", { name: "Back" }));
    await inItems("todo.txt");
    expect(tabNames()).toEqual(["me", "me"]);
  });

  it("comes back to where each tab was scrolled", async () => {
    await openHome();
    items().scrollTop = 240;
    fireEvent.scroll(items());
    newTab();
    await inItems("todo.txt");
    expect(items().scrollTop).toBe(0);
    shortcut("Tab", "Tab", { ctrl: true });
    await inItems("todo.txt");
    await waitFor(() => expect(items().scrollTop).toBe(240));
    fireEvent.click(listed("Projects"), { detail: 2 });
    await inItems("readme.md");
    newTab();
    shortcut("Tab", "Tab", { ctrl: true, shift: true });
    await inItems("readme.md");
    expect(items().scrollTop).not.toBe(240);
  });

  it("stops reading a folder once its tab is hidden", async () => {
    await openHome();
    await waitFor(() => expect(watching()).toEqual(["/Users/me"]));
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    await waitFor(() => expect(watching()).toEqual(["/Users/me/Downloads"]));
    expect(screen.getAllByRole("group", { name: "Items" })).toHaveLength(1);
    expect(screen.queryByText("todo.txt")).toBeNull();
  });

  it("moves a tab with the keyboard and closes others from its menu", async () => {
    await openHome();
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    act(() => tab("/Users/me/Downloads").focus());
    fireEvent.keyDown(tab("/Users/me/Downloads"), {
      key: "ArrowLeft",
      altKey: true,
      shiftKey: true,
    });
    expect(tabNames()).toEqual(["Downloads", "me"]);
    fireEvent.contextMenu(tab("/Users/me"));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Close other tabs" }));
    expect(tabNames()).toEqual(["me"]);
    expect(await inItems("todo.txt")).toBeTruthy();
  });

  it("closes a tab with the middle button", async () => {
    await openHome();
    newTab();
    auxClick(screen.getAllByRole("tab")[0]);
    expect(tabNames()).toEqual(["me"]);
  });
});

describe("dragging to a tab", () => {
  const rects = () =>
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
      this: HTMLElement,
    ) {
      const item = this.closest("[data-reorder-item]");
      if (!item) return new DOMRect(0, 0, 1000, 800);
      const at = [...document.querySelectorAll("[data-reorder-item]")].indexOf(item);
      return new DOMRect(at * 100, 0, 100, 30);
    });
  const frame = () =>
    act(() => new Promise((done) => requestAnimationFrame(() => done(undefined))));

  it("shows the tab a file rests on, and drops the file there", async () => {
    answer("op:files.conflicts", []);
    answer("files_transfer", { created: [], failed: [] });
    await openHome();
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    shortcut("Tab", "Tab", { ctrl: true });
    await inItems("todo.txt");
    rects();
    let now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => now);
    document.elementsFromPoint = () => [tab("/Users/me/Downloads")];
    pointer(within(items()).getByText("todo.txt"), "pointerdown", 500, 300);
    pointer(window, "pointermove", 150, 15);
    for (const at of [140, 280, 420, 560, 600]) {
      now = at;
      await frame();
    }
    expect(openTabName()).toEqual(["Downloads"]);
    expect(document.activeElement).toBe(items());
    document.elementsFromPoint = () => [items()];
    pointer(window, "pointermove", 500, 400);
    pointer(window, "pointerup", 500, 400);
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    expect(sent("files_transfer")[0]).toMatchObject({
      op: "move",
      sources: ["/Users/me/todo.txt"],
      dir: "/Users/me/Downloads",
    });
  });
});

describe("Files after a restart", () => {
  const save = (value: SavedTabs) => useSavedTabs.setState({ value, loaded: true });

  it("remembers only the places, and brings them back", async () => {
    await openHome();
    fireEvent.click(within(items()).getByText("todo.txt"));
    newTab();
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    cleanup();
    expect(useSavedTabs.getState().value).toEqual({
      sides: [{ places: [folder("/Users/me"), folder("/Users/me/Downloads")], open: 1 }],
      active: 0,
      split: 50,
    });
    page();
    await screen.findByRole("tablist");
    expect(tabNames()).toEqual(["me", "Downloads"]);
    expect(openTabName()).toEqual(["Downloads"]);
  });

  it("names an album's tab as it is named now, even while the sidebar's albums are folded", async () => {
    answer("albums_list", [{ id: "a1", name: "Holiday", count: 0, cover: null }]);
    answer("albums_items", []);
    const foldAlbums = () => fireEvent.click(screen.getByRole("button", { name: "Albums" }));
    await openHome();
    foldAlbums();
    cleanup();
    useAlbums.setState({ albums: null });
    const album = { kind: "album", id: "a1", name: "Trip" } as const;
    save({ sides: [{ places: [folder("/Users/me"), album], open: 0 }], active: 0, split: 50 });
    page();
    await waitFor(() => expect(tabNames()).toEqual(["me", "Holiday"]));
    foldAlbums();
  });

  it("opens a place that is gone as it always does", async () => {
    refuse("files_watch_open", "gone");
    refuse("op:files.list", "This folder isn't there anymore.");
    save({ sides: [{ places: [folder("/Users/me/Gone")], open: 0 }], active: 0, split: 50 });
    page();
    expect(await screen.findByText("This folder couldn't open")).toBeTruthy();
    expect(screen.getByText("This folder isn't there anymore.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });
});
