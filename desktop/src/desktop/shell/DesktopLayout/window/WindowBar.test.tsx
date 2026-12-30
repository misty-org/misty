// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";

vi.mock("@/features/app-windows", () => ({
  activeLayoutView: () => null,
  useWorkspaceStore: (select: (state: { layout: null }) => unknown) => select({ layout: null }),
  useWindowDockingLayout: () => ({ tabs: "left" as const }),
}));

vi.mock("@/features/spaces", () => ({
  setViewingPlace: vi.fn(),
  artifactIdFromRoute: () => null,
  ChatAvatar: () => null,
  useMemberPicture: () => null,
  useSpacesStore: (
    select: (state: {
      presenceBySpace: Record<string, never[]>;
      membersBySpace: Record<string, never[]>;
    }) => unknown,
  ) => select({ presenceBySpace: {}, membersBySpace: {} }),
  useWindowSpace: () => null,
}));

vi.mock("@/features/account/core", () => ({
  useUserStore: (select: (state: { me: null; accountId: null }) => unknown) =>
    select({ me: null, accountId: null }),
}));

vi.mock("@/desktop/shell/DesktopLayout/navbar/SidebarNav", () => ({
  SidebarNav: () => <div data-testid="sidebar-nav" />,
}));
vi.mock("@/desktop/shell/DesktopLayout/navbar/SpaceSwitcher", () => ({
  SpaceSwitcher: () => <button data-space-switcher="bar">Spaces</button>,
}));

vi.mock("@/desktop/shell/DesktopLayout/navbar/space_navigation", () => ({
  openWorkspaceRoute: vi.fn(),
}));
vi.mock("@/features/agents", () => ({ useSignedInEngines: () => [] }));

import { WindowBar } from "./WindowBar";

let host: HTMLDivElement | null = null;
let root: Root | null = null;

function renderBar() {
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  act(() => {
    root!.render(<WindowBar gridColumn="1 / -1" onOpen={vi.fn()} />);
  });
  return host;
}

afterEach(() => {
  act(() => {
    root?.unmount();
  });
  host?.remove();
  host = null;
  root = null;
  useSidebarCollapsedStore.setState({ collapsed: false });
});

describe("WindowBar", () => {
  it("holds the sidebar button and the navigation, and leaves search and the Inbox to the navbar", () => {
    const container = renderBar();

    expect(container.querySelector('button[aria-label="Hide the sidebar"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="sidebar-nav"]')).not.toBeNull();
    expect(container.querySelector('button[aria-label="Show the Misty panel"]')).toBeNull();

    expect(container.querySelector("[data-workspace-command]")).toBeNull();
    expect(container.querySelector('button[aria-label="Search"]')).toBeNull();
    expect(container.querySelector('button[aria-label^="Inbox"]')).toBeNull();
  });
});
