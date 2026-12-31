import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: { spacePicture: vi.fn(async () => null) },
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { SpacePresence } from "./SpaceBarItems";

const home: Space = {
  id: "home",
  owner_user_id: "me",
  name: "Home",
  role: "owner",
  member_count: 1,
  pending_count: 0,
  is_shared: false,
  created_at: "",
  updated_at: "",
};
const team: Space = { ...home, id: "team", name: "Team" };

const loadMembers = vi.fn(async () => undefined);

function inWindow(spaceId: string | null) {
  useSpaceWindowStore.setState({
    identity: { key: spaceId ?? "none", spaceId },
  });
}

function show(node: React.ReactNode) {
  render(<TooltipProvider>{node}</TooltipProvider>);
}

beforeEach(() => {
  loadMembers.mockClear();
  useSpacesStore.setState({
    spaces: [home, team],
    presenceBySpace: {},
    membersBySpace: {},
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("who else is in the Space", () => {
  it("shows avatars for the others here and loads their names", () => {
    inWindow("home");
    useSpacesStore.setState({
      presenceBySpace: {
        home: [
          { user_id: "me", active: true },
          { user_id: "ana", active: true },
          { user_id: "bo", active: false },
        ],
      },
    } as never);
    show(<SpacePresence />);
    expect(screen.getByLabelText("1 here")).toBeTruthy();
    expect(screen.queryByText("1 here")).toBeNull();
    expect(loadMembers).toHaveBeenCalledWith("home");
  });

  it("shows nothing when the person is alone", () => {
    inWindow("team");
    useSpacesStore.setState({
      presenceBySpace: { team: [{ user_id: "me", active: true }] },
    } as never);
    show(<SpacePresence />);
    expect(screen.queryByLabelText(/here/)).toBeNull();
    expect(loadMembers).not.toHaveBeenCalled();
  });
});
