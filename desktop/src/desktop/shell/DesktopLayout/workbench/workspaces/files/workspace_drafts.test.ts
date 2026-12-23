import { afterEach, describe, expect, it, vi } from "vitest";

const dirtyCalls = vi.hoisted(() => vi.fn());
const saveMock = vi.hoisted(() => vi.fn().mockResolvedValue(undefined));

vi.mock("@/features/app-windows", () => ({
  setWorkspaceFileDirty: dirtyCalls,
}));
vi.mock("@/features/agents/project_repository", () => ({
  isChatEditorDirty: () => false,
}));
vi.mock("./workspace_files", () => ({
  workspaceAbsolutePath: (owner: { root: string }, relative: string) => `${owner.root}/${relative}`,
  saveWorkspaceFile: saveMock,
}));

import {
  discardFile,
  documentKey,
  editFile,
  onFileSaved,
  pendingPaths,
  saveFile,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";

const workOwner: EditorOwner = {
  scope: "global",
  workspaceId: "local-11111111-1111-1111-1111-111111111111",
  viewId: "work-tab",
  account: "acc-1",
  root: "/projects/acme",
};

const editorOwner: EditorOwner = {
  ...workOwner,
  viewId: "editor-tab",
};

afterEach(() => {
  useWorkspaceDrafts.setState({ drafts: new Map() });
  dirtyCalls.mockClear();
  saveMock.mockClear();
});

describe("shared workspace drafts across Work and Editor", () => {
  it("shares the same draft key for file paths across views while keeping view-level ownerKey distinct", () => {
    expect(documentKey(workOwner, "src/auth.ts")).toBe(documentKey(editorOwner, "src/auth.ts"));
    expect(documentKey(workOwner, "")).not.toBe(documentKey(editorOwner, ""));
  });

  it("propagates edits, pending paths, saves, and discards between Work and Editor", async () => {
    const savedInWork = vi.fn();
    const unsub = onFileSaved(workOwner, "src/auth.ts", savedInWork);

    editFile(workOwner, "src/auth.ts", "const a = 1;\n", "const a = 2;\n");

    const drafts = useWorkspaceDrafts.getState().drafts;
    expect(pendingPaths(drafts, editorOwner)).toEqual(["src/auth.ts"]);
    expect(drafts.get(documentKey(editorOwner, "src/auth.ts"))?.text).toBe("const a = 2;\n");

    editFile(editorOwner, "src/auth.ts", "const a = 1;\n", "const a = 3;\n");
    expect(useWorkspaceDrafts.getState().drafts.get(documentKey(workOwner, "src/auth.ts"))?.text).toBe(
      "const a = 3;\n",
    );

    await saveFile(editorOwner, "src/auth.ts");
    expect(saveMock).toHaveBeenCalledWith(editorOwner, "src/auth.ts", "const a = 1;\n", "const a = 3;\n");
    expect(savedInWork).toHaveBeenCalledWith("const a = 3;\n");
    expect(pendingPaths(useWorkspaceDrafts.getState().drafts, workOwner)).toEqual([]);

    editFile(editorOwner, "src/auth.ts", "const a = 3;\n", "const a = 4;\n");
    expect(discardFile(workOwner, "src/auth.ts")).toBe(true);
    expect(pendingPaths(useWorkspaceDrafts.getState().drafts, editorOwner)).toEqual([]);

    unsub();
  });
});
