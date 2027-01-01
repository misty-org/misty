import { beforeEach, expect, it, vi } from "vitest";
import type { Refused } from "@misty/agent-kit/host/refused";

const disk = vi.hoisted(() => ({
  file: { kind: "text", text: "", revision: "r1", truncated: false } as Record<string, unknown>,
  save: vi.fn(),
  dirty: vi.fn(() => false),
  mutate: vi.fn(async () => null),
  requireClosed: vi.fn(),
  search: vi.fn(),
}));
vi.mock("./openWorkspace", () => ({
  openWorkspace: async (_scope: string, _account: string, id: string) => ({
    name: id,
    folder: id === "w1" ? "/Users/me/shop" : undefined,
  }),
}));
vi.mock("./files/workspaceFilesHelpers", () => ({
  listWorkspaceDirectory: async () => [
    { name: "src", isDir: true, path: "/Users/me/shop/src", mutationRevision: "m1" },
  ],
  previewMimeType: (path: string) => (path.endsWith(".png") ? "image/png" : undefined),
  readWorkspaceFile: async () => ({ blob: new Blob(["png"]) }),
  readWorkspaceVersion: async () => ({ size: 3, mtimeMs: 7, ...disk.file }),
  saveWorkspaceFile: disk.save,
  searchWorkspaceFiles: disk.search,
  workspaceAbsolutePath: ({ root }: { root: string }, path: string) => `${root}/${path}`,
}));
vi.mock("./files/fileExplorerWrites", () => ({
  hasDirtyAt: disk.dirty,
  mutate: disk.mutate,
  requireClosed: disk.requireClosed,
}));
vi.mock("@features/agents/projectRepository", () => ({ hasPendingChatEditsIn: () => false }));
vi.mock("@shared/lib/checkoutUpdates", () => ({ checkoutChanged: vi.fn() }));

import { fileAnswers } from "./deviceFiles";

const owner = { account: "me", scope: "s" };
const file = { workspace: "w1", path: "a.ts" };
const refusal = (work: Promise<unknown>) =>
  work.then(
    () => undefined,
    (error: Refused) => error,
  );

beforeEach(() => {
  vi.clearAllMocks();
  disk.dirty.mockReturnValue(false);
  disk.file = { kind: "text", text: "one\r\ntwo\r\n", revision: "r1", truncated: false };
});

it("lists a folder without saying where it is on the computer", async () => {
  const answer = await fileAnswers["workspace.files.list"](owner, { workspace: "w1", path: "" });
  expect(answer).toEqual({
    entries: [{ name: "src", isDir: true, ignored: undefined, revision: "m1" }],
  });
  const none = await refusal(
    fileAnswers["workspace.files.list"](owner, { workspace: "w2", path: "" }),
  );
  expect(none?.message).toBe("This workspace has no folder on that computer.");
});

it("reads text with plain line endings, and pictures as bytes", async () => {
  const read = fileAnswers["workspace.files.read"];
  expect(await read(owner, file)).toMatchObject({ kind: "text", text: "one\ntwo\n", changedAt: 7 });
  disk.file = { kind: "binary", revision: "r1", truncated: false };
  expect(await read(owner, { workspace: "w1", path: "a.png" })).toMatchObject({
    data: btoa("png"),
  });
  expect(await read(owner, { workspace: "w1", path: "a.bin" })).not.toHaveProperty("data");
  disk.file = { ...disk.file, size: 5 << 20 };
  expect(await read(owner, { workspace: "w1", path: "a.png" })).not.toHaveProperty("data");
});

it("saves edits with the line endings the file had", async () => {
  const edits = [{ at: 4, remove: 3, insert: "2\n3" }];
  await fileAnswers["workspace.files.save"](owner, { ...file, revision: "r1", edits });
  expect(disk.save).toHaveBeenCalledWith(
    expect.objectContaining({ root: "/Users/me/shop" }),
    "a.ts",
    "one\r\ntwo\r\n",
    "one\r\n2\r\n3\r\n",
  );
});

it("never saves over another change or over unsaved edits on the computer", async () => {
  const save = (revision: string) =>
    refusal(fileAnswers["workspace.files.save"](owner, { ...file, revision, edits: [] }));
  expect((await save("r0"))?.code).toBe("changed");
  disk.dirty.mockReturnValue(true);
  expect((await save("r1"))?.message).toContain("unsaved changes");
  disk.dirty.mockReturnValue(false);
  disk.file = { ...disk.file, truncated: true };
  expect((await save("r1"))?.message).toContain("only be changed on the computer");
  expect(disk.save).not.toHaveBeenCalled();
});

it("won't trash a file that is open with edits", async () => {
  disk.requireClosed.mockImplementation(() => {
    throw new Error("Save it first.");
  });
  const change = { action: "trash", path: "a.ts", expected: "r1" } as const;
  await refusal(fileAnswers["workspace.files.change"](owner, { workspace: "w1", change }));
  expect(disk.mutate).not.toHaveBeenCalled();
  disk.requireClosed.mockReset();
  await fileAnswers["workspace.files.change"](owner, { workspace: "w1", change });
  expect(disk.mutate).toHaveBeenCalledWith(expect.anything(), {
    action: "trash",
    relative: "a.ts",
    expected: "r1",
  });
});

it("keeps a search short enough to send", async () => {
  disk.search.mockResolvedValue(
    Array.from({ length: 201 }, () => ({ path: "a", line: 1, column: 1, text: "x".repeat(900) })),
  );
  const found = await fileAnswers["workspace.files.search"](owner, { workspace: "w1", query: "x" });
  expect([found.hits.length, found.more, found.hits[0]!.text.length]).toEqual([200, true, 400]);
});
