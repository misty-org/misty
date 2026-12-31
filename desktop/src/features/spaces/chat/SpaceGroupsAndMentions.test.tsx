import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { forgetSpaceResources } from "@/features/spaces/api/spaceResource";

const api = vi.hoisted(() => ({
  conversations: vi.fn(),
  roles: vi.fn(),
  createConversation: vi.fn(),
  updateConversation: vi.fn(),
  placeConversation: vi.fn(),
  setChannelOverwrites: vi.fn(),
}));
const auth = vi.hoisted(() => ({ id: "alex" }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: auth.id } }),
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: vi.fn(),
}));

import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { useSpaceRolesStore } from "@/features/spaces/roles/useSpaceRoles";
import { CreateEditConversationDialog } from "./sidebar/CreateEditConversationDialog";

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  forgetSpaceResources();
  Object.values(api).forEach((mock) => mock.mockReset());
  api.conversations.mockResolvedValue({ conversations: [], categories: [] });
  api.roles.mockResolvedValue([]);
  useSpaceRolesStore.setState({ bySpace: {} });
  useSpacesStore.setState({
    spaces: [
      { id: "cedar", role: "owner" },
      { id: "pine", role: "owner" },
    ] as never,
    referenceOnly: false,
    membersBySpace: {
      cedar: [
        { user_id: "alex", name: "Alex" },
        { user_id: "sam", name: "Sam" },
        { user_id: "jo", name: "Jo" },
      ] as never,
      pine: [
        { user_id: "alex", name: "Alex" },
        { user_id: "outsider", name: "PineOnly" },
      ] as never,
    },
  });
});

afterEach(cleanup);

describe("Space-scoped group creation", () => {
  it("submits audience='group' with only active Space participants", async () => {
    const created = {
      id: "conv_group_1",
      space_id: "cedar",
      kind: "text",
      audience: "group",
      title: "Cedar Core",
      created_by_user_id: "alex",
      participants: [],
      created_at: "2026-01-01",
      updated_at: "2026-01-01",
    } as SpaceConversation;
    api.createConversation.mockResolvedValue(created);
    const onSaved = vi.fn();

    render(
      <CreateEditConversationDialog
        spaceId="cedar"
        open
        onOpenChange={vi.fn()}
        onSaved={onSaved}
      />,
    );

    fireEvent.click(screen.getByRole("radio", { name: "Private group" }));
    // Active Space (Cedar) members are shown; Pine-only members are never merged in.
    expect(screen.getByText("Sam")).toBeTruthy();
    expect(screen.getByText("Jo")).toBeTruthy();
    expect(screen.queryByText("PineOnly")).toBeNull();
    expect(screen.queryByText("Alex")).toBeNull();

    fireEvent.click(screen.getByLabelText("Sam"));
    fireEvent.click(screen.getByLabelText("Jo"));
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "Cedar Core" } });
    fireEvent.click(screen.getByRole("button", { name: "Start" }));

    await waitFor(() => expect(onSaved).toHaveBeenCalledWith(created));
    expect(api.createConversation).toHaveBeenCalledWith("cedar", "Cedar Core", {
      audience: "group",
      participantUserIds: ["sam", "jo"],
      categoryId: null,
    });
    expect(api.setChannelOverwrites).not.toHaveBeenCalled();
  });
});
