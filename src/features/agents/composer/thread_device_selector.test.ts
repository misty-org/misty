import { beforeEach, describe, expect, it } from "vitest";
import { useEnvironmentStore } from "@/features/environment";
import { useSessionRegistry } from "@/features/sessions";
import {
  resolveThreadDevice,
  selectThreadDevice,
  type ThreadDeviceOption,
} from "./thread_device_selector";

const DEVICES: ThreadDeviceOption[] = [
  { deviceId: "local", label: "This Mac", kind: "local", online: true },
  { deviceId: "device:studio", label: "Mac Studio", kind: "remote", online: true, remoteControl: true },
  { deviceId: "device:mini", label: "Mac Mini", kind: "remote", online: false, remoteControl: true },
  { deviceId: "ssh:linux", label: "Linux Box", kind: "remote", online: true },
];

describe("thread_device_selector", () => {
  beforeEach(() => {
    useEnvironmentStore.setState({
      scope: "test",
      presets: [],
      workspaceOverrides: {},
      sessionOverrides: {},
    });
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("allows two threads in the same workspace to execute on different devices independently", () => {
    selectThreadDevice("sess_a", "device:studio", "Mac Studio");
    selectThreadDevice("sess_b", "ssh:linux", "Linux Box");

    const resA = resolveThreadDevice("sess_a", "local", DEVICES);
    const resB = resolveThreadDevice("sess_b", "local", DEVICES);

    expect(resA.deviceId).toBe("device:studio");
    expect(resA.executable).toBe(true);
    expect(resB.deviceId).toBe("ssh:linux");
    expect(resB.executable).toBe(true);

    // Switching Thread A leaves Thread B untouched
    selectThreadDevice("sess_a", "local", "This Mac");
    expect(resolveThreadDevice("sess_a", "local", DEVICES).deviceId).toBe("local");
    expect(resolveThreadDevice("sess_b", "local", DEVICES).deviceId).toBe("ssh:linux");
  });

  it("never silently falls back when the selected thread device is offline or missing", () => {
    selectThreadDevice("sess_offline", "device:mini", "Mac Mini");
    const offline = resolveThreadDevice("sess_offline", "local", DEVICES);
    expect(offline.deviceId).toBe("device:mini");
    expect(offline.executable).toBe(false);
    expect(offline.blockedReason).toContain("offline");

    selectThreadDevice("sess_missing", "ssh:removed");
    const missing = resolveThreadDevice("sess_missing", "local", DEVICES);
    expect(missing.deviceId).toBe("ssh:removed");
    expect(missing.executable).toBe(false);
  });
});
