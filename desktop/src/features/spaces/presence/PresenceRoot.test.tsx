import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("@features/spaces", () => ({
  TaskNotifier: ({ accountId }: { accountId: string }) => <p>{`Tasks for ${accountId}`}</p>,
  connectStatusControl: () => () => undefined,
}));
vi.mock("@features/spaces/voice", () => ({ CallHost: () => <p>Calls</p> }));
vi.mock("./presenceMirror", () => ({}));
vi.mock("./MessageNotifier", () => ({ MessageNotifier: () => <p>Messages</p> }));
const hooks = vi.hoisted(() => ({ useStatusUpdates: vi.fn(), useProfileUpdates: vi.fn() }));
vi.mock("./statusStore", () => ({
  useStatusUpdates: hooks.useStatusUpdates,
  setStatusFromApp: vi.fn(),
}));
vi.mock("./profileUpdates", () => ({ useProfileUpdates: hooks.useProfileUpdates }));

import { useSignedInAccount } from "@shared/lib/signedInAccount";
import { PresenceRoot } from "./PresenceRoot";

afterEach(() => {
  cleanup();
  useSignedInAccount.setState({ userId: undefined });
});

it("does nothing while signed out", () => {
  const { container } = render(<PresenceRoot accountId={undefined} />);
  expect(container.textContent).toBe("");
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith(undefined);
});

it("runs the account's listeners", () => {
  render(<PresenceRoot accountId="me" />);
  expect(useSignedInAccount.getState().userId).toBe("me");
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith("me");
  expect(hooks.useProfileUpdates).toHaveBeenCalledWith("me");
  expect(screen.getByText("Tasks for me")).toBeTruthy();
  expect(screen.getByText("Calls")).toBeTruthy();
  expect(screen.getByText("Messages")).toBeTruthy();
});
