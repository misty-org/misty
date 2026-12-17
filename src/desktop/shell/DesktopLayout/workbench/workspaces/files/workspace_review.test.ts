import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { navigationKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import { beginWorkspaceReview } from "./workspace_review";
import { documentKey, useWorkspaceDrafts } from "./workspace_drafts";

const local = vi.hoisted(() => ({
  account: "alice",
  profile: "personal",
  spaceId: "space",
  window: "window",
  generation: 1,
  transition: false,
  source: {} as Record<string, unknown>,
  invoke: vi.fn(),
  route: vi.fn(),
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => local.account,
  readAPISessionGeneration: () => local.generation,
  isAPISessionTransitioning: () => local.transition,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: local.profile }),
  currentWindowId: () => local.window,
  spaceWindow: () => ({ spaceId: local.spaceId }),
}));
vi.mock("@/shared/lib/device_setting_map", () => ({ createDeviceSettingMap: () => ({}) }));
vi.mock(
  "@/features/agents",
  async () => import("@/features/agents/conversations/ask/draft_records"),
);
vi.mock("@/features/agents/project_repository", () => ({ isChatEditorDirty: () => false }));
vi.mock("./workspace_file_target", () => ({
  useFileTarget: { getState: () => ({ source: local.source }) },
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: local.route }));
vi.mock("@/native/invoke", () => ({ invoke: local.invoke }));

const owner = {
  scope: navigationKey("alice", "personal", "window", "space"),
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
const id = "24680123-2468-4123-8123-123456789012";
const begin = () => beginWorkspaceReview(owner, path, raw, revision, "one\ntwo");
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(local, {
    account: "alice",
    profile: "personal",
    spaceId: "space",
    window: "window",
    generation: 1,
    transition: false,
    source: { ...owner, id: owner.workspaceId },
  });
  local.invoke.mockImplementation(async (op) => {
    if (op === "project_read_file") return file;
    if (op === "agent_local_drafts") return { id, revision: id, text: prompt, savedAt: 1 };
    throw Error("Unexpected operation");
  });
});
afterEach(() => useWorkspaceDrafts.setState({ drafts: new Map() }));

it("checks the exact authorized file, creates only an encrypted local record, and opens its opaque route", async () => {
  const save = begin();
  expect(local.invoke).not.toHaveBeenCalled();
  await save(prompt, () => true);
  expect(local.invoke.mock.calls).toEqual([
    [
      "project_read_file",
      { account: "alice", workspaceRoot: owner.root, path: owner.root + "/" + path },
    ],
    [
      "agent_local_drafts",
      {
        owner: { account: "alice", profile: "personal", spaceId: "space" },
        operation: { action: "create", text: prompt },
      },
    ],
  ]);
  expect(local.route).toHaveBeenCalledExactlyOnceWith("/draft/" + id, true);
});

it.each([
  { account: "other" },
  { spaceId: "different" },
  { profile: "shared" },
  { window: "window2" },
  { generation: 2 },
  { transition: true },
])("invalidates the captured owner on %j", async (change) => {
  const save = begin();
  Object.assign(local, change);
  await expect(save(prompt, () => true)).rejects.toThrow();
  expect(local.invoke).not.toHaveBeenCalled();
  expect(local.route).not.toHaveBeenCalled();
});

it.each([
  { scope: "different" },
  { id: "sibling" },
  { viewId: "other" },
  { root: "/another/checkout" },
  { account: "unknown" },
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
    expect(local.route).not.toHaveBeenCalled();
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
  expect(local.route).not.toHaveBeenCalled();
});

it("does not navigate into a different Space after the encrypted save completes", async () => {
  local.invoke.mockResolvedValueOnce(file).mockImplementationOnce(async () => {
    local.spaceId = "different";
    return { id, revision: id, text: prompt, savedAt: 1 };
  });
  await expect(begin()(prompt, () => true)).rejects.toThrow();
  expect(local.route).not.toHaveBeenCalled();
});
