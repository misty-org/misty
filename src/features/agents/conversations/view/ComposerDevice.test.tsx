import { beforeEach, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import {
  env,
  rows,
  channel,
  device,
  scope,
  draft,
  mounted,
  key,
  confirm,
} from "./ComposerAdvance.testFixtures";
import {
  useChannelDevicesStore,
  channelHostingAPI,
} from "@/features/agents/channel-threads/channel_hosting";
import { useSettingsStore } from "@/features/settings/preferences/use_settings_store";
import { hydrateShortcutsSnapshot } from "@/native/settings_plugins";

const remote = vi.hoisted(() => ({
  load: vi.fn(),
  loaded: true,
  error: "",
  devices: [] as object[],
}));
vi.mock("@/features/account", () => ({ useRemoteDevicesStore: { getState: () => remote } }));
const here = { ...device, name: "Laptop" };
const there = { ...device, id: "desktop", name: "Desktop", platform: "macos" };
const result = {
  engine_id: "codex",
  devices: [here, { ...device, owner_user_id: "other", name: "Wrong", id: "third" }, there],
};
const route = () => useChannelDevicesStore.getState().pickedByChannel.channel;
const cycle = () => key({ key: "u", code: "KeyU", altKey: true });
beforeEach(() => {
  remote.devices = [{ ...there, remote_control: true }];
  remote.error = "";
  rows[1].last_seq = 0;
  useSettingsStore.setState({
    shortcuts: hydrateShortcutsSnapshot({
      path: "test",
      overrides: [{ commandId: "composer.cycleHost", primary: "Cmd+Option+U" }],
    }),
  });
  useChannelDevicesStore.setState({ byChannel: { channel: result } });
  vi.mocked(channelHostingAPI.devices).mockResolvedValue(result);
  vi.spyOn(channelHostingAPI, "setHosting").mockRejectedValue(Error());
  vi.spyOn(channelHostingAPI, "setDefaultDevice").mockRejectedValue(Error());
});
function unchanged() {
  expect(env.send).not.toHaveBeenCalled();
  expect(env.normal).not.toHaveBeenCalled();
  expect(env.queue).not.toHaveBeenCalled();
  expect(env.open).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
  expect(channelHostingAPI.setHosting).not.toHaveBeenCalled();
  expect(channelHostingAPI.setDefaultDevice).not.toHaveBeenCalled();
}
it("reviews the next ready device owned by this account, leaves the draft and wraps", async () => {
  render(mounted());
  expect(cycle()).toBe(false);
  expect(screen.getByText("Laptop (this computer)")).toBeTruthy();
  expect(screen.getByText("Desktop")).toBeTruthy();
  expect(within(screen.getByRole("dialog")).queryByText(/Review this/)).toBeNull();
  expect(route()).toBeUndefined();
  expect(env.channels).not.toHaveBeenCalled();
  await confirm("Choose device");
  await waitFor(() => expect(route()).toBe("desktop"));
  expect(env.store.threadDrafts[scope]).toBe("Review this");
  key();
  expect(screen.queryByRole("dialog")).toBeNull();
  cycle();
  await confirm("Choose device");
  await waitFor(() => expect(route()).toBe("mac"));
  unchanged();
});
it("keeps empty drafts empty on cancel", async () => {
  draft("");
  render(mounted());
  cycle();
  await confirm("Cancel");
  expect(route()).toBeUndefined();
  expect(env.channels).not.toHaveBeenCalled();
  unchanged();
});
it.each([
  "active",
  "shared",
  "busy",
  "foreign",
  "offline",
  "ambiguous",
  "missing",
  "other engine",
  "file",
] as const)("ignores a %s target", (reason) => {
  if (reason === "active") rows[1].last_seq = 1;
  if (reason === "foreign")
    useChannelDevicesStore.setState({
      byChannel: { channel: { ...result, devices: [here, { ...there, is_own: false }] } },
    });
  if (reason === "offline")
    useChannelDevicesStore.setState({
      byChannel: { channel: { ...result, devices: [here, { ...there, online: false }] } },
    });
  if (reason === "ambiguous")
    useChannelDevicesStore.setState({
      byChannel: { channel: { ...result, devices: [here, there, there] } },
    });
  if (reason === "missing")
    useChannelDevicesStore.setState({ pickedByChannel: { channel: "gone" } });
  if (reason === "other engine")
    useChannelDevicesStore.setState({ byChannel: { channel: { ...result, engine_id: "other" } } });
  render(
    mounted({
      shared: reason === "shared",
      working: reason === "busy",
      enabled: reason !== "file",
    }),
  );
  cycle();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(env.channels).not.toHaveBeenCalled();
  unchanged();
});
it.each([
  "signed out",
  "different name",
  "not ready",
  "changed selection",
  "started",
  "moved",
  "mode",
  "shared",
] as const)("revalidates after review for %s", async (reason) => {
  const view = render(mounted());
  cycle();
  expect(screen.getByRole("dialog")).toBeTruthy();
  if (reason === "signed out") env.session++;
  if (reason === "different name")
    vi.mocked(channelHostingAPI.devices).mockResolvedValue({
      ...result,
      devices: [here, { ...there, name: "Other" }],
    });
  if (reason === "not ready")
    vi.mocked(channelHostingAPI.devices).mockResolvedValue({
      ...result,
      devices: [here, { ...there, ready: false }],
    });
  if (reason === "changed selection")
    useChannelDevicesStore.setState({ pickedByChannel: { channel: "mac" } });
  if (reason === "started") env.list.mockResolvedValue({ threads: [{ ...rows[1], last_seq: 1 }] });
  if (reason === "moved")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, project_id: "another" }] });
  if (reason === "shared")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, audience: "space" }] });
  if (reason === "mode") view.rerender(mounted({ settings: "full-access" }));
  await confirm("Choose device");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(route()).toBe(reason === "changed selection" ? "mac" : undefined);
  unchanged();
});

it.each(["disabled", "offline", "unavailable", "ambiguous"])(
  "preserves the selection when remote control is %s",
  async (reason) => {
    if (reason === "disabled") remote.devices = [{ ...there, remote_control: false }];
    if (reason === "offline") remote.devices = [{ ...there, online: false, remote_control: true }];
    if (reason === "unavailable") remote.error = "offline";
    if (reason === "ambiguous") remote.devices.push(remote.devices[0]);
    render(mounted());
    cycle();
    expect(remote.load).not.toHaveBeenCalled();
    await confirm("Choose device");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(remote.load).toHaveBeenCalledOnce();
    expect(route()).toBeUndefined();
    unchanged();
  },
);
