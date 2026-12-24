import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  request: vi.fn(),
  current: vi.fn(),
  port: { maybe: vi.fn() },
}));
vi.mock("@/features/account/api/device_trust", () => ({
  deviceTrustAPI: {
    requestCurrentConfirmation: mocks.request,
    getCurrentConfirmation: mocks.current,
  },
  signingInTrustAPI: {
    requestCurrentConfirmation: mocks.request,
    getCurrentConfirmation: mocks.current,
  },
  isDeviceConfirmationRequiredError: () => false,
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device-Name": "Ana%27s%20Mac" }),
}));
vi.mock("@/shared/lib/agent_control_port", () => ({
  agentControlPort: mocks.port,
  readLocalDeviceKeys: async () => ({
    device_id: "dev_new",
    user_present_jkt: "present",
    user_present_jwk: {},
    background_jkt: "background",
    background_jwk: {},
  }),
}));

import {
  confirmThisDevice,
  DeviceNotConfirmedError,
  registerThisDevice,
  useThisDevice,
} from "./confirm_this_device";

const pending = (code: string, minutes = 15) => ({
  confirmed: false,
  short_code: code,
  confirmation: {
    state: "pending",
    expires_at: new Date(Date.now() + minutes * 60_000).toISOString(),
  },
});

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  mocks.port.maybe.mockReturnValue({});
});
afterEach(() => {
  vi.useRealTimers();
});

describe("confirmThisDevice", () => {
  it("lets a confirmed computer through at once, with its keys", async () => {
    mocks.request.mockResolvedValue({ confirmed: true });
    await confirmThisDevice("ana");
    expect(mocks.request).toHaveBeenCalledWith(
      expect.objectContaining({
        device_id: "dev_new",
        name: "Ana's Mac",
        background_jkt: "background",
      }),
    );
    expect(useThisDevice.getState().waiting).toBeNull();
  });

  it("shows the code and waits, also over a lost connection", async () => {
    mocks.request.mockResolvedValue(pending("ABCD-2345"));
    mocks.current
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce(pending(""))
      .mockResolvedValueOnce({ confirmed: true });
    const done = vi.fn();
    const waiting = confirmThisDevice("ana").then(done);
    await vi.advanceTimersByTimeAsync(3000);
    expect(useThisDevice.getState().waiting?.code).toBe("ABCD-2345");
    await vi.advanceTimersByTimeAsync(3000);
    expect(done).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(3000);
    await waiting;
    expect(useThisDevice.getState().waiting).toBeNull();
  });

  it("gets a new code when the first one ends", async () => {
    mocks.request
      .mockResolvedValueOnce(pending("AAAA-2222", 0.1))
      .mockResolvedValueOnce(pending("BBBB-3333"));
    mocks.current.mockResolvedValue(pending(""));
    const waiting = confirmThisDevice("ana");
    await vi.advanceTimersByTimeAsync(9000);
    expect(useThisDevice.getState().waiting?.code).toBe("BBBB-3333");
    mocks.current.mockResolvedValue({ confirmed: true });
    await vi.advanceTimersByTimeAsync(3000);
    await waiting;
  });

  it("ends the sign-in when it is refused or canceled", async () => {
    mocks.request.mockResolvedValue(pending("ABCD-2345"));
    mocks.current.mockResolvedValue({ confirmed: false, confirmation: { state: "refused" } });
    const refused = expect(confirmThisDevice("ana")).rejects.toThrow("refused");
    await vi.advanceTimersByTimeAsync(3000);
    await refused;

    const canceled = expect(confirmThisDevice("ana")).rejects.toBeInstanceOf(
      DeviceNotConfirmedError,
    );
    await vi.advanceTimersByTimeAsync(10);
    useThisDevice.getState().waiting?.cancel();
    await vi.advanceTimersByTimeAsync(10);
    await canceled;
    expect(useThisDevice.getState().waiting).toBeNull();
  });

  it("ends a sign-in the server won't have, in its words", async () => {
    mocks.request.mockRejectedValue({ status: 409, message: "Another sign-in is still in use." });
    const ended = expect(confirmThisDevice("ana")).rejects;
    await ended.toBeInstanceOf(DeviceNotConfirmedError);
    await expect(confirmThisDevice("ana")).rejects.toThrow("Another sign-in is still in use.");
  });

  it("goes on waiting after a restart, and says that it waited", async () => {
    mocks.request.mockResolvedValue({ confirmed: true });
    await expect(registerThisDevice("ana")).resolves.toBe(false);
    mocks.request.mockResolvedValue(pending("ABCD-2345"));
    mocks.current.mockResolvedValue({ confirmed: true });
    const started = registerThisDevice("ana");
    await vi.advanceTimersByTimeAsync(3000);
    await expect(started).resolves.toBe(true);
  });
});
