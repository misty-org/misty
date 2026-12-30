import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { answer } from "@/features/file-manager/tests/native";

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

import { formatDate } from "@/features/file-manager/format";
import {
  entry,
  openHome,
  pointer,
  readyFiles,
  row,
  when,
} from "@/features/file-manager/tests/FilesPageSetup";

const added = Date.UTC(2025, 0, 5);

beforeEach(() => {
  localStorage.clear();
  readyFiles();
});
afterEach(cleanup);

const items = () => screen.getByRole("group", { name: "Items" });
const headers = () =>
  within(items())
    .getAllByRole("columnheader")
    .map((each) => each.getAttribute("aria-label"))
    .filter((name) => name !== "Actions");
const showColumn = async (name: string) => {
  fireEvent.keyDown(within(items()).getByRole("button", { name: "Columns" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitemcheckbox", { name }));
  fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
  await waitFor(() => expect(headers()).toContain(name));
};

describe("the list of files", () => {
  it("shows tags and the date added once chosen, and nothing where they aren't known", async () => {
    answer("files_watch_open", (args: Record<string, unknown>) => ({
      id: `w${args.path}`,
      path: args.path,
      entries:
        args.path === "/Users/me"
          ? [
              {
                ...entry("/Users/me/todo.txt", { tags: [{ name: "Red", color: 6 }] }),
                addedMs: added,
              },
              entry("/Users/me/photo.png"),
            ]
          : [],
    }));
    await openHome();
    expect(headers()).toEqual(["Name", "Modified", "Size", "Kind"]);
    await showColumn("Tags");
    await showColumn("Date added");
    expect(headers()).toEqual(["Name", "Modified", "Size", "Kind", "Tags", "Date added"]);
    const cells = (name: string) =>
      [...row(name).querySelectorAll("td, [role=gridcell]")].map((cell) => cell.textContent);
    expect(cells("todo.txt")).toEqual(expect.arrayContaining(["Red", formatDate(added)]));
    expect(cells("photo.png")).toContain(formatDate(when));
    expect(cells("photo.png")).not.toContain("Red");
    expect(cells("photo.png")).not.toContain(formatDate(added));
  });

  it("lets go of the selection on a press on empty space", async () => {
    await openHome();
    const selected = () => row("todo.txt").getAttribute("aria-selected");
    fireEvent.click(within(items()).getByText("todo.txt"));
    await waitFor(() => expect(selected()).toBe("true"));
    const space = within(items()).getByRole("grid").parentElement as HTMLElement;
    pointer(space, "pointerdown", 300, 700);
    pointer(window, "pointerup", 300, 700);
    await waitFor(() => expect(selected()).toBe("false"));
  });
});
