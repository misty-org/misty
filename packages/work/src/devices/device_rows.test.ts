import { expect, it, vi } from "vitest";
import { listReachableDevices } from "./device_picker";
import { createDeviceTrustApi } from "./device_trust_api";

// As misty-server sends it: an `id`, a list of CLIs, and nothing that is empty.
const row = {
  id: "dev_mac",
  name: "Test Mac",
  platform: "macos",
  remote_control: true,
  main: false,
  online: true,
  host_online: true,
  confirmed_at: "2026-12-24T06:11:29Z",
  capabilities: {
    clis: [
      { id: "claude", installed: true, signed_in: true },
      { id: "codex", installed: true, signed_in: false },
    ],
    browser_available: true,
    command_lock_support: true,
  },
  last_seen_at: "2026-12-24T06:11:29Z",
};

it("reads the server's devices, and offers a computer for what it can run", async () => {
  const request = vi.fn(async () => ({
    devices: [row, { ...row, id: "dev_new", confirmed_at: undefined }],
  }));
  const devices = await createDeviceTrustApi(request as never).listDevices();
  expect(devices.map((device) => [device.device_id, device.confirmed_at])).toEqual([
    ["dev_mac", "2026-12-24T06:11:29Z"],
    ["dev_new", null],
  ]);
  const reasons = (provider: string) =>
    listReachableDevices(devices, { provider, needsBrowser: true, needsCommandLock: true }).map(
      (option) => option.unmetReasons,
    );
  expect(reasons("claude")).toEqual([[]]);
  expect(reasons("codex")).toEqual([["Sign in to Codex there"]]);
  expect(reasons("gemini")).toEqual([["Gemini isn't installed"]]);
});
