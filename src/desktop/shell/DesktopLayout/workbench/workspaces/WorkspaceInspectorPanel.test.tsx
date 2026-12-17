import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider, type WorkspaceEntry } from "@misty/ui";
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
import { usePreviewTarget } from "./preview_target";
import { WorkspaceInspectorPanel } from "./WorkspaceInspectorPanel";
import { rememberSession, sessionKey } from "./workspace_sessions";
import { readInspectorInventory, validTerminalOrigin } from "./inspector_ports";

const host = vi.hoisted(() => ({
  sessions: vi.fn(),
  invoke: vi.fn(),
  control: vi.fn(),
  open: vi.fn(),
  copy: vi.fn(),
  close: vi.fn(),
  notify: vi.fn(),
  devices: vi.fn(),
  personal: false,
}));
vi.mock("@/features/spaces", () => ({ useWindowSpace: () => ({ is_personal: host.personal }) }));
vi.mock("@/features/agents", () => ({
  readResourceSessions: host.sessions,
  controlResourceSession: host.control,
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: host.open }));
vi.mock("@/desktop/shell/DesktopLayout/ConnectionStatus", () => ({
  InspectorComputers: () => {
    host.devices();
    return <div>My computers</div>;
  },
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: host.notify,
}));

const scope = JSON.stringify(["alice", "default", "main", "alpha"]);
const entries: WorkspaceEntry[] = [
  { id: "one", name: "Website", status: "todo", lastActivityAt: 1 },
];
const id = "mode-terminal-one";
const shell = {
  id,
  label: "Dev",
  folder: "/one",
  workspace: "Website",
  binding: "bound",
  state: "idle",
  agent: null,
};
const origin = "http://localhost:4321";
const report = { terminalId: id, origin };
const inspect = () =>
  render(
    <TooltipProvider>
      <WorkspaceInspectorPanel
        scope={scope}
        entries={entries}
        active="one"
        spaceId="alpha"
        onClose={host.close}
      />
    </TooltipProvider>,
  );
const tab = (name: string) => fireEvent.click(screen.getByRole("radio", { name }));
const button = async (name: string) => fireEvent.click(await screen.findByRole("button", { name }));

beforeEach(() => {
  vi.clearAllMocks();
  host.personal = false;
  host.sessions.mockResolvedValue([shell]);
  host.invoke.mockResolvedValue([report]);
  rememberSession(sessionKey(scope, "one"), id);
  vi.stubGlobal(
    "navigator",
    Object.create(navigator, { clipboard: { value: { writeText: host.copy } } }),
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  usePreviewTarget.setState({ target: undefined });
  sessionStorage.clear();
});

it("uses only scoped shell ids, ignores unverified reports and rechecks every link before opening or copying", async () => {
  host.sessions.mockResolvedValue([
    shell,
    ...["mode-terminal-two", "mode-terminal-", "mode-terminal-bad\n", "tui-123", "other"].map(
      (id) => ({ ...shell, id }),
    ),
  ]);
  host.invoke.mockResolvedValue([
    report,
    report,
    { terminalId: "outside", origin: "http://localhost:9876" },
    { terminalId: id, origin: "http://bad.test:4321" },
  ]);
  inspect();
  expect(await screen.findByText(origin)).toBeTruthy();
  expect(screen.queryByText(/bad.test|9876/)).toBeNull();
  expect(host.sessions).toHaveBeenCalledWith(scope);
  expect(host.invoke).toHaveBeenCalledWith("project_terminal_ports", {
    modeScope: scope,
    device: false,
    terminalIds: [id, "mode-terminal-two"],
  });
  expect(host.open).not.toHaveBeenCalled();
  expect(host.copy).not.toHaveBeenCalled();
  await button("Copy " + origin);
  await waitFor(() => expect(host.copy).toHaveBeenCalledWith(origin));
  await button("Open " + origin);
  await waitFor(() => expect(host.open).toHaveBeenCalledWith(origin));
  expect(host.invoke).toHaveBeenCalledTimes(3);
  expect(host.invoke).toHaveBeenLastCalledWith("project_terminal_ports", {
    modeScope: scope,
    device: false,
    terminalIds: [id],
  });
});

it("does not fall back to device-wide ports or infer an owner from an unscoped legacy response", async () => {
  host.sessions.mockResolvedValueOnce([]);
  inspect();
  expect(await screen.findByText("No local ports reported.")).toBeTruthy();
  expect(host.invoke).not.toHaveBeenCalled();
  host.invoke.mockResolvedValueOnce([origin]);
  await button("Refresh inspector");
  expect(await screen.findByText(/Couldn’t read/)).toBeTruthy();
  expect(screen.queryByText(origin)).toBeNull();
  await button("Refresh inspector");
  expect(await screen.findByText(origin)).toBeTruthy();
});

it("drops a disappeared link and a stale checkout on intent", async () => {
  inspect();
  await screen.findByText(origin);
  host.invoke.mockResolvedValueOnce([]);
  await button("Open " + origin);
  await waitFor(() => expect(host.notify).toHaveBeenCalledTimes(1));
  host.sessions.mockResolvedValueOnce([{ ...shell, folder: "/elsewhere" }]);
  await button("Copy " + origin);
  await waitFor(() => expect(host.notify).toHaveBeenCalledTimes(2));
  expect(host.copy).not.toHaveBeenCalled();
  expect(host.open).not.toHaveBeenCalled();
});

it("cancels a pending open on switching to terminals and reveals only in the original scope", async () => {
  const shown = vi.fn();
  const off = showFloatingTerminal.listen(shown);
  try {
    inspect();
    await screen.findByText(origin);
    let finish!: (reports: unknown) => void;
    host.invoke.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    await button("Open " + origin);
    await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
    tab("Terminals");
    await act(async () => finish([report]));
    expect(host.open).not.toHaveBeenCalled();
    await button("Reveal terminal Website, Dev");
    await waitFor(() =>
      expect(host.control).toHaveBeenCalledWith(scope, shell, "reveal", expect.any(Function)),
    );
    expect(shown).toHaveBeenCalledWith(scope);
    expect(host.close).toHaveBeenCalledOnce();
    expect(host.invoke).toHaveBeenCalledTimes(2);
  } finally {
    off();
  }
});

it("mounts the computer list only on opening Connections in Personal", async () => {
  const shared = inspect();
  await screen.findByText(origin);
  tab("Connections");
  expect(screen.getByText(/Switch to Personal/)).toBeTruthy();
  expect(host.devices).not.toHaveBeenCalled();
  shared.unmount();
  host.personal = true;
  inspect();
  await screen.findByText(origin);
  expect(host.devices).not.toHaveBeenCalled();
  tab("Connections");
  expect(screen.getByText("My computers")).toBeTruthy();
});

it("does not label a terminal with stale or ambiguous session hints", async () => {
  rememberSession(sessionKey(scope, "two"), id);
  const result = await readInspectorInventory(
    scope,
    [...entries, { ...entries[0]!, id: "two" }],
    false,
    () => true,
  );
  expect(result.terminals[0]?.workspace).toBeUndefined();
  expect(host.invoke).not.toHaveBeenCalled();
});

it("requires bare loopback HTTP(S) origins within the allowed port range", () => {
  for (const value of [origin, "https://127.0.0.1:1024", "https://[::1]:65535"])
    expect(validTerminalOrigin(value)).toBe(true);
  for (const value of [
    null,
    42,
    "http://localhost:1023",
    "http://localhost:65536",
    "http://user@localhost:4321",
    "file://localhost:4321",
    "http://localhost.test:4321",
    origin + "/dir",
    origin + "?x",
    origin + "\n",
  ])
    expect(validTerminalOrigin(value)).toBe(false);
});

it("offers an explicit local preview only with fresh origin and matching workspace checkout", async () => {
  const open = vi.fn();
  usePreviewTarget.setState({
    target: { scope, workspace: "one", view: "active", root: shell.folder, open },
  });
  host.invoke.mockResolvedValue([{ ...report, localPreview: true }]);
  inspect();
  await screen.findByText(origin);
  expect(open).not.toHaveBeenCalled();
  host.invoke.mockResolvedValueOnce([report]);
  await button("Preview " + origin + " in Misty");
  await waitFor(() => expect(host.notify).toHaveBeenCalledOnce());
  expect(open).not.toHaveBeenCalled();
  await button("Preview " + origin + " in Misty");
  await waitFor(() => expect(open).toHaveBeenCalledExactlyOnceWith(id, origin));
  expect(host.open).not.toHaveBeenCalled();
  expect(host.close).toHaveBeenCalledOnce();
});

it("hides preview for legacy hosts, mismatched folders, scratch or inactive owners", async () => {
  const target = { scope, workspace: "one", view: "active", root: shell.folder, open: vi.fn() };
  usePreviewTarget.setState({ target });
  inspect();
  await screen.findByText(origin);
  const preview = () => screen.queryByRole("button", { name: "Preview " + origin + " in Misty" });
  expect(preview()).toBeNull();
  host.invoke.mockResolvedValue([{ ...report, localPreview: true }]);
  await button("Refresh inspector");
  await waitFor(() => expect(preview()).toBeTruthy());
  for (const change of [
    { root: "" },
    { scope: "other" },
    { workspace: "other" },
    { root: "/new" },
  ]) {
    act(() => {
      usePreviewTarget.setState({ target: { ...target, ...change } });
    });
    expect(preview()).toBeNull();
  }
  expect(target.open).not.toHaveBeenCalled();
});

it("drops a pending preview if its pane changes while native inventory is loading", async () => {
  const target = { scope, workspace: "one", view: "active", root: shell.folder, open: vi.fn() };
  usePreviewTarget.setState({ target });
  const rows = [{ ...report, localPreview: true }];
  host.invoke.mockResolvedValue(rows);
  inspect();
  await screen.findByText(origin);
  let finish!: (value: unknown) => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finish = resolve;
      }),
  );
  await button("Preview " + origin + " in Misty");
  await waitFor(() => expect(host.invoke).toHaveBeenCalledTimes(2));
  act(() => {
    usePreviewTarget.setState({ target: { ...target, view: "changed" } });
  });
  await act(async () => finish(rows));
  expect(target.open).not.toHaveBeenCalled();
  expect(host.close).not.toHaveBeenCalled();
});
