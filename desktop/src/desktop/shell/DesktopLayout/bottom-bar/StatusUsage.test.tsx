import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { dispatchShortcutEvent } from "@/features/shortcuts";
import { StatusUsage } from "./StatusUsage";

const world = vi.hoisted(() => ({
  profile: "one",
  space: "a",
  suspend: vi.fn(),
  persisted: null as unknown,
  read: vi.fn(),
  settings: vi.fn(),
}));

vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: (read: (value: { identity: { spaceId: string } }) => string) =>
    read({ identity: { spaceId: world.space } }),
  setBrowserWebviewsSuspended: world.suspend,
}));
vi.mock("@/desktop/shell/DesktopLayout/navbar/shell_modes", () => ({
  useNavigationOwner: () => ({ account: "local", profile: world.profile, windowId: "one" }),
}));
vi.mock("@/features/settings", () => ({
  openSettings: world.settings,
  useSettingsStore: { getState: () => ({ shortcuts: null }) },
}));
vi.mock("@/shared/lib/hub_route", () => ({ openHubSection: world.settings }));
vi.mock("@/shared/shortcuts/bindings", async (importOriginal) => ({
  ...(await importOriginal<Record<string, unknown>>()),
  detectShortcutPlatform: () => "macos" as const,
}));
vi.mock("@/native/invoke", () => ({ invoke: world.read }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: async (command: string, args: { document?: unknown }) => {
    if (command === "settings_session_state") return { revision: 0, state: world.persisted };
    if (command === "settings_session_commit") world.persisted = args.document;
  },
}));

beforeEach(() => {
  world.profile = "one";
  world.space = "a";
  world.suspend.mockReset();
  world.read.mockReset();
  world.read.mockResolvedValue({
    providers: [
      {
        id: "codex",
        status: "ok",
        plan: "Plus",
        fetchedAt: Date.now(),
        windows: [{ id: "primary", usedPercent: 24, windowSeconds: 18_000, kind: "session" }],
      },
      { id: "claude", status: "noData", fetchedAt: Date.now(), windows: [] },
    ],
  });
});
afterEach(cleanup);

it("uses a fresh snapshot on mount and asks Codex for live limits on refresh", async () => {
  render(<StatusUsage />);
  const codex = await screen.findByRole("button", { name: "Codex, 24% used" });
  expect(world.read).toHaveBeenCalledWith("engine_cached_usage_limits");
  fireEvent.click(codex);
  fireEvent.click(await screen.findByRole("button", { name: "All agents" }));
  expect(await screen.findByText("Waiting for a local Claude Code usage report.")).toBeTruthy();
  expect(screen.getByText("5-hour 24%")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
  await waitFor(() => expect(world.read).toHaveBeenCalledTimes(3));
  expect(world.read.mock.calls).toEqual([
    ["engine_cached_usage_limits"],
    ["engine_cached_usage_limits"],
    ["engine_usage_limits", { providers: ["claude", "codex"], refresh: true }],
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Manage CLIs" }));
  expect(world.settings).toHaveBeenCalledWith("engines-clis");
});

it("does not fall back to starting a CLI on older builds or echo native errors", async () => {
  world.read.mockRejectedValue(new Error("unsupported command: private diagnostic text"));
  world.profile = "old-build";
  render(<StatusUsage />);
  const alertTrigger = await screen.findByRole("button", { name: /Could not read local usage/ });
  fireEvent.click(alertTrigger);
  expect(await screen.findByRole("alert")).toBeTruthy();
  expect(document.body.textContent).not.toContain("private diagnostic");
  expect(world.read.mock.calls).toEqual([["engine_cached_usage_limits"]]);
});

it("persists visibility and display preferences separately for each profile", async () => {
  world.profile = "owner-a";
  const { rerender } = render(<StatusUsage />);
  const trigger = await screen.findByRole("button", { name: "Codex, 24% used" });
  fireEvent.click(trigger);
  fireEvent.click(await screen.findByRole("radio", { name: "Remaining" }));
  await waitFor(() => expect(JSON.stringify(world.persisted)).toContain("remaining"));
  fireEvent.click(screen.getByRole("switch", { name: /Show Codex/ }));
  await waitFor(() => expect(JSON.stringify(world.persisted)).toContain("codex"));
  expect(screen.queryByRole("button", { name: /^Codex,/ })).toBeNull();
  world.profile = "owner-b";
  rerender(<StatusUsage />);
  expect(await screen.findByRole("button", { name: "Codex, 24% used" })).toBeTruthy();
  world.profile = "owner-a";
  rerender(<StatusUsage />);
  fireEvent.click(await screen.findByRole("button", { name: "Claude Code, no usage data" }));
  expect(
    (await screen.findByRole("radio", { name: "Remaining" })).getAttribute("aria-checked"),
  ).toBe("true");
  fireEvent.click(screen.getByRole("button", { name: "All agents" }));
  expect(screen.getByRole("switch", { name: /Show Codex/ }).getAttribute("aria-checked")).toBe(
    "false",
  );
});

it.each([
  ["grok", "Grok", "grok usage --json"],
  ["agy", "Antigravity", "agy usage --output-format json"],
])(
  "checks %s only after the person approves the dedicated usage command",
  async (id, label, command) => {
    world.profile = "checks-" + id;
    world.read.mockResolvedValue({ providers: [{ id, status: "noData", windows: [] }] });
    render(<StatusUsage />);
    fireEvent.click(await screen.findByRole("button", { name: `${label}, no usage data` }));
    const check = await screen.findByRole("button", { name: "Check " + label });
    fireEvent.click(check);
    expect(screen.getByText(new RegExp(command))).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(world.read.mock.calls).toEqual([["engine_cached_usage_limits"]]);
    fireEvent.click(screen.getByRole("button", { name: "Check " + label }));
    world.read.mockResolvedValueOnce({
      id,
      status: "ok",
      windows: [{ id: "weekly", kind: "weekly", usedPercent: 42 }],
    });
    fireEvent.click(screen.getByRole("button", { name: "Check usage" }));
    expect(await screen.findByText("42% used")).toBeTruthy();
    expect(world.read.mock.calls).toEqual([
      ["engine_cached_usage_limits"],
      ["engine_check_cli_usage", { provider: id, confirmed: true }],
    ]);
  },
);
it("discards a pending CLI confirmation after changing profiles", async () => {
  world.profile = "confirm-first";
  world.read.mockResolvedValue({ providers: [{ id: "grok", status: "noData", windows: [] }] });
  const { rerender } = render(<StatusUsage />);
  fireEvent.click(await screen.findByRole("button", { name: "Grok, no usage data" }));
  fireEvent.click(await screen.findByRole("button", { name: "Check Grok" }));
  expect(screen.getByRole("button", { name: "Check usage" })).toBeTruthy();
  world.profile = "confirm-next";
  rerender(<StatusUsage />);
  await waitFor(() => expect(screen.queryByRole("button", { name: "Check usage" })).toBeNull());
  expect(world.read.mock.calls.every(([command]) => command === "engine_cached_usage_limits")).toBe(
    true,
  );
});

it("opens the dashboard from the roster, reads only the requested local history and clears it on Space changes", async () => {
  world.profile = "history";
  const { rerender, unmount } = render(<StatusUsage />);
  fireEvent.click(await screen.findByRole("button", { name: "Codex, 24% used" }));
  fireEvent.click(await screen.findByRole("button", { name: "Usage dashboard" }));
  expect(await screen.findByRole("dialog", { name: "Usage dashboard" })).toBeTruthy();
  expect(world.suspend).toHaveBeenCalledWith(true, "usage-dashboard");
  expect(world.read.mock.calls).toEqual([
    ["engine_cached_usage_limits"],
    ["settings_session_state", { scope: "device:server" }],
  ]);
  const sample = {
    provider: "codex",
    model: "example",
    input: 100,
    cacheRead: 80,
    cacheWrite: 20,
    output: 40,
    reasoning: 32,
    costUsd: null,
    timestampMs: Date.now() - 60_000,
  };
  world.read.mockResolvedValueOnce({ samples: [sample], truncated: false });
  fireEvent.click(screen.getByRole("radio", { name: "Tokens" }));
  expect(await screen.findByRole("button", { name: "example on Codex" })).toBeTruthy();
  expect(world.read).toHaveBeenLastCalledWith("agent_run_usage", {
    profile: "history",
    account: "local",
    spaceId: "a",
  });
  fireEvent.click(screen.getByRole("radio", { name: "24h" }));
  expect(screen.getByRole("slider").getAttribute("aria-valuemax")).toBe("24");
  fireEvent.click(screen.getByRole("radio", { name: "Cost" }));
  expect(screen.queryByRole("slider")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "example on Codex" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Input" }), { target: { value: "2500" } });
  fireEvent.change(screen.getByRole("textbox", { name: "Output" }), { target: { value: "5000" } });
  fireEvent.click(screen.getByRole("button", { name: "Save price" }));
  expect(await screen.findByRole("slider")).toBeTruthy();
  expect(screen.getAllByText("$0.70").length).toBeGreaterThan(0);
  fireEvent.click(screen.getByRole("button", { name: "Reset price" }));
  expect(screen.queryByRole("slider")).toBeNull();
  world.space = "b";
  rerender(<StatusUsage />);
  expect(screen.queryByRole("button", { name: "example on Codex" })).toBeNull();
  expect(screen.getByRole("radio", { name: "Limits" }).getAttribute("aria-checked")).toBe("true");
  unmount();
  expect(world.suspend).toHaveBeenLastCalledWith(false, "usage-dashboard");
});

it("opens, changes history and closes by keyboard without starting a CLI", async () => {
  world.profile = "shortcut-profile";
  render(<StatusUsage />);
  const trigger = await screen.findByRole("button", { name: "Codex, 24% used" });
  const dispatch = (event: KeyboardEvent) => dispatchShortcutEvent(event);
  window.addEventListener("keydown", dispatch, true);
  try {
    const toggle = { key: "u", code: "KeyU", metaKey: true };
    fireEvent.keyDown(trigger, toggle);
    const dialog = await screen.findByRole("dialog", { name: "Usage dashboard" });
    world.read.mockResolvedValueOnce({ samples: [], truncated: false });
    fireEvent.keyDown(dialog, { key: "t", code: "KeyT" });
    await waitFor(() =>
      expect(screen.getByRole("radio", { name: "Tokens" }).getAttribute("aria-checked")).toBe(
        "true",
      ),
    );
    expect(dialog.isConnected).toBe(true);
    expect(
      fireEvent.keyDown(dialog, { key: "!", code: "Digit1", metaKey: true, shiftKey: true }),
    ).toBe(false);
    expect(screen.getByRole("radio", { name: "24h" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(dialog, { key: "c", code: "KeyC" });
    expect(screen.getByRole("radio", { name: "Cost" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(dialog, { key: "l", code: "KeyL" });
    expect(screen.getByRole("radio", { name: "Limits" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.keyDown(dialog, toggle);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Usage dashboard" })).toBeNull(),
    );
    expect(world.read.mock.calls).toEqual([
      ["engine_cached_usage_limits"],
      ["agent_run_usage", { profile: "shortcut-profile", account: "local", spaceId: "a" }],
    ]);
  } finally {
    window.removeEventListener("keydown", dispatch, true);
  }
});

it("keeps all four separated provider chips and panel refresh available without cached readings", async () => {
  world.profile = "no-reports";
  world.read.mockResolvedValue({ providers: [] });
  render(<StatusUsage />);
  const group = await screen.findByRole("group", { name: "Agent usage" });
  expect(group.querySelectorAll("[data-usage-chip]")).toHaveLength(4);
  expect(group.querySelectorAll("[data-usage-chip] [data-mark]")).toHaveLength(4);
  expect(group.textContent?.match(/--/g)).toHaveLength(4);
  expect(screen.queryByRole("button", { name: "Refresh local usage" })).toBeNull();
  fireEvent.click(group.querySelector("[data-usage-chip]")!);
  fireEvent.click(await screen.findByRole("button", { name: "Refresh usage" }));
  await waitFor(() => expect(world.read).toHaveBeenCalledTimes(2));
});

it("shows the reported Codex credit balance alongside the limiting percentage", async () => {
  world.profile = "credits";
  world.read.mockResolvedValue({
    providers: [
      {
        id: "codex",
        status: "ok",
        windows: [{ id: "primary", kind: "session", usedPercent: 100 }],
        credits: { hasCredits: true, balance: "240" },
      },
    ],
  });
  render(<StatusUsage />);
  const codex = await screen.findByRole("button", { name: /Codex, 100% used/ });
  expect(codex.textContent).toContain("240 credits");
});

it("fills an empty Codex cache from the account RPC without dropping other providers", async () => {
  world.profile = "live-codex";
  const cache = {
    providers: [
      { id: "codex", status: "noData", windows: [], fetchedAt: null },
      {
        id: "claude",
        status: "ok",
        fetchedAt: Date.now(),
        windows: [{ id: "week", kind: "weekly", usedPercent: 8 }],
      },
    ],
  };
  world.read
    .mockResolvedValue(cache)
    .mockResolvedValueOnce(cache)
    .mockResolvedValueOnce({
      providers: [
        {
          id: "codex",
          status: "ok",
          windows: [{ id: "session", kind: "session", usedPercent: 71 }],
          credits: { hasCredits: true, balance: "240" },
        },
      ],
    });
  render(<StatusUsage />);
  const codex = await screen.findByRole("button", {
    name: "Codex, 71% used, 240 credits",
  });
  expect(screen.getByRole("button", { name: "Claude Code, 8% used" })).toBeTruthy();
  expect(world.read.mock.calls).toEqual([
    ["engine_cached_usage_limits"],
    ["engine_usage_limits", { providers: ["codex"], refresh: false }],
  ]);
  fireEvent.focus(window);
  await waitFor(() => expect(world.read).toHaveBeenCalledTimes(3));
  expect(world.read).toHaveBeenLastCalledWith("engine_cached_usage_limits");
  expect(codex.textContent).toContain("240 credits");
});

it("keeps a signed-out Codex result over a stale cached balance on refocus", async () => {
  world.profile = "signed-out";
  const cache = {
    providers: [
      {
        id: "codex",
        status: "ok",
        fetchedAt: Date.now() - 600_000,
        windows: [],
        credits: { hasCredits: true, balance: "100" },
      },
    ],
  };
  world.read
    .mockResolvedValue(cache)
    .mockResolvedValueOnce(cache)
    .mockResolvedValueOnce({
      providers: [{ id: "codex", status: "signedOut", windows: [] }],
    });
  render(<StatusUsage />);
  const codex = await screen.findByRole("button", { name: "Codex, unavailable" });
  fireEvent.focus(window);
  await waitFor(() => expect(world.read).toHaveBeenCalledTimes(3));
  expect(codex.textContent).not.toContain("100 credits");
  fireEvent.click(codex);
  expect(await screen.findByText("Sign in to the CLI to see usage.")).toBeTruthy();
});

it("skips the live Codex read when the provider is hidden", async () => {
  world.profile = "hide-codex";
  render(<StatusUsage />);
  fireEvent.click(await screen.findByRole("button", { name: "Codex, 24% used" }));
  fireEvent.click(await screen.findByRole("switch", { name: /Show Codex/ }));
  fireEvent.click(screen.getByRole("button", { name: "Refresh usage" }));
  await waitFor(() => expect(world.read).toHaveBeenCalledTimes(3));
  expect(world.read.mock.calls).toEqual([
    ["engine_cached_usage_limits"],
    ["engine_cached_usage_limits"],
    ["engine_usage_limits", { providers: ["claude"], refresh: true }],
  ]);
});

it("fetches empty Claude and Codex together on mount and links Network settings on proxy errors", async () => {
  world.profile = "proxy-error";
  world.read
    .mockResolvedValueOnce({
      providers: [
        { id: "claude", status: "noData", windows: [], fetchedAt: null },
        { id: "codex", status: "noData", windows: [], fetchedAt: null },
      ],
    })
    .mockResolvedValueOnce({
      providers: [
        {
          id: "claude",
          status: "offline",
          windows: [],
          error: "Could not reach proxy http://127.0.0.1:7890. Check Settings → Network.",
        },
        {
          id: "codex",
          status: "ok",
          fetchedAt: Date.now(),
          windows: [{ id: "session", kind: "session", usedPercent: 15 }],
        },
      ],
    });
  render(<StatusUsage />);
  const claude = await screen.findByRole("button", { name: "Claude Code, unavailable" });
  expect(screen.getByRole("button", { name: "Codex, 15% used" })).toBeTruthy();
  expect(world.read.mock.calls).toEqual([
    ["engine_cached_usage_limits"],
    ["engine_usage_limits", { providers: ["claude", "codex"], refresh: false }],
  ]);
  fireEvent.click(claude);
  expect(
    await screen.findByText(
      "Could not reach proxy http://127.0.0.1:7890. Check Settings → Network.",
    ),
  ).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Network settings" }));
  expect(world.settings).toHaveBeenCalledWith("network");
});

it("does not echo rejected native errors from live usage reads", async () => {
  world.profile = "live-reject";
  world.read
    .mockResolvedValueOnce({
      providers: [{ id: "claude", status: "noData", windows: [], fetchedAt: null }],
    })
    .mockRejectedValueOnce(new Error("secret native stack trace"));
  render(<StatusUsage />);
  const claude = await screen.findByRole("button", { name: "Claude Code, unavailable" });
  fireEvent.click(claude);
  expect(await screen.findByText("The CLI could not report usage.")).toBeTruthy();
  expect(document.body.textContent).not.toContain("secret native stack trace");
});
