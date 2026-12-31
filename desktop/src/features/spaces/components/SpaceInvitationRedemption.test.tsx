import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ invitationPreview: vi.fn(), redeemInvitation: vi.fn() }));
const auth = vi.hoisted(() => ({ user: { id: "me", email: "me@example.com" } as unknown }));
const notices = vi.hoisted(() => ({ useNotice: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({ useAuth: () => auth }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  useNotice: notices.useNotice,
}));

import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { SpaceInvitationRedemption } from "./SpaceInvitationRedemption";

const load = vi.fn(async () => undefined);

function Where() {
  return <span data-testid="where">{useLocation().pathname}</span>;
}

function show() {
  render(
    <MemoryRouter initialEntries={["/invite/tok"]}>
      <Routes>
        <Route path="/invite/:token" element={<SpaceInvitationRedemption />} />
        <Route path="*" element={null} />
      </Routes>
      <Where />
    </MemoryRouter>,
  );
}

const preview = {
  space_name: "Team",
  inviter_name: "Ana",
  invited_email: "me@example.com",
  expires_at: "",
};

beforeEach(() => {
  api.invitationPreview.mockReset();
  api.redeemInvitation.mockReset();
  notices.useNotice.mockReset();
  load.mockClear();
  auth.user = { id: "me", email: "me@example.com" };
  useSpacesStore.setState({ load } as never);
});

afterEach(cleanup);

describe("accepting a Space invitation", () => {
  it("shows who invited the person and joins the Space", async () => {
    api.invitationPreview.mockResolvedValue(preview);
    api.redeemInvitation.mockResolvedValue({ id: "team" });
    show();
    expect(screen.getByRole("status", { name: "Loading invitation" })).toBeTruthy();
    expect(await screen.findByRole("heading", { name: "Join Team" })).toBeTruthy();
    expect(api.invitationPreview).toHaveBeenCalledWith("tok");
    expect(screen.getByText("Signed in as me@example.com")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Join Space" }));
    await waitFor(() => expect(screen.getByTestId("where").textContent).toBe("/spaces/team"));
    expect(api.redeemInvitation).toHaveBeenCalledWith("tok");
    expect(load).toHaveBeenCalled();
  });

  it("raises a notice when the invitation can't be accepted", async () => {
    api.invitationPreview.mockResolvedValue(preview);
    api.redeemInvitation.mockRejectedValue(new Error("wrong account"));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Join Space" }));
    await waitFor(() =>
      expect(notices.useNotice).toHaveBeenLastCalledWith(true, {
        message:
          "Misty could not accept this invitation. Make sure you are signed in with the invited email.",
        tone: "error",
        onDismiss: expect.any(Function),
      }),
    );
    expect(screen.getByTestId("where").textContent).toBe("/invite/tok");
  });

  it("does nothing on Join while signed out", async () => {
    auth.user = null;
    api.invitationPreview.mockResolvedValue(preview);
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Join Space" }));
    expect(api.redeemInvitation).not.toHaveBeenCalled();
    expect(screen.queryByText(/Signed in as/)).toBeNull();
  });

  it("says the invitation isn't available and tries again", async () => {
    api.invitationPreview.mockRejectedValueOnce(new Error("gone")).mockResolvedValue(preview);
    show();
    expect(await screen.findByText("This invitation isn't available")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("heading", { name: "Join Team" })).toBeTruthy();
    expect(api.invitationPreview).toHaveBeenCalledTimes(2);
  });
});
