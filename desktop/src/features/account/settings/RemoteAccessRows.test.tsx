import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { RemoteAccessRows } from "./RemoteAccessRows";

const host = vi.hoisted(() => ({
  enabled: false,
  generation: 1,
  me: "alice" as string | undefined,
  edit: vi.fn(),
  invoke: vi.fn(),
  notice: vi.fn(),
  focus: () => {},
}));
vi.mock("@tauri-apps/api/core", async (original) => ({
  ...(await original<object>()),
  invoke: host.invoke,
}));
vi.mock("@/shared/platform/windowFocus", () => ({
  onWindowFocus: (callback: () => void) => {
    host.focus = callback;
    return () => {};
  },
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: host.notice,
}));
vi.mock("@/api/client/session", async (original) => ({
  ...(await original<object>()),
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/account/sessions/useUserStore", () => ({ useUserStore: () => host.me }));
vi.mock("@/features/settings", async (original) => ({
  ...(await original<object>()),
  useDevicePreferences: (select: (s: unknown) => unknown) => select({ edit: host.edit }),
}));
const toggle = () => screen.findByRole("switch", { name: "Allow control from my other devices" });
const button = (name: string) => screen.getByRole("button", { name });

beforeEach(() => {
  vi.resetAllMocks();
  host.enabled = false;
  host.me = "alice";
  host.generation = 1;
  host.invoke.mockImplementation(async (command, options) => {
    if (command === "host_remote_control_get") return host.enabled;
    if (command === "host_remote_control_set") {
      host.enabled = options.enabled;
      return;
    }
    throw Error("unavailable");
  });
});
afterEach(() => cleanup());

it("displays actual native permissions on mount and focus without changing settings", async () => {
  host.enabled = true;
  render(<RemoteAccessRows />);
  expect((await toggle()).getAttribute("aria-checked")).toBe("true");
  host.enabled = false;
  await act(async () => host.focus());
  expect((await toggle()).getAttribute("aria-checked")).toBe("false");
  expect(host.invoke.mock.calls).toEqual([
    ["host_remote_control_get"],
    ["host_remote_control_get"],
  ]);
  expect(host.edit).not.toHaveBeenCalled();
});

it("requires a human confirmation before enabling and verifies changes against the host before updating the preference", async () => {
  render(<RemoteAccessRows />);
  fireEvent.click(await toggle());
  fireEvent.click(button("Cancel"));
  expect(host.enabled).toBe(false);
  fireEvent.click(await toggle());
  fireEvent.click(button("Turn on"));
  await waitFor(() => expect(host.edit).toHaveBeenCalledWith("remote.allow_control", true));
  expect((await toggle()).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(await toggle());
  await waitFor(() => expect(host.edit).toHaveBeenLastCalledWith("remote.allow_control", false));
  expect(host.invoke.mock.calls).toEqual([
    ["host_remote_control_get"],
    ["host_remote_control_set", { enabled: true }],
    ["host_remote_control_get"],
    ["host_remote_control_set", { enabled: false }],
    ["host_remote_control_get"],
  ]);
});

it("keeps the actual remote setting visible even if writing the preference fails", async () => {
  host.edit.mockRejectedValueOnce(Error("private error"));
  render(<RemoteAccessRows />);
  fireEvent.click(await toggle());
  fireEvent.click(button("Turn on"));
  await waitFor(() =>
    expect(host.notice).toHaveBeenCalledWith({
      tone: "error",
      message: expect.stringContaining("Access changed"),
    }),
  );
  expect((await toggle()).getAttribute("aria-checked")).toBe("true");
  expect(JSON.stringify(host.notice.mock.calls)).not.toContain("private error");
});

it("offers a fail-safe disable instead of displaying a guessed permission", async () => {
  host.enabled = true;
  host.invoke.mockResolvedValueOnce(null);
  render(<RemoteAccessRows />);
  fireEvent.click(await screen.findByRole("button", { name: "Turn off" }));
  expect((await toggle()).getAttribute("aria-checked")).toBe("false");
  expect(host.enabled).toBe(false);
  expect(host.invoke).not.toHaveBeenCalledWith("host_remote_control_set", { enabled: true });
});

it("isolates account transitions and cancels consent when the session changes", async () => {
  render(<RemoteAccessRows />);
  fireEvent.click(await toggle());
  host.generation++;
  fireEvent.click(button("Turn on"));
  expect(host.invoke.mock.calls).toEqual([["host_remote_control_get"]]);
  expect(host.edit).not.toHaveBeenCalled();
});

it("distinguishes an unavailable control log from an empty log", async () => {
  render(<RemoteAccessRows />);
  await toggle();
  fireEvent.click(button("View log"));
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  expect(
    host.invoke.mock.calls.filter((row) => row[0] === "host_remote_control_audit"),
  ).toHaveLength(2);
  expect(screen.queryByText(/No remote control requests/)).toBeNull();
  fireEvent.click(button("Done"));
});
