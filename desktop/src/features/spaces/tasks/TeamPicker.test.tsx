import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { TeamPicker } from "./TeamPicker";
import type { SpaceTeam } from "@misty/work/tasks/task_types";

afterEach(cleanup);

const team = (name: string, space_id: string, archived_at?: string) =>
  ({ id: name, name, key: name.slice(0, 3), space_id, archived_at }) as SpaceTeam;
const teams = [team("Alpha", "one"), team("Beta", "two"), team("Archived", "one", "2026-12-19")];
const spaces = [
  { id: "one", name: "Family" },
  { id: "two", name: "Work" },
];

it.each([
  ["Beta", "Beta"],
  ["All teams", undefined],
])("goes to %s from teams that name their Spaces", (label, id) => {
  const onPick = vi.fn();
  render(
    <TooltipProvider>
      <TeamPicker team={teams[0]} teams={teams} setups={[]} spaces={spaces} onPick={onPick} />
    </TooltipProvider>,
  );
  fireEvent.click(screen.getByRole("button", { name: /Team/ }));
  expect(screen.getByText("Family")).toBeTruthy();
  expect(screen.getByText("Work")).toBeTruthy();
  expect(screen.queryByText("Archived")).toBeNull();
  expect(screen.queryByText("New team")).toBeNull();
  fireEvent.click(screen.getByText(label));
  expect(onPick).toHaveBeenCalledWith(id);
});
