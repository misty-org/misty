import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { openSettingsEvent, searchSettings, type SettingsContentProps } from "@/features/settings";
import { settingsAreaEntry, settingsPage } from "@/features/settings/SettingsRegistry";
import { MaintenanceSection } from "./MaintenanceSection";

const host = vi.hoisted(() => ({
  account: "alice",
  profile: "desk",
  windowId: "win",
  spaceId: "team" as string | null,
  space: { id: "team", is_personal: false, owner_user_id: "alice" },
  inspect: vi.fn(),
  invoke: vi.fn(),
  open: vi.fn(),
  set: vi.fn(),
  folders: {} as Record<string, string>,
  native: true,
}));
vi.mock("@/shared/platform/tauri", async (original) => ({
  ...(await original<object>()),
  hasTauriInternals: () => host.native,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/features/agents", () => ({
  KeepAwakeSection: () => <div>Keep devices awake</div>,
  terminalAPI: { modeTabs: host.inspect },
  useAgentAccountId: () => host.account,
}));
vi.mock("@/features/spaces", () => ({ useWindowSpace: () => host.space }));
vi.mock("@/features/app-windows", async (original) => ({
  ...(await original<object>()),
  useSpaceWindowStore: () => host.spaceId,
  useProfileWindowStore: () => ({ profile: { id: host.profile }, windowId: host.windowId }),
  MenuBarSection: () => <div>Show menu bar</div>,
}));
vi.mock("@/features/updater", async () => import("@/features/updater/UpdatesSection"));
vi.mock("@/features/updater/DesktopUpdaterSettings", () => ({
  DesktopUpdaterSettings: () => <div>Version</div>,
}));
vi.mock("./resource_chat_rows", () => ({ useResourceChats: () => [{ title: "private title" }] }));
vi.mock("./workbench/workspaces/catalog", () => ({
  useWorkspaceCatalog: () => ({ items: [{ id: "w1", name: "Sample" }] }),
  workspacePath: (space: string, id: string) => "/spaces/" + space + "/workbench?workspace=" + id,
}));
vi.mock("./workbench/workspaces/workspace_folder", () => ({
  useWorkspaceFolders: () => host.folders,
}));

const settings = {
  app: null,
  document: {},
  launchOnLogin: null,
  working: false,
  onOpenResource: host.open,
  onSettingChange: host.set,
  onLoad: async () => {},
  onShortcutChange: async () => {},
  onShortcutReassign: async () => {},
  onResetShortcuts: async () => {},
  shortcuts: null,
} as SettingsContentProps;
const view = () => <MaintenanceSection {...settings} />;
const button = (name: string) => screen.getByRole("button", { name });
const rows = [
  { id: "mode-terminal-1", running: true, shown: true, folder: "/private/path" },
  { id: "mode-terminal-2", running: false, shown: false },
  { id: "tui-1", running: true, shown: true },
  { id: "tui-2", running: true, shown: false },
  { id: "other", running: true, shown: true },
];
beforeEach(() => {
  vi.resetAllMocks();
  Object.assign(host, {
    account: "alice",
    profile: "desk",
    windowId: "win",
    spaceId: "team",
    space: { id: "team", is_personal: false, owner_user_id: "alice" },
    native: true,
    folders: { w1: "/private/path" },
  });
  host.inspect.mockResolvedValue(rows);
});
afterEach(cleanup);

it("leaves existing settings routes intact alongside the searchable Maintenance area", () => {
  expect(settingsAreaEntry("maintenance")?.id).toBe("maintenance");
  expect(settingsPage("updates")?.area).toBe("general");
  expect(settingsPage("website-data")?.area).toBe("security");
  expect(settingsPage("agents-behavior")?.area).toBe("agents");
  for (const term of ["provider versions", "terminal sessions", "disk usage"])
    expect(searchSettings(term).some((row) => row.page === "maintenance")).toBe(true);
});

it("reuses app update and startup preferences, and keeps provider review and diagnostics explicit", async () => {
  const requested = vi.fn();
  window.addEventListener(openSettingsEvent, requested);
  try {
    render(view());
    await screen.findByText("1 shell, 2 Herdr clients, 1 detached");
    expect(host.set).not.toHaveBeenCalled();
    expect(requested).not.toHaveBeenCalled();
    expect(screen.getByText("Keep devices awake")).toBeTruthy();
    fireEvent.click(screen.getByRole("switch", { name: "Check for updates automatically" }));
    expect(host.set).toHaveBeenCalledWith("general", "auto_update_enabled", false);
    fireEvent.click(screen.getByRole("switch", { name: "Reopen last session" }));
    expect(host.set).toHaveBeenCalledWith("general", "reopen_last_session", false);
    const drafts = screen.getByRole("switch", { name: "Start with a local draft" });
    expect(drafts.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(drafts);
    expect(host.set).toHaveBeenCalledWith("general", "open_private_draft", true);
    fireEvent.click(button("View engines"));
    fireEvent.click(button("Diagnostics"));
    fireEvent.click(button("Review storage"));
    expect(requested.mock.calls.map(([event]) => event.detail.section)).toEqual([
      "engines-clis",
      "diagnostics",
      "website-data",
    ]);
    expect(host.invoke).not.toHaveBeenCalled();
  } finally {
    window.removeEventListener(openSettingsEvent, requested);
  }
});

it("uses only the calling scope, never displays paths or private activity, and scans only on request", async () => {
  const scope = JSON.stringify(["alice", "desk", "win", "team"]);
  host.invoke.mockResolvedValue({ bytes: 2048, files: 5, partial: false });
  render(view());
  await screen.findByText("1 shell, 2 Herdr clients, 1 detached");
  expect(host.inspect).toHaveBeenCalledExactlyOnceWith(scope);
  expect(host.invoke).not.toHaveBeenCalled();
  expect(screen.getByText("1 thread running here")).toBeTruthy();
  expect(document.body.textContent).not.toContain("private");
  fireEvent.click(button("Scan"));
  await screen.findByText("1 workspace scanned");
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("project_workspace_storage", {
    modeScope: scope,
    folder: "/private/path",
    requestId: expect.any(String),
  });
  fireEvent.click(button("Open workspace Sample"));
  fireEvent.click(button("Open Terminal"));
  fireEvent.click(button("View threads"));
  expect(host.open.mock.calls.map(([route]) => route)).toEqual([
    "/spaces/team/workbench?workspace=w1",
    "/spaces/team/terminal",
    "/spaces/team/agent-threads",
  ]);
  expect(document.body.textContent).not.toContain("private");
});

it("cancels storage and drops late counts at a Space change, including after failure", async () => {
  let finish!: (value: unknown) => void;
  host.inspect
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    )
    .mockRejectedValueOnce(new Error("private"));
  host.invoke.mockReturnValueOnce(new Promise(() => {})).mockResolvedValue(undefined);
  const { rerender } = render(view());
  fireEvent.click(button("Scan"));
  const requestId = host.invoke.mock.calls[0][1].requestId;
  host.spaceId = "next";
  host.space.id = "next";
  host.folders = {};
  rerender(view());
  expect(host.invoke).toHaveBeenLastCalledWith("project_cancel_workspace_storage", { requestId });
  await screen.findByText("Session counts are unavailable.");
  expect(screen.getByText(/No linked workspace folders/)).toBeTruthy();
  await act(async () => finish(rows));
  expect(screen.queryByText(/Herdr clients/)).toBeNull();
  expect(document.body.textContent).not.toContain("private");
  fireEvent.click(button("Refresh local activity"));
  await waitFor(() => expect(host.inspect).toHaveBeenCalledTimes(3));
  await screen.findByText("1 shell, 2 Herdr clients, 1 detached");
});

it.each([
  { account: "" },
  { windowId: "" },
  { spaceId: "missing" },
  { native: false },
  { space: { id: "team", is_personal: true, owner_user_id: "another" } },
])("disables all local inventory when identity is missing or invalid %o", (change) => {
  Object.assign(host, change);
  render(view());
  expect(host.inspect).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Scan" })).toBeNull();
  expect(host.invoke).not.toHaveBeenCalled();
});
