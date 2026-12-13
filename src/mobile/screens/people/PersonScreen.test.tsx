import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceMember } from "@/features/spaces";

const mocks = vi.hoisted(() => ({
  user: { id: "u-me", username: "me" } as { id: string; username: string } | null,
  membersBySpace: {} as Record<string, SpaceMember[]>,
  loadSpaceMembers: vi.fn(),
  blockPerson: vi.fn(),
  unblockPerson: vi.fn(),
  blockedIds: new Set<string>(),
  presenceByUser: {} as Record<string, "online" | "away" | "dnd" | "offline">,
  customByUser: {} as Record<string, string>,
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: mocks.user }),
}));

vi.mock("@/features/spaces", () => ({
  ChatAvatar: (props: { name: string }) => <span data-testid="chat-avatar">{props.name}</span>,
  blockPerson: mocks.blockPerson,
  loadSpaceMembers: mocks.loadSpaceMembers,
  unblockPerson: mocks.unblockPerson,
  useBlockedIds: () => mocks.blockedIds,
  useMemberPicture: () => null,
  useSpacesStore: Object.assign(
    (pick: (state: { membersBySpace: Record<string, SpaceMember[]> }) => unknown) =>
      pick({ membersBySpace: mocks.membersBySpace }),
    {
      getState: () => ({ membersBySpace: mocks.membersBySpace }),
    },
  ),
}));

vi.mock("@/shared/lib/account_presence", () => ({
  useAccountPresence: (
    pick: (state: {
      byUser: typeof mocks.presenceByUser;
      customByUser: typeof mocks.customByUser;
    }) => unknown,
  ) =>
    pick({
      byUser: mocks.presenceByUser,
      customByUser: mocks.customByUser,
    }),
}));

vi.mock("@/shared/lib/avatar_decoration", () => ({
  avatarOutline: () => undefined,
}));

const { PersonScreen } = await import("./PersonScreen");

function renderPerson(spaceId = "sp-1", userId = "u-2") {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <PersonScreen spaceId={spaceId} userId={userId} />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.user = { id: "u-me", username: "me" };
  mocks.membersBySpace = {};
  mocks.loadSpaceMembers.mockReturnValue(new Promise(() => undefined));
  mocks.blockPerson.mockResolvedValue(undefined);
  mocks.unblockPerson.mockResolvedValue(undefined);
  mocks.blockedIds = new Set<string>();
  mocks.presenceByUser = {};
  mocks.customByUser = {};
});

afterEach(() => {
  cleanup();
});

describe("PersonScreen", () => {
  it("loads members and shows loading state before members arrive", () => {
    renderPerson("sp-1", "u-2");

    expect(mocks.loadSpaceMembers).toHaveBeenCalledWith("sp-1");
    expect(screen.queryByText("Profile isn’t available")).toBeNull();
    expect(screen.queryByText("Profile couldn’t load")).toBeNull();
  });

  it("shows error state when the space is missing or members fail to load and retries", async () => {
    mocks.loadSpaceMembers.mockResolvedValueOnce(undefined);

    renderPerson("missing-space", "u-2");

    expect(await screen.findByText("Profile couldn’t load")).toBeTruthy();
    expect(screen.getByText("The Space’s people couldn’t load.")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(mocks.loadSpaceMembers).toHaveBeenCalledTimes(2);
  });

  it("shows empty state when the member is not found in the space", () => {
    mocks.membersBySpace = {
      "sp-1": [
        {
          user_id: "u-other",
          name: "Other",
          joined_at: "2026-01-15T00:00:00Z",
          avatar_version: 0,
        } as SpaceMember,
      ],
    };

    renderPerson("sp-1", "u-missing");

    expect(screen.getByText("Profile isn’t available")).toBeTruthy();
  });

  it("renders PersonProfile with presence, custom status, and joined date", () => {
    mocks.membersBySpace = {
      "sp-1": [
        {
          user_id: "u-2",
          name: "Sam Rivera",
          joined_at: "2026-02-10T00:00:00Z",
          avatar_version: 1,
        } as SpaceMember,
      ],
    };
    mocks.presenceByUser = { "u-2": "online" };
    mocks.customByUser = { "u-2": "Shipping mobile tests" };

    renderPerson("sp-1", "u-2");

    expect(screen.getByRole("heading", { name: "Sam Rivera" })).toBeTruthy();
    expect(screen.getByText("Shipping mobile tests")).toBeTruthy();
    expect(screen.getByText("Joined")).toBeTruthy();
  });

  it("blocks an unblocked person from the profile menu", async () => {
    mocks.membersBySpace = {
      "sp-1": [
        {
          user_id: "u-2",
          name: "Sam Rivera",
          joined_at: "2026-02-10T00:00:00Z",
          avatar_version: 0,
        } as SpaceMember,
      ],
    };

    renderPerson("sp-1", "u-2");

    fireEvent.click(screen.getByRole("button", { name: "More" }));
    fireEvent.click(await screen.findByText("Block"));

    await waitFor(() => {
      expect(mocks.blockPerson).toHaveBeenCalledWith("u-2");
    });
  });

  it("unblocks a blocked person from the profile menu", async () => {
    mocks.membersBySpace = {
      "sp-1": [
        {
          user_id: "u-2",
          name: "Sam Rivera",
          joined_at: "2026-02-10T00:00:00Z",
          avatar_version: 0,
        } as SpaceMember,
      ],
    };
    mocks.blockedIds = new Set(["u-2"]);

    renderPerson("sp-1", "u-2");

    fireEvent.click(screen.getByRole("button", { name: "More" }));
    fireEvent.click(await screen.findByText("Unblock"));

    await waitFor(() => {
      expect(mocks.unblockPerson).toHaveBeenCalledWith("u-2");
    });
  });
});
