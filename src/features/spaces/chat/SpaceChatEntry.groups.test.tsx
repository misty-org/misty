import type * as SpacesAPIModule from "@/features/spaces/api/api";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger, TooltipProvider } from "@misty/ui";
import type { ReactNode } from "react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { SpaceChatEntry } from "./SpaceChatEntry";

const state = vi.hoisted(() => ({
  conversations: [] as unknown[],
  remove: vi.fn(),
  upsert: vi.fn(),
  loadMembers: vi.fn(async () => undefined),
  loadNodes: vi.fn(async () => undefined),
}));
const api = vi.hoisted(() => ({ leaveConversation: vi.fn(), conversations: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (importOriginal) => ({
  ...(await importOriginal<typeof SpacesAPIModule>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({ useAuth: () => ({ user: { id: "me" } }) }));
vi.mock("./own_agents", () => ({ useOwnMentionableAgents: () => [] }));
vi.mock("./SpaceChat", () => ({
  SpaceChat: (props: { search?: ReactNode }) => <div>{props.search}</div>,
}));
vi.mock("./components/ChatBarButtons", () => ({
  useChatBar: (options: { more?: ReactNode }) => ({
    actions: [],
    searchedText: "",
    closeSearch: () => undefined,
    search: options.more ? (
      <DropdownMenu open>
        <DropdownMenuTrigger>More</DropdownMenuTrigger>
        <DropdownMenuContent>{options.more}</DropdownMenuContent>
      </DropdownMenu>
    ) : null,
  }),
}));
vi.mock("./sidebar/GroupDirectDialogs", () => ({
  AddPeopleDialog: (props: { open: boolean }) => (props.open ? <div>Adding people</div> : null),
  ConversationAgentsDialog: (props: { open: boolean; onChanged: () => void }) =>
    props.open ? (
      <button type="button" onClick={props.onChanged}>
        Agents changed
      </button>
    ) : null,
}));
vi.mock("./sidebar/use_space_conversations", () => ({
  useSpaceConversations: () => ({
    conversations: state.conversations,
    loading: false,
    remove: state.remove,
    upsert: state.upsert,
  }),
}));

function dm(id: string, people: string[]) {
  return {
    id,
    kind: "dm",
    participants: people.map((user_id) => ({ kind: "person", user_id, name: user_id })),
  } as unknown as SpaceConversation;
}

function Where() {
  return <output data-testid="where">{useLocation().pathname + useLocation().search}</output>;
}

beforeEach(() => {
  state.remove.mockReset();
  state.loadMembers.mockClear();
  state.loadNodes.mockClear();
  api.leaveConversation.mockReset();
  api.conversations.mockReset().mockResolvedValue({ conversations: [] });
  useSpacesStore.setState({
    referenceOnly: false,
    membersBySpace: {},
    nodesBySpace: {},
    loadMembers: state.loadMembers,
    loadNodes: state.loadNodes,
  } as never);
});

afterEach(cleanup);

function open(conversationId: string, spaceId = "s") {
  render(
    <TooltipProvider>
      <MemoryRouter
        initialEntries={[`/spaces/${spaceId}/social/misty?conversation=${conversationId}`]}
      >
        <Routes>
          <Route
            path="*"
            element={
              <>
                <SpaceChatEntry spaceId={spaceId} spaceName="Space" />
                <Where />
              </>
            }
          />
        </Routes>
      </MemoryRouter>
    </TooltipProvider>,
  );
}

describe("a group direct message's own actions", () => {
  it("loads the Space's members and links it needs", async () => {
    state.conversations = [];
    open("", "loads");
    await waitFor(() => expect(state.loadMembers).toHaveBeenCalledWith("loads"));
    expect(state.loadNodes).toHaveBeenCalledWith("loads");
  });

  it("offers adding people, the chat's agents and leaving in a group", async () => {
    state.conversations = [dm("g", ["me", "ana", "bo"])];
    open("g");
    fireEvent.click(await screen.findByRole("menuitem", { name: "Add people" }));
    expect(screen.getByText("Adding people")).toBeTruthy();
    fireEvent.click(screen.getByRole("menuitem", { name: "Agents in this chat" }));
    fireEvent.click(screen.getByText("Agents changed"));
    await waitFor(() => expect(api.conversations).toHaveBeenCalledWith("s"));
  });

  it("offers only the agents in a one-to-one message, and nothing while reference only", async () => {
    state.conversations = [dm("d", ["me", "ana"])];
    open("d");
    await screen.findByRole("menuitem", { name: "Agents in this chat" });
    expect(screen.queryByRole("menuitem", { name: "Add people" })).toBeNull();
    expect(screen.queryByRole("menuitem", { name: "Leave group" })).toBeNull();
    cleanup();
    useSpacesStore.setState({ referenceOnly: true } as never);
    open("d");
    expect(screen.queryByRole("menuitem")).toBeNull();
  });

  it("leaves the group and goes back to the Space chat", async () => {
    state.conversations = [dm("g", ["me", "ana", "bo"])];
    api.leaveConversation.mockResolvedValue(undefined);
    open("g");
    fireEvent.click(await screen.findByRole("menuitem", { name: "Leave group" }));
    fireEvent.click(await screen.findByRole("button", { name: "Leave" }));
    await waitFor(() => expect(state.remove).toHaveBeenCalledWith("g"));
    expect(api.leaveConversation).toHaveBeenCalledWith("s", "g");
    expect(screen.getByTestId("where").textContent).toBe("/spaces/s/social/misty");
  });

  it("says why leaving failed", async () => {
    state.conversations = [dm("g", ["me", "ana", "bo"])];
    api.leaveConversation
      .mockRejectedValueOnce(new Error("You own this group"))
      .mockRejectedValueOnce("x");
    open("g");
    fireEvent.click(await screen.findByRole("menuitem", { name: "Leave group" }));
    fireEvent.click(await screen.findByRole("button", { name: "Leave" }));
    expect(await screen.findByText("You own this group")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Leave" }));
    expect(await screen.findByText("You couldn't leave the group.")).toBeTruthy();
    expect(state.remove).not.toHaveBeenCalled();
  });
});
