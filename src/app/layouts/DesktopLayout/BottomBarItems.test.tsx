import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const host = vi.hoisted(() => ({
  server: { mode: "server", url: "https://misty.example.org" } as {
    mode: string;
    url: string;
  } | null,
  cloud: false,
  connection: "connected",
  openSettings: vi.fn(),
}));

vi.mock("@/features/agents", () => ({
  useMistyPanelStore: Object.assign(() => false, {
    getState: () => ({ toggle: () => undefined }),
  }),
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
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => "",
  isMistyCloud: () => host.cloud,
  useServerChoice: (select: (state: { choice: unknown }) => unknown) =>
    select({ choice: host.server }),
}));
vi.mock("./space_navigation", () => ({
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
});
afterEach(cleanup);

describe("the window bar's items", () => {
  it("names every item", () => {
    for (const entry of Object.values(bottomBarItems)) expect(entry.label).toBeTruthy();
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
