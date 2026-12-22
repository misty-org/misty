import { describe, expect, it, vi } from "vitest";
import {
  extractWorkTabs,
  isSyncableWorkRoute,
  mergeRemoteBots,
  mergeWorkTabs,
  mergeWorkspaces,
  pushWorkSync,
  type SyncedWorkTab,
} from "./work_sync";
import type { LocalWorkspaceEntry } from "./workspaces/catalog";
import type { RemoteBotEntry } from "./bot_registry";
import type { WorkspaceTab } from "@/features/app-windows";

const apiMocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  apiResponse: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({
  apiRequest: apiMocks.apiRequest,
  apiResponse: apiMocks.apiResponse,
}));

describe("isSyncableWorkRoute & extractWorkTabs", () => {
  it("keeps only account-local Work routes and excludes Shared Space and chat routes", () => {
    expect(isSyncableWorkRoute("/work")).toBe(true);
    expect(isSyncableWorkRoute("/work?workspace=local-1")).toBe(true);
    expect(isSyncableWorkRoute("/tasks")).toBe(true);
    expect(isSyncableWorkRoute("/hub")).toBe(true);
    expect(isSyncableWorkRoute("/automations")).toBe(true);

    expect(isSyncableWorkRoute("/spaces/team-1/chat/general")).toBe(false);
    expect(isSyncableWorkRoute("/spaces/team-1/artifacts")).toBe(false);
    expect(isSyncableWorkRoute("/chats")).toBe(false);
    expect(isSyncableWorkRoute("/chats/dm-1")).toBe(false);
  });

  it("extracts deduplicated syncable Work tabs", () => {
    const makeTab = (id: string, route: string, title: string, lastFocusedAt: number) =>
      ({
        id,
        title,
        focusedPaneId: `p-${id}`,
        root: {
          type: "leaf",
          id: `p-${id}`,
          activeViewId: `v-${id}`,
          views: [{ id: `v-${id}`, route, title, lastFocusedAt }],
        },
      }) as unknown as WorkspaceTab;

    const tabs = [
      makeTab("t1", "/work?workspace=a", "Repo A", 10),
      makeTab("t2", "/spaces/s1/chat/c1", "Space Chat", 20),
      makeTab("t3", "/work?workspace=a", "Duplicate", 30),
      makeTab("t4", "/tasks", "Tasks", 40),
    ];
    expect(extractWorkTabs(tabs)).toEqual([
      { id: "t1", route: "/work?workspace=a", title: "Repo A", updatedAt: 10 },
      { id: "t4", route: "/tasks", title: "Tasks", updatedAt: 40 },
    ]);
  });
});

describe("mergeWorkspaces, mergeRemoteBots & mergeWorkTabs", () => {
  it("merges workspaces by id using newest timestamp and strips invalid remote entries", () => {
    const local: LocalWorkspaceEntry[] = [
      {
        id: "local-11111111-1111-1111-1111-111111111111",
        name: "Alpha Local",
        status: "in-progress",
        lastActivityAt: 100,
        archived: false,
      },
    ];
    const remote: LocalWorkspaceEntry[] = [
      {
        id: "local-11111111-1111-1111-1111-111111111111",
        name: "Alpha Remote Newer",
        status: "in-progress",
        lastActivityAt: 200,
        archived: false,
      },
      {
        id: "local-22222222-2222-2222-2222-222222222222",
        name: "Beta Remote",
        status: "todo",
        lastActivityAt: 150,
        archived: false,
      },
      {
        id: "bad-id",
        name: "Invalid",
        status: "todo",
        lastActivityAt: 999,
        archived: false,
      },
    ];
    const merged = mergeWorkspaces(local, remote);
    expect(merged.map((w) => [w.id, w.name])).toEqual([
      ["local-11111111-1111-1111-1111-111111111111", "Alpha Remote Newer"],
      ["local-22222222-2222-2222-2222-222222222222", "Beta Remote"],
    ]);
  });

  it("merges remote bots and filters out bots pointing to the current device", () => {
    const local: RemoteBotEntry[] = [
      {
        id: "bot-1",
        name: "Build Bot",
        hostId: "ssh:prod-box",
        hostLabel: "prod-box",
        folder: "~/app",
        createdAt: 10,
        lastOpenedAt: 50,
      },
    ];
    const remote: RemoteBotEntry[] = [
      {
        id: "bot-1",
        name: "Build Bot Updated",
        hostId: "ssh:prod-box",
        hostLabel: "prod-box",
        folder: "~/app",
        createdAt: 10,
        lastOpenedAt: 90,
      },
      {
        id: "bot-self",
        name: "Points To This Mac",
        hostId: "device:mac-b",
        hostLabel: "Mac B",
        folder: "~",
        createdAt: 20,
        lastOpenedAt: 100,
      },
      {
        id: "bot-other",
        name: "Studio Bot",
        hostId: "device:mac-a",
        hostLabel: "Mac A",
        folder: "~",
        createdAt: 20,
        lastOpenedAt: 80,
      },
    ];
    const merged = mergeRemoteBots(local, remote, "mac-b");
    expect(merged.map((b) => [b.id, b.name])).toEqual([
      ["bot-1", "Build Bot Updated"],
      ["bot-other", "Studio Bot"],
    ]);
  });

  it("deduplicates Work tabs by route keeping the newest timestamp", () => {
    const local: SyncedWorkTab[] = [{ id: "t1", route: "/work", title: "Work", updatedAt: 10 }];
    const remote: SyncedWorkTab[] = [
      { id: "t2", route: "/work", title: "Work Newer", updatedAt: 50 },
      { id: "t3", route: "/hub", title: "Hub", updatedAt: 25 },
      { id: "t4", route: "/spaces/s1/chat/c1", title: "Ignored", updatedAt: 999 },
    ];
    expect(mergeWorkTabs(local, remote)).toEqual([
      { id: "t2", route: "/work", title: "Work Newer", updatedAt: 50 },
      { id: "t3", route: "/hub", title: "Hub", updatedAt: 25 },
    ]);
  });
});

describe("pushWorkSync", () => {
  it("returns ok snapshot on 200 and conflict snapshot on 409", async () => {
    apiMocks.apiResponse.mockResolvedValueOnce({
      ok: true,
      status: 200,
      json: async () => ({ revision: 2, workspaces: [], tabs: [], bots: [] }),
    });
    const okRes = await pushWorkSync(1, { workspaces: [], tabs: [], bots: [] });
    expect(okRes).toEqual({
      ok: true,
      snapshot: {
        revision: 2,
        workspaces: [],
        tabs: [],
        bots: [],
        presets: [],
        workspace_overrides: [],
        automation_owners: [],
        updated_at: undefined,
      },
    });

    apiMocks.apiResponse.mockResolvedValueOnce({
      ok: false,
      status: 409,
      json: async () => ({
        error: "revision_conflict",
        current: { revision: 3, workspaces: [], tabs: [], bots: [] },
      }),
    });
    const conflictRes = await pushWorkSync(1, { workspaces: [], tabs: [], bots: [] });
    expect(conflictRes).toEqual({
      ok: false,
      conflict: {
        revision: 3,
        workspaces: [],
        tabs: [],
        bots: [],
        presets: [],
        workspace_overrides: [],
        automation_owners: [],
        updated_at: undefined,
      },
    });
  });
});
