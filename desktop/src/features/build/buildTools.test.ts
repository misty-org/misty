import { beforeEach, expect, it, vi } from "vitest";
import { fakeDeviceSettings } from "@/tests/mocks/fakeDeviceSettings";

const mocks = vi.hoisted(() => ({
  native: undefined as unknown as ReturnType<typeof fakeDeviceSettings>,
  running: {} as Record<string, { activeRunId?: string }>,
}));
vi.mock("@shared/platform/nativeInvoke", () => ({
  invoke: (command: string, args?: Record<string, unknown>) => mocks.native.invoke(command, args),
}));
vi.mock("@features/agents", () => ({ agentAccountId: () => "me" }));
vi.mock("@features/agents/sessions", () => ({
  useSessionRegistry: { getState: () => ({ sessionsById: {} }) },
}));
vi.mock("./RepositoryTreeSection", () => ({ admitLocalFolder: vi.fn() }));
vi.mock("./workspaces/workspaceStructuredSessionStore", () => ({
  useWorkspaceStructuredSessionStore: { getState: () => ({ sessions: mocks.running }) },
}));

import { buildTools } from "./buildTools";
import { createBuildThread, getBuildThread } from "./buildThreads";
import { addLocalRepository, getLocalRepositories } from "./repositoryRegistry";

let scope = "";
let tries = 0;
const here = () => ({ buildScope: scope, open: vi.fn() });

function shop(isGit = true) {
  const folder = addLocalRepository(scope, { path: "/shop", isGit, spaceId: null })!;
  const thread = createBuildThread(scope, {
    folderId: folder.id,
    folderPath: folder.path,
    worktreeMode: "local",
  });
  return { folder, thread };
}

beforeEach(() => {
  localStorage.clear();
  mocks.native = fakeDeviceSettings();
  mocks.running = {};
  scope = JSON.stringify(["me", "personal", `win-${tries++}`, "global"]);
});

it("changes only what it is given about a thread", () => {
  const { thread } = shop();
  const threadId = thread.id;
  const update = (input: Record<string, unknown>) =>
    buildTools.updateThread({ threadId, ...input }, here()).thread;
  expect(update({ title: " Fix cart ", labels: ["Bug"], note: "Ask Sam", pinned: true })).toEqual({
    id: threadId,
    title: "Fix cart",
    pinned: true,
    archived: false,
    labels: ["Bug"],
    note: "Ask Sam",
  });
  expect(getBuildThread(scope, threadId)?.customTitle).toBe(true);
  expect(update({ labels: [], note: "" })).toMatchObject({
    title: "Fix cart",
    pinned: true,
    labels: [],
    note: null,
  });
  expect(update({ archived: true }).archived).toBe(true);
  expect(update({ archived: false }).archived).toBe(false);
  expect(() => update({ title: " " })).toThrow(/empty/);
  expect(() => buildTools.updateThread({ threadId: "ghost" }, here())).toThrow(
    /build_list_threads/,
  );
});

it("neither archives nor removes what an agent still works in", () => {
  const { folder, thread } = shop();
  mocks.running = { [thread.id]: { activeRunId: "run" } };
  expect(() =>
    buildTools.updateThread({ threadId: thread.id, title: "New", archived: true }, here()),
  ).toThrow(/still works/);
  expect(getBuildThread(scope, thread.id)?.title).not.toBe("New");
  expect(() => buildTools.removeFolder({ folderId: folder.id }, here())).toThrow(/still works/);
  expect(getLocalRepositories(scope)).toHaveLength(1);
});

it("renames a folder, and takes it and its threads off the list", () => {
  const { folder, thread } = shop(false);
  const folderId = folder.id;
  expect(
    buildTools.updateFolder({ folderId, name: "Store", pinned: true }, here()).folder,
  ).toMatchObject({ name: "Store", pinned: true, worktrees: false });
  expect(() => buildTools.updateFolder({ folderId, worktrees: true }, here())).toThrow(/Git/);
  expect(buildTools.removeFolder({ folderId }, here())).toEqual({
    removed: "Store",
    threads: 1,
    filesKept: "/shop",
  });
  expect(getLocalRepositories(scope)).toHaveLength(0);
  expect(getBuildThread(scope, thread.id)).toBeUndefined();
});
