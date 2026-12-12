import { beforeEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({ spaceRequest: vi.fn() }));
vi.mock("@/features/spaces", () => spaces);

import { presenceAPI } from "./api";

const sent = () => spaces.spaceRequest.mock.calls.at(-1) as [string, RequestInit | undefined];
const body = () => JSON.parse(String(sent()[1]?.body));

describe("presence api", () => {
  beforeEach(() => {
    spaces.spaceRequest.mockReset();
    spaces.spaceRequest.mockResolvedValue({});
  });

  it("unwraps the statuses the server sends inside an object", async () => {
    spaces.spaceRequest.mockResolvedValueOnce({ statuses: [{ user_id: "a" }] });
    await expect(presenceAPI.statuses()).resolves.toEqual([{ user_id: "a" }]);
  });

  it("asks only for the status fields that changed", async () => {
    await presenceAPI.setMyStatus({ chosen: "dnd", custom_text: "Away" }, [
      "chosen",
      "custom_text",
    ]);
    expect(sent()[0]).toBe("/me/status?fields=chosen%2Ccustom_text");
    await presenceAPI.setMyStatus({ chosen: "online" });
    expect(sent()[0]).toBe("/me/status");
    expect(body()).toEqual({ chosen: "online" });
    await presenceAPI.myStatus();
    expect(sent()[0]).toBe("/me/status");
  });

  it("passes a failed request on to the caller", async () => {
    spaces.spaceRequest.mockRejectedValue(new Error("429"));
    await expect(presenceAPI.myStatus()).rejects.toThrow("429");
  });
});
