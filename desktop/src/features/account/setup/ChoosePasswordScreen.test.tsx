import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  setPassword: vi.fn(),
  save: vi.fn(),
  current: "",
  choice: null as null | { mode: string; url?: string },
  tauri: true,
}));

vi.mock("@/features/account/sessions/account_password", () => ({
  accountSetFirstPassword: mocks.setPassword,
}));
vi.mock("@/api/deployment/server_choice", () => ({
  currentAPIBase: () => mocks.current,
  mistyCloudServer: () => "https://cloud.test/v1",
  saveServerChoice: mocks.save,
  useServerChoice: { getState: () => ({ choice: mocks.choice }) },
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => mocks.tauri }));

import { AuthContext } from "@/features/account/sessions/auth_state";
import type { AuthContextValue } from "@/features/account/sessions/auth_session";
import { ChoosePasswordScreen } from "./ChoosePasswordScreen";

const flush = () => act(() => new Promise((resolve) => setTimeout(resolve, 0)));

beforeEach(() => {
  for (const fn of [mocks.setPassword, mocks.save]) fn.mockReset();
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
    fill("correct horse", "correct mule");
    expect(screen.getByText("The passwords don't match.")).toBeTruthy();
    expect(mocks.setPassword).not.toHaveBeenCalled();
  });

  it("says why the password wasn't set", async () => {
    const { onDone, fill } = show();
    mocks.setPassword.mockRejectedValueOnce(new Error("Too short."));
    fill("correct horse", "correct horse");
    await flush();
    expect(screen.getByText("Too short.")).toBeTruthy();
    mocks.setPassword.mockRejectedValueOnce("x");
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await flush();
    expect(screen.getByText("Misty couldn't set that password.")).toBeTruthy();
    expect(onDone).not.toHaveBeenCalled();
  });

  it("asks for a new setup key once the session has ended", () => {
    const { fill } = show(null);
    fill("correct horse", "correct horse");
    expect(
      screen.getByText("Your session ended. Use a new setup key to sign in again."),
    ).toBeTruthy();
  });
});
