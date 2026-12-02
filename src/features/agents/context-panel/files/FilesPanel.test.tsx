import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({ closeFile: vi.fn(), moveOpenFile: vi.fn(), hydrate: vi.fn() }));

vi.mock("./files_store", async () => {
  const { create } = await import("zustand");
  const paths = await import("./paths");
  const useFilesStore = create<Record<string, unknown>>((set) => ({
    root: "",
    searchRoot: null,
    openFiles: [] as string[],
    activeFilePath: null,
    dirtyPaths: {},
    setRoot: (root: string) => set({ root }),
    activateFile: (path: string | null) => set({ activeFilePath: path }),
    closeFile: m.closeFile,
    moveOpenFile: m.moveOpenFile,
  }));
  return { useFilesStore, fileName: paths.fileName };
});
vi.mock("./tree_preferences", () => ({
  useTreePreferences: { getState: () => ({ hydrate: m.hydrate }) },
}));
vi.mock("./FileTree", () => ({ FileTree: () => <div>File tree</div> }));
vi.mock("./FileSearchOverlay", () => ({
  FileSearchOverlay: (props: { searchRoot: string }) => <div>Searching {props.searchRoot}</div>,
}));
vi.mock("@/features/agents/context-panel/editor/EditorPane", () => ({
  default: (props: { path: string }) => <div>Editing {props.path}</div>,
}));

import { CloseFileDialog, FileTabs, FilesPanel } from "./FilesPanel";
import { useFilesStore } from "./files_store";

beforeEach(() => {
  for (const fn of Object.values(m)) fn.mockReset();
  m.hydrate.mockResolvedValue(undefined);
  useFilesStore.setState({
    root: "",
    searchRoot: null,
    openFiles: [],
    activeFilePath: null,
    dirtyPaths: {},
  });
});
afterEach(cleanup);

describe("FilesPanel", () => {
  it("roots the tree at the chat's folder and shows a search over it", () => {
    useFilesStore.setState({ searchRoot: "/repo/src" });
    render(<FilesPanel folder="/repo" />);
    expect(screen.getByText("File tree")).toBeTruthy();
    expect(screen.getByText("Searching /repo/src")).toBeTruthy();
    expect(m.hydrate).toHaveBeenCalled();
    expect(screen.queryByRole("tablist")).toBeNull();
  });

  it("switches between the tree and open files, and closes a saved file at once", async () => {
    useFilesStore.setState({
      openFiles: ["/repo/a.ts", "/repo/b.md"],
      activeFilePath: "/repo/a.ts",
    });
    render(<FilesPanel folder="/repo" />);
    expect(await screen.findByText("Editing /repo/a.ts")).toBeTruthy();
    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((tab) => tab.textContent)).toEqual([
      "Files",
      expect.stringMatching(/a\.ts$/),
      expect.stringMatching(/b\.md$/),
    ]);
    fireEvent.click(screen.getByText("Files"));
    expect(useFilesStore.getState().activeFilePath).toBeNull();
    fireEvent.click(screen.getByText("b.md"));
    expect(useFilesStore.getState().activeFilePath).toBe("/repo/b.md");
    fireEvent.click(screen.getByRole("button", { name: "Close a.ts" }));
    expect(m.closeFile).toHaveBeenCalledWith("/repo/a.ts");
  });

  it("asks before closing a file with unsaved edits", () => {
    useFilesStore.setState({
      openFiles: ["/repo/a.ts"],
      activeFilePath: null,
      dirtyPaths: { "/repo/a.ts": true },
    });
    render(<FilesPanel folder="/repo" />);
    expect(screen.getByLabelText("Unsaved")).toBeTruthy();
    fireEvent(
      screen.getAllByRole("tab")[1]!,
      new MouseEvent("auxclick", { bubbles: true, button: 1 }),
    );
    expect(screen.getByText("Close without saving?")).toBeTruthy();
    expect(screen.getByText("Your edits to “a.ts” will be lost.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Keep editing" }));
    expect(m.closeFile).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close a.ts" }));
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(m.closeFile).toHaveBeenCalledWith("/repo/a.ts");
  });

  it("reorders open files by dragging one onto another", () => {
    useFilesStore.setState({ openFiles: ["/repo/a.ts", "/repo/b.ts"], activeFilePath: null });
    render(<FileTabs onClose={vi.fn()} withTree={false} blocks />);
    const [first, second] = screen.getAllByRole("tab");
    fireEvent.dragStart(first!, { dataTransfer: { effectAllowed: "" } });
    fireEvent.dragOver(second!);
    fireEvent.drop(second!);
    expect(m.moveOpenFile).toHaveBeenCalledWith("/repo/a.ts", 1);
    fireEvent.dragEnd(first!);
  });

  it("shows nothing until the tree moves to the folder", () => {
    useFilesStore.setState({ setRoot: () => undefined, root: "/other" });
    const { container } = render(<FilesPanel folder="/repo" />);
    expect(container.textContent).toBe("");
  });

  it("closes the dialog with nothing picked", () => {
    const onDone = vi.fn();
    render(<CloseFileDialog path={null} onDone={onDone} />);
    expect(screen.queryByText("Close without saving?")).toBeNull();
  });
});
