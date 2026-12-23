import { expect, it } from "vitest";
import { mergeWorkspaces, normalizeCatalog, type LocalWorkspaceEntry } from "./workspace_list";
import { sourceName } from "./workspace_name";
import {
  allowedWorkspaceRef,
  branchProblem,
  checkoutBranch,
  checkoutName,
  worktreeFolderName,
  worktreePrefix,
} from "./worktree_names";

const id = (n: number) => `local-00000000-0000-4000-8000-00000000000${n}`;
const entry = (n: number, at: number, more: Partial<LocalWorkspaceEntry> = {}) =>
  ({
    id: id(n),
    name: `w${n}`,
    status: "todo",
    lastActivityAt: at,
    archived: false,
    ...more,
  }) as LocalWorkspaceEntry;

it("keeps the computer a workspace belongs to, and nothing about its folder", () => {
  const raw = {
    groupBy: "none",
    items: [
      { ...entry(1, 5), deviceId: "mac-1", path: "/Users/someone/code", folder: "/secret" },
      { ...entry(2, 5), deviceId: "../../etc" },
      { ...entry(3, 5), id: "/not/an/id" },
    ],
  };
  const items = normalizeCatalog(raw)!.items;
  expect(items.map((item) => [item.id, item.deviceId])).toEqual([
    [id(1), "mac-1"],
    [id(2), undefined],
  ]);
  expect(JSON.stringify(items)).not.toMatch(/Users|secret/);
});

it("takes the newer of two computers' word for a workspace", () => {
  const merged = mergeWorkspaces(
    [entry(1, 10, { name: "old" }), entry(2, 30)],
    [entry(1, 20, { name: "new" }), entry(3, 1)],
  );
  expect(merged.map((item) => item.name)).toEqual(["w2", "new", "w3"]);
});

it("accepts only branch names Git and a folder can both have", () => {
  for (const good of ["main", "feat/currency", "release-1.2"])
    expect(allowedWorkspaceRef(good, "existing")).toBe(true);
  for (const bad of ["", "-x", "a..b", "x.lock", "a//b", "../up", "with space"])
    expect(allowedWorkspaceRef(bad, "existing")).toBe(false);
  expect(branchProblem("feat/")).toBeUndefined();
  expect(branchProblem("a b")).toBe("Enter a valid branch name.");
  expect(worktreePrefix(" ana/ ")).toBe("ana");
  expect(worktreePrefix("a b")).toBeNull();
  expect(worktreeFolderName("feat/currency")).toBe("feat-currency");
});

it("names a checkout after its workspace or its branch", () => {
  expect(checkoutBranch({ branch: "refs/heads/main" })).toBe("main");
  expect(checkoutBranch({ detached: true })).toBe("Detached HEAD");
  expect(checkoutName("shop", "main", "shop, main")).toBe("main");
  expect(checkoutName("shop", "main", "Checkout fixes")).toBe("Checkout fixes");
});

it("names a workspace after its task, once", () => {
  expect(sourceName({ key: "STO-4", title: "STO-4: Prix en été" })).toBe("sto-4-prix-en-ete");
  expect(sourceName({ key: "#12", title: "Fix it" }, ["12-fix-it"])).toBe("12-fix-it-2");
});
