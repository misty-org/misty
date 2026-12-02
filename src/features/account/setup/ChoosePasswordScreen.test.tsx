import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty/ui";

const mocks = vi.hoisted(() => ({
  setPassword: vi.fn(),
  probe: vi.fn(),
  save: vi.fn(),
  relaunch: vi.fn(),
  current: "",
  choice: null as null | { mode: string; url?: string },
  tauri: true,
  notify: vi.fn((_notice: { message: string }) => ({ dismiss: () => undefined })),
}));

vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
}));

vi.mock("@/features/account/sessions/account_password", () => ({
  accountSetFirstPassword: mocks.setPassword,
}));
vi.mock("@/api/deployment/probe", () => ({ probeServer: mocks.probe }));
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => mocks.current,
  mistyCloudServer: () => "https://cloud.test/v1",
  saveServerChoice: mocks.save,
  useServerChoice: { getState: () => ({ choice: mocks.choice }) },
}));
vi.mock("@/shared/platform/relaunch", () => ({ relaunch: mocks.relaunch }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.tauri }));

import { AuthContext } from "@/features/account/sessions/auth_state";
import type { AuthContextValue } from "@/features/account/sessions/auth_session";
import { ChoosePasswordScreen } from "./ChoosePasswordScreen";
import { useServerSwitch } from "./use_server_switch";

const said = () =>
  mocks.notify.mock.calls.map(([notice]) => notice.message);
const flush = () => act(() => new Promise((resolve) => setTimeout(resolve, 0)));

beforeEach(() => {
  mocks.notify.mockClear();
  for (const fn of [mocks.setPassword, mocks.probe, mocks.save, mocks.relaunch]) fn.mockReset();
  mocks.current = "";
  mocks.choice = null;
  mocks.tauri = true;
});
afterEach(cleanup);

describe("choosing the first password after a setup key", () => {
  function show(user: { id: string } | null = { id: "u1" }) {
    const onDone = vi.fn();
    const onBusy = vi.fn();
    render(
      <AuthContext.Provider value={{ user } as unknown as AuthContextValue}>
        <ChoosePasswordScreen onDone={onDone} onBusy={onBusy} />
      </AuthContext.Provider>,
    );
    const fill = (password: string, confirmation: string) => {
      fireEvent.change(screen.getByLabelText("Password"), { target: { value: password } });
      fireEvent.change(screen.getByLabelText("Confirm password"), {
        target: { value: confirmation },
      });
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    };
    return { onDone, onBusy, fill };
  }

  it("sets the password once both match", async () => {
    const { onDone, onBusy, fill } = show();
    mocks.setPassword.mockResolvedValueOnce(undefined);
    fill("correct horse", "correct horse");
    await flush();
    expect(mocks.setPassword).toHaveBeenCalledWith("u1", "correct horse");
    expect(onDone).toHaveBeenCalled();
    expect(onBusy.mock.calls).toEqual([[true], [false]]);
  });

  it("says when the two don't match", () => {
    const { fill } = show();
    fill("one", "two");
    expect(said()).toContain("The passwords don't match.");
    expect(mocks.setPassword).not.toHaveBeenCalled();
  });

  it("says why the password wasn't set", async () => {
    const { onDone, fill } = show();
    mocks.setPassword.mockRejectedValueOnce(new Error("Too short."));
    fill("a", "a");
    await flush();
    expect(said()).toContain("Too short.");
    mocks.setPassword.mockRejectedValueOnce("x");
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await flush();
    expect(said()).toContain("Misty couldn't set that password.");
    expect(onDone).not.toHaveBeenCalled();
  });

  it("asks for a new setup key once the session has ended", () => {
    const { fill } = show(null);
    fill("a", "a");
    expect(said()).toContain("Your session ended. Use a new setup key to sign in again.");
  });
});

describe("moving to another server", () => {
  const logout = vi.fn(async () => undefined);
  const removeAccount = vi.fn(async () => undefined);
  const wrap = ({ children }: { children: ReactNode }) => (
    <AuthContext.Provider
      value={
        {
          user: { id: "u1" },
          accounts: [{ id: "u1" }, { id: "u2" }],
          logout,
          removeAccount,
        } as unknown as AuthContextValue
      }
    >
      {children}
    </AuthContext.Provider>
  );

  beforeEach(() => {
    logout.mockClear();
    removeAccount.mockClear();
  });

  it("signs every account out before leaving a server, then restarts", async () => {
    mocks.current = "https://old.test/v1";
    mocks.choice = { mode: "server", url: "https://old.test/v1" };
    mocks.probe.mockResolvedValueOnce(true);
    const { result } = renderHook(() => useServerSwitch(), { wrapper: wrap });
    await expect(result.current.switchTo("https://new.test/v1")).resolves.toBe(true);
    expect(logout).toHaveBeenCalled();
    expect(removeAccount).toHaveBeenCalledWith("u2");
    expect(removeAccount).not.toHaveBeenCalledWith("u1");
    expect(mocks.save).toHaveBeenCalledWith({ mode: "server", url: "https://new.test/v1" });
    expect(mocks.relaunch).toHaveBeenCalled();
  });

  it("stays put when the new server can't be reached", async () => {
    mocks.probe.mockResolvedValueOnce(false);
    const { result } = renderHook(() => useServerSwitch(), { wrapper: wrap });
    await expect(result.current.switchTo("https://new.test/v1")).resolves.toBe(false);
    expect(mocks.save).not.toHaveBeenCalled();
    mocks.probe.mockResolvedValueOnce(false);
    await expect(result.current.switchToMistyCloud()).rejects.toThrow(
      "Misty couldn't reach Misty Cloud.",
    );
  });

  it("chooses a first server without signing out or restarting", async () => {
    mocks.probe.mockResolvedValueOnce(true);
    const { result } = renderHook(() => useServerSwitch(), { wrapper: wrap });
    await result.current.switchToMistyCloud();
    expect(mocks.save).toHaveBeenCalledWith({ mode: "server", url: "https://cloud.test/v1" });
    expect(logout).not.toHaveBeenCalled();
    expect(mocks.relaunch).not.toHaveBeenCalled();
  });
});
