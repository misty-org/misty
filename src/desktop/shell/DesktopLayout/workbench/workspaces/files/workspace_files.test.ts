import { findNameMatches, prepareFileNameFilterPaths } from "./explorer_name_matches";
import { searchWorkspaceFiles } from "./workspace_files";
import { beforeEach, expect, it, vi } from "vitest";
import {
  indexWorkspaceFiles,
  listWorkspaceDirectory,
  readWorkspaceFile,
  workspaceMatches,
  workspaceLinkTarget,
} from "./workspace_files";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
const owner = { account: "alice", root: "/trees/my-feature" };
beforeEach(() => invoke.mockReset());

it("passes the exact worktree and account to every scoped file command", async () => {
  invoke.mockResolvedValueOnce([
    { name: "demo10", isDir: false },
    { name: "demo2", isDir: false },
    { name: "src", isDir: true },
    { name: ".git", isDir: false },
  ]);
  expect((await listWorkspaceDirectory(owner, "")).map((item) => item.name)).toEqual([
    "src",
    "demo2",
    "demo10",
  ]);
  expect(invoke).toHaveBeenLastCalledWith("project_list_dir", {
    account: "alice",
    path: owner.root,
    workspaceRoot: owner.root,
  });
  invoke
    .mockResolvedValueOnce({ kind: "image", text: null })
    .mockResolvedValueOnce(new ArrayBuffer(2));
  const read = await readWorkspaceFile(owner, "src/icon.png");
  const expected = {
    account: "alice",
    path: owner.root + "/src/icon.png",
    workspaceRoot: owner.root,
  };
  expect(read.blob?.size).toBe(2);
  expect(invoke).toHaveBeenCalledWith("project_read_file", expected);
  expect(invoke).toHaveBeenCalledWith("project_read_bytes", expected);
});

it("resolves native paths on Windows while preserving relative search spelling", async () => {
  const root = "C:\\Work\\feature";
  invoke.mockResolvedValueOnce({ kind: "text", text: "hello" });
  await readWorkspaceFile({ account: "alice", root }, "src/Main.ts");
  expect(invoke).toHaveBeenCalledWith("project_read_file", {
    account: "alice",
    workspaceRoot: root,
    path: "C:\\Work\\feature\\src\\Main.ts",
  });
});

it("filters malformed index entries and never resolves sibling paths from a pasted query", async () => {
  const unsafe = [
    "../escape",
    "src/../../outside",
    "/absolute",
    "C:/drive",
    "src\\escape",
    ".git/config",
    "src/.GIT/index",
    "file:stream",
    "src//file",
  ];
  for (const name of unsafe) await expect(readWorkspaceFile(owner, name)).rejects.toThrow();
  await expect(listWorkspaceDirectory({ account: "", root: "/dir" }, "")).rejects.toThrow();
  expect(invoke).not.toHaveBeenCalled();
  invoke.mockResolvedValueOnce([...unsafe, "src/foo.ts"].map((rel) => ({ rel, isDir: false })));
  expect(await indexWorkspaceFiles(owner)).toEqual(["src/foo.ts"]);
});

it("uses Orca path scoring and only recent files still in this worktree", () => {
  const files = ["src/QuickOpen.tsx", "src/use-quick-open.ts", "src/FooTest.ts", "src/café.ts"];
  expect(
    workspaceMatches("quick open:15:4", files, [
      "outside/QuickOpen.java",
      "src/use-quick-open.ts",
    ])[0],
  ).toEqual({ relative: "src/use-quick-open.ts", line: 15, column: 4 });
  expect(workspaceMatches("cafe\u0301", files, [])[0].relative).toBe("src/café.ts");
  expect(workspaceMatches("quickopen", files, [])[0].relative).toBe("src/QuickOpen.tsx");
  expect(workspaceMatches("🐳".repeat(600), files, [])).toEqual([]);
});

it("rejects legacy absolute paths and traversal in combined search results", async () => {
  const filters = {
    caseSensitive: false,
    wholeWord: false,
    regex: false,
    include: "",
    exclude: "",
  };
  for (const path of ["/other/secret", "../elsewhere", ".git/config"]) {
    invoke.mockResolvedValueOnce([{ path, line: 1, column: 2, text: "other" }]);
    await expect(searchWorkspaceFiles(owner, "term", filters)).rejects.toThrow(/verify/);
  }
});
it("uses Orca name matching over Unicode file names and ranks name hits above directory hits", () => {
  const candidates = prepareFileNameFilterPaths(["demo/index.ts", "lib/demo.ts", "src/café.ts"]);
  expect(findNameMatches({ candidates, query: "demo ts", limit: 1 })).toMatchObject({
    total: 2,
    matches: [{ relativePath: "lib/demo.ts" }],
  });
  expect(findNameMatches({ candidates, query: "cafe\u0301", limit: 5 }).matches[0]?.name).toBe(
    "café.ts",
  );
});

it("resolves relative Markdown references strictly inside the linked checkout", () => {
  const resolve = (href: string) => workspaceLinkTarget("docs/guide.md", href);
  expect(resolve("../lib/one%20two.ts#L5C3")).toEqual({
    relative: "lib/one two.ts",
    line: 5,
    column: 3,
  });
  expect(resolve("next.md?from=here")).toEqual({ relative: "docs/next.md" });
  for (const href of [
    "../../secret",
    "%2e%2e/%2e%2e/secret",
    "/project",
    "//remote",
    "file:/elsewhere",
    "../.git/config",
    "javascript:alert(1)",
    "x%00.txt",
    "C:/local",
    "%5cserver",
    "%xx",
    "#notes",
  ])
    expect(resolve(href)).toBeNull();
  expect(invoke).not.toHaveBeenCalled();
});
