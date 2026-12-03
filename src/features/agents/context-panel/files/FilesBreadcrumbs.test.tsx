import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ selectPath: vi.fn(), revealDir: vi.fn(), activateFile: vi.fn() }));
vi.mock("./files_store", async () => {
  const { create } = await import("zustand");
  const paths = await import("./paths");
  const useFilesStore = create<Record<string, unknown>>(() => ({
    root: "/repo",
    activeFilePath: null,
    selectedPath: null,
    selectedIsDir: false,
    selectPath: m.selectPath,
    revealDir: m.revealDir,
    activateFile: m.activateFile,
  }));
  return { useFilesStore, fileName: paths.fileName };
});

import { FilesBreadcrumbs } from "./FilesBreadcrumbs";
import { useFilesStore } from "./files_store";

beforeEach(() => {
  for (const fn of Object.values(m)) fn.mockReset();
  useFilesStore.setState({
    root: "/repo",
    activeFilePath: null,
    selectedPath: null,
    selectedIsDir: false,
  });
});
afterEach(cleanup);

describe("FilesBreadcrumbs", () => {
  it("shows only the picker at the folder's root", () => {
    render(<FilesBreadcrumbs folder="/repo" picker={<span>Picker</span>} />);
    expect(screen.getByText("Picker")).toBeTruthy();
    expect(screen.queryAllByRole("button")).toHaveLength(0);
  });

  it("shows the open file's folders, folding all but the nearest two", async () => {
    useFilesStore.setState({ activeFilePath: "/repo/a/b/c/d/file.ts" });
    render(<FilesBreadcrumbs folder="/repo" picker={null} />);
    expect(screen.getByText("file.ts")).toBeTruthy();
    expect(screen.getByRole("button", { name: "c" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "d" }));
    expect(m.activateFile).toHaveBeenCalledWith(null);
    expect(m.selectPath).toHaveBeenCalledWith("/repo/a/b/c/d", true);
    expect(m.revealDir).toHaveBeenCalledWith("/repo/a/b/c/d");
    fireEvent.pointerDown(screen.getByRole("button", { name: "Folders above" }), {
      button: 0,
      pointerType: "mouse",
    });
    fireEvent.click(await screen.findByRole("menuitem", { name: "a" }));
    expect(m.selectPath).toHaveBeenLastCalledWith("/repo/a", true);
  });

  it("marks a picked folder as where you are", () => {
    useFilesStore.setState({ selectedPath: "/repo/src", selectedIsDir: true });
    render(<FilesBreadcrumbs folder="/repo" picker={null} />);
    expect(screen.getByRole("button", { name: "src" }).getAttribute("aria-current")).toBe(
      "location",
    );
  });

  it("ignores a selection from another folder", () => {
    useFilesStore.setState({ root: "/other", selectedPath: "/other/x.ts" });
    render(<FilesBreadcrumbs folder="/repo" picker={null} />);
    expect(screen.queryByText("x.ts")).toBeNull();
  });
});
