import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  pendingInvitations: vi.fn(),
  inviteByUsername: vi.fn(),
  invite: vi.fn(),
}));
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { forgetSpaceResources } from "@/features/spaces/api/spaceResource";
import { InviteDialog } from "./InviteDialog";

const space: Space = {
  id: "s1",
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 2,
  pending_count: 0,
  is_shared: true,
  created_at: "",
  updated_at: "",
};

function show() {
  const onOpenChange = vi.fn();
  render(
    <TooltipProvider>
      <InviteDialog space={space} open onOpenChange={onOpenChange} />
    </TooltipProvider>,
  );
  return onOpenChange;
}

const field = () => screen.getByRole("textbox", { name: "Email or username" }) as HTMLInputElement;

beforeEach(() => {
  forgetSpaceResources();
  Object.values(api).forEach((mock) => mock.mockReset());
  notices.notify.mockReset();
  api.pendingInvitations.mockResolvedValue({ invitations: [] });
});

afterEach(cleanup);

describe("inviting to a Space", () => {
  it("sends an invitation by email with a link to copy", async () => {
    api.invite.mockResolvedValue({ link: "https://misty.test/i/1" });
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    show();
    fireEvent.change(field(), { target: { value: " sam@example.com " } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(api.invite).toHaveBeenCalledWith("s1", "sam@example.com"));
    await waitFor(() => expect(field().value).toBe(""));
    const notice = notices.notify.mock.calls[0]![0] as {
      message: string;
      action: { onSelect: () => void };
    };
    expect(notice.message).toBe("Invitation sent to sam@example.com");
    notice.action.onSelect();
    expect(writeText).toHaveBeenCalledWith("https://misty.test/i/1");
  });

  it("invites someone by their username", async () => {
    api.inviteByUsername.mockResolvedValue({});
    show();
    fireEvent.change(field(), { target: { value: "@bo" } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(api.inviteByUsername).toHaveBeenCalledWith("s1", "bo"));
    expect(api.invite).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({
        message: "Invitation sent to bo",
        action: undefined,
      }),
    );
  });

  it("shows the error under the field and clears it on typing", async () => {
    api.inviteByUsername.mockRejectedValue(new Error("Nobody has that username."));
    show();
    fireEvent.change(field(), { target: { value: "nobody" } });
    fireEvent.submit(field().closest("form")!);
    expect(await screen.findByText("Nobody has that username.")).toBeTruthy();
    fireEvent.change(field(), { target: { value: "bo" } });
    expect(screen.queryByText("Nobody has that username.")).toBeNull();
  });

  it("keeps Send off until something is typed", () => {
    show();
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("closes with Done", () => {
    const onOpenChange = show();
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
