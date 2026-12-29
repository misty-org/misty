import type { LocalWorkspaceEntry } from "@misty/work/workspaces/workspace_list";
import { beforeEach, expect, it, vi } from "vitest";

vi.mock("@/model/kept", () => ({ keptOnPhone: () => undefined }));

import {
  buildMoveMap,
  defaultSpaceOf,
  teamSpaceMap,
  useMoveWorkspacesPrompt,
  withoutSpace,
} from "./move_workspaces";

const entry = (id: string, rest: Partial<LocalWorkspaceEntry> = {}): LocalWorkspaceEntry => ({
  id,
  name: id,
  status: "todo",
  lastActivityAt: 1,
  ...rest,
});

beforeEach(() => {
  useMoveWorkspacesPrompt.setState({ asked: false, open: false });
});

it("selects only active workspaces without a Space", () => {
  const items = [
    entry("a"),
    entry("b", { spaceId: "sp_1" }),
    entry("c", { archived: true }),
    entry("d", { projectId: "team_1" }),
  ];
  expect(withoutSpace(items).map((item) => item.id)).toEqual(["a", "d"]);
});

it("defaults team-linked workspaces to their team's Space and the rest to the open Space", () => {
  const teamSpaces = teamSpaceMap([
    { id: "team_eng", space_id: "sp_eng" },
    { id: "team_gone", space_id: "sp_left" },
  ]);
  const valid = new Set(["sp_home", "sp_eng"]);

  expect(defaultSpaceOf({ projectId: "team_eng" }, teamSpaces, "sp_home", valid)).toBe("sp_eng");
  expect(defaultSpaceOf({ projectId: "team_gone" }, teamSpaces, "sp_home", valid)).toBe("sp_home");
  expect(defaultSpaceOf({}, teamSpaces, "sp_home", valid)).toBe("sp_home");

  const map = buildMoveMap(
    [entry("w1", { projectId: "team_eng" }), entry("w2"), entry("w3")],
    new Map([["w3", "sp_eng"]]),
    teamSpaces,
    "sp_home",
    valid,
  );
  expect([...map.entries()]).toEqual([
    ["w1", "sp_eng"],
    ["w2", "sp_home"],
    ["w3", "sp_eng"],
  ]);
});

it("tracks one-time ask and explicit reopen state", () => {
  useMoveWorkspacesPrompt.getState().close();
  expect(useMoveWorkspacesPrompt.getState()).toMatchObject({ asked: true, open: false });

  useMoveWorkspacesPrompt.getState().reopen();
  expect(useMoveWorkspacesPrompt.getState()).toMatchObject({ asked: true, open: true });
});
