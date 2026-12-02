import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { workspaceSurfaceFromRoute } from "@/features/app-windows";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const host = vi.hoisted(() => ({
  statuses: {} as Record<string, string>,
  openHub: vi.fn(),
  opened: [] as string[],
  server: { mode: "server", url: "https://misty.example.org" } as {
    mode: string;
    url: string;
  } | null,
  cloud: false,
  connection: "connected",
  openSettings: vi.fn(),
  tour: null as string | null,
}));

vi.mock("@/features/agents", () => {
  const chat =
    (name: string) =>
    ({ conversationId }: { conversationId: string }) => <span>{`${name} ${conversationId}`}</span>;
  const opener =
    (name: string) =>
    ({ onOpenChat }: { onOpenChat(agent: string, conversation: string): void }) => (
      <button type="button" onClick={() => onOpenChat("scout", `from-${name}`)}>
        {name}
      </button>
    );
  return {
    AgentBrowsingStatus: opener("Browsing"),
    ApprovalsStatus: opener("Approvals"),
    BranchStatus: chat("Branch"),
    ChatModelStatus: chat("Model"),
    ContextStatus: chat("Context"),
    CostStatus: chat("Cost"),
    FolderStatus: chat("Folder"),
    openAgentsHub: host.openHub,
    RunTimeStatus: chat("Run time"),
    TutorStatus: () => null,
    UnreadStatus: opener("Unread"),
    useChatStatuses: () => host.statuses,
    useMistyPanelStore: Object.assign(() => false, {
      getState: () => ({ toggle: () => undefined }),
    }),
    readDeviceState: async () => null,
    updateDeviceState: async () => undefined,
  };
});
vi.mock("@/features/onboarding", () => ({
  TourInfoButton: ({ tour }: { tour: string }) => <span>{`Tour ${tour}`}</span>,
  tourForRoute: () => host.tour,
}));
vi.mock("@/features/spaces", () => ({
  SpaceBarMenu: () => null,
  SpacePresence: () => null,
  useSpacesConnection: (select: (state: { state: string }) => unknown) =>
    select({ state: host.connection }),
}));
vi.mock("@/features/voice", () => ({ CaptureBarStatus: () => null }));
vi.mock("@/features/settings", () => ({
  openSettings: host.openSettings,
  useAppThemeStore: () => "dark",
  useSettingsStore: { getState: () => ({ updateSetting: () => undefined }) },
}));
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => "",
  isMistyCloud: () => host.cloud,
  useServerChoice: (select: (state: { choice: unknown }) => unknown) =>
    select({ choice: host.server }),
}));
vi.mock("./space_navigation", () => ({
  openChatRoute: (agent: string, conversation: string) =>
    `/agents?agent=${agent}&conversation=${conversation}`,
  openWorkspaceRoute: (route: string) => host.opened.push(route),
  openNewChat: () => undefined,
  openNewTab: () => undefined,
}));

const { bottomBarItems } = await import("./BottomBarItems");

function item(id: keyof typeof bottomBarItems, wrap?: (node: ReactNode) => ReactNode) {
  const { Item } = bottomBarItems[id];
  const node = <Item />;
  return render(<TooltipProvider>{wrap ? wrap(node) : node}</TooltipProvider>);
}

function focus(route: string) {
  useWorkspaceStore.getState().openSurface(workspaceSurfaceFromRoute(route)!);
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  host.statuses = {};
  host.opened.length = 0;
  host.server = { mode: "server", url: "https://misty.example.org" };
  host.cloud = false;
  host.connection = "connected";
  host.tour = null;
  host.openHub.mockClear();
  host.openSettings.mockClear();
});
afterEach(cleanup);

describe("the window bar's items", () => {
  it("names every item with a description", () => {
    for (const entry of Object.values(bottomBarItems)) {
      expect(entry.label).toBeTruthy();
      expect(entry.description).toBeTruthy();
    }
  });

  it("counts agents at work and waiting, and opens the hub", () => {
    host.statuses = { a: "working", b: "working", c: "needs-you", d: "idle" };
    item("agents");
    fireEvent.click(screen.getByRole("button", { name: /2 working/ }));
    fireEvent.click(screen.getByRole("button", { name: /1 needs you/ }));
    expect(host.openHub).toHaveBeenCalledTimes(2);
    cleanup();
    host.statuses = { c: "needs-you", e: "needs-you" };
    item("agents");
    expect(screen.getByRole("button", { name: /2 need you/ })).toBeTruthy();
    cleanup();
    host.statuses = {};
    expect(item("agents").container.textContent).toBe("");
  });

  it("opens the chat an approval, unread reply or browsing agent belongs to", () => {
    for (const [id, name] of [
      ["approvals", "Approvals"],
      ["unread", "Unread"],
      ["browsing", "Browsing"],
    ] as const) {
      item(id);
      fireEvent.click(screen.getByRole("button", { name }));
      cleanup();
    }
    expect(host.opened).toEqual([
      "/agents?agent=scout&conversation=from-Approvals",
      "/agents?agent=scout&conversation=from-Unread",
      "/agents?agent=scout&conversation=from-Browsing",
    ]);
  });

  it("shows the focused chat's model, context, cost, branch, folder and run time", () => {
    expect(item("model").container.textContent).toBe("");
    cleanup();
    focus("/agents?agent=scout&conversation=c7");
    for (const [id, name] of [
      ["model", "Model"],
      ["context", "Context"],
      ["cost", "Cost"],
      ["branch", "Branch"],
      ["folder", "Folder"],
      ["runtime", "Run time"],
    ] as const) {
      item(id);
      expect(screen.getByText(`${name} c7`)).toBeTruthy();
      cleanup();
    }
  });

  it("shows the focused page's tour when it has one", () => {
    focus("/friends");
    expect(item("info").container.textContent).toBe("");
    cleanup();
    host.tour = "friends";
    item("info");
    expect(screen.getByText("Tour friends")).toBeTruthy();
  });
});

describe("the server items", () => {
  it("names the server, its connection, and opens its settings", () => {
    item("server");
    fireEvent.click(screen.getByRole("button", { name: /misty\.example\.org/ }));
    expect(host.openSettings).toHaveBeenCalledWith("server");
    expect(screen.getByLabelText("Connected")).toBeTruthy();
  });

  it("says Misty Cloud for the hosted server, and while reconnecting says so", () => {
    host.cloud = true;
    host.connection = "reconnecting";
    item("server");
    expect(screen.getByRole("button", { name: /Reconnecting to Misty Cloud/ })).toBeTruthy();
    cleanup();
    item("connection");
    fireEvent.click(screen.getByRole("button", { name: /Can't reach Misty Cloud/ }));
    expect(host.openSettings).toHaveBeenCalledWith("server");
  });

  it("shows a plain server mark while offline and nothing without a server", () => {
    host.connection = "offline";
    item("server");
    expect(screen.queryByLabelText("Connected")).toBeNull();
    expect(item("connection").container.textContent).toBe("");
    cleanup();
    host.server = { mode: "server", url: "not a url" };
    host.connection = "connecting";
    item("server");
    expect(screen.getByRole("button", { name: /not a url/ })).toBeTruthy();
    cleanup();
    host.server = { mode: "local", url: "" };
    expect(item("server").container.textContent).toBe("");
  });
});
