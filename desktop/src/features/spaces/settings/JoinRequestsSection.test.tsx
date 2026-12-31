import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Space } from "@/features/spaces/api/dto/entities";

const mocks = vi.hoisted(() => ({
  list: vi.fn(),
  decide: vi.fn(),
  loadMembers: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("./spaceSecurity", async (original) => ({
  ...(await original<object>()),
  spaceJoinRequestsAPI: { list: mocks.list, decide: mocks.decide },
}));
vi.mock("@/features/spaces/list/useSpacesStore", () => ({
  useSpacesStore: { getState: () => ({ loadMembers: mocks.loadMembers }) },
}));
vi.mock("./PersonFace", () => ({ PersonFace: () => null }));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));

import { TooltipProvider } from "@misty-ui/desktop";
import { JoinRequestsSection, useJoinRequests } from "./JoinRequestsSection";

const team: Space = {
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

const request = (id: string, name: string) => ({
  user_id: id,
  name,
  avatar_version: 0,
  invited_by_user_id: "me",
  invited_by_name: "sam",
  created_at: "",
});

function Requests({ space }: { space: Space }) {
  const joinRequests = useJoinRequests(space);
  return (
    <JoinRequestsSection
      space={space}
      requests={joinRequests.requests}
      onSettled={joinRequests.settle}
    />
  );
}

const flush = () => act(async () => new Promise((resolve) => setTimeout(resolve, 0)));

beforeEach(() => {
  for (const fn of Object.values(mocks)) fn.mockReset();
  mocks.loadMembers.mockResolvedValue(undefined);
  mocks.decide.mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("join requests", () => {
  it("lists who waits, with their count, and lets one in", async () => {
    mocks.list.mockResolvedValue([request("u1", "ana"), request("u2", "bo")]);
    render(
      <TooltipProvider>
        <Requests space={team} />
      </TooltipProvider>,
    );
    await flush();
    expect(mocks.list).toHaveBeenCalledWith("s1");
    expect(screen.getByText("Requests")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(screen.getAllByText("Invited by sam")).toHaveLength(2);
    fireEvent.click(screen.getAllByRole("button", { name: "Approve" })[0]);
    await flush();
    expect(mocks.decide).toHaveBeenCalledWith("s1", "u1", true);
    expect(mocks.loadMembers).toHaveBeenCalledWith("s1");
    expect(screen.queryByText("ana")).toBeNull();
    expect(screen.getByText("bo")).toBeTruthy();
  });

  it("refuses a request without touching the members", async () => {
    mocks.list.mockResolvedValue([request("u2", "bo")]);
    render(
      <TooltipProvider>
        <Requests space={team} />
      </TooltipProvider>,
    );
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Refuse" }));
    await flush();
    expect(mocks.decide).toHaveBeenCalledWith("s1", "u2", false);
    expect(mocks.loadMembers).not.toHaveBeenCalled();
    expect(screen.queryByText("Requests")).toBeNull();
  });

  it("keeps a request and says so when the answer fails", async () => {
    mocks.list.mockResolvedValue([request("u2", "bo")]);
    mocks.decide.mockRejectedValue(new Error("offline"));
    render(
      <TooltipProvider>
        <Requests space={team} />
      </TooltipProvider>,
    );
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await flush();
    expect(screen.getByText("bo")).toBeTruthy();
    expect(mocks.notify).toHaveBeenCalledWith({
      message: "bo couldn't be let in. Try again.",
      tone: "error",
    });
  });

  it("adds a new request and drops a decided one as they happen", async () => {
    mocks.list.mockResolvedValue([request("u1", "ana")]);
    render(
      <TooltipProvider>
        <Requests space={team} />
      </TooltipProvider>,
    );
    await flush();
    const send = (type: string, payload: Record<string, unknown>, space = "s1") =>
      act(() => {
        window.dispatchEvent(
          new CustomEvent("misty:space-join-request-event", {
            detail: { id: 1, space_id: space, type, payload, created_at: "" },
          }),
        );
      });
    send("member.requested", request("u3", "cy"));
    expect(screen.getByText("cy")).toBeTruthy();
    send("member.requested", request("u4", "dee"), "other");
    expect(screen.queryByText("dee")).toBeNull();
    send("member.request_decided", { user_id: "u1", approved: false });
    expect(screen.queryByText("ana")).toBeNull();
    expect(screen.getByText("cy")).toBeTruthy();
  });

  it("asks nothing for a member who can't answer requests", async () => {
    render(
      <TooltipProvider>
        <Requests space={{ ...team, role: "member", permissions: [] }} />
      </TooltipProvider>,
    );
    await flush();
    expect(mocks.list).not.toHaveBeenCalled();
    expect(screen.queryByText("Requests")).toBeNull();
  });
});
