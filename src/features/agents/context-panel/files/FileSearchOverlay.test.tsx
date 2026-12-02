import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  searchText: vi.fn(),
  fileIndex: vi.fn(),
  closeSearch: vi.fn(),
  revealDir: vi.fn(),
  selectPath: vi.fn(),
  openFile: vi.fn(),
}));

vi.mock("./files_api", () => ({ filesAPI: { searchText: m.searchText, fileIndex: m.fileIndex } }));
vi.mock("@/features/agents/context-panel/project_api", () => ({
  errorText: (reason: Error) => reason.message,
}));
vi.mock("./files_store", async () => {
  const { create } = await import("zustand");
  const useFilesStore = create<Record<string, unknown>>((set) => ({
    root: "/repo",
    searchMode: "files",
    closeSearch: m.closeSearch,
    revealDir: m.revealDir,
    selectPath: m.selectPath,
    openFile: m.openFile,
    openSearch: (_root: string, mode: string) => set({ searchMode: mode }),
  }));
  return {
    useFilesStore,
    joinPath: (a: string, b: string) => `${a}/${b}`,
    fileName: (path: string) => path.split("/").pop(),
  };
});

import { FileSearchOverlay } from "./FileSearchOverlay";
import { useFilesStore } from "./files_store";
import { useFileIndex } from "./file_index";

const indexed = [
  { rel: "src", isDir: true },
  { rel: "src/button.tsx", isDir: false },
  { rel: "src/form.tsx", isDir: false },
  { rel: "docs/button.md", isDir: false },
];

beforeEach(() => {
  for (const fn of Object.values(m)) fn.mockReset();
  m.fileIndex.mockResolvedValue(indexed);
  m.searchText.mockResolvedValue([]);
  useFileIndex.setState({ byRoot: {} });
  useFilesStore.setState({ searchMode: "files", root: "/repo" });
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const type = (text: string) =>
  fireEvent.change(screen.getByRole("textbox"), { target: { value: text } });

describe("FileSearchOverlay", () => {
  it("finds files by name, moves through them with the arrows and opens one", async () => {
    render(<FileSearchOverlay searchRoot="/repo" />);
    await vi.waitFor(() => expect(useFileIndex.getState().byRoot["/repo"]?.loading).toBe(false));
    type("button");
    const options = screen.getAllByRole("option");
    expect(options.length).toBe(2);
    expect(options[0]!.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(window, { key: "ArrowDown" });
    fireEvent.keyDown(window, { key: "ArrowDown" });
    expect(screen.getAllByRole("option")[1]!.getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(window, { key: "ArrowUp" });
    fireEvent.mouseMove(screen.getAllByRole("option")[1]!);
    fireEvent.keyDown(window, { key: "Enter" });
    expect(m.openFile).toHaveBeenCalledTimes(1);
    expect(m.openFile.mock.calls[0]![0]).toMatch(/^\/repo\/.*button/);
    expect(m.closeSearch).toHaveBeenCalled();
  });

  it("reveals a folder it finds", async () => {
    render(<FileSearchOverlay searchRoot="/repo" />);
    await vi.waitFor(() => expect(useFileIndex.getState().byRoot["/repo"]?.loading).toBe(false));
    type("src");
    fireEvent.click(screen.getByText("src"));
    expect(m.revealDir).toHaveBeenCalledWith("/repo/src");
    expect(m.selectPath).toHaveBeenCalledWith("/repo/src", true);
  });

  it("says when nothing matches and closes on Escape or its button", async () => {
    render(<FileSearchOverlay searchRoot="/repo/src" />);
    expect(screen.getByRole("textbox").getAttribute("placeholder")).toBe("Search files in src");
    await vi.waitFor(() => expect(useFileIndex.getState().byRoot["/repo"]?.loading).toBe(false));
    type("zzz");
    expect(screen.getByText("No matches.")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Enter" });
    expect(m.openFile).not.toHaveBeenCalled();
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(screen.getByRole("button", { name: "Close search" }));
    expect(m.closeSearch).toHaveBeenCalledTimes(2);
  });

  it("searches inside files after a pause and opens a matching line", async () => {
    vi.useFakeTimers();
    m.searchText.mockResolvedValue([
      { path: "/repo/src/form.tsx", line: 12, text: "const button = 1" },
    ]);
    render(<FileSearchOverlay searchRoot="/repo" />);
    fireEvent.click(screen.getByRole("radio", { name: "Text" }));
    expect(screen.getByRole("listbox", { name: "Matching lines" })).toBeTruthy();
    type("button");
    expect(screen.getByRole("status")).toBeTruthy();
    await act(async () => vi.advanceTimersByTimeAsync(300));
    expect(m.searchText).toHaveBeenCalledWith("/repo", "button");
    expect(screen.getByText("form.tsx:12")).toBeTruthy();
    expect(screen.getByText("const button = 1")).toBeTruthy();
    fireEvent.click(screen.getByText("form.tsx:12"));
    expect(m.openFile).toHaveBeenCalledWith("/repo/src/form.tsx");
    type("");
    expect(screen.queryByRole("option")).toBeNull();
  });

  it("shows why a text search failed", async () => {
    vi.useFakeTimers();
    m.searchText.mockRejectedValue(new Error("ripgrep is missing"));
    useFilesStore.setState({ searchMode: "text" });
    render(<FileSearchOverlay searchRoot="/repo" />);
    type("x");
    await act(async () => vi.advanceTimersByTimeAsync(300));
    expect(screen.getByRole("alert").textContent).toBe("ripgrep is missing");
    expect(screen.getByText("No matches.")).toBeTruthy();
  });
});
