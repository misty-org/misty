import { describe, expect, it, vi } from "vitest";
import { createPermissionsApi } from "../permissions/permissionsApi";
import { createPagesApi } from "./pagesApi";

function makeRecorder() {
  const calls: Array<{ method: string; path: string; body: unknown }> = [];
  const request = vi.fn(async (path: string, init?: { method?: string; body?: unknown }) => {
    const method = init?.method ?? "GET";
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : undefined;
    calls.push({ method, path, body });
    return {};
  });
  return { calls, request: request as never };
}

describe("the page and permission requests", () => {
  it("permissions_api changes what agents may remember from one place", async () => {
    const { calls, request } = makeRecorder();
    await createPermissionsApi(request).remember("sp_1", "channel", "c_1", false);
    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "PUT /spaces/sp_1/permission-documents",
    ]);
  });

  it("pages_api hits exact endpoints", async () => {
    const { calls, request } = makeRecorder();
    const pages = createPagesApi(request);

    await pages.list({ botId: "b1" });
    await pages.addToLibrary("pg_1", { space_id: "sp_1", name: "report.md" });

    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual([
      "GET /me/pages?bot_id=b1",
      "POST /me/pages/pg_1/add-to-library",
    ]);
  });

  it("unwraps the page and the file it became", async () => {
    const request = vi.fn(async () => ({
      page: { id: "pg_1", published_space_id: "sp_1" },
      artifact: { id: "art_42", space_id: "sp_1", name: "brief.md" },
    }));
    const pages = createPagesApi(request as never);
    const added = await pages.addToLibrary("pg_1", { space_id: "sp_1", name: "brief.md" });
    expect(added).toEqual({
      page: expect.objectContaining({ id: "pg_1", published_space_id: "sp_1", sources: [] }),
      artifact: { id: "art_42", space_id: "sp_1", name: "brief.md" },
      artifact_id: "art_42",
      space_id: "sp_1",
    });
  });
});
