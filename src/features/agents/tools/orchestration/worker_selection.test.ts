import { expect, it } from "vitest";
import { commands, nativeCatalog } from "./contract";

const selection = {
  worktree: "new-top-level",
  repo: "github.com/owner/repo",
  baseBranch: "release/V2.0-RC_1",
};
const parse = (input: Record<string, unknown>) =>
  commands.safeParse({ action: "worker-start", spec: "Review", ...input }).success;

it.each([
  "github.com/o/r",
  "gitlab.com/foo/bar",
  "gitlab.com/first/sub_team/leaf.repo",
  "github.com/a/" + "x".repeat(242),
])("preserves an exact local repository and branch %s", (repo) => {
  for (const command of [
    { action: "worker-start", spec: "Review" },
    { action: "dispatch", task: "ready" },
  ]) {
    const value = { ...command, ...selection, repo };
    expect(commands.parse(value)).toEqual(value);
  }
});
it("publishes both optional selectors only for dispatch and worker start", () => {
  expect(
    nativeCatalog()
      .filter(({ inputSchema }) => "repo" in (inputSchema.properties ?? {}))
      .map((row) => row.action),
  ).toEqual(["dispatch", "worker-start"]);
  expect(parse({})).toBe(true);
  expect(parse({ worktree: "new-child" })).toBe(true);
  expect(parse({ worktree: "new-child", baseBranch: "A".repeat(255) })).toBe(true);
});
it.each([
  {},
  { worktree: undefined },
  { worktree: "new-child" },
  { baseBranch: undefined },
  { browser: true },
])("requires a detached independent checkout, base branch and browser off for repo %#", (patch) => {
  expect(
    parse(Object.keys(patch).length ? { ...selection, ...patch } : { baseBranch: "main" }),
  ).toBe(false);
});
it.each([
  "",
  " ",
  " github.com/o/r",
  "github.com/o/r\n",
  "https://github.com/o/r",
  "git@github.com:o/r",
  "github.com/O/r",
  "GitHub.com/o/r",
  "github.com/o/r.git",
  "github.com/o/r.lock",
  "gitlab.com/group.lock/project",
  "github.com/o/r/extra",
  "example.com/o/r",
  "gitlab.com/group",
  "github.com/./r",
  "gitlab.com/g/../r",
  "github.com/o/-worker",
  "gitlab.com/g/.nested/r",
  "gitlab.com/g//r",
  "github.com/a/r..t",
  "github.com/a./r",
  "github.com/o/foo.",
  "gitlab.com/g/r%2fother",
  "github.com/a/" + "x".repeat(243),
  null,
  0,
])("refuses a noncanonical or unsafe repository %#", (repo) =>
  expect(parse({ ...selection, repo })).toBe(false),
);
it.each([
  "",
  " ",
  " main",
  "main\n",
  "-b",
  "HEAD",
  "refs/heads/main",
  "refs/remotes/x",
  "/main",
  "main/",
  "ab//cd",
  "bad..name",
  "one/.git/abc",
  "a/-here",
  "bad~2",
  "branch:foo",
  "branch@{1}",
  "branch.lock",
  "branch.lock/here",
  "a./here",
  "here.",
  "../main",
  "two words",
  "main\\test",
  "ø",
  "x".repeat(256),
  null,
  0,
])("refuses unsafe branch %#", (baseBranch) =>
  expect(parse({ ...selection, baseBranch })).toBe(false),
);
