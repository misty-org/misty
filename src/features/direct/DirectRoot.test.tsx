import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@/features/spaces", () => ({
  TaskNotifier: ({ accountId }: { accountId: string }) => <p>{`Tasks for ${accountId}`}</p>,
}));
vi.mock("./calls/CallHost", () => ({ CallHost: () => <p>Calls</p> }));
vi.mock("./MessageNotifier", () => ({ MessageNotifier: () => <p>Messages</p> }));
const hooks = vi.hoisted(() => ({ useStatusUpdates: vi.fn(), useProfileUpdates: vi.fn() }));
vi.mock("./status_store", () => ({ useStatusUpdates: hooks.useStatusUpdates }));
vi.mock("./direct_data", () => ({ useProfileUpdates: hooks.useProfileUpdates }));

import { useDirectAccount } from "./direct_account";
import { DirectRoot } from "./DirectRoot";

afterEach(() => {
  cleanup();
  useDirectAccount.setState({ userId: undefined });
});

it("does nothing while signed out", () => {
  const { container } = render(<DirectRoot accountId={undefined} />);
  expect(container.textContent).toBe("");
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith(undefined);
});

it("runs the account's listeners", () => {
  render(<DirectRoot accountId="me" />);
  expect(useDirectAccount.getState().userId).toBe("me");
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith("me");
  expect(hooks.useProfileUpdates).toHaveBeenCalledWith("me");
  expect(screen.getByText("Tasks for me")).toBeTruthy();
  expect(screen.getByText("Calls")).toBeTruthy();
  expect(screen.getByText("Messages")).toBeTruthy();
});
