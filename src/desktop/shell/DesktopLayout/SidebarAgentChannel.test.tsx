import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import type { AgentProfile } from "@/shared/schemas";
import type { SpaceConversation } from "@/features/spaces";
import { SidebarAgentChannel } from "./SidebarAgentChannel";
import { WorkbenchBotProfile } from "./workbench/WorkbenchBotProfile";

const world = vi.hoisted(() => ({
  open: vi.fn(),
  settings: vi.fn(),
  readOnly: false,
  visible: true,
}));
vi.mock("@/features/agents", () => ({
  AgentAvatar: () => <span>Avatar</span>,
  engineDisplayName: (id: string) => id,
  useAgentAccountId: () => "owner",
  usePersonalAgentsStore: () => "owner",
  useAgentChannelThreads: () => ({
    place: world.visible ? { spaceId: "s" } : null,
    threads: [
      { id: "child", main: false, last_seq: 2, read_seq: 1, updated_at: "2026-12-15T11:00:00Z" },
    ],
    working: false,
    unread: true,
    titles: { child: "Check release" },
  }),
  SidebarAgentThreads: ({ canManage }: { canManage: boolean }) => (
    <span>{canManage ? "Manage threads" : "View threads"}</span>
  ),
  NewThreadDialog: () => <span>New thread dialog</span>,
}));
vi.mock("@/features/spaces", () => ({
  channelAudience: () => "single",
  useSpacesStore: () => world.readOnly,
}));
vi.mock("@/shared/lib/open_agent_settings", () => ({ requestAgentSettings: world.settings }));
afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  world.readOnly = false;
  world.visible = true;
});
const agent = {
  id: "bot",
  name: "Milo",
  space_id: "s",
  owner_user_id: "owner",
  engine: "codex",
} as AgentProfile;
function row(workbench = true, profile = agent) {
  return (
    <SidebarAgentChannel
      workbench={workbench}
      agent={profile}
      spaceId="s"
      conversation={
        {
          id: "c",
          agent_id: "bot",
          title: "Milo",
          permissions: ["messages.write", "channels.manage"],
        } as SpaceConversation
      }
      here={{ conversation: "c", thread: null }}
      menu={(value, tools) => (
        <div>
          {value}
          {tools}
          <span>Channel menu</span>
        </div>
      )}
      onOpen={world.open}
      onOpenClosed={vi.fn()}
    />
  );
}
it("keeps channel and thread actions, open modifiers, unread and keyboard folds in Workbench", () => {
  render(row());
  expect(screen.getByText("Channel menu")).toBeTruthy();
  expect(screen.getByText("Manage threads")).toBeTruthy();
  expect(screen.getByLabelText("Unread")).toBeTruthy();
  const button = screen.getByRole("button", { name: /Milo.*Check release/ });
  fireEvent.click(button, { metaKey: true });
  expect(world.open).toHaveBeenCalledWith(undefined, expect.objectContaining({ metaKey: true }));
  fireEvent.keyDown(button, { key: "ArrowLeft" });
  expect(screen.queryByText("Manage threads")).toBeNull();
  fireEvent.keyDown(button, { key: "ArrowRight" });
  expect(screen.getByText("Manage threads")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Agent settings" }));
  expect(world.settings).toHaveBeenCalledWith("bot");
  fireEvent.click(screen.getByRole("button", { name: "New thread" }));
  expect(screen.getByText("New thread dialog")).toBeTruthy();
});
it("never offers personal settings for a different agent or a different owner and respects restricted channels", () => {
  const { rerender } = render(row(true, { ...agent, id: "other" }));
  expect(screen.queryByLabelText("Agent settings")).toBeNull();
  rerender(row(true, { ...agent, owner_user_id: "other" }));
  expect(screen.queryByLabelText("Agent settings")).toBeNull();
  world.readOnly = true;
  rerender(row());
  expect(screen.queryByLabelText("Agent settings")).toBeNull();
  expect(screen.queryByLabelText("New thread")).toBeNull();
  expect(screen.getByText("View threads")).toBeTruthy();
  world.visible = false;
  rerender(row());
  expect(screen.queryByText("Check release")).toBeNull();
});
it("keeps old row markup outside Workbench and does not duplicate profile names", () => {
  const { rerender } = render(row(false));
  expect(screen.queryByText("Check release")).toBeNull();
  expect(screen.getByText("Manage threads")).toBeTruthy();
  rerender(<WorkbenchBotProfile agent={agent} />);
  expect(screen.getAllByText("Milo")).toHaveLength(1);
  expect(screen.getByText("codex")).toBeTruthy();
});
