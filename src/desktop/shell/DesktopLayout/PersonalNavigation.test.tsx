import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { PersonalMessages } from "./PersonalNavigation";

const open = vi.hoisted(() => vi.fn());
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("./space_navigation", () => ({ openSidebarRoute: open }));
vi.mock("./use_start_conversation", () => ({
  directMessagePath: (id: string) => "/home/messages/" + id,
  useStartConversation: () => ({ busy: false, create: vi.fn() }),
}));
vi.mock("@/features/spaces/messages", () => ({
  FriendFace: () => null,
  StartGroup: () => null,
  directName: (dm: { title: string }) => dm.title,
  useAccountDirectory: () => ({
    owner: "account",
    conversations: [
      {
        kind: "direct",
        id: "direct",
        title: "Ana",
        members: [{ user_id: "ana", username: "Ana" }],
        read_seq: 1,
        last_seq: 1,
      },
      {
        kind: "group",
        id: "group",
        title: "Launch",
        members: [
          { user_id: "me", username: "Me" },
          { user_id: "pat", username: "Pat" },
        ],
        read_seq: 1,
        last_seq: 4,
      },
    ],
  }),
}));
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});
it("keeps groups separate, searches group members and only opens on explicit navigation", () => {
  render(
    <TooltipProvider>
      <PersonalMessages onOpen={vi.fn()} route="/home/friends" />
    </TooltipProvider>,
  );
  expect(
    within(screen.getByRole("region", { name: "Direct messages" })).getByText("Ana"),
  ).toBeTruthy();
  expect(within(screen.getByRole("region", { name: "Groups" })).getByText("Launch")).toBeTruthy();
  const field = screen.getByRole("searchbox", { name: "Search people and groups" });
  fireEvent.change(field, { target: { value: "@pat" } });
  expect(screen.queryByText("Ana")).toBeNull();
  expect(screen.getByText("Launch")).toBeTruthy();
  expect(open).not.toHaveBeenCalled();
  fireEvent.keyDown(field, { key: "Enter" });
  expect(open.mock.calls[0][0]).toBe("/home/messages/group");
  fireEvent.change(field, { target: { value: "Ana" } });
  fireEvent.click(screen.getByRole("button", { name: "Unread only" }));
  expect(screen.getByText("No matches")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
  expect(screen.getByText("Ana")).toBeTruthy();
  expect(screen.getByText("Launch")).toBeTruthy();
});
