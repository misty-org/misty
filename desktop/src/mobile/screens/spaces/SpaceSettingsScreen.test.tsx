import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Space, SpaceConversation, SpaceMember } from "@/features/spaces";

const nav = vi.hoisted(() => ({
  openMobilePlace: vi.fn(),
  setActiveSpace: vi.fn(),
}));

const mocks = vi.hoisted(() => ({
  spaces: [] as Space[],
  membersBySpace: {} as Record<string, SpaceMember[]>,
  conversations: [] as SpaceConversation[],
  categories: [] as { id: string; name: string }[],
  renameSpace: vi.fn().mockResolvedValue(undefined),
  deleteSpace: vi.fn().mockResolvedValue(undefined),
  spaceRequest: vi.fn(),
  roles: vi.fn().mockResolvedValue([]),
  createRole: vi.fn(),
  pendingInvitations: vi.fn().mockResolvedValue({ invitations: [] }),
  loadSpaceMembers: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "u-1", username: "owner" } }),
  useUserStore: (pick: (state: { me: { second_factor: boolean } }) => unknown) =>
    pick({ me: { second_factor: true } }),
}));

vi.mock("@/features/spaces", () => ({
  MemberFace: ({ name }: { name: string }) => <span>{name[0]}</span>,
  channelAudience: (c: SpaceConversation) => c.audience ?? "space",
  channelLayout: (conversations: SpaceConversation[], categories: typeof mocks.categories) => ({
    loose: conversations.filter((c) => !c.category_id),
    categories: categories.map((category) => ({
      category,
      channels: conversations.filter((c) => c.category_id === category.id),
    })),
  }),
  inviteToken: () => null,
  loadSpaceMembers: mocks.loadSpaceMembers,
  refreshSpaceResource: vi.fn().mockResolvedValue(undefined),
  spaceCan: (space: Space | undefined, permission: string) => {
    if (!space) return false;
    if (space.role === "owner") return true;
    return (space.permissions ?? []).includes(permission as never);
  },
  spaceNavigationName: (space: Space) => space.name,
  spaceRequest: mocks.spaceRequest,
  spacesAPI: {
    roles: mocks.roles,
    createRole: mocks.createRole,
    updateRole: vi.fn(),
    deleteRole: vi.fn(),
    pendingInvitations: mocks.pendingInvitations,
    resendInvitation: vi.fn(),
    revokeInvitation: vi.fn(),
    removeMember: vi.fn(),
    setChannelOverwrites: vi.fn(),
    invite: vi.fn(),
    inviteByUsername: vi.fn(),
  },
  useSpaceConversations: () => ({
    conversations: mocks.conversations,
    categories: mocks.categories,
    error: null,
    retry: vi.fn(),
    upsert: vi.fn(),
    reload: vi.fn().mockResolvedValue(undefined),
  }),
  useSpaceResource: (key: string | null) => {
    if (!key) return { data: undefined, error: null };
    if (key.includes("/roles")) {
      return {
        data: [
          { id: "r-everyone", name: "Everyone", color: "", is_default: true, permissions: [] },
          {
            id: "r-admin",
            name: "Admins",
            color: "#4488ff",
            is_default: false,
            permissions: ["administrator"],
          },
        ],
        error: null,
      };
    }
    return { data: [], error: null };
  },
  useSpacesStore: Object.assign(
    (
      pick: (state: {
        spaces: Space[];
        snapshotReady: boolean;
        error: null;
        membersBySpace: Record<string, SpaceMember[]>;
        renameSpace: typeof mocks.renameSpace;
        deleteSpace: typeof mocks.deleteSpace;
        load: () => Promise<void>;
      }) => unknown,
    ) =>
      pick({
        spaces: mocks.spaces,
        snapshotReady: true,
        error: null,
        membersBySpace: mocks.membersBySpace,
        renameSpace: mocks.renameSpace,
        deleteSpace: mocks.deleteSpace,
        load: vi.fn().mockResolvedValue(undefined),
      }),
    {
      getState: () => ({
        spaces: mocks.spaces,
        snapshotReady: true,
        error: null,
        membersBySpace: mocks.membersBySpace,
        renameSpace: mocks.renameSpace,
        deleteSpace: mocks.deleteSpace,
        load: vi.fn().mockResolvedValue(undefined),
      }),
    },
  ),
}));

vi.mock("@/mobile/shell/mobile_navigation", () => ({
  openMobilePlace: nav.openMobilePlace,
  useMobileNavigation: Object.assign((pick: (state: typeof nav) => unknown) => pick(nav), {
    getState: () => nav,
  }),
}));

const { SpaceSettingsScreen } = await import("./SpaceSettingsScreen");

function renderSettings(spaceId = "sp-1") {
  return render(
    <TooltipProvider>
      <StackNavigator
        label="Spaces"
        initialRoutes={[
          {
            key: `space-settings:${spaceId}`,
            render: () => <SpaceSettingsScreen spaceId={spaceId} />,
          },
        ]}
      />
    </TooltipProvider>,
  );
}

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  mocks.spaces = [];
  mocks.membersBySpace = {};
  mocks.conversations = [];
  mocks.categories = [];
});

describe("SpaceSettingsScreen", () => {
  it("renders MissingSpace when space does not exist", () => {
    renderSettings("unknown");
    expect(screen.getByText("Space isn’t available")).toBeTruthy();
  });

  it("shows all sections for a Space owner and pushes General & security onto the stack", async () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    mocks.membersBySpace = {
      "sp-1": [{ user_id: "u-1", name: "Alice", role: "owner" } as SpaceMember],
    };
    mocks.conversations = [
      {
        id: "ch-1",
        space_id: "sp-1",
        title: "general",
        kind: "text",
        audience: "space",
      } as SpaceConversation,
    ];
    mocks.spaceRequest.mockResolvedValue({
      approve_joins: false,
      require_second_factor: false,
    });

    renderSettings("sp-1");

    expect(screen.getByText("General & security")).toBeTruthy();
    expect(screen.getByText("People & join requests")).toBeTruthy();
    expect(screen.getByText("Invitations")).toBeTruthy();
    expect(screen.getByText("Roles & access")).toBeTruthy();
    expect(screen.getByText("Channels")).toBeTruthy();

    fireEvent.click(screen.getByText("General & security"));
    await waitFor(() => {
      expect(screen.getByLabelText("Space name")).toBeTruthy();
    });

    fireEvent.change(screen.getByLabelText("Space name"), { target: { value: "Acme HQ" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(mocks.renameSpace).toHaveBeenCalledWith("sp-1", "Acme HQ");
  });

  it("hides admin sections for a plain member", () => {
    mocks.spaces = [
      { id: "sp-1", name: "Acme", role: "member", permissions: [] } as unknown as Space,
    ];
    renderSettings("sp-1");

    expect(screen.queryByText("General & security")).toBeNull();
    expect(screen.getByText("People & join requests")).toBeTruthy();
    expect(screen.queryByText("Invitations")).toBeNull();
    expect(screen.queryByText("Roles & access")).toBeNull();
    expect(screen.queryByText("Channels")).toBeNull();
  });

  it("pushes Roles & access section and lists roles", async () => {
    mocks.spaces = [{ id: "sp-1", name: "Acme", role: "owner" } as Space];
    renderSettings("sp-1");

    fireEvent.click(screen.getByText("Roles & access"));
    await waitFor(() => {
      expect(screen.getByText("Admins")).toBeTruthy();
      expect(screen.getByText("Everyone")).toBeTruthy();
    });
  });
});
