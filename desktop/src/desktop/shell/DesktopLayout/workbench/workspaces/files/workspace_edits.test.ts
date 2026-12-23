import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { applyWorkspaceEdits, currentText } from "./workspace_edits";
import { documentKey, editFile, useWorkspaceDrafts, type EditorOwner } from "./workspace_drafts";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/app-windows", () => ({ setWorkspaceFileDirty: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({ isChatEditorDirty: () => false }));

const owner: EditorOwner = {
  account: "me",
  scope: "window",
  workspaceId: "workspace",
  viewId: "view",
  root: "/w",
};
const disk = new Map<string, string>();
let refuse: string | undefined;
const draft = (path: string) =>
  useWorkspaceDrafts.getState().drafts.get(documentKey(owner, path))?.text;
const edit = (line: number, from = 0) => ({
  range: { start: { line, character: from }, end: { line, character: from + 3 } },
  newText: "new",
});

beforeEach(() => {
  disk.clear();
  disk.set("a.ts", "old\n").set("b.ts", "x\r\nold\r\n").set("c.ts", "old\nx\n");
  refuse = undefined;
  invoke.mockImplementation(
    async (command: string, args: { path: string; expected: string; content: string }) => {
      const path = args.path.replace("/w/", "");
      if (command === "project_read_file")
        return { kind: "text", text: disk.get(path), size: 1, mtimeMs: 0, truncated: false };
      if (command === "project_write_file") {
        if (path === refuse || disk.get(path) !== args.expected) throw new Error("no");
        disk.set(path, args.content);
      }
    },
  );
});
afterEach(() => useWorkspaceDrafts.setState({ drafts: new Map() }));

it("changes open files in the editor and the others on disk", async () => {
  await expect(
    applyWorkspaceEdits(
      owner,
      [
        { relative: "a.ts", seen: "old\n", edits: [edit(0)] },
        { relative: "b.ts", edits: [edit(1)] },
      ],
      "old",
    ),
  ).resolves.toEqual({ unsaved: 1 });
  expect(disk.get("a.ts")).toBe("old\n");
  expect(draft("a.ts")).toBe("new\n");
  expect(await currentText(owner, "a.ts")).toBe("new\n");
  expect(disk.get("b.ts")).toBe("x\r\nnew\r\n");
});

it("keeps unsaved edits in a file the server only knows from the disk", async () => {
  editFile(owner, "c.ts", "old\nx\n", "old\nx\ntyped\n");
  await applyWorkspaceEdits(owner, [{ relative: "c.ts", edits: [edit(0)] }], "old");
  expect(draft("c.ts")).toBe("new\nx\ntyped\n");
  expect(disk.get("c.ts")).toBe("old\nx\n");
});

it("changes nothing when a file no longer has that name there", async () => {
  disk.set("b.ts", "x\ny\nold\n");
  const files = [
    { relative: "a.ts", edits: [edit(0)] },
    { relative: "b.ts", edits: [edit(1)] },
  ];
  await expect(applyWorkspaceEdits(owner, files, "old")).rejects.toThrow(/b\.ts changed/);
  expect(disk.get("a.ts")).toBe("old\n");
});

it("puts back what it wrote when a later file can't be written", async () => {
  refuse = "b.ts";
  const files = [
    { relative: "a.ts", edits: [edit(0)] },
    { relative: "c.ts", seen: "old\nx\n", edits: [edit(0)] },
    { relative: "b.ts", edits: [edit(1)] },
  ];
  await expect(applyWorkspaceEdits(owner, files, "old")).rejects.toThrow(/Nothing was changed/);
  expect(disk.get("a.ts")).toBe("old\n");
  expect(draft("c.ts")).toBeUndefined();
});
