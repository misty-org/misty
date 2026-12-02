import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceMember } from "@/features/spaces/api/dto/entities";

const api = vi.hoisted(() => ({
  pendingInvitations: vi.fn(),
  inviteFriend: vi.fn(),
  invite: vi.fn(),
}));
const request = vi.hoisted(() => vi.fn());
const notices = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
  spaceRequest: request,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: notices.notify,
}));

import { TooltipProvider } from "@misty/ui";
import { forgetSpaceResources } from "@/features/spaces/api/space_resource";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { InviteDialog } from "./InviteDialog";

const space: Space = {
  id: "s1",
  is_default: false,
  owner_user_id: "me",
  name: "Team",
  role: "owner",
  member_count: 2,
  pending_count: 0,
  is_shared: true,
  created_at: "",
  updated_at: "",
};

function member(userId: string): SpaceMember {
  return {
    space_id: "s1",
    user_id: userId,
    name: userId,
    email: "",
    role: "member",
    joined_at: "",
    read_message_seq: 0,
  };
}

const loadMembers = vi.fn(async () => undefined);

function show() {
  const onOpenChange = vi.fn();
  render(
    <TooltipProvider>
      <InviteDialog space={space} open onOpenChange={onOpenChange} />
    </TooltipProvider>,
  );
  return onOpenChange;
}

function friends(...names: string[]) {
  return { friends: names.map((name) => ({ user_id: name, username: name, avatar_version: 0 })) };
}

beforeEach(() => {
  forgetSpaceResources();
  Object.values(api).forEach((mock) => mock.mockReset());
  request.mockReset();
  notices.notify.mockReset();
  loadMembers.mockClear();
  api.pendingInvitations.mockResolvedValue({ invitations: [] });
  useSpacesStore.setState({
    membersBySpace: { s1: [member("me"), member("ana")] },
    loadMembers,
  } as never);
});

afterEach(cleanup);

describe("inviting to a Space", () => {
  it("lists friends who aren't in the Space yet and invites one", async () => {
    request.mockResolvedValue(friends("ana", "bo", "cy"));
    api.inviteFriend.mockResolvedValue(undefined);
    show();
    expect(await screen.findByText("bo")).toBeTruthy();
    expect(screen.queryByText("ana")).toBeNull();
    const invite = screen.getAllByRole("button", { name: "Invite" })[0]!;
    fireEvent.click(invite);
    await waitFor(() => expect(api.inviteFriend).toHaveBeenCalledWith("s1", "bo"));
    expect(await screen.findByRole("button", { name: "Sent" })).toBeTruthy();
  });

  it("marks friends already invited as sent", async () => {
    request.mockResolvedValue(friends("bo"));
    api.pendingInvitations.mockResolvedValue({
      invitations: [{ id: "i", invited_user_id: "bo", invited_email: "" }],
    });
    show();
    expect(await screen.findByRole("button", { name: "Sent" })).toBeTruthy();
  });

  it("narrows friends by name", async () => {
    request.mockResolvedValue(friends("bo", "cy"));
    show();
    await screen.findByText("bo");
    fireEvent.change(screen.getByRole("searchbox", { name: "Search friends" }), {
      target: { value: "C" },
    });
    expect(screen.queryByText("bo")).toBeNull();
    expect(screen.getByText("cy")).toBeTruthy();
  });

  it("says so when a friend couldn't be invited", async () => {
    request.mockResolvedValue(friends("bo"));
    api.inviteFriend.mockRejectedValue(new Error("Bo's inbox is full"));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Invite" }));
    await waitFor(() =>
      expect(notices.notify).toHaveBeenCalledWith({ message: "Bo's inbox is full", tone: "error" }),
    );
    expect(screen.getByRole("button", { name: "Invite" })).toBeTruthy();
  });

  it("shows no friends section when every friend is already here", async () => {
    request.mockResolvedValue(friends("ana"));
    show();
    await waitFor(() => expect(request).toHaveBeenCalled());
    expect(screen.queryByRole("searchbox", { name: "Search friends" })).toBeNull();
    expect(screen.queryByText("Friends")).toBeNull();
  });

  it("offers Try again when friends couldn't load", async () => {
    request.mockRejectedValueOnce(new Error("down")).mockResolvedValue(friends("bo"));
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
    expect(await screen.findByText("bo")).toBeTruthy();
  });

  it("sends an invitation by email with a link to copy", async () => {
    request.mockResolvedValue(friends());
    api.invite.mockResolvedValue({ link: "https://misty.test/i/1" });
    const writeText = vi.fn(async () => undefined);
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    show();
    const field = screen.getByRole("textbox", { name: "Email" }) as HTMLInputElement;
    fireEvent.change(field, { target: { value: " sam@example.com " } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await waitFor(() => expect(api.invite).toHaveBeenCalledWith("s1", "sam@example.com"));
    await waitFor(() => expect(field.value).toBe(""));
    const notice = notices.notify.mock.calls[0]![0] as {
      message: string;
      action: { onSelect: () => void };
    };
    expect(notice.message).toBe("Invitation sent to sam@example.com");
    notice.action.onSelect();
    expect(writeText).toHaveBeenCalledWith("https://misty.test/i/1");
  });

  it("shows the error under the email field and clears it on typing", async () => {
    request.mockResolvedValue(friends());
    api.invite.mockRejectedValue(new Error("That address can't be invited"));
    show();
    const field = screen.getByRole("textbox", { name: "Email" });
    fireEvent.change(field, { target: { value: "x@example.com" } });
    fireEvent.submit(field.closest("form")!);
    expect(await screen.findByText("That address can't be invited")).toBeTruthy();
    fireEvent.change(field, { target: { value: "y@example.com" } });
    expect(screen.queryByText("That address can't be invited")).toBeNull();
  });

  it("keeps Send off until an address is typed", () => {
    request.mockResolvedValue(friends());
    show();
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("closes with Done and loads members when needed", () => {
    request.mockResolvedValue(friends());
    useSpacesStore.setState({ membersBySpace: {} } as never);
    const onOpenChange = show();
    expect(loadMembers).toHaveBeenCalledWith("s1");
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });
});
