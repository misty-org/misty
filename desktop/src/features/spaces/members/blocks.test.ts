import { beforeEach, describe, expect, it, vi } from "vitest";

const request = vi.hoisted(() => vi.fn());
vi.mock("@/features/spaces/api/api", () => ({ spaceRequest: request }));

import { blocksAPI } from "./blocks";

const sent = () => request.mock.calls.at(-1) as [string, RequestInit | undefined];

describe("blocking people", () => {
  beforeEach(() => {
    request.mockReset();
    request.mockResolvedValue({});
  });

  it("lists, blocks and unblocks people", async () => {
    request.mockResolvedValueOnce({ blocked: [{ user_id: "a" }] });
    await expect(blocksAPI.blocked()).resolves.toEqual([{ user_id: "a" }]);
    expect(sent()[0]).toBe("/blocks");
    request.mockResolvedValueOnce({ blocked: null });
    await expect(blocksAPI.blocked()).resolves.toEqual([]);
    await blocksAPI.block("u/1");
    expect(sent()).toEqual(["/blocks/u%2F1", { method: "PUT" }]);
    await blocksAPI.unblock("u1");
    expect(sent()).toEqual(["/blocks/u1", { method: "DELETE" }]);
  });
});
