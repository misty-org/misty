import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router-dom";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { ListedExtension } from "@misty/work/extensions/extension_requests";
import type { UnifiedDevice } from "@/features/account";
import type { AddedExtensionRepo, ExtensionHubState } from "@/features/extensions/github_repos";

const hub = vi.hoisted(() => ({
  load: vi.fn(),
  scan: vi.fn(),
  saveRepo: vi.fn(async () => {}),
  saveInstall: vi.fn(async () => {}),
  ask: vi.fn(),
  devices: { computers: [], picked: undefined, pick: () => {} } as {
    computers: UnifiedDevice[];
    picked?: UnifiedDevice;
    pick(id: string): void;
  },
}));

vi.mock("@/features/extensions/github_repos", () => ({
  fetchAndScanGitHubRepo: hub.scan,
  loadExtensionHubState: hub.load,
  removeExtensionRepo: vi.fn(async () => {}),
  saveExtensionInstall: hub.saveInstall,
  saveExtensionRepo: hub.saveRepo,
}));
vi.mock("@/features/sessions/desktop_persistence", () => ({
  desktopBotsPersistence: { list: vi.fn(async () => []) },
}));

vi.mock("@misty/work/host/app_requests", async (original) => ({
  ...(await original<object>()),
  askApp: hub.ask,
}));
vi.mock("./hub_device", async (original) => ({
  ...(await original<object>()),
  useHubDevices: () => hub.devices,
}));
vi.mock("./HubAgents", () => ({ HubAgents: ({ at }: { at?: string }) => <p>Agents {at}</p> }));
vi.mock("./HubSettings", () => ({
  HubSettings: ({ area }: { area: string }) => <p>Settings {area}</p>,
}));

import { HubPage } from "./HubPage";

const repo: AddedExtensionRepo = {
  repoUrl: "https://github.com/acme/tools",
  owner: "acme",
  repo: "tools",
  defaultBranch: "main",
  commitSha: "1111111aaaa",
  digestSha256: "",
  description: null,
  detectedFormats: ["skill-markdown"],
  extensions: [
    {
      id: "acme/tools:review",
      kind: "skill",
      name: "Review",
      description: "Reviews a change",
      version: "1.2.0",
      sourceFormat: "skill-markdown",
      path: "review/SKILL.md",
    },
  ],
  security: { verdict: "safe", findings: [] },
  truncated: false,
  fetchedAt: 0,
};

function open(state: Partial<ExtensionHubState>, tab: string) {
  hub.load.mockResolvedValue({ repos: [], installedIds: [], bindings: {}, ...state });
  render(
    <MemoryRouter>
      <HubPage scope="personal" route={`?tab=${tab}`} />
    </MemoryRouter>,
  );
}

const studio: UnifiedDevice = {
  id: "studio",
  name: "Studio",
  platform: "macos",
  isCurrent: false,
  isComputer: true,
  online: true,
  hostOnline: true,
  remoteControl: true,
  isMain: false,
  confirmedAt: "2026-12-01T00:00:00Z",
  revokedAt: null,
};
const listed: ListedExtension = {
  id: "handle-1",
  name: "Lint",
  kind: "skill",
  source: "acme/tools",
  description: "Lints a change",
  installed: true,
  removable: true,
  enabledEngines: ["claude"],
  enabledBots: [],
};

function At() {
  const { pathname, search } = useLocation();
  return <output data-testid="at">{pathname + search}</output>;
}
function openAt(route: string) {
  hub.load.mockResolvedValue({ repos: [], installedIds: [], bindings: {} });
  render(
    <MemoryRouter initialEntries={[route]}>
      <HubPage scope="personal" route={route} />
      <At />
    </MemoryRouter>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  hub.devices = { computers: [], pick: vi.fn() };
});
afterEach(cleanup);

it("installs an extension from its row without opening its details", async () => {
  open({ repos: [repo] }, "all");
  await screen.findByText("Review");
  fireEvent.click(screen.getByRole("button", { name: "Install" }));

  await waitFor(() => expect(hub.saveInstall).toHaveBeenCalledTimes(1));
  expect(hub.saveInstall).toHaveBeenCalledWith(
    expect.objectContaining({ extensionId: "acme/tools:review", installed: true }),
  );
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("turns an installed extension off for one engine", async () => {
  open(
    {
      repos: [repo],
      installedIds: ["acme/tools:review"],
      bindings: { "acme/tools:review": { engines: ["claude", "codex"], bots: [] } },
    },
    "installed",
  );
  fireEvent.click(await screen.findByRole("button", { name: "Review" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("switch", { name: "Enable Review for Codex" }));

  expect(hub.saveInstall).toHaveBeenCalledWith({
    extensionId: "acme/tools:review",
    installed: true,
    engines: ["claude"],
    bots: [],
  });
});

it("won't add a repo the scan blocks", async () => {
  hub.scan.mockResolvedValue({
    ...repo,
    security: {
      verdict: "blocked",
      findings: [{ severity: "critical", code: "binary_file", message: "Ships a binary" }],
    },
  });
  open({}, "installed");
  fireEvent.click(screen.getByRole("button", { name: "Add GitHub repo" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.change(within(dialog).getByRole("textbox"), { target: { value: "acme/tools" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Scan repo" }));

  await within(dialog).findByText("Ships a binary");
  expect(within(dialog).queryByRole("button", { name: /^Add/ })).toBeNull();
});

it("opens each part at its own address", () => {
  openAt("/hub?part=health");
  expect(screen.getByText("Settings health")).toBeTruthy();
  expect(screen.queryByRole("button", { name: /Device/ })).toBeNull();
  expect(screen.queryByRole("radio", { name: "Devices" })).toBeNull();
  expect(screen.queryByRole("radio", { name: "Server" })).toBeNull();
  fireEvent.click(screen.getByRole("radio", { name: "Agents" }));
  expect(screen.getByTestId("at").textContent).toBe("/hub?part=agents");
});

it("shows another computer's extensions and changes them there", async () => {
  hub.devices = { computers: [studio], picked: studio, pick: vi.fn() };
  hub.ask.mockImplementation(async (_id: string, op: string) =>
    op === "extensions.list" ? { items: [listed], bots: [], repos: [] } : {},
  );
  openAt("/hub?part=extensions");
  fireEvent.click(await screen.findByRole("button", { name: "Lint" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.click(within(dialog).getByRole("switch", { name: "Enable Lint for Codex" }));
  await waitFor(() =>
    expect(hub.ask).toHaveBeenCalledWith("studio", "extensions.change", {
      id: "handle-1",
      change: { engine: "codex", on: true },
    }),
  );
  expect(hub.saveInstall).not.toHaveBeenCalled();
});

it("only shows what an offline computer had, and says why", async () => {
  const away = { ...studio, id: "away", hostOnline: false };
  hub.devices = { computers: [away], picked: away, pick: vi.fn() };
  openAt("/hub?part=extensions");
  expect(
    await screen.findByText("Studio is offline. This is what it had when it was last online."),
  ).toBeTruthy();
  expect(
    (screen.getByRole("button", { name: "Add GitHub repo" }) as HTMLButtonElement).disabled,
  ).toBe(true);
  expect(hub.ask).not.toHaveBeenCalled();
});
