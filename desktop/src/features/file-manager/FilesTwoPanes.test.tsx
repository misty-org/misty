import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, emit, flush, refuse, sent } from "./tests/native";

// Outside a browser the panes' own library leaves its resizing out, so its browser build stands in.
vi.mock(
  "react-resizable-panels",
  () =>
    // @ts-expect-error The build has no types of its own.
    import("@/../../node_modules/react-resizable-panels/dist/react-resizable-panels.browser.development.esm.js"),
);
vi.mock("@/shared/platform/native_invoke", async () => ({
  invoke: (await import("./tests/native")).invoke,
}));
vi.mock("@tauri-apps/api/webview", async () => (await import("./tests/native")).webview);
vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => true,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/native/invoke", async () => ({ invoke: (await import("./tests/native")).invoke }));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tests/native")).webview.getCurrentWebview().listen,
}));

import { useSavedTabs } from "./store/saved_tabs";
import {
  auxClick,
  entry,
  folders,
  openHome,
  openTabName,
  page,
  pointer,
  readyFiles,
  shortcut,
  tabNames,
} from "./tests/FilesPageSetup";

const originalElementsFromPoint = document.elementsFromPoint;

beforeEach(() => {
  readyFiles();
  answer("op:files.conflicts", []);
  answer("files_transfer", { created: [], failed: [] });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  folders["/Users/me/Downloads"] = [];
  document.elementsFromPoint = originalElementsFromPoint;
});

const side = (which: "Left" | "Right") => screen.getByRole("region", { name: `${which} pane` });
const list = (which: "Left" | "Right") => within(side(which)).getByRole("group", { name: "Items" });
const isActive = (which: "Left" | "Right") => side(which).getAttribute("aria-current") === "true";
const inList = (which: "Left" | "Right", name: string) => within(list(which)).getByText(name);
const primary = { metaKey: true };
const goLeft = () => shortcut("˙", "KeyH", { alt: true });
const goRight = () => shortcut("¬", "KeyL", { alt: true });

function search(text: string) {
  const box = screen.getAllByRole("combobox").find((each) => each.tagName === "INPUT");
  fireEvent.change(box as HTMLInputElement, { target: { value: text } });
}

/** Presses and lets go of a mouse button, in a browser that gives what it presses no focus. */
function press(element: Element, button = 0) {
  fireEvent.pointerDown(element, { button });
  if (fireEvent.mouseDown(element, { button })) (document.activeElement as HTMLElement).blur();
  fireEvent.pointerUp(element, { button });
  fireEvent.mouseUp(element, { button });
  if (button === 1) auxClick(element);
  else fireEvent.click(element, { detail: 1 });
}

/** Home on the left, Downloads on the right and in use. */
async function openTwo() {
  await openHome();
  fireEvent.keyDown(screen.getByRole("group", { name: "Items" }), { key: "\\", ...primary });
  fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
  await within(side("Right")).findByText("This folder is empty.");
}

describe("two panes in Files", () => {
  it("opens and closes the second pane from the toolbar and the keyboard", async () => {
    await openHome();
    const button = () => screen.getByRole("button", { name: "Two panes" });
    expect(button().getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(button());
    expect(button().getAttribute("aria-pressed")).toBe("true");
    expect(isActive("Right")).toBe(true);
    expect(isActive("Left")).toBe(false);
    expect(await within(side("Left")).findByText("todo.txt")).toBeTruthy();
    expect(await within(side("Right")).findByText("todo.txt")).toBeTruthy();
    expect(document.activeElement).toBe(list("Right"));
    fireEvent.keyDown(list("Right"), { key: "\\", ...primary });
    expect(screen.queryByRole("region", { name: "Left pane" })).toBeNull();
    expect(button().getAttribute("aria-pressed")).toBe("false");
  });

  it("has the toolbar, sidebar and inspector follow the pane in use", async () => {
    await openTwo();
    const path = () => screen.getByRole("group", { name: "Path" }).textContent;
    const here = () => screen.getByRole("navigation", { name: "Places" });
    const current = () => here().querySelector("[aria-current='page']")?.textContent;
    expect(path()).toBe("/UsersmeDownloads");
    expect(current()).toBe("Downloads");
    act(() => list("Left").focus());
    fireEvent.click(within(list("Left")).getByText("todo.txt"));
    expect(isActive("Left")).toBe(true);
    expect(path()).toBe("/Usersme");
    expect(current()).toBe("Home");
    await waitFor(
      () => expect(sent("op:files.info")).toContainEqual({ path: "/Users/me/todo.txt" }),
      { timeout: 3000 },
    );
    expect(screen.getAllByRole("group", { name: "Path" })).toHaveLength(1);
  });

  it("moves either way between the panes with Misty's own pane shortcuts", async () => {
    await openTwo();
    expect(goRight()).toBe(false);
    expect(goLeft()).toBe(true);
    expect(isActive("Left")).toBe(true);
    expect(document.activeElement).toBe(list("Left"));
    expect(goLeft()).toBe(false);
    expect(goRight()).toBe(true);
    expect(document.activeElement).toBe(list("Right"));
    fireEvent.click(within(side("Right")).getByRole("button", { name: "Close pane" }));
    expect(goRight()).toBe(false);
  });

  it("goes to the next pane with Tab, and on from the last one", async () => {
    await openTwo();
    expect(fireEvent.keyDown(list("Right"), { key: "Tab" })).toBe(true);
    expect(isActive("Right")).toBe(true);
    act(() => list("Left").focus());
    expect(fireEvent.keyDown(list("Left"), { key: "Tab", shiftKey: true })).toBe(true);
    expect(fireEvent.keyDown(inList("Left", "todo.txt"), { key: "Tab" })).toBe(true);
    expect(isActive("Left")).toBe(true);
    expect(fireEvent.keyDown(list("Left"), { key: "Tab" })).toBe(false);
    expect(document.activeElement).toBe(list("Right"));
  });

  it("lets Tab reach Try again in a folder that can't open", async () => {
    await openTwo();
    act(() => list("Left").focus());
    refuse("files_watch_open", "gone");
    refuse("op:files.list", "This folder isn't there anymore.");
    fireEvent.click(inList("Left", "Projects"), { detail: 2 });
    const again = await within(side("Left")).findByRole("button", { name: "Try again" });
    expect(fireEvent.keyDown(list("Left"), { key: "Tab" })).toBe(true);
    expect(fireEvent.keyDown(again, { key: "Tab" })).toBe(true);
    expect(isActive("Left")).toBe(true);
  });

  it("gives each pane its own tabs", async () => {
    await openTwo();
    shortcut("t", "KeyT");
    expect(within(side("Right")).getAllByRole("tab")).toHaveLength(2);
    expect(within(side("Left")).getAllByRole("tab")).toHaveLength(1);
    act(() => list("Left").focus());
    shortcut("t", "KeyT");
    fireEvent.click(screen.getByRole("button", { name: "Recent" }));
    expect(tabNames()).toEqual(["me", "Recent", "Downloads", "Downloads"]);
    expect(openTabName()).toEqual(["Recent", "Downloads"]);
    shortcut("w", "KeyW");
    shortcut("w", "KeyW");
    expect(screen.queryByRole("region", { name: "Left pane" })).toBeNull();
    expect(tabNames()).toEqual(["Downloads", "Downloads"]);
  });

  it("hears keys in the pane in use only", async () => {
    await openTwo();
    fireEvent.keyDown(list("Left"), { key: "a", ...primary });
    await act(flush);
    expect(list("Left").querySelector("[aria-selected='true']")).toBeNull();
    act(() => list("Left").focus());
    fireEvent.keyDown(list("Left"), { key: "a", ...primary });
    await waitFor(() =>
      expect(list("Left").querySelectorAll("[aria-selected='true']")).toHaveLength(3),
    );
  });

  it("copies and moves to the other pane by shortcut and from the menu", async () => {
    await openTwo();
    act(() => list("Left").focus());
    fireEvent.click(within(list("Left")).getByText("todo.txt"));
    fireEvent.keyDown(list("Left"), { key: "C", shiftKey: true, ...primary });
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    fireEvent.keyDown(list("Left"), { key: "X", shiftKey: true, ...primary });
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(2));
    for (const name of [/Copy to other pane/, /Move to other pane/]) {
      fireEvent.contextMenu(within(list("Left")).getByText("photo.png"));
      fireEvent.click(await screen.findByRole("menuitem", { name }));
    }
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(4));
    const dir = "/Users/me/Downloads";
    expect(sent("files_transfer")).toMatchObject([
      { op: "copy", sources: ["/Users/me/todo.txt"], dir },
      { op: "move", sources: ["/Users/me/todo.txt"], dir },
      { op: "copy", sources: ["/Users/me/photo.png"], dir },
      { op: "move", sources: ["/Users/me/photo.png"], dir },
    ]);
  });

  it("says why when the other pane can't take the files", async () => {
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    fireEvent.click(await within(list("Right")).findByText("todo.txt"));
    fireEvent.keyDown(list("Right"), { key: "C", shiftKey: true, ...primary });
    expect(await screen.findByText(/can't be copied to the other pane/)).toBeTruthy();
    expect(sent("files_transfer")).toEqual([]);
    fireEvent.contextMenu(within(list("Right")).getByText("todo.txt"));
    const copy = await screen.findByRole("menuitem", { name: /Copy to other pane/ });
    expect(copy.getAttribute("aria-disabled")).toBe("true");
  });

  it("offers nothing about another pane while there is one", async () => {
    await openHome();
    fireEvent.contextMenu(screen.getAllByText("todo.txt")[0]);
    await screen.findByRole("menuitem", { name: /Rename/ });
    expect(screen.queryByRole("menuitem", { name: /other pane/ })).toBeNull();
  });

  it("asks about a name that is taken even after the tab that asked is hidden", async () => {
    let reply: (value: unknown) => void = () => undefined;
    answer("op:files.conflicts", () => new Promise((resolve) => (reply = resolve)));
    await openTwo();
    act(() => list("Left").focus());
    fireEvent.click(within(list("Left")).getByText("todo.txt"));
    fireEvent.keyDown(list("Left"), { key: "C", shiftKey: true, ...primary });
    await waitFor(() => expect(sent("op:files.conflicts")).toHaveLength(1));
    shortcut("t", "KeyT");
    await act(async () => {
      reply([{ source: "/Users/me/todo.txt", existing: entry("/Users/me/Downloads/todo.txt") }]);
      await flush();
    });
    const question = await screen.findByRole("dialog");
    expect(within(question).getByText("“todo.txt” is already in Downloads")).toBeTruthy();
    expect(question.textContent).toContain("The one in Downloads is 1.2 KB");
  });

  it("finds in both panes at once, though a newer search ends an older one", async () => {
    const running: { query: string; end(): void; done(): void }[] = [];
    answer("sources_search", []);
    answer("files_index_status", { state: "indexing", files: 1 });
    answer("files_search", ({ query }: Record<string, unknown>) => {
      running.splice(0).forEach((older) => older.end());
      return new Promise((resolve, reject) =>
        running.push({
          query: String(query),
          end: () => reject(new Error("superseded")),
          done: () => resolve([entry(`/Users/me/deep/${query}-hit.txt`)]),
        }),
      );
    });
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    search("bbb");
    act(() => list("Left").focus());
    search("aaa");
    act(() => emit("files://index", { state: "ready", files: 9 }));
    const finish = async () => {
      await waitFor(() => expect(running).toHaveLength(1), { timeout: 2000 });
      await act(async () => {
        running.splice(0).forEach((each) => each.done());
        await flush();
      });
    };
    await act(() => new Promise((resolve) => setTimeout(resolve, 300)));
    await finish();
    await finish();
    expect(await within(list("Left")).findByText("aaa-hit.txt")).toBeTruthy();
    expect(await within(list("Right")).findByText("bbb-hit.txt")).toBeTruthy();
  });

  it("keeps what was picked in the other pane while a copy into it ran", async () => {
    folders["/Users/me/Downloads"] = [
      entry("/Users/me/Downloads/old.txt"),
      entry("/Users/me/Downloads/todo.txt"),
    ];
    let finish: (value: unknown) => void = () => undefined;
    answer("files_transfer", () => new Promise((resolve) => (finish = resolve)));
    answer("op:files.trash", []);
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    fireEvent.click(screen.getByRole("button", { name: "Downloads" }));
    await within(side("Right")).findByText("old.txt");
    act(() => list("Left").focus());
    fireEvent.click(inList("Left", "todo.txt"));
    fireEvent.keyDown(list("Left"), { key: "C", shiftKey: true, ...primary });
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    act(() => list("Right").focus());
    fireEvent.click(inList("Right", "old.txt"));
    await act(async () => {
      finish({ created: ["/Users/me/Downloads/todo.txt"], failed: [] });
      await flush();
    });
    fireEvent.keyDown(list("Right"), { key: "Backspace", ...primary });
    await waitFor(() =>
      expect(sent("op:files.trash")).toEqual([{ paths: ["/Users/me/Downloads/old.txt"] }]),
    );
  });

  it("shows items as cut only while they are, whichever pane copies or pastes next", async () => {
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Column view" }));
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    const option = (which: "Left" | "Right", name: string) =>
      within(side(which)).getByRole("option", { name });
    const look = () => option("Left", "todo.txt").outerHTML;
    await within(side("Right")).findByRole("option", { name: "todo.txt" });
    const useOn = (which: "Left" | "Right", name: string, key: string) => {
      act(() => within(side(which)).getAllByRole("listbox")[0].focus());
      fireEvent.click(option(which, name));
      fireEvent.keyDown(option(which, name), { key, ...primary });
    };
    act(() => within(side("Left")).getAllByRole("listbox")[0].focus());
    fireEvent.click(option("Left", "todo.txt"));
    const plain = look();
    useOn("Left", "todo.txt", "x");
    await waitFor(() => expect(look()).not.toBe(plain));
    useOn("Right", "photo.png", "c");
    await waitFor(() => expect(look()).toBe(plain));
    useOn("Left", "todo.txt", "x");
    await waitFor(() => expect(look()).not.toBe(plain));
    answer("files_clipboard", { paths: ["/Users/me/deep/x.txt"], cut: true });
    useOn("Right", "photo.png", "v");
    await waitFor(() => expect(look()).toBe(plain));
    fireEvent.click(screen.getByRole("button", { name: "List view" }));
  });

  it("hears keys in a pane after any press there, the middle button too", async () => {
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    await within(side("Right")).findByText("todo.txt");
    act(() => list("Left").focus());
    press(inList("Right", "todo.txt"), 1);
    expect(isActive("Right")).toBe(true);
    expect(document.activeElement).toBe(list("Right"));
    press(within(side("Left")).getAllByText("me")[0]);
    expect(isActive("Left")).toBe(true);
    expect(document.activeElement).toBe(list("Left"));
  });

  /** Drags an item of the left pane onto the right pane's list; true when that lit up. */
  function dragAcross(name: string) {
    const right = side("Right");
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (
      this: Element,
    ) {
      if (this.closest("[data-panel-resize-handle-id]")) return new DOMRect(500, 0, 1, 800);
      if (right.contains(this)) return new DOMRect(501, 0, 499, 800);
      return new DOMRect(0, 0, side("Left").contains(this) ? 500 : 1000, 800);
    });
    const onto = list("Right").querySelector("[data-reorder-list]") ?? list("Right");
    document.elementsFromPoint = () => [onto];
    pointer(inList("Left", name), "pointerdown", 10, 100);
    pointer(document.body, "pointermove", 700, 300);
    const lit = document.querySelector<HTMLElement>(".pointer-reorder-indicator")?.hidden === false;
    pointer(document.body, "pointerup", 700, 300);
    return lit;
  }

  it("drags files from one pane to the other", async () => {
    await openTwo();
    expect(dragAcross("todo.txt")).toBe(true);
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    expect(sent("files_transfer")[0]).toMatchObject({
      op: "move",
      sources: ["/Users/me/todo.txt"],
      dir: "/Users/me/Downloads",
    });
  });

  it("drags a found file into the folder that was searched, unless it is there already", async () => {
    answer("sources_search", []);
    answer("files_search", [
      entry("/Users/me/Projects/readme.md"),
      entry("/Users/me/readme-too.md"),
    ]);
    await openHome();
    fireEvent.click(screen.getByRole("button", { name: "Two panes" }));
    await within(side("Right")).findByText("todo.txt");
    act(() => list("Left").focus());
    search("readme");
    await within(list("Left")).findByText("readme.md", {}, { timeout: 2000 });
    expect(dragAcross("readme-too.md")).toBe(false);
    expect(dragAcross("readme.md")).toBe(true);
    await waitFor(() => expect(sent("files_transfer")).toHaveLength(1));
    expect(sent("files_transfer")[0]).toMatchObject({
      op: "move",
      sources: ["/Users/me/Projects/readme.md"],
      dir: "/Users/me",
    });
  });

  it("leaves the other pane when one is closed", async () => {
    await openTwo();
    fireEvent.click(within(side("Right")).getByRole("button", { name: "Close pane" }));
    expect(screen.queryByRole("region", { name: "Right pane" })).toBeNull();
    expect(screen.getByRole("group", { name: "Path" }).textContent).toBe("/Usersme");
    expect(screen.getByText("todo.txt")).toBeTruthy();
    expect(screen.queryByRole("separator", { name: "Resize the panes" })).toBeNull();
  });

  it("resizes the panes, and brings both back after a restart", async () => {
    await openTwo();
    const seam = screen.getByRole("separator", { name: "Resize the panes" });
    expect(seam.getAttribute("aria-valuenow")).toBe("50");
    fireEvent.keyDown(seam, { key: "ArrowRight" });
    await waitFor(() => expect(Number(seam.getAttribute("aria-valuenow"))).toBeGreaterThan(50));
    const share = seam.getAttribute("aria-valuenow");
    cleanup();
    expect(useSavedTabs.getState().value).toMatchObject({
      sides: [
        { places: [{ kind: "disk", path: "/Users/me" }], open: 0 },
        { places: [{ kind: "disk", path: "/Users/me/Downloads" }], open: 0 },
      ],
      active: 1,
    });
    page();
    expect(await screen.findByRole("region", { name: "Left pane" })).toBeTruthy();
    expect(isActive("Right")).toBe(true);
    expect(
      screen.getByRole("separator", { name: "Resize the panes" }).getAttribute("aria-valuenow"),
    ).toBe(share);
  });
});
