import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Held = { message: string; onDismiss?: () => void };
const mocks = vi.hoisted(() => ({ alerts: vi.fn(), shown: [] as Held[] }));

vi.mock("@/features/account/api/api", async () => {
  const { AccountAPIError } = await import("@/features/account/api/responses");
  return { accountAPI: { serverAlerts: mocks.alerts }, AccountAPIError };
});
vi.mock("@misty-ui/desktop", () => ({
  useNotice: (show: boolean, options: Held) => {
    if (show) mocks.shown.push(options);
  },
}));

import { AccountAPIError } from "@/features/account/api/responses";
import { AuthContext } from "@/features/account/sessions/authState";
import type { AuthContextValue } from "@/features/account/sessions/authSession";
import { ServerAlertsNotice } from "./ServerAlertsNotice";

const alert = {
  probe: "disk",
  title: "Disk almost full",
  detail: "92% used.",
  opened_at: "2026-01-01T00:00:00Z",
};

function show(user: { id: string } | null = { id: "u1" }) {
  return render(
    <AuthContext.Provider value={{ user } as unknown as AuthContextValue}>
      <ServerAlertsNotice />
    </AuthContext.Provider>,
  );
}

const settle = () =>
  act(async () => {
    await Promise.resolve();
    await Promise.resolve();
  });

describe("what the server says needs a look", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mocks.alerts.mockReset();
    mocks.shown = [];
  });
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("tells the owner about each open alert and asks again later", async () => {
    mocks.alerts.mockResolvedValueOnce({ alerts: [alert] });
    show();
    await settle();
    const last = mocks.shown.at(-1)!;
    expect(last.message).toBe(
      "Your server needs a look. Disk almost full. 92% used. Each clears here once the server checks it is fixed.",
    );
    mocks.alerts.mockResolvedValueOnce({ alerts: [] });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    });
    expect(mocks.alerts).toHaveBeenCalledTimes(2);
  });

  it("stays quiet about alerts the person dismissed", async () => {
    mocks.alerts.mockResolvedValue({ alerts: [alert] });
    show();
    await settle();
    act(() => mocks.shown.at(-1)!.onDismiss!());
    mocks.shown = [];
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    });
    expect(mocks.shown).toEqual([]);
  });

  it("stops asking someone the server won't tell, and keeps asking after a hiccup", async () => {
    mocks.alerts.mockRejectedValueOnce(new AccountAPIError("forbidden", 403));
    const forbidden = show();
    await settle();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    });
    expect(mocks.alerts).toHaveBeenCalledTimes(1);
    forbidden.unmount();

    mocks.alerts.mockRejectedValueOnce(new Error("offline"));
    mocks.alerts.mockResolvedValueOnce({});
    show();
    await settle();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5 * 60 * 1000);
    });
    expect(mocks.alerts).toHaveBeenCalledTimes(3);
    expect(mocks.shown).toEqual([]);
  });

  it("asks nothing while signed out", () => {
    show(null);
    expect(mocks.alerts).not.toHaveBeenCalled();
  });
});
