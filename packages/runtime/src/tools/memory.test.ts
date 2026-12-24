import { describe, expect, it, vi } from "vitest";
import { createDirectSpaceClients } from "../api_client.js";
import { createMistyToolRouter } from "./domains.js";

function setup() {
  const file = {
    id: "mf_1",
    space_id: "team",
    owner_user_id: "u1",
    path: "launch/notes.md",
    content: "Launch is May 4",
    is_public: false,
    version: 2,
    origin: "agent",
  };
  const fetch = vi.fn<typeof globalThis.fetch>(async (url, init) => {
    const target = String(url);
    if (target.includes("/memory-files/search")) {
      return Response.json({
        hits: [
          {
            id: file.id,
            space_id: file.space_id,
            owner_user_id: file.owner_user_id,
            path: file.path,
            is_public: false,
            origin: "agent",
            snippet: "Launch is May 4",
            version: 2,
          },
        ],
      });
    }
    if (target.endsWith("/memory-files") && (!init?.method || init.method === "GET")) {
      return Response.json({ files: [file] });
    }
    if (target.includes("/memory-files?") && (!init?.method || init.method === "GET")) {
      return Response.json({ files: [file] });
    }
    return Response.json(file);
  });
  const clients = createDirectSpaceClients({ server: "https://misty.invalid", fetch, spaceId: "team" });
  const router = createMistyToolRouter();
  const call = (args: Record<string, unknown>) =>
    router.call("memory", args, { spaceId: "team", agent: { id: "b1", name: "Bot" }, clients });
  return { fetch, router, call };
}

describe("unified memory files tool", () => {
  it("routes list, read, search, write, move, trash, restore, and request_public to /v1/me/memory-files", async () => {
    const { call, fetch } = setup();

    expect((await call({ action: "list", spaceId: "team", includeTeammates: true })).isError).toBeUndefined();
    expect((await call({ action: "read", fileId: "mf_1" })).content[0]?.text).toContain("May 4");
    expect((await call({ action: "search", query: "May 4", spaceId: "team" })).content[0]?.text).toContain("launch/notes.md");
    expect(
      (
        await call({
          action: "write",
          spaceId: "team",
          path: "launch/notes.md",
          content: "Launch is May 5",
          expectedVersion: 2,
          origin: "agent",
        })
      ).isError,
    ).toBeUndefined();
    expect(
      (
        await call({
          action: "move",
          fileId: "mf_1",
          targetSpaceId: "sp2",
          targetPath: "archive/notes.md",
          expectedVersion: 2,
        })
      ).isError,
    ).toBeUndefined();
    expect((await call({ action: "trash", fileId: "mf_1", expectedVersion: 3 })).isError).toBeUndefined();
    expect((await call({ action: "restore", fileId: "mf_1" })).isError).toBeUndefined();
    expect(
      (
        await call({
          action: "request_public",
          fileId: "mf_1",
          expectedVersion: 3,
          reason: "Team reference",
        })
      ).isError,
    ).toBeUndefined();

    expect(fetch.mock.calls.map(([url, init]) => [String(url), init?.method ?? "GET"])).toEqual([
      ["https://misty.invalid/v1/me/memory-files?space_id=team&include_teammates=true", "GET"],
      ["https://misty.invalid/v1/me/memory-files/mf_1", "GET"],
      ["https://misty.invalid/v1/me/memory-files/search?q=May+4&space_id=team", "GET"],
      ["https://misty.invalid/v1/me/memory-files", "PUT"],
      ["https://misty.invalid/v1/me/memory-files/mf_1/move", "POST"],
      ["https://misty.invalid/v1/me/memory-files/mf_1/trash", "POST"],
      ["https://misty.invalid/v1/me/memory-files/mf_1/restore", "POST"],
      ["https://misty.invalid/v1/me/memory-files/mf_1/request-public", "POST"],
    ]);
  });

  it("permanently disallows memory.delete and exposes only read actions in Plan mode", async () => {
    const { router, call, fetch } = setup();
    const deleted = await call({ action: "delete", fileId: "mf_1" });
    expect(deleted.isError).toBe(true);
    expect(fetch).not.toHaveBeenCalled();

    expect(router.safetyOf("memory", "delete")).toBeUndefined();
    expect(router.safetyOf("memory", "request_public")).toBe("admin");
    expect(router.safetyOf("memory", "write")).toBe("write");
    const tool = router.tools({ readOnlyOnly: true }).find((each) => each.name === "memory");
    const actions =
      (tool?.inputSchema.properties as Record<string, { enum?: string[] }>)?.action?.enum ?? [];
    expect(actions).toEqual(["list", "read", "search"]);
  });
});
