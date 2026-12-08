import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  fileIndex: vi.fn(),
  folders: [] as string[],
  openFile: vi.fn(),
}));

vi.mock("./files_api", () => ({ filesAPI: { fileIndex: mocks.fileIndex } }));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  useChatFolders: {
    getState: () => ({
      byConversation: Object.fromEntries(
        mocks.folders.map((path, index) => [`c${index}`, { path, kind: "chat" }]),
      ),
    }),
  },
}));
vi.mock("./files_store", () => ({
  joinPath: (a: string, b: string) => `${a}/${b}`,
  useFilesStore: { getState: () => ({ openFile: mocks.openFile }) },
}));

import { openFolderFile, searchFolderFiles } from "./folder_file_search";
import { useFileIndex } from "./file_index";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";

const byName = (query: string) => (name: string) =>
  name.includes(query) ? 10 - name.length / 10 : 0;

beforeEach(() => {
  useFileIndex.setState({ byRoot: {} });
  mocks.fileIndex.mockReset();
  mocks.folders = [];
  mocks.openFile.mockReset();
});
afterEach(() => vi.useRealTimers());

describe("searchFolderFiles", () => {
  it("searches every lent folder's files, best match first, skipping folders", async () => {
    mocks.folders = ["/a", "/b"];
    mocks.fileIndex.mockImplementation(async (root: string) =>
      root === "/a"
        ? [
            { rel: "src", isDir: true },
            { rel: "src/app.ts", isDir: false },
            { rel: "readme.md", isDir: false },
          ]
        : [{ rel: "deep/nested/app.tsx", isDir: false }],
    );
    const hits = await searchFolderFiles(byName("app"));
    expect(hits.map((hit) => hit.path)).toEqual(["/a/src/app.ts", "/b/deep/nested/app.tsx"]);
    expect(hits[0]).toMatchObject({ folder: "/a", rel: "src/app.ts", name: "app.ts" });
  });

  it("keeps to the limit and uses an index that is already loaded", async () => {
    mocks.folders = ["/a"];
    useFileIndex.setState({
      byRoot: {
        "/a": {
          loading: false,
          loadedAt: Date.now(),
          entries: ["x1", "x2", "x3"].map((rel) => ({
            rel,
            name: rel,
            isDir: false,
            depth: 0,
            key: rel,
            nameStart: 0,
          })),
        },
      },
    });
    const hits = await searchFolderFiles(() => 1, 2);
    expect(hits).toHaveLength(2);
    expect(mocks.fileIndex).not.toHaveBeenCalled();
  });

  it("gives up waiting on a slow index with what it has", async () => {
    vi.useFakeTimers();
    mocks.folders = ["/slow"];
    mocks.fileIndex.mockReturnValue(new Promise(() => undefined));
    const pending = searchFolderFiles(() => 1);
    await vi.advanceTimersByTimeAsync(2600);
    expect(await pending).toEqual([]);
  });
});

describe("openFolderFile", () => {
  it("shows the files panel and opens the file", () => {
    useSidePanel.setState({ panes: [], active: null });
    expect(openFolderFile("/a/x.ts")).toBe("/agents");
    expect(useSidePanel.getState().active).toBe("files");
    expect(mocks.openFile).toHaveBeenCalledWith("/a/x.ts");
  });
});
