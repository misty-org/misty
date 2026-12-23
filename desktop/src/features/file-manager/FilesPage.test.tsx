import { act, cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer, flush, refuse, sent } from "./tests/native";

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
import { entry, openHome, page, readyFiles, row, when } from "./tests/FilesPageSetup";

beforeEach(readyFiles);
afterEach(cleanup);

describe("FilesPage", () => {
  it("asks for access to the disk before showing it", async () => {
    answer("files_grant_status", "off");
    answer("files_grant", "on");
    page();
    fireEvent.click(await screen.findByRole("button", { name: "Allow access" }));
    await waitFor(() => expect(sent("files_grant")).toHaveLength(1));
    expect((await screen.findAllByText("notes.txt")).length).toBeGreaterThan(0);
  });

  it("says when checking access fails", async () => {
    refuse("files_grant_status", "no helper");
    page();
    await waitFor(() => expect(screen.getAllByText("no helper").length).toBeGreaterThan(0), {
      timeout: 3000,
    });
  });

  it("opens on recent files and goes into a folder from the sidebar", async () => {
    await openHome();
    expect(sent("files_watch_open")).toContainEqual({ path: "/Users/me", hidden: false });
    expect(screen.getAllByText("Projects").length).toBeGreaterThan(0);
    fireEvent.click(row("Projects"), { detail: 2 });
    expect((await screen.findAllByText("readme.md")).length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("button", { name: "Back" })[0]);
    expect((await screen.findAllByText("todo.txt")).length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("button", { name: "Forward" })[0]);
    expect((await screen.findAllByText("readme.md")).length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("button", { name: "Enclosing folder" })[0]);
    expect((await screen.findAllByText("todo.txt")).length).toBeGreaterThan(0);
  });

  it("shows the picked file's details in the inspector", async () => {
    await openHome();
    fireEvent.click(row("todo.txt"));
    await waitFor(
      () => expect(sent("op:files.info")).toContainEqual({ path: "/Users/me/todo.txt" }),
      {
        timeout: 3000,
      },
    );
    expect((await screen.findAllByText("rw-r--r--")).length).toBeGreaterThan(0);
  });

  it("moves the picked file to the Trash from the toolbar", async () => {
    answer("op:files.trash", []);
    await openHome();
    fireEvent.click(row("todo.txt"));
    const trash = screen.getAllByRole("button", { name: "Move to Trash" })[0];
    await waitFor(() => expect(trash.hasAttribute("disabled")).toBe(false));
    fireEvent.click(trash);
    await waitFor(() =>
      expect(sent("op:files.trash")).toEqual([{ paths: ["/Users/me/todo.txt"] }]),
    );
  });

  it("makes a new folder from the keyboard", async () => {
    answer("op:files.create_folder", entry("/Users/me/Drafts", { kind: "folder" }));
    await openHome();
    const list = row("todo.txt");
    fireEvent.keyDown(list, { key: "N", metaKey: isMac, ctrlKey: !isMac, shiftKey: true });
    const field = await screen.findByDisplayValue("untitled folder");
    fireEvent.change(field, { target: { value: "Drafts" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() =>
      expect(sent("op:files.create_folder")).toEqual([{ dir: "/Users/me", name: "Drafts" }]),
    );
  });

  it("undoes the last change", async () => {
    answer("op:files.undo", {});
    await openHome();
    const undo = screen.getAllByRole("button", { name: "Move" })[0];
    await waitFor(() => expect(undo.hasAttribute("disabled")).toBe(false));
    fireEvent.click(undo);
    await waitFor(() => expect(sent("op:files.undo")).toHaveLength(1));
  });

  it("switches views, zooms the grid and opens transfers", async () => {
    await openHome();
    fireEvent.click(screen.getAllByRole("button", { name: "Grid view" })[0]);
    fireEvent.click(screen.getAllByRole("button", { name: "Zoom in" })[0]);
    expect(screen.getAllByText("todo.txt").length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("button", { name: "Zoom out" })[0]);
    fireEvent.click(screen.getAllByRole("button", { name: /column/i })[0]);
    await act(flush);
    expect(screen.getAllByText("todo.txt").length).toBeGreaterThan(0);
    fireEvent.click(screen.getAllByRole("button", { name: "List view" })[0]);
    fireEvent.click(screen.getAllByRole("button", { name: "Transfers" })[0]);
    await act(flush);
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("renames from a row's right-click menu", async () => {
    answer("op:files.rename", entry("/Users/me/done.txt"));
    await openHome();
    fireEvent.contextMenu(row("todo.txt"));
    const rename = await screen.findByRole("menuitem", { name: /Rename/ });
    fireEvent.click(rename);
    const field = await screen.findByDisplayValue("todo.txt");
    fireEvent.change(field, { target: { value: "done.txt" } });
    fireEvent.submit(field.closest("form") ?? field);
    await waitFor(() =>
      expect(sent("op:files.rename")).toEqual([{ path: "/Users/me/todo.txt", name: "done.txt" }]),
    );
  });

  it("refreshes and shows hidden files from the more menu", async () => {
    await openHome();
    const more = screen.getAllByRole("button", { name: "More file actions" })[0];
    fireEvent.keyDown(more, { key: "Enter" });
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: /Show hidden files/ }));
    await waitFor(() =>
      expect(sent("files_watch_open")).toContainEqual({ path: "/Users/me", hidden: true }),
    );
  });

  it("lists the Trash and other quick places", async () => {
    answer("op:files.trashed", [
      {
        id: "t1",
        name: "gone.txt",
        originalPath: "/Users/me/gone.txt",
        trashedPath: "/T/gone.txt",
        trashedAt: when,
        kind: "file",
        size: 3,
      },
    ]);
    answer("op:files.put_back", { created: [], failed: [], cancelled: false });
    page();
    await screen.findAllByText("notes.txt");
    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    expect((await screen.findAllByText("gone.txt")).length).toBeGreaterThan(0);
    fireEvent.click(row("gone.txt"));
    await act(flush);
    answer("op:files.collection", []);
    fireEvent.click(screen.getByRole("button", { name: "Screenshots" }));
    fireEvent.click(screen.getByRole("button", { name: "Starred" }));
    await act(flush);
  });

  it("runs a file's actions from its right-click menu", async () => {
    answer("op:files.duplicate", ["/Users/me/todo copy.txt"]);
    answer("op:files.compress", "/Users/me/todo.zip");
    answer("op:files.make_link", "/Users/me/todo alias");
    answer("op:files.star", null);
    answer("files_clipboard_set", undefined);
    await openHome();
    const pick = async (name: RegExp) => {
      fireEvent.contextMenu(row("todo.txt"));
      fireEvent.click(await screen.findByRole("menuitem", { name }));
      await act(flush);
    };
    await pick(/^Duplicate/);
    await pick(/^Compress/);
    await pick(/^Make alias/);
    await pick(/^Star/);
    await pick(/^Copy(?! path)/);
    await pick(/^Cut/);
    await pick(/^Quick Look/);
    await waitFor(() =>
      expect(sent("op:files.duplicate")).toEqual([{ paths: ["/Users/me/todo.txt"] }]),
    );
    expect(sent("op:files.compress")).toEqual([{ paths: ["/Users/me/todo.txt"] }]);
    expect(sent("op:files.make_link")).toEqual([{ path: "/Users/me/todo.txt" }]);
    expect(sent("op:files.star")).toEqual([{ paths: ["/Users/me/todo.txt"], on: true }]);
    expect(sent("files_clipboard_set").length).toBeGreaterThan(0);
  });

  it("opens a file's attributes and a folder's tools from the menu", async () => {
    answer("op:files.duplicates", []);
    answer("op:files.size_tree", []);
    await openHome();
    fireEvent.contextMenu(row("todo.txt"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /^Attributes/ }));
    expect(await screen.findByText("Attributes of “todo.txt”")).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "Cancel" }).at(-1) as HTMLElement);
    await act(flush);
    fireEvent.contextMenu(row("Projects"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /^Find duplicates/ }));
    expect(await screen.findByText("Duplicates in Projects")).toBeTruthy();
    await waitFor(() =>
      expect(sent("op:files.duplicates")).toEqual([{ dir: "/Users/me/Projects" }]),
    );
  });

  it("renames several picked files at once", async () => {
    answer("op:files.rename_preview", []);
    await openHome();
    fireEvent.click(row("todo.txt"));
    fireEvent.click(row("photo.png"), { metaKey: true, ctrlKey: true });
    fireEvent.contextMenu(row("photo.png"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /^Rename 2 items/ }));
    expect(await screen.findByText("Rename 2 items")).toBeTruthy();
  });

  it("puts trashed items back from their menu", async () => {
    answer("op:files.trashed", [
      {
        id: "t1",
        name: "gone.txt",
        originalPath: "/Users/me/gone.txt",
        trashedPath: "/T/gone.txt",
        trashedAt: when,
        kind: "file",
        size: 3,
      },
    ]);
    answer("op:files.put_back", { created: [], failed: [], cancelled: false });
    page();
    await screen.findAllByText("notes.txt");
    fireEvent.click(screen.getByRole("button", { name: "Trash" }));
    await screen.findAllByText("gone.txt");
    fireEvent.contextMenu(row("gone.txt"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /^Put back/ }));
    await waitFor(() => expect(sent("op:files.put_back")).toEqual([{ ids: ["t1"] }]));
  });

  it("suggests places and files while searching, and opens the one picked", async () => {
    answer("files_search", [entry("/Users/me/Downloads/report.pdf")]);
    answer("sources_search", []);
    await openHome();
    const search = screen
      .getAllByRole("combobox")
      .find((each) => each.tagName === "INPUT") as HTMLElement;
    fireEvent.focus(search);
    fireEvent.change(search, { target: { value: "down" } });
    expect((await screen.findAllByText("Downloads")).length).toBeGreaterThan(0);
    await waitFor(() => expect(screen.getAllByText("report.pdf").length).toBeGreaterThan(0), {
      timeout: 3000,
    });
    fireEvent.keyDown(search, { key: "Enter" });
    await act(flush);
    expect(screen.queryByRole("combobox", { name: "Search Downloads" })).toBeNull();
    expect(search.getAttribute("aria-activedescendant")).toBeNull();
    fireEvent.keyDown(search, { key: "ArrowDown" });
    const picked = document.getElementById(search.getAttribute("aria-activedescendant") ?? "");
    expect(picked?.textContent).toContain("Downloads");
    expect(picked?.getAttribute("aria-selected")).toBe("true");
    expect(document.getElementById(search.getAttribute("aria-controls") ?? "")).toBeTruthy();
    fireEvent.keyDown(search, { key: "Enter" });
    expect(await screen.findByRole("combobox", { name: "Search Downloads" })).toBeTruthy();
  });
});
