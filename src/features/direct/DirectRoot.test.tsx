import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/features/spaces", () => ({
  TaskNotifier: ({ accountId }: { accountId: string }) => <p>{`Tasks for ${accountId}`}</p>,
}));
vi.mock("./calls/IncomingCallHost", () => ({ IncomingCallHost: () => <p>Incoming calls</p> }));
vi.mock("./MessageNotifier", () => ({ MessageNotifier: () => <p>Messages</p> }));
const hooks = vi.hoisted(() => ({ useStatusUpdates: vi.fn(), useProfileUpdates: vi.fn() }));
vi.mock("./status_store", () => ({ useStatusUpdates: hooks.useStatusUpdates }));
vi.mock("./direct_data", () => ({ useProfileUpdates: hooks.useProfileUpdates }));
vi.mock("./api", () => ({ directApi: { notices: vi.fn(), markNoticeSeen: vi.fn() } }));

import { NoticeViewport } from "@misty/ui";
import { directApi } from "./api";
import { useDirectAccount } from "./direct_account";
import { DirectRoot } from "./DirectRoot";

const api = vi.mocked(directApi);

beforeEach(() => {
  api.notices.mockReset();
  api.markNoticeSeen.mockReset();
  api.markNoticeSeen.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
  useDirectAccount.setState({ userId: undefined });
});

it("does nothing while signed out", () => {
  const { container } = render(<DirectRoot accountId={undefined} />);
  expect(container.textContent).toBe("");
  expect(api.notices).not.toHaveBeenCalled();
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith(undefined);
});

it("runs the account's listeners and tells the person about notices once", async () => {
  api.notices.mockResolvedValue([
    {
      id: "n1",
      kind: "personal_space_private",
      payload: { owner_username: "Ana" },
      created_at: "2026-11-30T00:00:00Z",
    },
    { id: "n2", kind: "personal_space_private", payload: {}, created_at: "2026-11-30T00:00:00Z" },
  ]);
  render(
    <>
      <DirectRoot accountId="me" />
      <NoticeViewport />
    </>,
  );
  expect(useDirectAccount.getState().userId).toBe("me");
  expect(hooks.useStatusUpdates).toHaveBeenCalledWith("me");
  expect(hooks.useProfileUpdates).toHaveBeenCalledWith("me");
  expect(screen.getByText("Tasks for me")).toBeTruthy();
  expect(
    await screen.findByText(
      "Ana's Space is now their private Personal, so you're no longer in it.",
    ),
  ).toBeTruthy();
  expect(
    screen.getByText("Someone's Space is now their private Personal, so you're no longer in it."),
  ).toBeTruthy();
  await waitFor(() => expect(api.markNoticeSeen).toHaveBeenCalledTimes(2));
});

it("stays quiet when notices can't load", async () => {
  api.notices.mockRejectedValue(new Error("offline"));
  render(<DirectRoot accountId="me" />);
  await waitFor(() => expect(api.notices).toHaveBeenCalled());
  expect(api.markNoticeSeen).not.toHaveBeenCalled();
});
