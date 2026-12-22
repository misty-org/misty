import { describe, expect, it, vi } from "vitest";
import { createDirectSpaceClients } from "../api_client.js";
import { createMistyToolRouter } from "./domains.js";

function setup() {
  const item = { id: "m/1", title: "Launch", body: "May 4", revision: 2 };
  const fetch = vi.fn<typeof globalThis.fetch>(async (_url, init) =>
    Response.json(init?.method && init.method !== "GET" ? item : { items: [item], publications: [item] }),
  );
  const clients = createDirectSpaceClients({ server: "https://misty.invalid", fetch, spaceId: "team" });
  const router = createMistyToolRouter();
  const call = (args: Record<string, unknown>) => router.call("memory", args, { spaceId: "team", clients });
  return { fetch, router, call };
}

describe("memory", () => {
  it.each([
    ["private", "https://misty.invalid/v1/me/memory"],
    ["space", "https://misty.invalid/v1/spaces/team/memory-publications"],
  ])("keeps %s memory in its own place", async (scope, place) => {
    const { call, fetch } = setup();
    expect((await call({ action: "read", scope, id: "m/1" })).content[0]?.text).toContain("May 4");
    await call({ action: "save", scope, title: "Launch", body: "May 4" });
    await call({ action: "update", scope, id: "m/1", body: "May 5", revision: 2 });
    await call({ action: "delete", scope, id: "m/1" });
    expect(fetch.mock.calls.map(([url, init]) => [url, init?.method ?? "GET"])).toEqual([
      [place, "GET"],
      [place, "POST"],
      [place + "/m%2F1", "PATCH"],
      [place + "/m%2F1", "DELETE"],
    ]);
    expect(JSON.parse(String(fetch.mock.calls[2]?.[1]?.body))).toEqual({ body: "May 5", expected_revision: 2 });
  });

  it("never guesses who should see a memory", async () => {
    const { call, fetch } = setup();
    for (const scope of [undefined, "user", "everyone"]) {
      const answer = await call({ action: "save", scope, title: "a", body: "b" }).catch(() => ({ isError: true }));
      expect(answer.isError).toBe(true);
    }
    expect(fetch).not.toHaveBeenCalled();
  });

  it("offers only reading in Plan mode and marks deletion as destructive", () => {
    const { router } = setup();
    expect(router.safetyOf("memory", "delete")).toBe("destructive");
    expect(router.safetyOf("memory", "save")).toBe("write");
    const tool = router.tools({ readOnlyOnly: true }).find((each) => each.name === "memory");
    expect(JSON.stringify(tool?.inputSchema)).toContain('"list","read"');
  });
});
