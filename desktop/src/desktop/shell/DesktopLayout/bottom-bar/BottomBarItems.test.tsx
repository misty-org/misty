import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { useWorkspaceStore } from "@/features/app-windows/tabs/useWorkspaceStore";

const host = vi.hoisted(() => ({
  server: { mode: "server", url: "https://misty.example.org" } as {
    mode: string;
    url: string;
  } | null,
  cloud: false,
  connection: "connected",
  openSettings: vi.fn(),
  openHub: vi.fn(),
}));

vi.mock("@/features/agents", () => ({
  readDeviceState: async () => null,
  updateDeviceState: async () => undefined,
}));
vi.mock("@/features/spaces", () => ({
  SpaceBarMenu: () => null,
  SpacePresence: () => null,
  useSpacesConnection: (select: (state: { state: string }) => unknown) =>
    select({ state: host.connection }),
}));
vi.mock("@/features/settings", () => ({
  openSettings: host.openSettings,
  useAppThemeStore: () => "dark",
  useSettingsStore: { getState: () => ({ updateSetting: () => undefined }) },
}));
vi.mock("@/shared/lib/hubRoute", () => ({ openHubSection: host.openHub }));
vi.mock("@/shared/lib/serverDialog", () => ({
  openServerDialog: () => host.openHub("server"),
  useServerDialog: () => false,
}));
vi.mock("@/api/deployment/serverChoice", () => ({
  currentAPIBase: () => "",
  isMistyCloud: () => host.cloud,
  useServerChoice: (select: (state: { choice: unknown }) => unknown) =>
    select({ choice: host.server }),
}));
vi.mock("@/desktop/shell/DesktopLayout/navbar/spaceNavigation", () => ({
  openNewTab: () => undefined,
}));

const { bottomBarItems } = await import("./BottomBarItems");

function item(id: keyof typeof bottomBarItems, wrap?: (node: ReactNode) => ReactNode) {
  const { Item } = bottomBarItems[id];
  const node = <Item />;
  return render(<TooltipProvider>{wrap ? wrap(node) : node}</TooltipProvider>);
}

beforeEach(() => {
  useWorkspaceStore.getState().reset();
  host.server = { mode: "server", url: "https://misty.example.org" };
  host.cloud = false;
  host.connection = "connected";
  host.openSettings.mockClear();
  host.openHub.mockClear();
});
afterEach(cleanup);

describe("the window bar's items", () => {
  it("names every item", () => {
    for (const entry of Object.values(bottomBarItems)) expect(entry.label).toBeTruthy();
  });
});

describe("the connection item", () => {
  it("says so while the server can't be reached, and opens it in the Hub", () => {
    host.connection = "reconnecting";
    item("connection");
    fireEvent.click(screen.getByRole("button", { name: /Can't reach misty\.example\.org/ }));
    expect(host.openHub).toHaveBeenCalledWith("server");
  });

  it("shows nothing while connected or without a server", () => {
    expect(item("connection").container.textContent).toBe("");
    cleanup();
    host.connection = "reconnecting";
    host.server = { mode: "local", url: "" };
    expect(item("connection").container.textContent).toBe("");
  });
});
