import { expect, it } from "vitest";
import {
  defaultProjectLook,
  projectGroups,
  projectsShown,
  readProjectLook,
  sortProjects,
} from "./project_lists";
import type { SpaceProject } from "./project_types";

const project = (id: string, more: Partial<SpaceProject> = {}) =>
  ({
    id,
    name: id,
    status: "in_progress",
    priority: "none",
    team_ids: ["web"],
    member_ids: [],
    position: 0,
    milestones: [],
    task_count: 0,
    started_count: 0,
    done_count: 0,
    ...more,
  }) as SpaceProject;
const ids = (projects: readonly SpaceProject[]) => projects.map(({ id }) => id);

it("leaves finished projects out until they are asked for", () => {
  const all = [project("open"), project("shipped", { status: "completed" })];
  expect(ids(projectsShown(all, defaultProjectLook))).toEqual(["open"]);
  expect(ids(projectsShown(all, { ...defaultProjectLook, closed: true }))).toHaveLength(2);
  expect(
    ids(projectsShown(all, { ...defaultProjectLook, only: { status: ["completed"] } })),
  ).toEqual(["shipped"]);
});

it("narrows projects to those someone is a member of", () => {
  const all = [project("both", { member_ids: ["sam", "ana"] }), project("alone")];
  const look = { ...defaultProjectLook, ...readProjectLook({ only: { member: ["ana"] } }) };
  expect(ids(projectsShown(all, look))).toEqual(["both"]);
});

it("puts projects without a date after every one that has one", () => {
  const all = [project("never"), project("soon", { target_on: "2027-01-05" })];
  expect(ids(sortProjects(all, { field: "target", descending: false }))).toEqual(["soon", "never"]);
});

it("lists a shared project under each of its teams", () => {
  const groups = projectGroups([project("launch", { team_ids: ["web", "app"] })], "team", {
    teams: [
      { id: "web", name: "Website" },
      { id: "app", name: "Mobile" },
    ],
    members: [],
  });
  expect(groups.map(({ title, projects }) => [title, ids(projects)])).toEqual([
    ["Website", ["launch"]],
    ["Mobile", ["launch"]],
  ]);
});

it("keeps what it knows of a saved look and drops the rest", () => {
  expect(
    readProjectLook({
      layout: "globe",
      groupBy: "lead",
      sort: { field: "name" },
      hidden: ["team", 4, "mood"],
      only: { lead: ["me"], mood: ["good"] },
    }),
  ).toEqual({
    groupBy: "lead",
    sort: { field: "name", descending: false },
    hidden: ["team"],
    only: { lead: ["me"] },
  });
  expect(readProjectLook("list")).toEqual({});
});
