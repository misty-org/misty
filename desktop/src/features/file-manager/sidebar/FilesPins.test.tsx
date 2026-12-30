import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Source } from "@/features/file-access";
import { answer, refuse, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/native_invoke", async () => ({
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

import {
  openHome,
  page,
  pointer,
  readyFiles,
  row,
} from "@/features/file-manager/tests/FilesPageSetup";

const pin = (id: string, name: string, path: string): Source => ({
  id,
  kind: "folder",
  name,
  origin: { type: "local", path },
  contents: false,
  availability: "live",
  createdAt: 0,
  indexedAt: null,
  records: 0,
  bytes: 0,
});
const pinned = (...sources: Source[]) => answer("sources_places", { sources, volumes: [] });
const originalElementsFromPoint = document.elementsFromPoint;

beforeEach(() => {
  localStorage.clear();
  readyFiles();
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  document.elementsFromPoint = originalElementsFromPoint;
});

const locations = () =>
  screen.getByRole("button", { name: /^Locations/ }).closest("section") as HTMLElement;
const actionsOf = async (name: string) =>
  fireEvent.keyDown(await screen.findByRole("button", { name: `Actions for ${name}` }), {
    key: "Enter",
  });
const choose = async (name: string) =>
  fireEvent.click(await screen.findByRole("menuitem", { name }));
const order = () =>
  within(locations())
    .getAllByRole("button", { name: /^Actions for / })
    .map((each) => each.getAttribute("aria-label")?.replace("Actions for ", ""));

describe("pinned folders", () => {
  it("pins a folder from its menu, and offers to unpin one that is pinned", async () => {
    pinned(pin("d", "Downloads folder", "/Users/me/Downloads"));
    await openHome();
    fireEvent.contextMenu(row("Projects"));
    await choose("Pin to sidebar");
    await waitFor(() =>
      expect(sent("sources_add_folder")).toEqual([{ path: "/Users/me/Projects", contents: false }]),
    );
    fireEvent.contextMenu(row("todo.txt"));
    await screen.findByRole("menuitem", { name: /^Rename/ });
    expect(screen.queryByRole("menuitem", { name: "Pin to sidebar" })).toBeNull();
  });

  it("asks before unpinning from the folder's own menu", async () => {
    pinned(pin("p", "Work", "/Users/me/Projects"));
    await openHome();
    await screen.findByRole("button", { name: "Actions for Work" });
    fireEvent.contextMenu(row("Projects"));
    await choose("Unpin from sidebar");
    expect(await screen.findByText("Unpin Work?")).toBeTruthy();
    expect(sent("sources_remove")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Unpin" }));
    await waitFor(() => expect(sent("sources_remove")).toEqual([{ id: "p" }]));
  });

  it("pins the folders chosen in the picker", async () => {
    answer("files_pick", ["/Users/me/One", "/Users/me/Two"]);
    await openHome();
    fireEvent.keyDown(screen.getByRole("button", { name: "Add to locations" }), { key: "Enter" });
    await choose("Pin a folder");
    await waitFor(() =>
      expect(sent("sources_add_folder").map(({ path }) => path)).toEqual([
        "/Users/me/One",
        "/Users/me/Two",
      ]),
    );
    expect(sent("files_pick")[0]).toMatchObject({ folders: true });
  });

  it("renames only the pin, not its folder", async () => {
    pinned(pin("p", "Projects pin", "/Users/me/Projects"));
    page();
    await actionsOf("Projects pin");
    await choose("Rename pin");
    fireEvent.change(await screen.findByRole("textbox", { name: "Name in the sidebar" }), {
      target: { value: "Work" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(sent("sources_set")).toEqual([
        { id: "p", name: "Work", contents: null, versions: null },
      ]),
    );
    expect(sent("op:files.rename")).toEqual([]);
  });

  it("moves a pin from its menu and with the keyboard, and remembers the order", async () => {
    pinned(pin("a", "Alpha", "/a"), pin("b", "Beta", "/b"), pin("c", "Gamma", "/c"));
    page();
    await actionsOf("Gamma");
    await choose("Move up");
    await waitFor(() => expect(order()).toEqual(["Alpha", "Gamma", "Beta"]));
    fireEvent.keyDown(within(locations()).getByText("Alpha"), {
      key: "ArrowDown",
      altKey: true,
      shiftKey: true,
    });
    expect(order()).toEqual(["Gamma", "Alpha", "Beta"]);
    cleanup();
    page();
    await screen.findByRole("button", { name: "Actions for Alpha" });
    expect(order()).toEqual(["Gamma", "Alpha", "Beta"]);
  });

  it("keeps a pin whose folder is gone, says so and still unpins it", async () => {
    pinned(pin("g", "Old work", "/Users/me/Gone"));
    refuse("op:files.info", "/Users/me/Gone: It isn't there anymore.");
    page();
    expect(await screen.findByText("Not found")).toBeTruthy();
    await actionsOf("Old work");
    await choose("Unpin");
    fireEvent.click(await screen.findByRole("button", { name: "Unpin" }));
    await waitFor(() => expect(sent("sources_remove")).toEqual([{ id: "g" }]));
  });

  it("pins a folder dragged onto the locations, but not a file", async () => {
    await openHome();
    const section = locations();
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(
      new DOMRect(0, 0, 1000, 800),
    );
    document.elementsFromPoint = () => [section];
    const items = within(screen.getByRole("group", { name: "Items" }));
    for (const name of ["todo.txt", "Projects"]) {
      pointer(items.getByText(name), "pointerdown", 500, 100);
      pointer(document.body, "pointermove", 100, 600);
      pointer(document.body, "pointerup", 100, 600);
    }
    await waitFor(() =>
      expect(sent("sources_add_folder")).toEqual([{ path: "/Users/me/Projects", contents: false }]),
    );
    expect(sent("files_transfer")).toEqual([]);
  });
});
