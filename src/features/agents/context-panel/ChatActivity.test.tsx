import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { AgentProfileSchema } from "@/shared/schemas/native_agents_schema";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useUserStore } from "@/features/account/core";
import { openAgentSettingsEvent } from "@/shared/lib/open_agent_settings";
import { openRouteEvent } from "@/shared/lib/open_route";
import { ChatActivity } from "./ChatActivity";
const projectName = vi.hoisted(() => vi.fn());
const toggleMode = vi.hoisted(() => vi.fn());
vi.mock("@/features/agents/personal/project_names", () => ({
  projectNames: { maybe: () => projectName },
}));

vi.mock("@/features/agents/spaces-gateway/spaces_gateway", async (original) => ({
  ...(await original<object>()),
  useAgentPace: (select: (state: { mode: string; toggleMode: () => void }) => unknown) =>
    select({ mode: "human", toggleMode }),
}));

afterEach(cleanup);

it("opens environment settings from chat activity and returns to the workspace", async () => {
  const agent = AgentProfileSchema.parse({
    id: "main",
    name: "Main",
    role: "Assistant",
    owner_user_id: "owner",
    system_managed: false,
    version: 1,
    created_at: "",
    updated_at: "",
  });
  render(
    <TooltipProvider>
      <ChatActivity conversationId="draft" agent={agent} />
    </TooltipProvider>,
  );
  for (const name of ["Add folder", "Agent pace", "Instructions", "Memory", "Choose connectors"])
    expect(screen.getByRole("button", { name: new RegExp(name) })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /Agent pace/ }));
  expect(toggleMode).toHaveBeenCalledTimes(1);
  const settings = vi.fn();
  window.addEventListener(openAgentSettingsEvent, settings, { once: true });
  fireEvent.click(screen.getByRole("button", { name: "Main" }));
  expect(settings).toHaveBeenCalledWith(expect.objectContaining({ detail: { agentId: "main" } }));
  fireEvent.click(screen.getByRole("button", { name: "Configure" }));
  expect(screen.getByText("Engine")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  expect(screen.getByText("Workspace")).toBeTruthy();
  await act(async () => {});
});

it("opens the linked project in a new tab, discards old labels and stops lookup outside the Space", async () => {
  const previousSpace = useSpaceWindowStore.getState().identity;
  const previousAccount = useUserStore.getState().accountId;
  const navigate = vi.fn();
  window.addEventListener(openRouteEvent, navigate);
  try {
    useSpaceWindowStore.setState({ identity: { key: "team", spaceId: "team" } });
    useUserStore.setState({ accountId: "me" });
    const agent = AgentProfileSchema.parse({
      id: "helper",
      name: "Helper",
      role: "Assistant",
      owner_user_id: "me",
      system_managed: false,
      version: 1,
      space_id: "team",
      created_at: "",
      updated_at: "",
    });
    const content = (projectId: string) => (
      <TooltipProvider>
        <ChatActivity conversationId="draft" agent={{ ...agent, project_id: projectId }} />
      </TooltipProvider>
    );
    projectName.mockResolvedValueOnce("Misty project").mockResolvedValueOnce("");
    const view = render(content("my/project"));
    fireEvent.click(await screen.findByRole("button", { name: "Misty project" }));
    expect(navigate).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        detail: {
          route: "/spaces/team/tasks?project=my%2Fproject",
          newTab: true,
        },
      }),
    );
    expect(screen.getByRole("button", { name: "Configure" })).toBeTruthy();
    view.rerender(content("gone"));
    expect(screen.queryByText("Misty project")).toBeNull();
    await act(async () => {});
    expect(screen.queryByRole("button", { name: "Project" })).toBeNull();
    act(() => useSpaceWindowStore.setState({ identity: { key: "other", spaceId: "other" } }));
    view.rerender(content("other"));
    expect(projectName).toHaveBeenCalledTimes(2);
    view.unmount();
  } finally {
    window.removeEventListener(openRouteEvent, navigate);
    useSpaceWindowStore.setState({ identity: previousSpace });
    useUserStore.setState({ accountId: previousAccount });
  }
});
