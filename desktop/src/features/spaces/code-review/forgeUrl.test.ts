import { expect, it } from "vitest";
import { forgeUrl } from "./ProjectRepositorySurface";

it.each([
  ["git@github.com:user/repo.git", "prs", "https://github.com/user/repo/pulls"],
  ["https://github.com/user/repo/", "issues", "https://github.com/user/repo/issues"],
  ["https://gitlab.com/group/repo.git", "prs", "https://gitlab.com/group/repo/-/merge_requests"],
  [
    "https://gitlab.example.org/group/repo/",
    "issues",
    "https://gitlab.example.org/group/repo/-/issues",
  ],
  ["https://code.example.org/group/repo", "prs", "https://code.example.org/group/repo"],
  ["", "prs", null],
  ["file:///etc/temp", "prs", null],
  ["https://guest:secret@github.com/me/repo", "prs", null],
  ["javascript:alert(1)", "prs", null],
] as const)("%s has its %s at %s", (repository, surface, address) => {
  expect(forgeUrl(repository, surface)).toBe(address);
});
