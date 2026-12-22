import { describe, expect, it, vi } from "vitest";
import { mergeWorkspaces, pushWorkSync } from "./work_sync";
import type { LocalWorkspaceEntry } from "./workspaces/catalog";

const apiMocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  apiResponse: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({
  apiRequest: apiMocks.apiRequest,
  apiResponse: apiMocks.apiResponse,
}));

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
