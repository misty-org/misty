import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { ConversationMembers } from "./DirectOptions";
import { socialAPI, type Direct } from "./social_api";

vi.mock("@/features/spaces/artifacts/MyLibrary", () => ({ PersonalFiles: () => null }));
vi.mock("@/features/spaces/members/blocks", () => ({ blockPerson: vi.fn() }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: vi.fn() }));
vi.mock("./social_directory", () => ({ refreshDirectory: vi.fn() }));
vi.mock("./social_api", () => ({
  directName: () => "Design",
  socialAPI: { publications: vi.fn(), addAgent: vi.fn() },
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

function show(agents?: Direct["agents"]) {
  const close = vi.fn();
  render(
    <ConversationMembers
      dm={{
        id: "group",
        kind: "group",
        title: "Design",
        last_seq: 5,
        read_seq: 5,
        members: [{ user_id: "me", username: "Alex", avatar_version: 0 }],
        agents,
      }}
      friends={[{ user_id: "bo", username: "Bo", avatar_version: 0 }]}
      me="me"
      close={close}
      leave={vi.fn()}
    />,
  );
  return close;
}

it("keeps inviting people separate from agent tools", () => {
  show();
  expect(screen.getByText("Add a friend")).toBeTruthy();
  expect(screen.getByText("Bo")).toBeTruthy();
  expect(screen.queryByText("Invite a published agent")).toBeNull();
  expect(socialAPI.publications).not.toHaveBeenCalled();
});

it("shows prior membership and opens Workbench without forwarding conversation data", () => {
  const close = show([{ name: "Scout", publication_id: "p1", join_seq: 4 }]);
  expect(screen.getByText("Scout")).toBeTruthy();
  expect(screen.getByText(/Joined after message 4/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Open agents in Workbench" }));
  expect(close).toHaveBeenCalledOnce();
  expect(requestOpenRoute).toHaveBeenCalledWith("/home/agents", true);
  expect(socialAPI.addAgent).not.toHaveBeenCalled();
});
