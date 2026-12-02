import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: {
    spacePicture: vi.fn(async () => null),
    people: vi.fn(async () => ({ people: [] })),
  },
}));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  switchSpaceWindow: vi.fn(),
}));

import { TooltipProvider } from "@misty/ui";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceSwitcher } from "./SpaceSwitcher";

const team: Space = {
  id: "team",
  is_default: false,
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 1,
  pending_count: 0,
  is_shared: true,
  created_at: "",
  updated_at: "",
};

const clearError = vi.fn();

beforeEach(() => {
  clearError.mockClear();
  useSpacesStore.setState({ spaces: [team], error: "", clearError } as never);
});

afterEach(cleanup);

it("starts a new Space from the switcher", async () => {
  render(
    <MemoryRouter>
      <TooltipProvider>
        <SpaceSwitcher space={team} />
      </TooltipProvider>
    </MemoryRouter>,
  );
  fireEvent.pointerDown(screen.getByRole("button", { name: /Team, switch Space/ }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
  fireEvent.click(await screen.findByRole("menuitem", { name: "New Space" }));
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  expect(await screen.findByRole("dialog", { name: "Create a Space" })).toBeTruthy();
  expect(clearError).toHaveBeenCalled();
});
