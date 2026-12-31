import { cleanup, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

import { DropdownMenu, DropdownMenuContent } from "@misty-ui/desktop";
import { SpaceSettingsItems } from "./SpaceMenuItems";

afterEach(cleanup);

function space(patch: Partial<Space>): Space {
  return {
    id: "space",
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

const own = space({ id: "own", name: "Home" });
const team = space({ id: "team", name: "Team" });
const theirs = space({ id: "theirs", name: "Theirs", role: "member", owner_user_id: "them" });

it("keeps the Space list and creation action out of the current Space menu", () => {
  open(<SpaceSettingsItems space={team} onDialog={vi.fn()} card />);
  expect(screen.queryByText("New Space")).toBeNull();
  expect(screen.queryByText(team.name)).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
});

it("never offers its owner Delete or Leave in the menu", () => {
  open(<SpaceSettingsItems space={own} onDialog={vi.fn()} />);
  expect(screen.queryByRole("menuitem", { name: /Delete/ })).toBeNull();
  expect(screen.queryByRole("menuitem", { name: /Leave/ })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
});

it("keeps Delete out of the menu: its owner finds it in Preferences", () => {
  open(<SpaceSettingsItems space={team} onDialog={vi.fn()} />);
  expect(screen.queryByRole("menuitem", { name: /Delete/ })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "Preferences" })).toBeTruthy();
  expect(screen.getByRole("menuitem", { name: "Invite people" })).toBeTruthy();
});

it("offers People and Leave to a member who manages nothing", () => {
  open(
    <SpaceSettingsItems space={{ ...theirs, permissions: ["messages.read"] }} onDialog={vi.fn()} />,
  );
  expect(screen.queryByRole("menuitem", { name: "Preferences" })).toBeNull();
  expect(screen.getByRole("menuitem", { name: "People" })).toBeTruthy();
  expect(screen.getByRole("menuitem", { name: "Leave Space" })).toBeTruthy();
});
