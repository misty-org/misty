import { beforeEach, describe, expect, it, vi } from "vitest";
import { searchSpaceText } from "./space_search";

const request = vi.hoisted(() => vi.fn());
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: request }));

function said(id: string, patch: Record<string, unknown> = {}) {
  return {
    id,
    sender_name: "Ana",
    content: [
      { type: "text", text: "Hello " },
      { type: "mention", label: "Sam" },
    ],
    created_at: "2026-07-15T00:00:00Z",
    ...patch,
  };
}

describe("searching a Space", () => {
  beforeEach(() => request.mockReset());

  it("finds notebooks, messages and tasks together, each opening where it lives", async () => {
    request.mockImplementation(async (...args: unknown[]) => {
      const path = String(args[0]);
      if (path.includes("/messages/search"))
        return { messages: [said("m1"), said("m2", { conversation_id: "c1", sender_name: "" })] };
      return {
        hits: [
          { task: { id: "t1", key: "WEB-3", title: "Ship" }, excerpt: "ship it", where: "title" },
        ],
      };
    });
    const hits = await searchSpaceText("s1", "idea");
    expect(hits.map((hit) => [hit.kind, hit.title])).toEqual([
      ["message", "Ana"],
      ["message", "Message"],
      ["task", "WEB-3 Ship"],
    ]);
    expect(hits[0].text).toBe("Hello @Sam");
    expect(hits[1].href).toContain("conversation=c1");
    expect(hits[2].href).toBe("/spaces/s1/tasks?task=t1");
  });

  it("keeps what it found when one kind of search fails", async () => {
    request
      .mockResolvedValueOnce({ messages: [said("m1")] })
      .mockRejectedValueOnce(new Error("down"));
    const hits = await searchSpaceText("s1", "x");
    expect(hits.map((hit) => hit.id)).toEqual(["m1"]);
  });

  it("stops when the search was called off", async () => {
    request.mockResolvedValue({});
    const controller = new AbortController();
    controller.abort();
    await expect(searchSpaceText("s1", "x", controller.signal)).rejects.toBeTruthy();
    expect(request.mock.calls[0][1]).toEqual({ signal: controller.signal });
  });
});
