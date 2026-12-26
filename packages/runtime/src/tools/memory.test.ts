import { describe, expect, it, vi } from "vitest";
import { createDirectSpaceClients } from "../api_client.js";
import { createMistyToolRouter } from "./domains.js";

function setup() {
  const fetch = vi.fn<typeof globalThis.fetch>(async (url) =>
    String(url).endsWith("/me/memory-recall")
      ? Response.json({ hits: [{ kind: "fact", id: "fact_1", line: "Launch is May 4", when: "2026-12-24T10:00:00Z" }] })
      : Response.json({ id: "fact_1", statement: "Launch is May 4", version: 2 }),
  );
  const clients = createDirectSpaceClients({ server: "https://misty.invalid", fetch, spaceId: "team" });
  const router = createMistyToolRouter();
  const call = (args: Record<string, unknown>) =>
    router.call("memory", args, { spaceId: "team", agent: { id: "b1", name: "Bot" }, clients });
  return { fetch, call };
}

describe("memory tool", () => {
  it("searches, reads, keeps and forgets", async () => {
    const { call, fetch } = setup();
    expect((await call({ action: "recall", query: "launch" })).content[0]?.text).toContain("Launch is May 4");
    expect((await call({ action: "open", id: "fact_1" })).content[0]?.text).toContain("May 4");
    expect((await call({ action: "remember", text: "Launch is May 4", subjects: ["Launch"] })).isError).toBeUndefined();
    expect((await call({ action: "forget", id: "fact_1" })).isError).toBeUndefined();
    expect(fetch).toHaveBeenCalledTimes(4);
  });

  it("refuses the actions that managed files", async () => {
    const { call, fetch } = setup();
    for (const action of ["list", "read", "write", "request_public"]) {
      expect((await call({ action })).isError).toBe(true);
    }
    expect(fetch).not.toHaveBeenCalled();
  });
});
