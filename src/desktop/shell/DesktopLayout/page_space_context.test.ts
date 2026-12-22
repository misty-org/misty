import { beforeEach, describe, expect, it } from "vitest";
import {
  defaultPageContext,
  getPageSpaceContext,
  pageContextKey,
  pageSpaceContext,
  updatePageSpaceContext,
} from "./page_space_context";

describe("page_space_context", () => {
  const key = pageContextKey("acct-1", "personal", "win-1");

  beforeEach(() => {
    pageSpaceContext.set(key, defaultPageContext);
  });

  it("defaults to channels view and all tasks", () => {
    expect(getPageSpaceContext(key)).toEqual({
      chatsSpaceId: null,
      chatsView: "channels",
      librarySpaceId: null,
      tasksContext: "all",
    });
  });

  it("updates chats, chatsView, library, and tasks independently", () => {
    updatePageSpaceContext(key, { chatsSpaceId: "space-a", chatsView: "dms" });
    expect(getPageSpaceContext(key)).toEqual({
      chatsSpaceId: "space-a",
      chatsView: "dms",
      librarySpaceId: null,
      tasksContext: "all",
    });

    updatePageSpaceContext(key, { librarySpaceId: "space-b" });
    expect(getPageSpaceContext(key)).toEqual({
      chatsSpaceId: "space-a",
      chatsView: "dms",
      librarySpaceId: "space-b",
      tasksContext: "all",
    });

    updatePageSpaceContext(key, { tasksContext: "agents" });
    expect(getPageSpaceContext(key)).toEqual({
      chatsSpaceId: "space-a",
      chatsView: "dms",
      librarySpaceId: "space-b",
      tasksContext: "agents",
    });
  });
});
