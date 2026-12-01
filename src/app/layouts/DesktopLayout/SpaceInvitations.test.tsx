import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";

const spaces = vi.hoisted(() => ({
  invitations: [] as { id: string; space_id: string; space_name: string; inviter_name?: string }[],
  respond: vi.fn(async (_id: string, _accept: boolean) => undefined),
  switchTo: vi.fn(),
}));

vi.mock("@/features/spaces", () => ({
  useSpacesStore: (select: (state: Record<string, unknown>) => unknown) =>
    select({ invitations: spaces.invitations, respondInvite: spaces.respond }),
}));
vi.mock("@/features/app-windows", () => ({ switchSpaceWindow: spaces.switchTo }));

const { SpaceInvitations } = await import("./SpaceInvitations");

function show() {
  return render(
    <TooltipProvider>
      <SpaceInvitations />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  spaces.invitations = [
    { id: "i1", space_id: "team", space_name: "Team", inviter_name: "Ana" },
    { id: "i2", space_id: "club", space_name: "Club" },
  ];
  spaces.respond.mockReset();
  spaces.respond.mockResolvedValue(undefined);
  spaces.switchTo.mockClear();
});
afterEach(cleanup);

describe("Space invitations in the sidebar", () => {
  it("shows nothing without invitations", () => {
    spaces.invitations = [];
    expect(show().container.textContent).toBe("");
  });

  it("lists each invitation with who sent it", () => {
    show();
    expect(screen.getByRole("region", { name: "Invitations" })).toBeTruthy();
    expect(screen.getByText("Team")).toBeTruthy();
    expect(screen.getByText("From Ana")).toBeTruthy();
    expect(screen.getByText("Club")).toBeTruthy();
  });

  it("opens a Space once its invitation is accepted", async () => {
    show();
    fireEvent.click(screen.getAllByRole("button", { name: "Accept" })[0]!);
    await act(async () => undefined);
    expect(spaces.respond).toHaveBeenCalledWith("i1", true);
    expect(spaces.switchTo).toHaveBeenCalledWith("team", false);
  });

  it("declines without opening the Space", async () => {
    show();
    fireEvent.click(screen.getAllByRole("button", { name: "Decline" })[1]!);
    await act(async () => undefined);
    expect(spaces.respond).toHaveBeenCalledWith("i2", false);
    expect(spaces.switchTo).not.toHaveBeenCalled();
  });

  it("lets the person try again when answering fails", async () => {
    spaces.respond.mockRejectedValue(new Error("offline"));
    show();
    fireEvent.click(screen.getAllByRole("button", { name: "Accept" })[0]!);
    await act(async () => undefined);
    expect(spaces.switchTo).not.toHaveBeenCalled();
    expect(
      (screen.getAllByRole("button", { name: "Accept" })[0] as HTMLButtonElement).disabled,
    ).toBe(false);
    fireEvent.click(screen.getAllByRole("button", { name: "Decline" })[0]!);
    await act(async () => undefined);
    expect(spaces.respond).toHaveBeenCalledTimes(2);
  });
});
