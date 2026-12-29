import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MenuItem, ProfileCardGroup, TooltipProvider } from "@misty/ui";
import { SpaceSwitcher, useSpaceSwitcher } from "./SpaceSwitcher";

const world = vi.hoisted(() => ({
  spaces: [
    { id: "local", name: "Private", member_count: 1 },
    { id: "team", name: "Design", member_count: 4 },
    { id: "work", name: "Engineering", member_count: 12 },
    { id: "club", name: "Club", member_count: 3 },
  ],
  current: "team",
  shortcut: () => {},
  asked: [] as string[][],
  create: vi.fn(),
  switchTo: vi.fn(),
  openPicture: vi.fn(),
  openedDialog: vi.fn(),
}));
vi.mock("@/features/spaces", () => ({
  GlobalCreateSpaceDialog: ({ children }: { children: (start: () => void) => ReactNode }) =>
    children(world.create),
  SpaceInvitations: () => <span>Invitations</span>,
  SpaceAvatar: () => null,
  SpaceDialogs: ({ open }: { open: string | null }) =>
    open ? <div data-testid="space-dialog">{open}</div> : null,
  SpaceSettingsItems: ({ onDialog }: { onDialog: (d: string) => void }) => (
    <ProfileCardGroup>
      <MenuItem label="Invite people" onSelect={() => onDialog("invite")} />
      <MenuItem label="Preferences" onSelect={() => onDialog("overview")} />
    </ProfileCardGroup>
  ),
  canChangeSpacePicture: () => true,
  useSpacePictureEditor: () => ({ open: world.openPicture, dialog: null }),
  spaceNavigationName: (s: { name: string }) => s.name,
  spaceTone: () => "blue",
  useSpaceTint: () => "none",
  spaceChatPath: (id: string) => `/spaces/${id}/chat`,
  spaceArtifactsPath: (id: string) => `/spaces/${id}/library`,
  useWindowSpace: () => world.spaces.find((s) => s.id === world.current),
  useSpacesStore: (select: (store: unknown) => unknown) =>
    select({ spaces: world.spaces, invitations: [{}] }),
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "alice" } }) }));
vi.mock("@/features/app-windows", () => ({
  switchSpaceWindow: world.switchTo,
  useSpaceWindowStore: Object.assign(
    (select: (store: unknown) => unknown) => select({ identity: { spaceId: world.current } }),
    { subscribe: () => () => {} },
  ),
}));
vi.mock("@/features/shortcuts", () => ({
  useShortcutHandler: (key: string, fn: () => void) => {
    if (key === "app.switch_space") world.shortcut = fn;
  },
}));
vi.mock("@/features/spaces/sidebar", async () => ({
  ...(await import("@/features/spaces/chat/sidebar/SpaceSwitcher")),
  useSpacesUnread: (ids: string[]) => {
    world.asked.push(ids);
    return new Map([["work", 2]]);
  },
}));
vi.mock("@/shell/shell_navigation_port", () => ({
  shellSwitchSpace: world.switchTo,
}));

const button = (name: string) => screen.getByRole("button", { name });
function openDropdown(trigger: HTMLElement) {
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
}
function show() {
  return render(
    <TooltipProvider>
      <SpaceSwitcher side="left" />
    </TooltipProvider>,
  );
}
beforeEach(() => {
  vi.clearAllMocks();
  world.current = "team";
  useSpaceSwitcher.setState({ open: false });
});
afterEach(cleanup);

describe("Space switcher", () => {
  it("says which Space is open and how much waits in the others", () => {
    show();
    const trigger = button("Switch Space, Design");
    expect(trigger.getAttribute("aria-description")).toBe("3 new in other Spaces");
    expect(world.asked.at(-1)).toEqual(["local", "work", "club"]);
  });

  it("switches the window's Space, and leaves where to land to the window", async () => {
    show();
    openDropdown(button("Switch Space, Design"));
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Club" }));
    expect(world.switchTo).toHaveBeenCalledExactlyOnceWith("club");
    await waitFor(() => expect(useSpaceSwitcher.getState().open).toBe(false));
  });

  it("does nothing for the Space that is already open", async () => {
    show();
    openDropdown(button("Switch Space, Design"));
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Design" }));
    expect(world.switchTo).not.toHaveBeenCalled();
  });

  it("opens as a profile-style card with Space options and a flat Spaces list (no Groups)", async () => {
    show();
    expect(button("Switch Space, Design").getAttribute("data-misty-window-drag-block")).toBe(
      "true",
    );
    act(() => world.shortcut());
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByText("4 members")).toBeTruthy();
    expect(within(menu).getByRole("menuitem", { name: "Invite people" })).toBeTruthy();
    expect(within(menu).getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
    expect(within(menu).queryByPlaceholderText("Search Spaces")).toBeNull();
    const active = within(menu).getByRole("menuitemcheckbox", { name: "Design" });
    expect(active.getAttribute("aria-checked")).toBe("true");
    const work = within(menu).getByRole("menuitemcheckbox", { name: /Engineering/ });
    expect(within(work).getByLabelText("2 unread")).toBeTruthy();
    fireEvent.click(work);
    expect(world.switchTo).toHaveBeenCalledWith("work");
    expect(useSpaceSwitcher.getState().open).toBe(false);
  });

  it("opens Space dialogs directly from the dropdown without a separate ellipsis menu", async () => {
    show();
    act(() => world.shortcut());
    fireEvent.click(await screen.findByRole("menuitem", { name: "Invite people" }));
    expect((await screen.findByTestId("space-dialog")).textContent).toBe("invite");
  });

  it("hands Space creation off outside the menu", async () => {
    show();
    act(() => world.shortcut());
    fireEvent.click(await screen.findByRole("menuitem", { name: "New Space" }));
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(world.create).toHaveBeenCalledOnce();
    expect(useSpaceSwitcher.getState().open).toBe(false);
  });

  it("is a folder on the rail: a click folds it and a right-click opens the menu", async () => {
    const onToggle = vi.fn();
    render(
      <TooltipProvider>
        <SpaceSwitcher side="left" folder={{ open: false, onToggle, active: true, count: 4 }} />
      </TooltipProvider>,
    );
    const picture = button("Design");
    expect(picture.getAttribute("aria-current")).toBe("page");
    expect(picture.getAttribute("aria-description")).toBe(
      "Folded, 4 unread, 3 new in other Spaces",
    );
    openDropdown(picture);
    fireEvent.click(picture);
    fireEvent.keyDown(picture, { key: "Enter" });
    expect(onToggle).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("menu")).toBeNull();
    fireEvent.contextMenu(picture);
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Club" }));
    expect(world.switchTo).toHaveBeenCalledExactlyOnceWith("club");
  });
});
