import { describe, expect, it } from "vitest";
import type { WorkbenchRow } from "@misty-ui/desktop";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import type { SpaceProject } from "@misty/work/tasks/projectTypes";
import { matchBuildProjects } from "./linkedProjects";
import type { LocalRepositoryEntry } from "./repositoryRegistry";

const repo = (
  id: string,
  name: string,
  more: Partial<LocalRepositoryEntry> = {},
): LocalRepositoryEntry => ({
  id,
  name,
  path: `/code/${name}`,
  isGit: true,
  executionHostId: "local",
  addedAt: 1,
  ...more,
});

const project = (id: string, name: string, repository_url = ""): SpaceProject => ({
  id,
  space_id: "space-1",
  name,
  summary: "",
  icon: "",
  tone: 0,
  status: "in_progress",
  priority: "none",
  member_ids: [],
  team_ids: ["team-1"],
  repository_url,
  position: 0,
  milestones: [],
  task_count: 3,
  started_count: 1,
  done_count: 1,
  can_manage: true,
  revision: 1,
  created_at: "2026-12-30T00:00:00Z",
  updated_at: "2026-12-30T00:00:00Z",
});

const shared = (id: string, name: string, repo_url: string): SharedWorkspace =>
  ({
    id,
    space_id: "space-1",
    name,
    repo_url,
    branch: "shared/main",
    state: "active",
    members: [],
  }) as unknown as SharedWorkspace;

const rowOf = (id: string, title: string): WorkbenchRow => ({
  id: `shared:${id}`,
  title,
  icon: null,
  onOpen: () => {},
});

describe("matchBuildProjects", () => {
  it("auto-links local Build folders to Space Projects and folds matching Shared Workspaces", () => {
    const r1 = repo("repo-1", "misty");
    const r2 = repo("repo-2", "scratch");
    const p1 = project("p1", "Misty Desktop", "https://github.com/misty-org/misty.git");
    const p2 = project("p2", "Misty v2", "git@github.com:misty-org/misty.git");
    const p3 = project("p3", "Misty Website", "https://github.com/misty-org/misty-website.git");
    const wsMatched = shared("ws-1", "release-v1", "git@github.com:Misty-Org/misty.git");
    const wsOther = shared("ws-2", "docs-sync", "https://github.com/misty-org/docs.git");

    const result = matchBuildProjects({
      repos: [r1, r2],
      remoteKeyByRepoId: { "repo-1": "github.com/misty-org/misty" },
      spaceId: "space-1",
      spaceProjects: [p1, p2, p3],
      sharedWorkspaces: [wsMatched, wsOther],
      sharedRows: [rowOf("ws-1", "release-v1"), rowOf("ws-2", "docs-sync")],
    });

    expect(result.linkedByRepoId["repo-1"]?.map((p) => p.id)).toEqual(["p1", "p2"]);
    expect(result.linkedByRepoId["repo-2"]).toEqual([]);
    expect(result.sharedRowsByRepoId["repo-1"]?.map((r) => r.title)).toEqual(["release-v1"]);
    expect(result.unmatchedSharedRows.map((r) => r.title)).toEqual(["docs-sync"]);
    expect(result.unclonedSpaceProjects.map((p) => p.id)).toEqual(["p3"]);
  });

  it("respects manual link and explicit unlink overrides per Space", () => {
    const r1 = repo("repo-1", "misty", { linkedSpaceProjects: { "space-1": "" } });
    const r2 = repo("repo-2", "custom", { linkedSpaceProjects: { "space-1": "p2" } });
    const p1 = project("p1", "Misty", "https://github.com/misty-org/misty.git");
    const p2 = project("p2", "Custom Initiative", "https://github.com/misty-org/custom.git");

    const result = matchBuildProjects({
      repos: [r1, r2],
      remoteKeyByRepoId: { "repo-1": "github.com/misty-org/misty" },
      spaceId: "space-1",
      spaceProjects: [p1, p2],
      sharedWorkspaces: [],
      sharedRows: [],
    });

    expect(result.linkedByRepoId["repo-1"]).toEqual([]);
    expect(result.linkedByRepoId["repo-2"]?.map((p) => p.id)).toEqual(["p2"]);
    expect(result.unclonedSpaceProjects).toEqual([]);
  });
});
