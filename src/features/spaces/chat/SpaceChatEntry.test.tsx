import { cleanup, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceChatEntry } from "./SpaceChatEntry";
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "owner" } }) }));
vi.mock("./hooks/use_space_chat_access", () => ({
  useSpaceChatAccess: () => ({ isOwner: false, canWriteMessages: true }),
}));
vi.mock("./SpaceChat", () => ({
  SpaceChat: (props: {
    actions?: { id: string; label: string; onSelect?: () => void }[];
    search?: ReactNode;
  }) => (
    <div>
      {props.actions?.map((action) => (
        <button key={action.id} type="button" onClick={action.onSelect}>
          {action.label}
        </button>
      ))}
      {props.search}
    </div>
  ),
}));
vi.mock("./sidebar/use_space_conversations", () => ({
  useSpaceConversations: () => ({ conversations: [], loading: false, upsert: vi.fn() }),
}));
afterEach(cleanup);
const mount = () => {
  useSpacesStore.setState({
    membersBySpace: { test: [] },
    nodesBySpace: { test: [] },
    spaces: [{ id: "test", name: "Test", owner_user_id: "owner" } as never],
  });
  render(
    <MemoryRouter initialEntries={["/spaces/test/social/misty"]}>
      <SpaceChatEntry spaceId="test" spaceName="Test" />
    </MemoryRouter>,
  );
};

it("puts the chat's controls in its own bar: Notifications, Pinned, Members and search", () => {
  mount();
  expect(screen.getByRole("button", { name: "Mute notifications" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Pinned" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Members" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Search messages" })).toBeTruthy();
});
