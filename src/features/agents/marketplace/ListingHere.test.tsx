import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Button, NoticeViewport, TooltipProvider } from "@misty/ui";

const here = vi.hoisted(() => ({
  engines: [] as Array<{ id: string; name: string; skills?: string; mcp?: boolean }>,
  skillRow: undefined as undefined | { id: string; targets: string[] },
  skillsReload: vi.fn(async () => undefined),
  records: [] as Array<Record<string, unknown>>,
  recordsReload: vi.fn(async () => undefined),
  mcp: { connection: undefined, configured: [] } as {
    connection?: { id: string };
    configured: Array<Record<string, unknown>>;
  },
  mcpReload: vi.fn(),
  setEnabled: vi.fn(async () => undefined),
  disconnect: vi.fn(async () => undefined),
  remove: vi.fn(async () => undefined),
  add: vi.fn(async () => undefined),
  setTargets: vi.fn(async () => undefined),
  uninstall: vi.fn(async () => undefined),
  removePlugin: vi.fn(async () => undefined),
}));

vi.mock("./explore_installs", () => ({
  useReadyEngines: () => here.engines,
  useSkillsHere: () => ({ of: () => here.skillRow, reload: here.skillsReload }),
  useInstallRecords: () => ({ data: here.records, reload: here.recordsReload }),
  useMcpHere: () => ({
    of: () => here.mcp,
    reload: here.mcpReload,
    setEnabled: here.setEnabled,
  }),
  runsHere: (entry: { package?: unknown }) => Boolean(entry.package),
  disconnectRemote: here.disconnect,
  removePackage: here.remove,
  addPackage: here.add,
}));
vi.mock("@/features/engine-config/skills", () => ({
  skillsHubAPI: { setTargets: here.setTargets, uninstall: here.uninstall },
}));
vi.mock("@/native/registry", () => ({ registryInstalls: { removePlugin: here.removePlugin } }));

import { ListingHere, useListingUninstall } from "./ListingHere";
import type { ListingItem } from "./explore_view";

function Uninstall({ item }: { item: ListingItem }) {
  const { uninstall, dialog } = useListingUninstall(item);
  return (
    <>
      {uninstall ? <Button onClick={uninstall.onSelect}>Uninstall</Button> : null}
      {dialog}
    </>
  );
}

const show = (item: unknown) =>
  render(
    <TooltipProvider>
      <ListingHere item={item as ListingItem} />
      <Uninstall item={item as ListingItem} />
      <NoticeViewport />
    </TooltipProvider>,
  );

const confirmUninstall = async () => {
  fireEvent.click(screen.getByRole("button", { name: "Uninstall" }));
  const buttons = await screen.findAllByRole("button", { name: "Uninstall" });
  fireEvent.click(buttons[buttons.length - 1]!);
};

beforeEach(() => {
  vi.clearAllMocks();
  here.engines = [
    { id: "claude", name: "Claude Code", skills: "claude", mcp: true },
    { id: "codex", name: "Codex", skills: "codex", mcp: true },
  ];
  here.skillRow = undefined;
  here.records = [];
  here.mcp = { connection: undefined, configured: [] };
});
afterEach(cleanup);

const skill = { kind: "skills", entry: { id: "s1", name: "Writer", maker: "acme" } };
const plugin = { kind: "plugins", entry: { id: "p1", name: "Toolkit", maker: "acme" } };
const mcp = (entry: Record<string, unknown> = {}) => ({
  kind: "mcps",
  entry: { id: "m1", name: "Search", maker: "Acme", ...entry },
});

it("shows nothing for a skill that isn't on this computer", () => {
  show(skill);
  expect(screen.queryByRole("button", { name: "Uninstall" })).toBeNull();
});

it("turns a skill on or off for each engine and uninstalls it after asking", async () => {
  here.skillRow = { id: "row-1", targets: ["claude"] };
  show(skill);
  const claude = screen.getByRole("switch", { name: "Writer in Claude Code" });
  expect(claude.getAttribute("aria-checked")).toBe("true");
  fireEvent.click(screen.getByRole("switch", { name: "Writer in Codex" }));
  await waitFor(() => expect(here.setTargets).toHaveBeenCalledWith("row-1", ["claude", "codex"]));
  fireEvent.click(claude);
  await waitFor(() => expect(here.setTargets).toHaveBeenLastCalledWith("row-1", []));
  expect(here.skillsReload).toHaveBeenCalled();
  await confirmUninstall();
  await waitFor(() => expect(here.uninstall).toHaveBeenCalledWith("row-1"));
});

it("says when a skill couldn't be changed", async () => {
  here.skillRow = { id: "row-1", targets: [] };
  here.setTargets.mockRejectedValueOnce(new Error("disk full"));
  show(skill);
  fireEvent.click(screen.getByRole("switch", { name: "Writer in Codex" }));
  await waitFor(() => expect(document.body.textContent).toMatch(/disk full|couldn't be changed/));
});

it("lists where a plugin went and uninstalls it after asking", async () => {
  here.records = [
    {
      kind: "plugins",
      id: "p1",
      placed: [
        { engine: "claude", how: "plugin", skills: [] },
        { engine: "codex", how: "skills", skills: ["a"] },
        { engine: "grok", how: "skills", skills: ["a", "b"] },
      ],
    },
  ];
  show(plugin);
  expect(screen.getByText("Installed as the engine's own plugin")).toBeTruthy();
  expect(screen.getByText("Its skill, in the engine's skills")).toBeTruthy();
  expect(screen.getByText("Its 2 skills, in the engine's skills")).toBeTruthy();
  expect(screen.getByText("grok")).toBeTruthy();
  await confirmUninstall();
  await waitFor(() => expect(here.removePlugin).toHaveBeenCalledWith("p1"));
  expect(here.recordsReload).toHaveBeenCalled();
});

it("shows nothing for a plugin that isn't installed", () => {
  show(plugin);
  expect(document.body.textContent).toBe("");
});

it("signs out of a connected server, and says when that fails", async () => {
  here.mcp = { connection: { id: "conn-1" }, configured: [] };
  show(mcp({ remote: { url: "https://mcp.acme" } }));
  expect(screen.getByText("Signed in to Acme")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  await waitFor(() => expect(here.disconnect).toHaveBeenCalledWith("conn-1"));
  await waitFor(() => expect(here.mcpReload).toHaveBeenCalled());
  here.disconnect.mockRejectedValueOnce(new Error("offline"));
  fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
  await waitFor(() => expect(document.body.textContent).toMatch(/offline|couldn't be signed out/));
});

it("switches a configured server per engine and uninstalls it from the engines it is on", async () => {
  here.mcp = {
    configured: [
      { id: "c1", engine: "claude", enabled: true, writable: true },
      { id: "c2", engine: "cursor", enabled: false, writable: false },
    ],
  };
  here.setEnabled.mockRejectedValueOnce(new Error("locked"));
  show(mcp());
  expect(
    (screen.getByRole("switch", { name: "Search in cursor" }) as HTMLButtonElement).disabled,
  ).toBe(true);
  fireEvent.click(screen.getByRole("switch", { name: "Search in Claude Code" }));
  await waitFor(() => expect(here.setEnabled).toHaveBeenCalled());
  await waitFor(() => expect(document.body.textContent).toMatch(/locked|couldn't be changed/));
  await confirmUninstall();
  await waitFor(() =>
    expect(here.remove).toHaveBeenCalledWith(expect.objectContaining({ id: "m1" }), ["claude"]),
  );
});

it("asks for a server's keys before adding it to the engines", async () => {
  const entry = {
    package: { type: "npm", identifier: "search", version: "1" },
    env: [
      { name: "API_KEY", required: true, secret: true },
      { name: "REGION", required: false },
    ],
  };
  show(mcp(entry));
  const add = screen.getByRole("button", { name: "Add to your engines" }) as HTMLButtonElement;
  expect(add.disabled).toBe(true);
  fireEvent.change(screen.getByLabelText("API_KEY"), { target: { value: " secret " } });
  expect(screen.getByLabelText("REGION (optional)")).toBeTruthy();
  fireEvent.click(add);
  await waitFor(() =>
    expect(here.add).toHaveBeenCalledWith(
      expect.objectContaining({ id: "m1" }),
      ["claude", "codex"],
      [["API_KEY", "secret"]],
    ),
  );
  expect(here.mcpReload).toHaveBeenCalled();
  here.add.mockRejectedValueOnce(new Error("npx missing"));
  fireEvent.click(add);
  await waitFor(() => expect(document.body.textContent).toMatch(/npx missing|couldn't be added/));
});

it("offers nothing for a server that needs no setup or can't run here", () => {
  here.engines = [{ id: "claude", name: "Claude Code", mcp: true }];
  show(mcp({ package: { type: "npm" }, env: [] }));
  expect(document.body.textContent).toBe("");
  cleanup();
  show(mcp({ package: { type: "npm" }, env: [{ name: "K", required: true }] }));
  expect(screen.getByRole("button", { name: "Add to your engine" })).toBeTruthy();
});
