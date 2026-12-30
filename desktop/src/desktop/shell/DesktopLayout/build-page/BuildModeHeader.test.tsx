import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const spaceState = vi.hoisted(() => ({
  space: { id: "space-1", name: "Acme" } as { id: string; name: string } | undefined,
}));

vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => spaceState.space,
}));

const { BuildModeHeader } = await import("./BuildModeHeader");

afterEach(cleanup);

describe("BuildModeHeader", () => {
  it("shows the active Space name without view-switcher buttons", () => {
    spaceState.space = { id: "space-1", name: "Acme" };
    render(<BuildModeHeader />);
    expect(screen.getByRole("heading", { name: "Acme" })).toBeTruthy();
    expect(screen.queryByRole("radio")).toBeNull();
  });

  it("falls back to Build when no Space is active", () => {
    spaceState.space = undefined;
    render(<BuildModeHeader />);
    expect(screen.getByRole("heading", { name: "Build" })).toBeTruthy();
  });
});
