import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const windows = vi.hoisted(() => ({ switchSpaceWindow: vi.fn() }));

vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  switchSpaceWindow: windows.switchSpaceWindow,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: { spacePicture: vi.fn(async () => null) },
}));

import { TooltipProvider } from "@misty/ui";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceBarMenu, SpacePresence } from "./SpaceBarItems";

const personal: Space = {
  id: "home",
  is_default: true,
  owner_user_id: "me",
  name: "Personal",
  role: "owner",
  member_count: 1,
  pending_count: 0,
  is_shared: false,
  created_at: "",
  updated_at: "",
};
const team: Space = { ...personal, id: "team", name: "Team", is_default: false };

const loadMembers = vi.fn(async () => undefined);

function inWindow(spaceId: string | null) {
  useSpaceWindowStore.setState({
    identity: { key: spaceId ?? "personal", spaceId, personal: !spaceId },
  });
}

function show(node: React.ReactNode) {
  render(<TooltipProvider>{node}</TooltipProvider>);
}

beforeEach(() => {
  windows.switchSpaceWindow.mockReset();
  loadMembers.mockClear();
  useSpacesStore.setState({
    spaces: [team, personal],
    presenceBySpace: {},
    membersBySpace: {},
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("the bar's Space menu", () => {
  it("switches the window to another Space, Personal first", async () => {
    inWindow("team");
    show(<SpaceBarMenu />);
    fireEvent.pointerDown(screen.getByRole("button", { name: /Switch Space/ }), {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    const rows = await screen.findAllByRole("menuitemcheckbox");
    expect(rows.map((row) => /Personal$|Team$/.exec(row.textContent ?? "")?.[0])).toEqual([
      "Personal",
      "Team",
    ]);
    fireEvent.click(rows[1]!);
    expect(windows.switchSpaceWindow).not.toHaveBeenCalled();
    fireEvent.pointerDown(screen.getByRole("button", { name: /Switch Space/ }), {
      button: 0,
      ctrlKey: false,
      pointerType: "mouse",
    });
    fireEvent.click((await screen.findAllByRole("menuitemcheckbox"))[0]!);
    expect(windows.switchSpaceWindow).toHaveBeenCalledWith("home", true);
  });

  it("shows nothing while the window's Space isn't known", () => {
    inWindow("gone");
    show(<SpaceBarMenu />);
    expect(screen.queryByRole("button")).toBeNull();
  });
});

describe("who else is in the Space", () => {
  it("counts the others here and loads their names", () => {
    inWindow(null);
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
    expect(screen.getByText("1 here")).toBeTruthy();
    expect(loadMembers).toHaveBeenCalledWith("home");
  });

  it("shows nothing when the person is alone", () => {
    inWindow("team");
    useSpacesStore.setState({
      presenceBySpace: { team: [{ user_id: "me", active: true }] },
    } as never);
    show(<SpacePresence />);
    expect(screen.queryByText(/here/)).toBeNull();
    expect(loadMembers).not.toHaveBeenCalled();
  });
});
