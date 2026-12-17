import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ComponentProps, ReactNode } from "react";
import { SpaceRailNav } from "@/features/spaces/rail/SpaceRailNav";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useSpaceRailGroups } from "@/features/spaces/rail/space_rail_groups";
import { SpaceSwitcher, useSpaceSwitcher } from "./SpaceSwitcher";

const world = vi.hoisted(() => ({
  spaces: [
    { id: "local", name: "Private", is_personal: true },
    { id: "team", name: "Design" },
    { id: "work", name: "Engineering" },
    { id: "club", name: "Club" },
  ],
  current: "team",
  route: "/files",
  shortcut: () => {},
  counts: { total: 3, bySpace: new Map([["work", { count: 2, state: "waiting" }]]) },
  create: vi.fn(),
  switchTo: vi.fn(),
  openRoute: vi.fn(),
}));
vi.mock("@/features/spaces", () => ({
  SpaceRailNav: (props: ComponentProps<typeof SpaceRailNav>) => <SpaceRailNav {...props} />,
  GlobalCreateSpaceDialog: ({ children }: { children: (start: () => void) => ReactNode }) =>
    children(world.create),
  SpaceInvitations: () => <span>Invitations</span>,
  SpaceAvatar: () => null,
  spaceChatPath: (id: string) => `/spaces/${id}/chat`,
  useWindowSpace: () => world.spaces.find((s) => s.id === world.current),
  useSpacesStore: (select: (store: unknown) => unknown) =>
    select({ spaces: world.spaces, invitations: [{}] }),
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "alice" } }) }));
vi.mock("@/features/app-windows", () => ({
  switchSpaceWindow: world.switchTo,
  useSpaceWindowStore: (select: (store: unknown) => unknown) =>
    select({ identity: { spaceId: world.current } }),
}));
vi.mock("@/features/spaces/messages", () => ({
  useAccountDirectory: () => ({
    friends: { incoming: [{}] },
    conversations: [{ last_seq: 7, read_seq: 4 }],
  }),
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (key: string, fn: () => void) => {
    if (key === "app.switch_space") world.shortcut = fn;
  },
}));
vi.mock("./attention", () => ({ useAttentionCounts: () => world.counts }));
vi.mock("./shell_modes", () => ({
  lastSocialSection: { get: () => undefined },
  socialSectionKey: (_a: string, _p: string, s: string | null) => s ?? "personal",
  useNavigationOwner: () => ({ account: "me", profile: "personal", windowId: "w" }),
}));
vi.mock("@/shell/shell_navigation_port", () => ({
  useShellActiveSpace: () => world.spaces.find((s) => s.id === world.current),
  useShellFocusedRoute: () => world.route,
  useShellAttentionCounts: () => world.counts,
  shellSwitchSpace: world.switchTo,
  shellOpenRoute: world.openRoute,
}));

const button = (name: string) => screen.getByRole("button", { name });
function show() {
  return render(
    <TooltipProvider>
      <SpaceSwitcher />
    </TooltipProvider>,
  );
}
beforeEach(() => {
  vi.clearAllMocks();
  world.current = "team";
  world.route = "/files";
  useSpaceSwitcher.setState({ open: false });
  useSpaceRailGroups.setState({
    loaded: true,
    load: async () => {},
    set: (next) =>
      useSpaceRailGroups.setState(({ value }) => ({
        value: typeof next === "function" ? next(value) : next,
      })),
    value: {
      groups: [{ id: "g", name: "Studio", spaceIds: ["work"], expanded: false }],
      order: ["space:club", "group:g", "space:team"],
    },
  });
});
afterEach(cleanup);

describe("Space switcher", () => {
  it("shows the current name in the sidebar and keeps the same picker on the collapsed rail", () => {
    const { rerender } = show();
    const trigger = button("Switch Space, Design");
    expect(trigger.textContent).toContain("Design");
    expect(trigger.dataset.slot).toBe("menu-trigger-heading");
    expect(within(trigger).getByLabelText("Space activity")).toBeTruthy();
    rerender(
      <TooltipProvider>
        <SpaceSwitcher compact side="right" />
      </TooltipProvider>,
    );
    expect(screen.getAllByLabelText("Switch Space, Design")).toHaveLength(1);
    const rail = button("Switch Space, Design");
    expect(rail.hasAttribute("data-icon-button")).toBe(true);
    fireEvent.click(rail);
    fireEvent.click(button("Club"));
    expect(world.switchTo).toHaveBeenCalledWith("club");
    expect(useSpaceSwitcher.getState().open).toBe(false);
  });

  it("opens from the shortcut, searches collapsed groups and switches through the shell", () => {
    show();
    expect(button("Switch Space, Design").getAttribute("data-misty-window-drag-block")).toBe(
      "true",
    );
    act(() => world.shortcut());
    expect(within(button("Personal")).getByLabelText("4 unread")).toBeTruthy();
    expect(within(button("Studio")).getByLabelText("2 unread")).toBeTruthy();
    expect(screen.getByText("Invitations")).toBeTruthy();
    expect(screen.queryByText("Engineering")).toBeNull();
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "  ENGIN " } });
    expect(button("Engineering")).toBeTruthy();
    expect(screen.queryByText("Personal")).toBeNull();
    fireEvent.keyDown(input, { key: "Enter" });
    expect(world.switchTo).toHaveBeenCalledWith("work");
    expect(world.openRoute).toHaveBeenCalledWith("/spaces/work/chat");
    expect(useSpaceSwitcher.getState().open).toBe(false);
    expect(useSpaceRailGroups.getState().value.groups[0]?.expanded).toBe(false);
  });
  it("opens Chats for picked Spaces and follows saved order with arrow keys", () => {
    show();
    fireEvent.click(button("Switch Space, Design"));
    fireEvent.keyDown(screen.getByRole("textbox"), { key: "ArrowDown" });
    expect(document.activeElement).toBe(button("Personal"));
    fireEvent.keyDown(button("Personal"), { key: "ArrowDown" });
    expect(document.activeElement).toBe(button("Club"));
    fireEvent.click(button("Design"));
    expect(world.switchTo).not.toHaveBeenCalled();
    expect(world.openRoute).toHaveBeenCalledWith("/spaces/team/chat");
    fireEvent.click(button("Switch Space, Design"));
    fireEvent.click(button("Personal"));
    expect(world.switchTo).toHaveBeenCalledWith("local");
    expect(world.openRoute).toHaveBeenCalledWith("/home/friends");
  });
  it("opens Chats when picking the active Space on an empty tab", () => {
    world.route = "/new?blank=1";
    show();
    act(() => world.shortcut());
    fireEvent.click(button("Design"));
    expect(world.openRoute).toHaveBeenCalledWith("/spaces/team/chat");
  });
  it("handles no results and hands creation off outside the popover", () => {
    show();
    act(() => world.shortcut());
    const input = screen.getByRole("textbox");
    fireEvent.change(input, { target: { value: "zzz" } });
    expect(screen.getByText("No Spaces match")).toBeTruthy();
    fireEvent.keyDown(input, { key: "Enter" });
    expect(world.switchTo).not.toHaveBeenCalled();
    act(() => world.shortcut());
    act(() => world.shortcut());
    fireEvent.click(button("New Space"));
    expect(world.create).toHaveBeenCalledOnce();
    expect(useSpaceSwitcher.getState().open).toBe(false);
  });
  it("renames a group from its row menu without switching Spaces", async () => {
    show();
    act(() => world.shortcut());
    fireEvent.pointerDown(button("Studio actions"), { button: 0, ctrlKey: false });
    fireEvent.click(await screen.findByText("Rename group"));
    fireEvent.change(await screen.findByDisplayValue("Studio"), { target: { value: "Office" } });
    await act(async () => {
      fireEvent.click(button("Save"));
    });
    expect(useSpaceRailGroups.getState().value.groups[0]?.name).toBe("Office");
    expect(world.switchTo).not.toHaveBeenCalled();
  });
  it("keeps the rail's group store when grouping by drag and drop", () => {
    show();
    act(() => world.shortcut());
    const dataTransfer = { getData: () => "space:club", setData: vi.fn() };
    fireEvent.drop(button("Studio"), { dataTransfer });
    expect(useSpaceRailGroups.getState().value.groups[0]?.spaceIds).toEqual(["work"]);
    fireEvent.dragStart(button("Club"), { dataTransfer });
    fireEvent.drop(button("Studio"), { dataTransfer });
    expect(useSpaceRailGroups.getState().value.groups[0]?.spaceIds).toEqual(["work", "club"]);
  });
});
