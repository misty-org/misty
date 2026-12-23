import { expect, it } from "vitest";
import { issuePrompt, issueTask, namesTyped, startedIssue } from "./issue_draft";
import { everyIssue, issueAuthors, shownIssues } from "./issue_list";
import type { ForgeIssue } from "./repository_types";

const issue = (number: number, more: Partial<ForgeIssue> = {}) =>
  ({
    number,
    title: `Issue ${number}`,
    author: "ana",
    labels: [],
    assignees: [],
    url: `https://example.com/${number}`,
    ...more,
  }) as unknown as ForgeIssue;
const issues = [
  issue(3, { labels: ["bug"], updatedAt: "2026-01-01T00:00:00Z" }),
  issue(12, { author: "Ben", body: "The tax is wrong", updatedAt: "2026-01-03T00:00:00Z" }),
  issue(31, { author: "ben", assignees: ["cam"], updatedAt: "2026-01-02T00:00:00Z" }),
];
const found = (search: Partial<typeof everyIssue>) =>
  shownIssues(issues, { ...everyIssue, ...search }).map((item) => item.number);

it("finds issues by number, words, label and author", () => {
  expect(found({})).toEqual([31, 12, 3]);
  expect(found({ query: "#3" })).toEqual([3]);
  expect(found({ query: "3" })).toEqual([31, 3]);
  expect(found({ query: "tax" })).toEqual([12]);
  expect(found({ query: "cam" })).toEqual([31]);
  expect(found({ label: "bug" })).toEqual([3]);
  expect(found({ author: "BEN" })).toEqual([31, 12]);
  expect(found({ sort: "updated" })).toEqual([12, 31, 3]);
  expect(found({ sort: "oldest" })).toEqual([3, 12, 31]);
  expect(issueAuthors(issues)).toEqual(["ana", "Ben"]);
});

it("keeps a label with a comma apart from the ones that are typed", () => {
  const draft = startedIssue({
    key: "bug",
    name: "Bug",
    about: "",
    title: "[Bug] ",
    body: "Steps",
    labels: ["bug", "area: a, b"],
    assignees: ["ana", "ben"],
  });
  expect(draft).toMatchObject({
    labelText: "bug",
    literal: ["area: a, b"],
    assigneeText: "ana, ben",
  });
  expect(namesTyped("bug, Bug ,ui,,", draft.literal)).toEqual(["bug", "ui", "area: a, b"]);
});

it("hands an issue to a task and to an agent", () => {
  expect(issueTask(issues[1]!)).toEqual({
    title: "#12 Issue 12",
    description: "Linked issue: https://example.com/12",
  });
  expect(issuePrompt(issues[1]!)).toBe(
    "Work on issue #12: Issue 12\nhttps://example.com/12\n\nThe tax is wrong",
  );
});
