import { afterEach, expect, it, vi } from "vitest";
import { workspaceSymbols } from "./workspace_symbols";
import { useWorkspaceDrafts, documentKey } from "./workspace_drafts";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke }));
vi.mock("@/features/app-windows", () => ({ setWorkspaceFileDirty: vi.fn() }));
vi.mock("@/features/agents/project_repository", () => ({ isChatEditorDirty: () => false }));
const owner = {
  scope: "account-a",
  workspaceId: "workspace",
  root: "/approved",
  viewId: "v",
  account: "a",
};
afterEach(() => {
  vi.resetAllMocks();
  useWorkspaceDrafts.setState({ drafts: new Map() });
});
it("binds index, candidate reads, text searches and opening locations to this checkout", async () => {
  const open = vi.fn();
  const source = workspaceSymbols(owner, "main.ts", open);
  invoke
    .mockResolvedValueOnce([
      { rel: "ok.ts", isDir: false },
      { rel: "../other.ts", isDir: false },
    ])
    .mockResolvedValueOnce({ kind: "text", text: "one\r\ntwo" })
    .mockResolvedValueOnce([]);
  expect(await source.index()).toEqual(["ok.ts"]);
  expect(await source.read("ok.ts")).toBe("one\ntwo");
  await source.search("go", true, "*.ts");
  for (const [, args] of invoke.mock.calls)
    expect(args).toMatchObject({ workspaceRoot: "/approved", account: "a" });
  await expect(source.read("../outside.ts")).rejects.toThrow();
  source.open({ relative: "/outside.ts", line: 1, column: 1 });
  expect(open).not.toHaveBeenCalled();
  expect(invoke).toHaveBeenCalledTimes(3);
});
it("uses unsaved buffers only in the same account, view, checkout and workspace", () => {
  const source = workspaceSymbols(owner, "main.ts", vi.fn());
  const drafts = new Map();
  for (const [key, patch] of Object.entries({
    local: {},
    anotherAccount: { account: "b" },
    space: { scope: "space" },
    other: { workspaceId: "other" },
    view: { viewId: "other" },
    branch: { root: "/other" },
  })) {
    const candidate = { ...owner, ...patch };
    drafts.set(documentKey(candidate, "demo.ts"), {
      relative: "demo.ts",
      owner: candidate,
      text: key,
      original: "",
      saving: false,
    });
  }
  useWorkspaceDrafts.setState({ drafts });
  expect(source.drafts()).toEqual(new Map([["demo.ts", "local"]]));
});
