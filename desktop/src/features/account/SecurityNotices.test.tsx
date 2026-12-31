import { act, cleanup, render } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AccountEvent } from "@/api/accountEventModel";

const mocks = vi.hoisted(() => ({
  listener: null as null | ((event: AccountEvent) => void),
  notify: vi.fn(),
  openSettings: vi.fn(),
  target: true,
  sessions: vi.fn(),
  refreshUser: vi.fn(async () => null),
}));

vi.mock("@/api/accountEvents", () => ({
  subscribeAccountEvents: (_account: string, listener: (event: AccountEvent) => void) => {
    mocks.listener = listener;
    return () => {
      mocks.listener = null;
    };
  },
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@/features/app-windows", () => ({ isLinkTargetWindow: async () => mocks.target }));
vi.mock("@/features/settings", () => ({ openSettings: mocks.openSettings }));
vi.mock("@/features/account/api/api", () => ({ accountAPI: { sessions: mocks.sessions } }));

import { AuthContext } from "./sessions/authState";
import type { AuthContextValue } from "./sessions/authSession";
import { SecurityNotices } from "./SecurityNotices";
import { useSessionsStore } from "./settings/sessionsStore";

const session = (id: string, current: boolean) => ({
  id,
  name: current ? "Studio Mac" : "Work PC",
  client: "desktop",
  platform: current ? "macos" : "windows",
  app_version: "",
  second_factor: false,
  created_at: "",
  last_used_at: "",
  expires_at: "",
  current,
});

function signedIn(children: ReactNode) {
  return (
    <AuthContext.Provider
      value={{ user: { id: "u1" }, refreshUser: mocks.refreshUser } as unknown as AuthContextValue}
    >
      {children}
    </AuthContext.Provider>
  );
}

const send = async (event: AccountEvent) => {
  await act(async () => {
    mocks.listener?.(event);
    for (let i = 0; i < 4; i++) await new Promise((resolve) => setTimeout(resolve, 0));
  });
};

beforeEach(() => {
  mocks.notify.mockReset();
  mocks.openSettings.mockReset();
  mocks.refreshUser.mockClear();
  mocks.target = true;
  mocks.sessions.mockResolvedValue({ sessions: [session("s1", true), session("s2", false)] });
  useSessionsStore.getState().reset();
});
afterEach(cleanup);

it("says when the account signs in on another device, with a way to review it", async () => {
  render(signedIn(<SecurityNotices />));
  await send({ topic: "security.new_sign_in", session_id: "s2", name: "Work PC" });
  expect(mocks.notify).toHaveBeenCalledTimes(1);
  const notice = mocks.notify.mock.calls[0]![0] as {
    message: string;
    action: { label: string; onSelect(): void };
  };
  expect(notice.message).toBe("Signed in on Work PC");
  notice.action.onSelect();
  expect(mocks.openSettings).toHaveBeenCalledWith("sessions");
  expect(useSessionsStore.getState().sessions?.map((item) => item.id)).toEqual(["s1", "s2"]);
});

it("says nothing about this device's own sign-in, or in a window that isn't the one in front", async () => {
  render(signedIn(<SecurityNotices />));
  await send({ topic: "security.new_sign_in", session_id: "s1" });
  mocks.target = false;
  await send({ topic: "security.new_sign_in", session_id: "s2" });
  expect(mocks.notify).not.toHaveBeenCalled();
});

it("warns when a session was signed out for reusing its sign-in", async () => {
  render(signedIn(<SecurityNotices />));
  await send({ topic: "security.session_revoked", session_id: "s2" });
  expect(mocks.notify).toHaveBeenCalledWith(expect.objectContaining({ tone: "error" }));
});

it("reloads the account when two-factor changes", async () => {
  render(signedIn(<SecurityNotices />));
  await send({ topic: "security.second_factor_changed" });
  expect(mocks.refreshUser).toHaveBeenCalled();
});
