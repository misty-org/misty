import { describe, expect, it } from "vitest";
import {
  leaveSpaces,
  mergeWorkspaces,
  normalizeCatalog,
  putInSpace,
  workspacesIn,
  type LocalWorkspaceEntry,
} from "./workspace_list";

const id = (at: number) => `local-${String(at).padStart(8, "0")}-0000-4000-8000-000000000000`;
const entry = (at: number, more: Partial<LocalWorkspaceEntry> = {}) =>
  ({
    id: id(at),
    name: `W${at}`,
    status: "todo",
    lastActivityAt: at,
    ...more,
  }) as LocalWorkspaceEntry;
const ids = (items: readonly LocalWorkspaceEntry[]) => items.map((item) => item.id);

describe("workspaces and their Space", () => {
  it("shows a Space its own ones, and the ones that have no Space yet", () => {
    const items = [entry(1, { spaceId: "a" }), entry(2, { spaceId: "b" }), entry(3)];
    expect(ids(workspacesIn(items, "a"))).toEqual([id(1), id(3)]);
  });

  it("lets the same folder be a workspace in two Spaces", () => {
    const items = [
      entry(1, { spaceId: "a", projectId: "shop" }),
      entry(2, { spaceId: "b", projectId: "shop" }),
    ];
    expect(ids(workspacesIn(items, "a"))).toEqual([id(1)]);
    expect(ids(workspacesIn(items, "b"))).toEqual([id(2)]);
  });

  it("puts a left Space's workspaces away, under the name it had", () => {
    const items = [entry(1, { spaceId: "gone", sleeping: true }), entry(2, { spaceId: "a" })];
    const [left, kept] = leaveSpaces(items, new Set(["a"]), () => "Harbor", 9);
    expect(left).toMatchObject({
      archived: true,
      sleeping: undefined,
      leftSpace: "Harbor",
      spaceId: "gone",
      lastActivityAt: 9,
    });
    expect(kept).toBe(items[1]);
    // They stay readable from every Space, so they can be brought back into one.
    expect(ids(workspacesIn([left!, kept!], "a"))).toEqual([id(1), id(2)]);
    // Doing it again changes nothing.
    expect(leaveSpaces([left!], new Set(["a"]), () => "Other")[0]).toBe(left);
  });

  it("brings one back into the Space the person picked", () => {
    const away = entry(1, { spaceId: "gone", archived: true, leftSpace: "Harbor" });
    const back = { ...away, ...putInSpace("a", 9) };
    expect(back).toMatchObject({ archived: false, leftSpace: undefined, spaceId: "a" });
  });

  it("syncs the Space and the computer, and drops anything that isn't an id", () => {
    const saved = (more: Record<string, unknown>) =>
      normalizeCatalog({ groupBy: "none", items: [{ ...entry(1), ...more }] })!.items[0]!;
    expect(saved({ spaceId: "a", deviceId: "mini" })).toMatchObject({
      spaceId: "a",
      deviceId: "mini",
    });
    const odd = saved({ spaceId: "/Users/me", deviceId: "../x", leftSpace: "Harbor", path: "/x" });
    expect(odd).not.toHaveProperty("spaceId");
    expect(odd).not.toHaveProperty("deviceId");
    // Only an archived one has a Space it left.
    expect(odd).not.toHaveProperty("leftSpace");
    expect(JSON.stringify(odd)).not.toContain("/x");
  });

  it("lets archived ones make room first when the list is full", () => {
    const open = Array.from({ length: 249 }, (_, at) => entry(at + 10));
    const away = [entry(900, { archived: true }), entry(901, { archived: true })];
    const merged = mergeWorkspaces([...open, ...away], []);
    expect(merged).toHaveLength(250);
    expect(ids(merged)).toContain(id(10));
    expect(ids(merged)).not.toContain(id(900));
  });
});
