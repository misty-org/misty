// @vitest-environment jsdom
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { useSearchDialog } from "./search/search_store";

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

vi.mock("@/features/browser", () => ({
  BrowserTravel: () => <div data-testid="browser-travel" />,
}));

vi.mock("@/features/shortcuts", () => ({
  useShortcutLabel: () => "⌘K",
}));

vi.mock("./SidebarNav", () => ({
  SidebarNav: () => <div data-testid="sidebar-nav" />,
}));

vi.mock("./StatusAttention", () => ({
  StatusAttention: () => <div data-testid="status-attention" />,
}));

vi.mock("./space_navigation", () => ({ openWorkspaceRoute: vi.fn() }));
vi.mock("@/features/agents", () => ({ useSignedInEngines: () => [] }));

import { WindowBar } from "./WindowBar";

let host: HTMLDivElement | null = null;
let root: Root | null = null;

function renderBar(section: "work" | "browser") {
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  act(() => {
    root!.render(<WindowBar gridColumn="1 / -1" section={section} onOpen={vi.fn()} />);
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
  useSearchDialog.setState({ open: false });
});

describe("WindowBar", () => {
  it("keeps sidebar toggle and browser navigation in the top bar even when sidebar is expanded", () => {
    useSidebarCollapsedStore.setState({ collapsed: false });
    const container = renderBar("browser");

    expect(container.querySelector('button[aria-label="Hide the sidebar"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="browser-travel"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="sidebar-nav"]')).toBeNull();
  });

  it("renders a search icon beside the navigation that opens search, and right-side quick controls", () => {
    const container = renderBar("work");

    expect(container.querySelector('button[aria-label="Hide the sidebar"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="sidebar-nav"]')).not.toBeNull();
    expect(container.querySelector('[data-testid="status-attention"]')).not.toBeNull();
    expect(container.querySelector('button[aria-label="Show the Misty panel"]')).toBeNull();

    expect(container.querySelector("[data-workspace-command]")).toBeNull();
    const search = container.querySelector<HTMLButtonElement>('button[aria-label="Search"]');
    expect(search).not.toBeNull();
    expect(search?.textContent).toBe("");

    act(() => {
      search?.click();
    });
    expect(useSearchDialog.getState().open).toBe(true);
  });
});
