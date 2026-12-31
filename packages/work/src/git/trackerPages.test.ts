import { expect, it, vi } from "vitest";
import type { TrackerPage } from "@misty-ui/shared/review";
import {
  appendTrackerPage,
  includeTrackerSelection,
  type LocalTrackerTarget,
} from "./trackerPages";

const target: LocalTrackerTarget = {
  projectId: "p",
  url: "https://github.com/org/example/issues/31",
  number: 31,
  filter: "open",
  tracker: { account: "local", remote: "https://github.com/org/example" },
};
const page: TrackerPage = {
  repository: "github.com/org/example",
  viewer: "person",
  next: "a",
  items: [
    {
      number: target.number,
      title: "First",
      author: "someone",
      url: target.url,
      state: "open",
      headBranch: "",
      labels: [],
      people: [],
      isDraft: false,
      createdAt: "",
      updatedAt: "",
    },
  ],
};

it("rejects a cyclic cursor without replacing previous rows, and accepts an empty final GitLab page", () => {
  const first = appendTrackerPage(undefined, page);
  const second = appendTrackerPage(first, { ...page, next: "b" });
  const loop = appendTrackerPage(second, page);
  expect(loop.page).toBe(second.page);
  expect(loop.message).toContain("repeated a page");
  const last = appendTrackerPage(second, { ...page, next: null, items: [] });
  expect(last.page?.items).toEqual(page.items);
  expect(last.page?.next).toBeNull();
});

it("does not combine pages across origin changes or conflicting links for the same number", () => {
  const first = appendTrackerPage(undefined, page);
  for (const change of [
    { repository: "github.com/another/example" },
    { items: [{ ...page.items[0]!, url: "https://github.com/org/other/issues/31" }] },
  ]) {
    const result = appendTrackerPage(first, { ...page, ...change, next: "b" });
    expect(result.page).toBeUndefined();
    expect(result.message).toBeTruthy();
  }
});

it("fails closed on reused numbers, changed item URLs and an unverified target without triggering a fallback read", async () => {
  const other = { number: target.number, url: "https://github.com/other/example/issues/31" };
  const read = vi.fn().mockResolvedValue(other);
  expect(await includeTrackerSelection([other], target, "/local", read)).toBeNull();
  expect(
    await includeTrackerSelection([], { ...target, tracker: undefined }, "/local", read),
  ).toBeNull();
  expect(read).not.toHaveBeenCalled();
  expect(await includeTrackerSelection([], target, "/local", read)).toBeNull();
  expect(read).toHaveBeenCalledExactlyOnceWith(
    "local",
    "/local",
    target.tracker!.remote,
    "open",
    target,
  );
});
