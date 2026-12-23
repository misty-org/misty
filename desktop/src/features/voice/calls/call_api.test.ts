import { beforeEach, describe, expect, it, vi } from "vitest";

import { callAPI } from "@misty/work/calls/call_api";
import { provideCalls, type CallHome } from "@misty/work/calls/call_home";

const spaces = { spaceRequest: vi.fn() };
provideCalls({ request: spaces.spaceRequest } as unknown as CallHome);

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
