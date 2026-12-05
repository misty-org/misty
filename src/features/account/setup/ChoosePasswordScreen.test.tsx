import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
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

const said = () => mocks.notify.mock.calls.map(([notice]) => notice.message);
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
