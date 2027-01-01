import { expect, it } from "vitest";
import { movedColumn } from "./teamColumns";
import { canonicalRepoKey, typedTeamKey, typedRepository } from "./teamSource";
import { dueGroups, taskGroups } from "./taskGroups";
import { placeTask } from "./taskLists";
import type { SpaceTask } from "./taskTypes";

const task = (id: string, more: Partial<SpaceTask> = {}) =>
  ({ id, title: id, status: "todo", team_id: "p", revision: 1, ...more }) as SpaceTask;

it("puts the backlog, then finished work, under the work that is left", () => {
  const groups = taskGroups(
    [
      task("a"),
      task("b", { status: "done" }),
      task("c", { status: "backlog" }),
      task("d", { status: "canceled" }),
      task("e", { archived_at: "2026-01-01T00:00:00Z" } as Partial<SpaceTask>),
    ],
    "status",
    { teams: [], labels: [], members: [], me: "" },
  );
  const where = Object.fromEntries(
    groups.flatMap((group) => group.tasks.map((item) => [item.id, group.key])),
  );
  expect(where).toMatchObject({ c: "backlog", d: "canceled", e: "archived" });
  const at = (id: string) =>
    groups.findIndex((group) => group.tasks.some((item) => item.id === id));
  expect(at("a")).toBeLessThan(at("c"));
  expect(at("c")).toBeLessThan(at("b"));
  expect(groups.filter((group) => group.read).map((group) => group.read)).toEqual([
    "finished",
    "finished",
    "archived",
  ]);
});

it("sorts open tasks by when they are due", () => {
  const now = new Date(2026, 0, 10, 12);
  const due = dueGroups(
    [
      task("late", { due_on: "2026-01-09" }),
      task("today", { due_on: "2026-01-10" }),
      task("soon", { due_on: "2026-01-17" }),
      task("later", { due_on: "2026-01-18" }),
      task("never"),
    ],
    now,
  );
  expect(due.map((group) => group.tasks.map((item) => item.id))).toEqual([
    ["late"],
    ["today"],
    ["soon"],
    ["later"],
    ["never"],
  ]);
});

it("never puts an older save over a newer one", () => {
  const list = [task("a", { revision: 5, title: "new" })];
  expect(placeTask(list, task("a", { revision: 4, title: "old" }))[0]!.title).toBe("new");
  expect(placeTask(list, task("a", { revision: 6, status: "done" }))).toEqual([]);
});

it("moves a column one place and stops at both ends", () => {
  const columns = ["a", "b", "c"].map((id) => ({ id, name: id, kind: "todo" as const }));
  const order = (at: number, by: -1 | 1) => movedColumn(columns, at, by).map((item) => item.id);
  expect(order(0, 1)).toEqual(["b", "a", "c"]);
  expect(order(2, -1)).toEqual(["a", "c", "b"]);
  expect(order(0, -1)).toEqual(["a", "b", "c"]);
  expect(order(2, 1)).toEqual(["a", "b", "c"]);
});

it("reads a repository someone typed, and refuses one with a password in it", () => {
  expect(typedRepository("github", "harbor/shop")).toEqual({
    url: "https://github.com/harbor/shop.git",
    name: "shop",
    problem: undefined,
  });
  expect(typedRepository("github", "shop").problem).toBeTruthy();
  expect(
    typedRepository("url", "https://ana:secret@git.example.com/shop.git").problem,
  ).toBeTruthy();
  expect(typedRepository("url", "git@git.example.com:team/shop.git").name).toBe("shop");
  expect(typedTeamKey("st-o 1")).toBe("STO1");
  expect(canonicalRepoKey("https://github.com/Misty-Org/Misty.git")).toBe(
    "github.com/misty-org/misty",
  );
  expect(canonicalRepoKey("git@github.com:misty-org/misty.git")).toBe("github.com/misty-org/misty");
  expect(canonicalRepoKey("ssh://git@github.com/misty-org/misty/")).toBe(
    "github.com/misty-org/misty",
  );
  expect(canonicalRepoKey("misty-org/misty")).toBe("github.com/misty-org/misty");
  expect(canonicalRepoKey("")).toBe("");
});
