import { describe, expect, it } from "vitest";
import {
  WORKTREE_TAB_KINDS,
  closeWorktreeTab,
  focusWorktreeTab,
  getWorktreeTabLayout,
  moveWorktreeTab,
  openWorktreeTab,
  setWorktreeTabTarget,
  setWorktreeTabViewMode,
  splitWorktreeGroup,
  togglePinWorktreeTab,
  totalWorktreeTabs,
} from "./workspace_tab_groups";

describe("workspace_tab_groups", () => {
  it("supports all 19 Orca + Misty tab kinds and persists per worktree", () => {
    const scope = "acct:default:win:tabs-1";
    expect(WORKTREE_TAB_KINDS).toHaveLength(19);
    expect(WORKTREE_TAB_KINDS).toContain("plugin-panel");

    const a = openWorktreeTab(scope, "wt-a", {
      kind: "editor",
      title: "App.tsx",
      target: "src/App.tsx",
    });
    const b = openWorktreeTab(scope, "wt-a", { kind: "doc", title: "Spec.md", target: "doc-1" });
    const p = openWorktreeTab(scope, "wt-a", {
      kind: "plugin-panel",
      title: "PR Radar",
      target: "file.pr-radar:summary",
    });
    openWorktreeTab(scope, "wt-b", { kind: "terminal", title: "Shell" });

    const layoutA = getWorktreeTabLayout(scope, "wt-a");
    const layoutB = getWorktreeTabLayout(scope, "wt-b");
    expect(totalWorktreeTabs(layoutA)).toBe(3);
    expect(totalWorktreeTabs(layoutB)).toBe(1);
    expect(layoutA.groups[layoutA.focusedGroupId]!.activeTabId).toBe(p.id);
    expect(b.kind).toBe("doc");

    // Reopening the same target focuses the existing tab instead of duplicating.
    const reopened = openWorktreeTab(scope, "wt-a", {
      kind: "editor",
      title: "App.tsx",
      target: "src/App.tsx",
    });
    expect(reopened.id).toBe(a.id);
    const reopenedPanel = openWorktreeTab(scope, "wt-a", {
      kind: "plugin-panel",
      title: "PR Radar",
      target: "file.pr-radar:summary",
    });
    expect(reopenedPanel.id).toBe(p.id);
    expect(totalWorktreeTabs(getWorktreeTabLayout(scope, "wt-a"))).toBe(3);
  });

  it("replaces preview tabs, promotes pinned tabs, and restores MRU on close", () => {
    const scope = "acct:default:win:tabs-2";
    const t1 = openWorktreeTab(scope, "wt-1", { kind: "editor", title: "a.ts", target: "a.ts" });
    const p1 = openWorktreeTab(scope, "wt-1", {
      kind: "editor",
      title: "p1.ts",
      target: "p1.ts",
      preview: true,
    });
    const p2 = openWorktreeTab(scope, "wt-1", {
      kind: "editor",
      title: "p2.ts",
      target: "p2.ts",
      preview: true,
    });

    let layout = getWorktreeTabLayout(scope, "wt-1");
    const groupId = layout.focusedGroupId;
    expect(layout.groups[groupId]!.tabs.map((t) => t.id)).toEqual([t1.id, p2.id]);
    expect(layout.groups[groupId]!.tabs.some((t) => t.id === p1.id)).toBe(false);

    togglePinWorktreeTab(scope, "wt-1", groupId, p2.id);
    layout = getWorktreeTabLayout(scope, "wt-1");
    expect(layout.groups[groupId]!.tabs[0]!.id).toBe(p2.id);
    expect(layout.groups[groupId]!.tabs[0]!.pinned).toBe(true);
    expect(layout.groups[groupId]!.tabs[0]!.preview).toBeUndefined();

    focusWorktreeTab(scope, "wt-1", groupId, t1.id);
    focusWorktreeTab(scope, "wt-1", groupId, p2.id);
    closeWorktreeTab(scope, "wt-1", groupId, p2.id);
    layout = getWorktreeTabLayout(scope, "wt-1");
    expect(layout.groups[groupId]!.activeTabId).toBe(t1.id);
  });

  it("splits groups, moves tabs across groups, collapses empty groups, and toggles viewMode", () => {
    const scope = "acct:default:win:tabs-3";
    const t1 = openWorktreeTab(scope, "wt-1", {
      kind: "agent-session",
      title: "Claude",
      viewMode: "chat",
    });
    const t2 = openWorktreeTab(scope, "wt-1", { kind: "diff", title: "Changes" });
    const initialGroupId = getWorktreeTabLayout(scope, "wt-1").focusedGroupId;

    setWorktreeTabViewMode(scope, "wt-1", initialGroupId, t1.id, "terminal");
    expect(
      getWorktreeTabLayout(scope, "wt-1").groups[initialGroupId]!.tabs.find((t) => t.id === t1.id)
        ?.viewMode,
    ).toBe("terminal");

    setWorktreeTabTarget(
      scope,
      "wt-1",
      initialGroupId,
      t1.id,
      "mode-terminal-agent-1",
      "Claude Code",
    );
    expect(
      getWorktreeTabLayout(scope, "wt-1").groups[initialGroupId]!.tabs.find((t) => t.id === t1.id),
    ).toMatchObject({ target: "mode-terminal-agent-1", title: "Claude Code" });
    setWorktreeTabTarget(scope, "wt-1", initialGroupId, t1.id, undefined);
    expect(
      getWorktreeTabLayout(scope, "wt-1").groups[initialGroupId]!.tabs.find((t) => t.id === t1.id)
        ?.target,
    ).toBeUndefined();

    const secondGroupId = splitWorktreeGroup(scope, "wt-1", initialGroupId, "horizontal", t2.id)!;
    expect(secondGroupId).toBeTruthy();
    let layout = getWorktreeTabLayout(scope, "wt-1");
    expect(layout.root.kind).toBe("split");
    expect(Object.keys(layout.groups)).toHaveLength(2);

    moveWorktreeTab(scope, "wt-1", secondGroupId, t2.id, initialGroupId);
    layout = getWorktreeTabLayout(scope, "wt-1");
    expect(Object.keys(layout.groups)).toHaveLength(1);
    expect(layout.root.kind).toBe("group");
  });
});
