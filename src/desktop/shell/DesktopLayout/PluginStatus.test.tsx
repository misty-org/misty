import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { PluginStatusStart, PluginStatusEnd, usePluginStatusContribution } from "./PluginStatus";

const host = vi.hoisted(() => ({
  owner: { account: "one", profile: "work", windowId: "main" },
  space: "alpha",
  settings: vi.fn(),
}));
vi.mock("./shell_modes", () => ({
  navigationKey: (...parts: string[]) => JSON.stringify(parts),
  useNavigationOwner: () => host.owner,
}));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: Object.assign(
    (selector: (state: unknown) => unknown) => selector({ identity: { spaceId: host.space } }),
    { subscribe: () => () => {} },
  ),
}));
vi.mock("@/features/settings", () => ({ openSettings: host.settings }));
vi.mock("@/features/spaces", () => ({ useWindowSpace: () => ({ id: host.space }) }));
afterEach(cleanup);

function Publisher({ label }: { label: string }) {
  usePluginStatusContribution({
    id: "build",
    name: "Builds",
    items: [
      { id: "queue", text: label, alignment: "left" },
      { id: "keys", text: "Keys", command: "misty.shortcuts" },
      { id: "unknown", text: "Run", command: "run.unregistered" },
    ],
  });
  return null;
}

it("updates mounted declarations, honors command allowlisting and removes them on unmount", () => {
  const view = (label?: string) => (
    <>
      {label ? <Publisher label={label} /> : null}
      <PluginStatusStart />
      <PluginStatusEnd />
    </>
  );
  const { rerender, container } = render(view("Running"));
  expect(screen.getByText("Running").closest('[data-plugin-status-bar-group="left"]')).toBeTruthy();
  rerender(view("Done"));
  expect(screen.queryByText("Running")).toBeNull();
  expect(screen.getByText("Done")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /Run,.*unavailable/ }));
  expect(host.settings).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: /Keys/ }));
  expect(host.settings).toHaveBeenCalledWith("shortcuts");
  rerender(view());
  expect(container.childElementCount).toBe(0);
});

it("never transfers retained contributions between Spaces, accounts, profiles or windows", () => {
  const view = () => (
    <>
      <Publisher label="Alpha build" />
      <PluginStatusStart />
      <PluginStatusEnd />
    </>
  );
  const { rerender, container } = render(view());
  host.space = "beta";
  rerender(view());
  expect(container.childElementCount).toBe(0);
  host.space = "alpha";
  for (const field of ["profile", "account", "windowId"] as const) {
    const old = host.owner[field];
    host.owner[field] = "other";
    rerender(view());
    expect(container.childElementCount).toBe(0);
    host.owner[field] = old;
    rerender(view());
    expect(screen.getByText("Alpha build")).toBeTruthy();
  }
});
