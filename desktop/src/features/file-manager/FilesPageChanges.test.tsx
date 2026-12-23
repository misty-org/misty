import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, emit, refuse, sent } from "./tests/native";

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

import { isMac } from "./key_labels";
import { entry, folders, openHome, page, readyFiles, row, when } from "./tests/FilesPageSetup";

beforeEach(readyFiles);
afterEach(cleanup);

describe("FilesPage as things change", () => {
  const items = () => screen.getByRole("group", { name: "Items" });
  const find = () =>
    screen.getAllByRole("combobox").find((each) => each.tagName === "INPUT") as HTMLElement;
  const type = (value: string) => {
    fireEvent.focus(find());
    fireEvent.change(find(), { target: { value } });
  };
  const narrow = async (group: string, option: string) => {
    fireEvent.keyDown(screen.getAllByRole("button", { name: /^Filter/ })[0], { key: "Enter" });
    fireEvent.keyDown(await screen.findByRole("menuitem", { name: group }), { key: "ArrowRight" });
    fireEvent.click(await screen.findByRole("menuitemradio", { name: option }));
  };

  it("says which item is current and selected, in the list and in the grid", async () => {
    await openHome();
    for (const view of ["Grid view", "List view"]) {
      fireEvent.click(screen.getAllByRole("button", { name: view })[0]);
      fireEvent.click(within(items()).getByText("todo.txt"));
      await waitFor(() => {
        const current = document.getElementById(
          items().getAttribute("aria-activedescendant") ?? "",
        );
        expect(current?.textContent).toContain("todo.txt");
        expect(current?.closest("[aria-selected]")?.getAttribute("aria-selected")).toBe("true");
      });
    }
  });

  it("keeps the keyboard in the list when the picked file goes to the Trash", async () => {
    await openHome();
    fireEvent.click(within(items()).getByText("photo.png"));
    const name = within(items()).getByText("photo.png").closest("button") as HTMLElement;
    act(() => name.focus());
    expect(document.activeElement).toBe(name);
    answer("op:files.trash", () => {
      emit("files://folder", {
        id: "w/Users/me",
        added: [],
        changed: [],
        removed: ["/Users/me/photo.png"],
      });
      return [];
    });
    fireEvent.keyDown(items(), { key: "Backspace", metaKey: isMac, ctrlKey: !isMac });
    if (!sent("op:files.trash").length) fireEvent.keyDown(items(), { key: "Delete" });
    await waitFor(() => expect(screen.queryByText("photo.png")).toBeNull());
    expect(document.activeElement).toBe(items());
    await waitFor(() => {
      const current = document.getElementById(items().getAttribute("aria-activedescendant") ?? "");
      expect(current?.textContent).toContain("todo.txt");
    });
  });

  it("says when the open folder is gone instead of showing its old files", async () => {
    await openHome();
    refuse("op:files.list", "No such folder");
    act(() =>
      emit("files://folder", {
        id: "w/Users/me",
        added: [],
        changed: [],
        removed: [],
        reset: true,
      }),
    );
    expect(await screen.findByText("This folder couldn't open")).toBeTruthy();
    expect(screen.queryByText("todo.txt")).toBeNull();
    answer("op:files.list", { path: "/Users/me", entries: folders["/Users/me"] });
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect((await screen.findAllByText("todo.txt")).length).toBeGreaterThan(0);
  });

  it("ejects a drive from the button on its row, and takes it off the list", async () => {
    let drives = [{ name: "USB", path: "/Volumes/USB", removable: true, total: 10, free: 5 }];
    answer("files_places", () => ({ home: "/Users/me", drives }));
    answer("files_eject", () => {
      drives = [];
      return null;
    });
    page();
    fireEvent.keyDown(await screen.findByRole("button", { name: "Actions for USB" }), {
      key: "Enter",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: /Eject/ }));
    await waitFor(() => expect(screen.queryByText("USB")).toBeNull());
  });

  it("keeps a tag's and an album's actions on their rows, not only on a right-click", async () => {
    answer("albums_list", [{ id: "1", name: "Trip", count: 0, cover: null }]);
    page();
    fireEvent.keyDown(await screen.findByRole("button", { name: "Actions for Trip" }), {
      key: "Enter",
    });
    expect(await screen.findByRole("menuitem", { name: /Rename/ })).toBeTruthy();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    fireEvent.keyDown(await screen.findByRole("button", { name: "Actions for Red" }), {
      key: "Enter",
    });
    expect((await screen.findAllByRole("menuitem")).length).toBeGreaterThan(0);
  });

  it("asks before removing a place, saying what goes with it", async () => {
    answer("sources_places", {
      sources: [
        {
          id: "g",
          kind: "cloud_drive",
          name: "me@example.com",
          origin: { type: "cloud", service: "gdrive", account: "", root: "", options: {} },
          contents: false,
          availability: "live",
          createdAt: 0,
          indexedAt: null,
          records: 0,
          bytes: 0,
        },
      ],
      volumes: [],
    });
    answer("sources_remove", null);
    page();
    fireEvent.keyDown(await screen.findByRole("button", { name: "Actions for me@example.com" }), {
      key: "Enter",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: /Remove from Files/ }));
    expect(await screen.findByText("Sign out of me@example.com?")).toBeTruthy();
    expect(sent("sources_remove")).toEqual([]);
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    await waitFor(() => expect(sent("sources_remove")).toEqual([{ id: "g" }]));
  });

  it.runIf(isMac)("offers a first tag when there are none yet", async () => {
    answer("files_tags", []);
    await openHome();
    fireEvent.contextMenu(row("todo.txt"));
    const tags = await screen.findByRole("menuitem", { name: /^Tags/ });
    fireEvent.keyDown(tags, { key: "ArrowRight" });
    expect(await screen.findByRole("menuitem", { name: /New tag/ })).toBeTruthy();
  });

  it("opens every picked file from the menu", async () => {
    await openHome();
    fireEvent.click(row("todo.txt"));
    fireEvent.click(row("photo.png"), { metaKey: true, ctrlKey: true });
    fireEvent.contextMenu(row("photo.png"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /^Open 2 files/ }));
    await waitFor(() =>
      expect(sent("files_open")).toEqual([
        { paths: ["/Users/me/todo.txt", "/Users/me/photo.png"], confirmed: false },
      ]),
    );
  });

  it("reads the picked file's details again when it changes", async () => {
    await openHome();
    fireEvent.click(row("todo.txt"));
    await waitFor(() => expect(sent("op:files.info")).toHaveLength(1), { timeout: 3000 });
    act(() =>
      emit("files://folder", {
        id: "w/Users/me",
        added: [],
        changed: [entry("/Users/me/todo.txt", { size: 9000, modifiedMs: when + 1000 })],
        removed: [],
      }),
    );
    await waitFor(() => expect(sent("op:files.info")).toHaveLength(2), { timeout: 3000 });
  });

  it("says a filter matched nothing, not that the folder is empty", async () => {
    await openHome();
    await narrow("Kind", "Videos");
    await waitFor(() => expect(screen.queryByText("todo.txt")).toBeNull());
    expect(screen.queryByText("This folder is empty.")).toBeNull();
  });

  it("says a search couldn't run, and searches again on Try again", async () => {
    refuse("files_search", "index broke");
    answer("sources_search", []);
    await openHome();
    type("plan");
    await narrow("Search in", "Everywhere");
    expect(await screen.findByText("Search couldn't run", {}, { timeout: 3000 })).toBeTruthy();
    answer("files_search", [entry("/Users/me/deep/plan-b.txt")]);
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(within(items()).getByText("plan-b.txt")).toBeTruthy(), {
      timeout: 3000,
    });
  });

  it("says this computer is still being indexed, and searches it once it is", async () => {
    answer("files_index_status", { state: "indexing", files: 3 });
    answer("files_search", [entry("/Users/me/deep/plan-b.txt")]);
    answer("sources_search", []);
    await openHome();
    type("plan");
    await narrow("Search in", "Everywhere");
    expect(
      await screen.findByText(/This computer is still being indexed/, {}, { timeout: 3000 }),
    ).toBeTruthy();
    act(() => emit("files://index", { state: "ready", files: 9 }));
    await waitFor(() => expect(within(items()).getByText("plan-b.txt")).toBeTruthy(), {
      timeout: 3000,
    });
  });

  it("reads the Trash again after an undo", async () => {
    let trashed: unknown[] = [
      {
        id: "t1",
        name: "gone.txt",
        originalPath: "/Users/me/gone.txt",
        trashedPath: "/T/gone.txt",
        trashedAt: when,
        kind: "file",
        size: 3,
      },
    ];
    answer("op:files.trashed", () => trashed);
    answer("op:files.undo", () => {
      trashed = [];
      return {};
    });
    page();
    await screen.findAllByText("notes.txt");
    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    await screen.findAllByText("gone.txt");
    const undo = screen.getAllByRole("button", { name: "Move" })[0];
    await waitFor(() => expect(undo.hasAttribute("disabled")).toBe(false));
    fireEvent.click(undo);
    expect(
      await screen.findByText(
        isMac ? "The Trash is empty." : "Nothing Misty moved to the Trash is here.",
      ),
    ).toBeTruthy();
  });
});
