import { expect, it } from "vitest";
import { taskBranch } from "./task_copy";

it("names a branch after the task", () => {
  expect(taskBranch({ key: "WEB-12", title: "Fix the header (again!)" })).toBe(
    "web-12-fix-the-header-again",
  );
  expect(taskBranch({ key: "WEB-13", title: "Café menu ünder load" })).toBe(
    "web-13-cafe-menu-under-load",
  );
  expect(taskBranch({ key: "WEB-14", title: "…" })).toBe("web-14");
  expect(taskBranch({ key: "WEB-15", title: `${"a".repeat(47)} bee` })).toBe(
    `web-15-${"a".repeat(47)}`,
  );
});
