import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces";

const nav = vi.hoisted(() => ({
  activeSpaceId: "",
  setActiveSpace: vi.fn(),
  openMobilePlace: vi.fn(),
}));

const spacesState = vi.hoisted(() => ({
  state: {
    spaces: [] as Space[],
    snapshotReady: false,
    error: null as string | null,
    load: vi.fn(),
  },
}));

vi.mock("@/features/spaces", () => ({
  NoSpaces: () => <div data-testid="no-spaces">No spaces yet</div>,
  SpaceInvitations: () => <div data-testid="space-invitations" />,
  useWindowSpace: () => undefined,
  inviteToken: (raw: string) => {
    const match = raw.trim().match(/invite\/([a-zA-Z0-9_-]+)/);
    return match ? match[1] : null;
  },
  refreshSpaceResource: vi.fn(),
  spaceNavigationName: (space: Space) => space.name,
  spacesAPI: {},
  useSpacesStore: Object.assign(
    (pick: (state: typeof spacesState.state) => unknown) => pick(spacesState.state),
    { getState: () => spacesState.state },
  ),
}));

vi.mock("@/mobile/shell/mobile_navigation", () => ({
  openMobilePlace: nav.openMobilePlace,
  useMobileNavigation: Object.assign((pick: (state: typeof nav) => unknown) => pick(nav), {
    getState: () => nav,
  }),
}));

vi.mock("@/features/spaces/chat/sidebar/SpaceSwitcher", () => ({
  SpaceSwitcher: ({ value }: { value: string }) => <span>{value}</span>,
}));
vi.mock("@/features/spaces/chat/sidebar/SpaceSections", () => ({
  SpaceSections: () => <div>Channels list</div>,
}));
vi.mock("@/features/spaces/chat/sidebar/DirectMessagesSidebar", () => ({
  DirectMessagesSidebar: () => <div>DM list</div>,
}));

const { SpacesScreen } = await import("./SpacesScreen");

function renderScreen() {
  return render(
    <TooltipProvider>
      <SpacesScreen />
    </TooltipProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  nav.activeSpaceId = "";
});

describe("SpacesScreen", () => {
  it("shows loading state before snapshot is ready", () => {
    spacesState.state = { spaces: [], snapshotReady: false, error: null, load: vi.fn() };
    renderScreen();
    expect(screen.getByRole("heading", { name: "Chats" })).toBeTruthy();
    expect(screen.queryByTestId("no-spaces")).toBeNull();
    expect(screen.queryByText("Spaces couldn’t load")).toBeNull();
  });

  it("shows empty state with NoSpaces when ready and no spaces exist", () => {
    spacesState.state = { spaces: [], snapshotReady: true, error: null, load: vi.fn() };
    renderScreen();
    expect(screen.getByTestId("no-spaces")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Join with an invite" })).toBeTruthy();
  });

  it("shows error state and retries loading", () => {
    const load = vi.fn().mockResolvedValue(undefined);
    spacesState.state = { spaces: [], snapshotReady: false, error: "Network offline", load };
    renderScreen();
    expect(screen.getByText("Spaces couldn’t load")).toBeTruthy();
    expect(screen.getByText("Network offline")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(load).toHaveBeenCalledWith({ force: true });
  });

  it("shares the desktop Channels and Direct Messages toggle", () => {
    spacesState.state = {
      spaces: [{ id: "sp-1", name: "Acme" } as Space],
      snapshotReady: true,
      error: null,
      load: vi.fn(),
    };
    renderScreen();
    expect(screen.getByText("sp-1")).toBeTruthy();
    expect(screen.getByText("Channels list")).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Direct Messages" }));
    expect(screen.getByText("DM list")).toBeTruthy();
    expect(screen.queryByText("Channels list")).toBeNull();
  });
  it("accepts invitations before the first Space", () => {
    spacesState.state = { spaces: [], snapshotReady: true, error: null, load: vi.fn() };
    renderScreen();
    fireEvent.click(screen.getByRole("button", { name: "Join with an invite" }));
    expect(screen.getByText("Join with an invite")).toBeTruthy();

    const input = screen.getByLabelText("Invite link");
    fireEvent.change(input, { target: { value: "not-a-link" } });
    fireEvent.click(screen.getByRole("button", { name: "Join" }));
    expect(screen.getByText("That isn’t an invite link.")).toBeTruthy();

    fireEvent.change(input, { target: { value: "misty://open/invite/abc123" } });
    fireEvent.click(screen.getByRole("button", { name: "Join" }));
    expect(nav.openMobilePlace).toHaveBeenCalledWith({ kind: "invite", token: "abc123" }, true);
  });
});
