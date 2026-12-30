import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { beginWorkspaceReview } from "./workspace_review";
import { documentKey, useWorkspaceDrafts } from "./workspace_drafts";

const local = vi.hoisted(() => ({
  scope: "alice/personal/window",
  source: {} as Record<string, unknown>,
  invoke: vi.fn(),
  open: vi.fn(),
}));
vi.mock("@/shared/lib/device_setting_map", () => ({ createDeviceSettingMap: () => ({}) }));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/work_draft", () => ({
  currentWorkScope: () => local.scope,
  openWorkDraft: local.open,
}));
vi.mock("@/features/agents/project_repository", () => ({ isChatEditorDirty: () => false }));
vi.mock("./workspace_file_target", () => ({
  useFileTarget: { getState: () => ({ source: local.source }) },
}));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));

const owner = {
  scope: "alice/personal/window",
  account: "alice",
  workspaceId: "workspace",
  viewId: "view",
  root: "/approved/worktree",
};
const path = "src/demo.ts";
const raw = "one\r\ntwo";
const revision = "8".repeat(64);
const file = { kind: "text", text: raw, revision, truncated: false };
const prompt = 'File: src/demo.ts\nLine 1\nUser comment: "Review this."';
const begin = () => beginWorkspaceReview(owner, path, raw, revision, "one\ntwo");
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(local, {
    scope: owner.scope,
    source: { ...owner, id: owner.workspaceId },
  });
  local.invoke.mockImplementation(async (op) => {
    if (op === "project_read_file") return file;
    throw Error("Unexpected operation");
  });
});
afterEach(() => useWorkspaceDrafts.setState({ drafts: new Map() }));

it("checks the exact authorized file and puts the note in its workspace's draft", async () => {
  const save = begin();
  expect(local.invoke).not.toHaveBeenCalled();
  await save(prompt, () => true);
  expect(local.invoke.mock.calls).toEqual([
    [
      "project_read_file",
      { account: "alice", workspaceRoot: owner.root, path: owner.root + "/" + path },
    ],
  ]);
  expect(local.open).toHaveBeenCalledExactlyOnceWith("workspace", prompt);
});

it("stops when the account, profile or window changed", async () => {
  const save = begin();
  local.scope = "other";
  await expect(save(prompt, () => true)).rejects.toThrow();
  expect(local.invoke).not.toHaveBeenCalled();
  expect(local.open).not.toHaveBeenCalled();
});

it.each([
  { scope: "different" },
  { id: "sibling" },
  { viewId: "other" },
  { root: "/another/checkout" },
])("disallows mismatched file targets %j", (change) => {
  Object.assign(local.source, change);
  expect(begin).toThrow();
  expect(local.invoke).not.toHaveBeenCalled();
});

it.each([{ text: "changed" }, { revision: "other" }, { truncated: true }, { kind: "binary" }])(
  "refuses stale source metadata %j before drafting",
  async (change) => {
    local.invoke.mockResolvedValueOnce({ ...file, ...change });
    await expect(begin()(prompt, () => true)).rejects.toThrow(/workspace or file changed/);
    expect(local.invoke).toHaveBeenCalledOnce();
    expect(local.open).not.toHaveBeenCalled();
  },
);

it("retains an unsaved editor buffer and rejects a newer edit made during the approved read", async () => {
  const key = documentKey(owner, path);
  const draft = { owner, relative: path, original: raw, text: "local change", saving: false };
  useWorkspaceDrafts.setState({ drafts: new Map([[key, draft]]) });
  const save = beginWorkspaceReview(owner, path, raw, revision, draft.text);
  local.invoke.mockImplementationOnce(async () => {
    useWorkspaceDrafts.setState({ drafts: new Map([[key, { ...draft, text: "new edit" }]]) });
    return file;
  });
  await expect(save(prompt, () => true)).rejects.toThrow();
  expect(useWorkspaceDrafts.getState().drafts.get(key)?.text).toBe("new edit");
  expect(local.invoke).toHaveBeenCalledOnce();
});

it("aborts if focus or checkout changes during a read and does not disclose native errors", async () => {
  const save = begin();
  local.invoke.mockRejectedValueOnce(new Error("/private/device/file"));
  await expect(save(prompt, () => true)).rejects.toThrow("The workspace or file changed.");
  local.invoke.mockImplementationOnce(async () => {
    local.source = { ...local.source, root: "/other" };
    return file;
  });
  await expect(save(prompt, () => true)).rejects.toThrow();
  expect(local.invoke).toHaveBeenCalledTimes(2);
  expect(local.open).not.toHaveBeenCalled();
});
