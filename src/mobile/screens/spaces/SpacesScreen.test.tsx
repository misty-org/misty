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
  SpaceRailNav: () => <div data-testid="space-rail" />,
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
  useMobileNavigation: Object.assign(
    (pick: (state: typeof nav) => unknown) => pick(nav),
    { getState: () => nav },
  ),
}));

vi.mock("./SpaceScreen", () => ({
  SpaceScreen: ({ spaceId, onJoinInvite }: { spaceId: string; onJoinInvite?: () => void }) => (
    <div data-testid="space-screen" data-space-id={spaceId}>
      {onJoinInvite ? (
        <button type="button" onClick={onJoinInvite}>
          Trigger join
        </button>
      ) : null}
    </div>
  ),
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
    expect(screen.getByRole("heading", { name: "Spaces" })).toBeTruthy();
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

  it("renders active space and lets users with spaces join with an invite", () => {
    const space = { id: "sp-1", name: "Acme", role: "owner" } as Space;
    spacesState.state = { spaces: [space], snapshotReady: true, error: null, load: vi.fn() };
    renderScreen();

    expect(screen.getByTestId("space-rail")).toBeTruthy();
    expect(screen.getByTestId("space-screen").getAttribute("data-space-id")).toBe("sp-1");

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
