import { beforeEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({ spaceRequest: vi.fn() }));
vi.mock("@/features/spaces", () => spaces);

import { directAPI } from "./api";

const sent = () => spaces.spaceRequest.mock.calls.at(-1) as [string, RequestInit | undefined];
const body = () => JSON.parse(String(sent()[1]?.body));

describe("direct api", () => {
  beforeEach(() => {
    spaces.spaceRequest.mockReset();
    spaces.spaceRequest.mockResolvedValue({});
  });

  it("unwraps the statuses the server sends inside an object", async () => {
    spaces.spaceRequest.mockResolvedValueOnce({ statuses: [{ user_id: "a" }] });
    await expect(directAPI.statuses()).resolves.toEqual([{ user_id: "a" }]);
  });

  it("asks only for the status fields that changed", async () => {
    await directAPI.setMyStatus({ chosen: "dnd", custom_text: "Away" }, ["chosen", "custom_text"]);
    expect(sent()[0]).toBe("/me/status?fields=chosen%2Ccustom_text");
    await directAPI.setMyStatus({ chosen: "online" });
    expect(sent()[0]).toBe("/me/status");
    expect(body()).toEqual({ chosen: "online" });
    await directAPI.myStatus();
    expect(sent()[0]).toBe("/me/status");
  });

  it("reaches calls", async () => {
    await directAPI.callConfig();
    expect(sent()[0]).toBe("/calls/config");
    await directAPI.callToken("space:s1:voice:c1");
    expect(sent()).toEqual(["/calls/space%3As1%3Avoice%3Ac1/token", { method: "POST" }]);
    await directAPI.moderateCall("space:s1:voice:c1", "mute", "u2");
    expect(body()).toEqual({ action: "mute", person: "u2" });
  });

  it("passes a failed request on to the caller", async () => {
    spaces.spaceRequest.mockRejectedValue(new Error("429"));
    await expect(directAPI.myStatus()).rejects.toThrow("429");
  });
});
