import { beforeEach, describe, expect, it, vi } from "vitest";

const stores = vi.hoisted(() => ({
  user: null as unknown as { setState(state: object): void },
  spaces: null as unknown as { setState(state: object): void },
}));

vi.mock("@/features/account/core", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({ me: undefined as unknown }));
  stores.user = store;
  return { useUserStore: store };
});
vi.mock("@/features/spaces/list/use_spaces_store", async () => {
  const { create } = await import("zustand");
  const store = create(() => ({ spaces: [] as unknown[] }));
  stores.spaces = store;
  return { useSpacesStore: store };
});
vi.mock("@/features/spaces/api/api", () => ({
  spacesAPI: {
    openDirectMessage: vi.fn(),
    sendMessage: vi.fn(),
    members: vi.fn(),
  },
}));
vi.mock("@/features/spaces/routes/default_space", () => ({
  windowSpace: (spaces: { id: string }[]) => spaces[0],
}));

import { spacesAPI } from "@/features/spaces/api/api";
import { handoffGateway } from "./handoff_gateway";

const spaces = vi.mocked(spacesAPI);

beforeEach(() => {
  vi.clearAllMocks();
  stores.user.setState({ me: { id: "me", username: "", email: "me@x.io" } });
  stores.spaces.setState({ spaces: [] });
});

describe("handoffGateway", () => {
  it("offers the window's Space for handoffs only when it is shared with others", () => {
    expect(handoffGateway.sharedWindowSpace()).toBeUndefined();
    stores.spaces.setState({
      spaces: [{ id: "s1", name: "Team", is_shared: true, member_count: 1 }],
    });
    expect(handoffGateway.sharedWindowSpace()).toBeUndefined();
    stores.spaces.setState({
      spaces: [{ id: "s1", name: "Team", is_shared: true, member_count: 3 }],
    });
    expect(handoffGateway.sharedWindowSpace()).toEqual({ id: "s1", name: "Team" });
  });

  it("lists everyone else in the Space", async () => {
    spaces.members.mockResolvedValue({
      members: [
        { user_id: "me", name: "Me", email: "" },
        { user_id: "ana", name: "Ana", email: "" },
        { user_id: "ben", name: "", email: "ben@x.io" },
      ],
    } as never);
    await expect(handoffGateway.otherMembers("s1")).resolves.toEqual([
      { userId: "ana", name: "Ana" },
      { userId: "ben", name: "ben@x.io" },
    ]);
  });

  it("sends a handoff as a direct message", async () => {
    spaces.openDirectMessage.mockResolvedValue({ id: "dm2" } as never);
    await handoffGateway.sendHandoff("s1", "ana", "Check the login");
    expect(spaces.sendMessage).toHaveBeenCalledWith("dm2", [
      { type: "text", text: "Handoff:\nCheck the login" },
    ]);
  });
});
