import { describe, expect, it, vi } from "vitest";
import { resolveProjectTarget } from "./project_access";
import {
  isOfflineError,
  RELAY_CHUNK_BYTES,
  RemoteHostOfflineError,
  sendDeviceProjectCall,
  splitPayloadChunks,
} from "./remote_project_transport";
import { useRemoteDevicesStore } from "@/features/account";

describe("remote project transport", () => {
  it("resolves local, Misty device, and SSH project targets cleanly", () => {
    expect(resolveProjectTarget(null, "acct-1", "/repo")).toEqual({
      kind: "local",
      account: "acct-1",
      root: "/repo",
    });
    expect(resolveProjectTarget("device:mac-studio", "acct-1", "/repo")).toEqual({
      kind: "device",
      account: "acct-1",
      deviceId: "mac-studio",
      root: "/repo",
    });
    expect(resolveProjectTarget("ssh:buildbox", "acct-1", "/srv/app")).toEqual({
      kind: "ssh",
      account: "acct-1",
      remote: "buildbox",
      root: "/srv/app",
    });
  });

  it("splits payloads larger than the 12 KiB server relay cap into safe UTF-8 chunks", () => {
    const big = "const line = '🚀 hello world';\n".repeat(600);
    const chunks = splitPayloadChunks(big, RELAY_CHUNK_BYTES);
    expect(chunks.length).toBeGreaterThan(1);
    const encoder = new TextEncoder();
    for (const chunk of chunks) {
      expect(encoder.encode(chunk).length).toBeLessThanOrEqual(RELAY_CHUNK_BYTES);
    }
    expect(chunks.join("")).toBe(big);
  });

  it("refuses offline Misty computers immediately without silent fallback", async () => {
    useRemoteDevicesStore.setState({
      devices: [
        {
          id: "dev-offline",
          name: "Studio Mac",
          platform: "macos",
          online: false,
          remote_control: true,
          is_main: false,
          last_seen_at: "",
        },
      ],
    });
    const call = sendDeviceProjectCall("dev-offline", "/repo", { op: "gitStatus" });
    await expect(call).rejects.toBeInstanceOf(RemoteHostOfflineError);
    expect(isOfflineError(new RemoteHostOfflineError("Studio Mac"))).toBe(true);
    useRemoteDevicesStore.setState({ devices: [] });
  });

  it("detects SSH offline errors for draft retention", () => {
    expect(isOfflineError(new Error("SSH server buildbox went offline."))).toBe(true);
    expect(isOfflineError(new Error("connection refused"))).toBe(true);
    expect(isOfflineError(new Error("syntax error in file"))).toBe(false);
    vi.restoreAllMocks();
  });
});
