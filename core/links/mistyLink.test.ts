import { describe, expect, it } from "vitest";
import { taskLink } from "@misty/core/tasks/taskCopy";
import { readMistyLink } from "./mistyLink";

describe("Misty links", () => {
  it("reads the links Misty copies", () => {
    expect(readMistyLink(taskLink({ id: "t 1", space_id: "s/1" }))).toEqual({
      kind: "task",
      spaceId: "s/1",
      id: "t 1",
    });
  });
  it("keeps an invitation whole and never takes over a code for another device", () => {
    const link = "misty://open/invite/abc";
    expect(readMistyLink(link)).toEqual({ kind: "invite", link });
    expect(readMistyLink("misty://pair?code=ABCD")).toEqual({ kind: "approve" });
  });
  it("leaves everything else alone", () => {
    for (const url of [
      "https://example.com/open/spaces/s1/tasks?task=t1",
      "misty://auth/google/complete?code=ABCDEFGHJK",
      "misty://open/spaces/%E0%A4%A",
      "misty://open/invite",
      "misty://",
    ])
      expect(readMistyLink(url), url).toBeUndefined();
  });
});
