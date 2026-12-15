import { dockLeaves, layoutTabs, workspaceSurfaceFromRoute } from "@/features/app-windows";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger, TooltipProvider } from "@misty/ui";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { openSidebarRoute } from "./space_navigation";
import { GroupMenu, TabMenu, groupName } from "./WorkspaceTabMenus";

const actions = {
  newTabGroup: vi.fn(),
  addTabToGroup: vi.fn(),
  removeTabFromGroup: vi.fn(),
  separateTab: vi.fn(),
  updateTabGroup: vi.fn(),
  newTabInGroup: vi.fn(() => ({ id: "fresh" })),
  showTabGroupSideBySide: vi.fn(),
  ungroupTabs: vi.fn(),
  closeTabGroup: vi.fn(() => true),
};

const leaf = { type: "leaf", id: "p1", views: [], activeViewId: "" };
const split = {
  type: "split",
  direction: "horizontal",
  ratio: 0.5,
  first: leaf,
  second: { ...leaf, id: "p2" },
};
const work = { id: "g1", title: "Work", color: "blue", collapsed: false };
const play = { id: "g2", title: "", color: "red", collapsed: false };

function inMenu(node: ReactNode) {
  render(
    <TooltipProvider>
      <DropdownMenu open modal={false}>
        <DropdownMenuTrigger>Menu</DropdownMenuTrigger>
        <DropdownMenuContent>{node}</DropdownMenuContent>
      </DropdownMenu>
    </TooltipProvider>,
  );
}

const item = (name: RegExp | string) => screen.getByRole("menuitem", { name });

function submenu(name: RegExp) {
  fireEvent.keyDown(item(name), { key: "ArrowRight" });
  return screen.getAllByRole("menu").at(-1)!;
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  for (const fn of Object.values(actions)) fn.mockClear();
  useWorkspaceStore.setState(actions as never);
});
afterEach(cleanup);

describe("a tab's menu", () => {
  it.each([
    ["Split right", "horizontal"],
    ["Split below", "vertical"],
  ])("combines existing tabs via %s", (label, direction) => {
    const state = useWorkspaceStore.getState;
    const first = state().addSurface({
      ...workspaceSurfaceFromRoute("/spaces/s/tasks")!,
      title: "Projects",
    });
    const second = state().addSurface({
      ...workspaceSurfaceFromRoute("/home/friends")!,
      title: "Friends",
    });
    const tab = layoutTabs(state().layout).find(
      (t) => dockLeaves(t.root)[0]?.views[0]?.id === first.id,
    )!;
    const changed = vi.fn();
    inMenu(<TabMenu tab={tab} groups={[]} onClose={vi.fn()} onChanged={changed} />);
    fireEvent.click(within(submenu(new RegExp(label))).getByRole("menuitem", { name: "Friends" }));
    expect(changed).toHaveBeenCalledOnce();
    expect(state().layout.root).toMatchObject({ type: "split", direction });
    expect(dockLeaves(state().layout.root).map((pane) => pane.views[0].id)).toEqual([
      first.id,
      second.id,
    ]);
  });
  it("keeps the other pane in place when opening a sidebar page", () => {
    const state = useWorkspaceStore.getState;
    const open = vi.fn();
    openSidebarRoute("/spaces/s/tasks", open);
    const left = state().layout.focusedPaneId;
    openSidebarRoute("/spaces/s/artifacts", open, { metaKey: true, ctrlKey: false });
    const right = open.mock.calls[1]![0].id;
    expect(state().dockView(right, left, "right")).toBe(true);
    openSidebarRoute("/spaces/s/agents", open);
    expect(dockLeaves(state().layout.root).map((pane) => pane.views[0].route)).toEqual([
      "/spaces/s/tasks",
      "/spaces/s/agents",
    ]);
    expect(open.mock.calls[2]![0].id).toBe(right);
    expect(state().navigatePane(-1)?.route).toBe("/spaces/s/artifacts");
  });

  it("adds a lone tab to a new group and closes it", () => {
    const onClose = vi.fn();
    inMenu(
      <TabMenu
        tab={{ id: "t1", root: leaf } as never}
        groups={[]}
        onClose={onClose}
        onChanged={vi.fn()}
      />,
    );
    fireEvent.click(item(/Add tab to new group/));
    expect(actions.newTabGroup).toHaveBeenCalledWith("t1");
    fireEvent.click(item(/Close tab/));
    expect(onClose).toHaveBeenCalled();
    expect(screen.queryByRole("menuitem", { name: /Separate into tabs/ })).toBeNull();
  });

  it("moves a grouped tab to another group, out of its group, or separates its panes", () => {
    const onChanged = vi.fn();
    inMenu(
      <TabMenu
        tab={{ id: "t1", root: split, group: "g1" } as never}
        groups={[work, play] as never}
        onClose={vi.fn()}
        onChanged={onChanged}
      />,
    );
    const groups = submenu(/Move tab to group/);
    expect(within(groups).queryByRole("menuitem", { name: /Work/ })).toBeNull();
    fireEvent.click(within(groups).getByRole("menuitem", { name: /Unnamed group/ }));
    expect(actions.addTabToGroup).toHaveBeenCalledWith("t1", "g2");
    fireEvent.click(item(/Remove from group/));
    expect(actions.removeTabFromGroup).toHaveBeenCalledWith("t1");
    fireEvent.click(item(/Separate into tabs/));
    expect(actions.separateTab).toHaveBeenCalledWith("t1");
    expect(onChanged).toHaveBeenCalled();
  });

  it("adds a tab to a group or a new one from the submenu", () => {
    inMenu(
      <TabMenu
        tab={{ id: "t1", root: leaf } as never}
        groups={[work] as never}
        onClose={vi.fn()}
        onChanged={vi.fn()}
      />,
    );
    fireEvent.click(
      within(submenu(/Add tab to group/)).getByRole("menuitem", { name: /New group/ }),
    );
    expect(actions.newTabGroup).toHaveBeenCalledWith("t1");
  });
});

describe("a group's menu", () => {
  it("names a group, colors it and opens a tab in it", () => {
    const onName = vi.fn();
    const onOpen = vi.fn();
    inMenu(<GroupMenu group={play as never} onName={onName} onOpen={onOpen} onChanged={vi.fn()} />);
    fireEvent.click(item(/Name group/));
    expect(onName).toHaveBeenCalled();
    fireEvent.click(within(submenu(/Color/)).getByRole("menuitemradio", { name: /Green/ }));
    expect(actions.updateTabGroup).toHaveBeenCalledWith("g2", { color: "green" });
    fireEvent.click(item(/New tab in group/));
    expect(onOpen).toHaveBeenCalledWith({ id: "fresh" });
  });

  it("says why it can't show a lone tab side by side, and ungroups or closes", () => {
    const onChanged = vi.fn();
    inMenu(
      <GroupMenu group={work as never} onName={vi.fn()} onOpen={vi.fn()} onChanged={onChanged} />,
    );
    expect(item(/Rename group/)).toBeTruthy();
    expect(item(/Show side by side/).getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(item(/Ungroup/));
    expect(actions.ungroupTabs).toHaveBeenCalledWith("g1");
    fireEvent.click(item(/Close group/));
    expect(actions.closeTabGroup).toHaveBeenCalledWith("g1");
    expect(onChanged).toHaveBeenCalled();
  });

  it("names an untitled group", () => {
    expect(groupName(play as never)).toBe("Unnamed group");
    expect(groupName(work as never)).toBe("Work");
  });
});
