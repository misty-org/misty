import { cleanup, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const spaces: Space[] = [];
vi.mock("@/features/spaces/list/use_spaces_store", () => ({
  useSpacesStore: (selector: (state: { spaces: Space[] }) => unknown) => selector({ spaces }),
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  switchSpaceWindow: vi.fn(),
}));

import { DropdownMenu, DropdownMenuContent } from "@misty/ui";
import { SpaceMenuItems, SpaceSettingsItems } from "./SpaceMenuItems";

afterEach(cleanup);

function space(patch: Partial<Space>): Space {
  return {
    id: "space",
    is_default: false,
    owner_user_id: "me",
    name: "Space",
    role: "owner",
    member_count: 1,
    pending_count: 0,
    is_shared: false,
    created_at: "2026-11-01T00:00:00Z",
    updated_at: "2026-11-01T00:00:00Z",
    ...patch,
  };
}

function open(children: ReactNode) {
  render(
    <DropdownMenu open>
      <DropdownMenuContent>{children}</DropdownMenuContent>
    </DropdownMenu>,
  );
}

const own = space({ id: "own", name: "Personal", is_default: true });
const team = space({ id: "team", name: "Team" });
const theirs = space({ id: "theirs", name: "Theirs", role: "member", owner_user_id: "them" });

it("lists the person's own Space first in the switcher", () => {
  spaces.splice(0, spaces.length, team, theirs, own);
  open(<SpaceMenuItems space={team} onDialog={vi.fn()} onCreate={vi.fn()} />);
  const rows = screen
    .getAllByRole("menuitemcheckbox")
    .map((item) => item.textContent ?? "")
    .slice(0, 3);
  expect(rows.map((text, index) => text.endsWith(["Personal", "Team", "Theirs"][index]!))).toEqual([
    true,
    true,
    true,
  ]);
});

it("never offers to delete or leave the person's own Space", () => {
  spaces.splice(0, spaces.length, own, team);
  open(<SpaceSettingsItems space={own} onDialog={vi.fn()} />);
  expect(screen.queryByRole("menuitem", { name: /Delete/ })).toBeNull();
  expect(screen.queryByRole("menuitem", { name: /Leave/ })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
});

it("keeps Delete out of the menu: its owner finds it in Preferences", () => {
  spaces.splice(0, spaces.length, own, team);
  open(<SpaceSettingsItems space={team} onDialog={vi.fn()} />);
  expect(screen.queryByRole("menuitem", { name: /Delete/ })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
  expect(screen.getByRole("menuitem", { name: "Invite people" })).toBeTruthy();
});

it("offers People and Leave to a member who manages nothing", () => {
  spaces.splice(0, spaces.length, own, theirs);
  open(
    <SpaceSettingsItems space={{ ...theirs, permissions: ["messages.read"] }} onDialog={vi.fn()} />,
  );
  expect(screen.queryByRole("menuitem", { name: "Preferences" })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "People" })).toBeTruthy();
  expect(screen.getByRole("menuitem", { name: "Leave Space" })).toBeTruthy();
});
