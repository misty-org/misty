import { beforeEach, describe, expect, it, vi } from "vitest";

const spaces = vi.hoisted(() => ({ spaceRequest: vi.fn() }));
vi.mock("@/features/spaces", () => spaces);

import { callAPI } from "./call_api";

const sent = () => spaces.spaceRequest.mock.calls.at(-1) as [string, RequestInit | undefined];
const body = () => JSON.parse(String(sent()[1]?.body));

describe("call api", () => {
  beforeEach(() => {
    spaces.spaceRequest.mockReset();
    spaces.spaceRequest.mockResolvedValue({});
  });

  it("reaches calls", async () => {
    await callAPI.callConfig();
    expect(sent()[0]).toBe("/calls/config");
    await callAPI.callToken("space:s1:voice:c1");
    expect(sent()).toEqual(["/calls/space%3As1%3Avoice%3Ac1/token", { method: "POST" }]);
    await callAPI.moderateCall("space:s1:voice:c1", "mute", "u2");
    expect(body()).toEqual({ action: "mute", person: "u2" });
  });
});
