import { beforeEach, describe, expect, test, vi } from "vitest";

const authMock = vi.hoisted(() => ({
  authenticateUserPresence: vi.fn<(_: string) => Promise<boolean>>(),
  signRecordWithPresence: vi.fn(),
}));

vi.mock("../../modules/session", () => authMock);
vi.mock("./account_store", () => ({
  useAccount: { getState: () => ({ server: "https://api.misty.test" }) },
}));
vi.mock("./servers", () => ({
  apiOf: (server: string) => `${server}/v1`,
}));

import { INACTIVITY_LOCK_MS, requirePresenceStepUp, usePresenceLock } from "./presence_lock";

describe("presence_lock", () => {
  beforeEach(() => {
    usePresenceLock.getState().reset();
    authMock.authenticateUserPresence.mockReset();
  });

  test("locks when returning to active after more than 3 minutes away", () => {
    const start = 1_700_000_000_000;
    usePresenceLock.getState().onAppStateChange("background", true, start);
    expect(usePresenceLock.getState().locked).toBe(false);

    usePresenceLock.getState().onAppStateChange("active", true, start + INACTIVITY_LOCK_MS + 1);
    expect(usePresenceLock.getState().locked).toBe(true);
  });

  test("stays unlocked when returning within 3 minutes", () => {
    const start = 1_700_000_000_000;
    usePresenceLock.getState().onAppStateChange("background", true, start);
    usePresenceLock.getState().onAppStateChange("active", true, start + INACTIVITY_LOCK_MS - 1_000);
    expect(usePresenceLock.getState().locked).toBe(false);
  });

  test("does not lock when signed out", () => {
    const start = 1_700_000_000_000;
    usePresenceLock.getState().onAppStateChange("background", false, start);
    usePresenceLock.getState().onAppStateChange("active", false, start + INACTIVITY_LOCK_MS + 60_000);
    expect(usePresenceLock.getState().locked).toBe(false);
  });

  test("unlocks after successful biometric/passcode authentication", async () => {
    usePresenceLock.setState({ locked: true });
    expect(usePresenceLock.getState().locked).toBe(true);
    authMock.authenticateUserPresence.mockResolvedValueOnce(true);

    const ok = await usePresenceLock.getState().unlock();
    expect(ok).toBe(true);
    expect(usePresenceLock.getState().locked).toBe(false);
    expect(authMock.authenticateUserPresence).toHaveBeenCalledWith("Unlock Misty");
  });

  test("stays locked and records error if authentication is refused", async () => {
    usePresenceLock.setState({ locked: true });
    authMock.authenticateUserPresence.mockRejectedValueOnce(new Error("Face ID canceled"));

    const ok = await usePresenceLock.getState().unlock();
    expect(ok).toBe(false);
    expect(usePresenceLock.getState().locked).toBe(true);
    expect(usePresenceLock.getState().error).toBe("Face ID canceled");
  });

  test("requirePresenceStepUp rejects when user cancels confirmation", async () => {
    authMock.authenticateUserPresence.mockResolvedValueOnce(false);
    await expect(requirePresenceStepUp("Switch memory file to Public")).rejects.toThrow("Confirmation was canceled.");
  });
});
