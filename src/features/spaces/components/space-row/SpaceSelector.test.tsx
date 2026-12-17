import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  spacePicture: vi.fn(async () => null),
  roles: vi.fn(async () => []),
  pendingInvitations: vi.fn(async () => ({ invitations: [] })),
  conversations: vi.fn(async () => ({ conversations: [], categories: [] })),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
  spaceRequest: vi.fn(async () => ({ friends: [] })),
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "me" } }),
  useUserStore: (select: (state: { me: { second_factor: boolean } }) => unknown) =>
    select({ me: { second_factor: true } }),
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsFrame: (props: {
    ariaLabel: string;
    title: React.ReactNode;
    navigationOverride: React.ReactNode;
    children: React.ReactNode;
  }) => (
    <section aria-label={props.ariaLabel}>
      {props.navigationOverride}
      <h2>{props.title}</h2>
      {props.children}
    </section>
  ),
}));

import { TooltipProvider } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceSelector } from "./SpaceSelector";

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
const team: Space = { ...home, id: "team", name: "Team", is_shared: true };
const theirs: Space = {
  ...team,
  id: "theirs",
  name: "Theirs",
  role: "member",
  owner_user_id: "them",
};

const leaveSpace = vi.fn();
const loadMembers = vi.fn(async () => undefined);

function Where() {
  return <span data-testid="where">{useLocation().pathname}</span>;
}

function show(space: Space) {
  render(
    <MemoryRouter initialEntries={["/spaces/x/home"]}>
      <TooltipProvider>
        <SpaceSelector space={space} />
        <Where />
      </TooltipProvider>
    </MemoryRouter>,
  );
}

async function choose(space: Space, item: string) {
  fireEvent.pointerDown(screen.getByRole("button", { name: space.name }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: item }));
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

beforeEach(() => {
  leaveSpace.mockReset();
  loadMembers.mockClear();
  useSpacesStore.setState({
    spaces: [home, team, theirs],
    membersBySpace: { team: [], theirs: [] },
    error: "",
    leaveSpace,
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("the Space's own menu", () => {
  it("leaves only after confirmation and opens Personal tasks even when another team is listed first", async () => {
    useSpacesStore.setState({ spaces: [team, { ...home, is_personal: true }, theirs] });
    leaveSpace.mockImplementation(async (_spaceId: string, left?: () => void) => left?.());
    show(theirs);
    await choose(theirs, "Leave Space");
    const dialog = await screen.findByRole("dialog", { name: "Leave Theirs?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Leave" }));
    await waitFor(() => expect(leaveSpace).toHaveBeenCalledWith("theirs", expect.any(Function)));
    await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/spaces/home/tasks"));
  });

  it("shows why leaving failed and Cancel closes it", async () => {
    leaveSpace.mockImplementation(async () => {
      useSpacesStore.setState({ error: "Try again later" } as never);
      throw new Error("no");
    });
    show(theirs);
    await choose(theirs, "Leave Space");
    const dialog = await screen.findByRole("dialog", { name: "Leave Theirs?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Leave" }));
    expect(await within(dialog).findByText("Try again later")).toBeTruthy();
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Leave Theirs?" })).toBeNull());
    expect(screen.getByTestId("where").textContent).toBe("/spaces/x/home");
  });

  it("opens Preferences on its overview, with People one row away", async () => {
    show(team);
    await choose(team, "Preferences");
    const frame = await screen.findByRole(
      "dialog",
      { name: "Team preferences" },
      { timeout: 10_000 },
    );
    expect(frame.querySelector('[data-space-settings="overview"]')).not.toBeNull();
    const sections = within(frame).getByRole("navigation", { name: "Preferences sections" });
    fireEvent.click(within(sections).getByText("People"));
    await waitFor(() =>
      expect(frame.querySelector('[data-space-settings="people"]')).not.toBeNull(),
    );
  });

  it("opens People for a member who manages nothing", async () => {
    show(theirs);
    await choose(theirs, "People");
    const frame = await screen.findByRole(
      "dialog",
      { name: "Theirs preferences" },
      { timeout: 10_000 },
    );
    expect(frame.querySelector('[data-space-settings="people"]')).not.toBeNull();
    expect(frame.querySelector('[data-space-settings="overview"]')).toBeNull();
  });

  it("opens the invite dialog", async () => {
    show(team);
    await choose(team, "Invite people");
    expect(
      await screen.findByRole("dialog", { name: "Invite to Team" }, { timeout: 10_000 }),
    ).toBeTruthy();
  });
});
