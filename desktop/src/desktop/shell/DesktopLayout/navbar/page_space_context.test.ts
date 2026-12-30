import { expect, it } from "vitest";
import { normalizeSocialView } from "./page_space_context";

it("reads what each page kept before a window had one Space", () => {
  expect(normalizeSocialView({ chatsSpaceId: "a", chatsView: "dms" })).toBe("dms");
  expect(normalizeSocialView({ chatsSpaceId: "a" })).toBeUndefined();
});

it("reads its own value and nothing else", () => {
  expect(normalizeSocialView("channels")).toBe("channels");
  expect(normalizeSocialView("everything")).toBeUndefined();
  expect(normalizeSocialView(null)).toBeUndefined();
});
