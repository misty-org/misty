import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MenuItem, ProfileCardGroup, TooltipProvider } from "@misty/ui";
import { SpaceSwitcher, useSpaceSwitcher } from "./SpaceSwitcher";

const world = vi.hoisted(() => ({
  spaces: [
    { id: "local", name: "Private", is_personal: true, member_count: 1 },
    { id: "team", name: "Design", member_count: 4 },
    { id: "work", name: "Engineering", member_count: 12 },
    { id: "club", name: "Club", member_count: 3 },
  ],
  current: "team",
  shortcut: () => {},
  counts: { total: 3, bySpace: new Map([["work", { count: 2, state: "waiting" as const }]]) },
  create: vi.fn(),
  switchTo: vi.fn(),
  openRoute: vi.fn(),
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
  spaceChatPath: (id: string) => `/spaces/${id}/chat`,
  spaceArtifactsPath: (id: string) => `/spaces/${id}/library`,
  useWindowSpace: () => world.spaces.find((s) => s.id === world.current),
  useSpacesStore: (select: (store: unknown) => unknown) =>
    select({ spaces: world.spaces, invitations: [{}] }),
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "alice" } }) }));
vi.mock("@/features/spaces/messages", () => ({
  useAccountDirectory: () => ({ conversations: [] }),
}));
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
vi.mock("./attention", () => ({ useAttentionCounts: () => world.counts }));
vi.mock("./shell_modes", () => ({
  lastSocialSection: { get: () => undefined },
  socialSectionKey: (_a: string, _p: string, s: string | null) => s ?? "personal",
  useNavigationOwner: () => ({ account: "me", profile: "personal", windowId: "w" }),
}));
vi.mock("@/shell/shell_navigation_port", () => ({
  shellSwitchSpace: world.switchTo,
  shellOpenRoute: world.openRoute,
}));

const button = (name: string) => screen.getByRole("button", { name });
function openDropdown(trigger: HTMLElement) {
  fireEvent.pointerDown(trigger, { button: 0, ctrlKey: false, pointerType: "mouse" });
}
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
  useSpaceSwitcher.setState({ open: false });
});
afterEach(cleanup);

describe("Space switcher", () => {
  it("shows the current name in the sidebar and keeps the same picker on the collapsed rail", async () => {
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
    openDropdown(rail);
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Club" }));
    expect(world.switchTo).toHaveBeenCalledWith("club");
    expect(world.openRoute).toHaveBeenCalledWith("/spaces/club/chat");
    expect(useSpaceSwitcher.getState().open).toBe(false);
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
    expect(within(menu).getByText("Invitations")).toBeTruthy();
    expect(within(menu).queryByPlaceholderText("Search Spaces")).toBeNull();
    const active = within(menu).getByRole("menuitemcheckbox", { name: "Design" });
    expect(active.getAttribute("aria-checked")).toBe("true");
    const work = within(menu).getByRole("menuitemcheckbox", { name: /Engineering/ });
    expect(within(work).getByLabelText("2 unread")).toBeTruthy();
    fireEvent.click(work);
    expect(world.switchTo).toHaveBeenCalledWith("work");
    expect(world.openRoute).toHaveBeenCalledWith("/spaces/work/chat");
    expect(useSpaceSwitcher.getState().open).toBe(false);
  });

  it("opens Space dialogs directly from the dropdown without a separate ellipsis menu", async () => {
    show();
    act(() => world.shortcut());
    fireEvent.click(await screen.findByRole("menuitem", { name: "Invite people" }));
    expect((await screen.findByTestId("space-dialog")).textContent).toBe("invite");
  });

  it("supports controlled onSelect without mutating the window Space", async () => {
    const onSelect = vi.fn();
    render(
      <TooltipProvider>
        <SpaceSwitcher isolated value="team" onSelect={onSelect} />
      </TooltipProvider>,
    );
    openDropdown(button("Switch Space, Design"));
    fireEvent.click(await screen.findByRole("menuitemcheckbox", { name: "Club" }));
    expect(onSelect).toHaveBeenCalledWith("club");
    expect(world.switchTo).not.toHaveBeenCalled();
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
});
