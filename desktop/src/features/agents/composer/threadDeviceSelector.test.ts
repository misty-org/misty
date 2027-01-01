import { beforeEach, describe, expect, it } from "vitest";
import { sessionDevices } from "@features/settings/environment";
import { useSessionRegistry } from "@features/agents/sessions";
import { selectThreadDevice } from "./threadDeviceSelector";

describe("thread_device_selector", () => {
  beforeEach(() => {
    useSessionRegistry.setState({ account: "acc_1", sessionsById: {}, hydrated: true });
  });

  it("moves one thread without moving another in the same workspace", () => {
    selectThreadDevice("sess_a", "device:studio", "Mac Studio");
    selectThreadDevice("sess_b", "ssh:linux", "Linux Box");
    selectThreadDevice("sess_a", "local", "This Mac");
    expect(sessionDevices.get("sess_a")).toBe("local");
    expect(sessionDevices.get("sess_b")).toBe("ssh:linux");
  });
});
