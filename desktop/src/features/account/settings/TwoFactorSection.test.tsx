import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type * as UiModule from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({
  notify: vi.fn(),
  api: {
    startSecondFactor: vi.fn(),
    confirmSecondFactor: vi.fn(),
    removeSecondFactor: vi.fn(),
    regenerateBackupCodes: vi.fn(),
    sessions: vi.fn(async () => ({ sessions: [] })),
  },
}));

vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: mocks.api }));

import { useUserStore } from "@/features/account/sessions/useUserStore";
import { TwoFactorSection } from "./TwoFactorSection";

const codes = ["aaaa-1111", "bbbb-2222", "cccc-3333", "dddd-4444"];

const flush = async () => {
  for (let i = 0; i < 4; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};

function signedInWith(secondFactor: boolean) {
  useUserStore.setState({
    me: {
      id: "u1",
      username: "ana",
      email: "ana@misty.test",
      created_at: "2025-01-02T00:00:00Z",
      second_factor: secondFactor,
    },
  } as unknown as Parameters<typeof useUserStore.setState>[0]);
}

beforeEach(() => {
  Object.values(mocks.api).forEach((mock) => mock.mockClear());
  mocks.notify.mockClear();
});

afterEach(() => {
  cleanup();
  useUserStore.setState({ me: null } as unknown as Parameters<typeof useUserStore.setState>[0]);
});

describe("turning on two-factor", () => {
  it("prompts for current password re-entry, then shows the key to scan with Copy beside it", async () => {
    signedInWith(false);
    mocks.api.startSecondFactor.mockResolvedValue({
      secret: "JBSWY3DPEHPK3PXP",
      uri: "otpauth://totp/Misty:ana?secret=JBSWY3DPEHPK3PXP&issuer=Misty",
    });
    render(<TwoFactorSection />);
    expect(screen.queryByRole("button", { name: "Make new codes…" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Turn on…" }));
    const continueBtn = screen.getByRole("button", { name: "Continue" }) as HTMLButtonElement;
    expect(continueBtn.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Current password"), {
      target: { value: "my-secret-password" },
    });
    fireEvent.click(continueBtn);
    await flush();
    expect(mocks.api.startSecondFactor).toHaveBeenCalledWith("my-secret-password");
    expect(screen.getByRole("img", { name: "Scan with your authenticator app" })).toBeTruthy();
    expect(screen.getByText("JBSW Y3DP EHPK 3PXP")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy the key" })).toBeTruthy();
  });
});

describe("turning off two-factor", () => {
  it("requires both current password and 2FA code before removing two-factor", async () => {
    signedInWith(true);
    mocks.api.removeSecondFactor.mockResolvedValue(undefined);
    render(<TwoFactorSection />);
    fireEvent.click(screen.getByRole("button", { name: "Turn off…" }));
    const turnOff = screen.getByRole("button", { name: "Turn off" }) as HTMLButtonElement;
    expect(turnOff.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Current password"), {
      target: { value: "my-secret-password" },
    });
    expect(turnOff.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Code from your authenticator app, or a backup code"), {
      target: { value: "654321" },
    });
    expect(turnOff.disabled).toBe(false);
    fireEvent.click(turnOff);
    await flush();
    expect(mocks.api.removeSecondFactor).toHaveBeenCalledWith("654321", "my-secret-password");
  });
});

describe("new backup codes", () => {
  it("asks for a code, then shows the new codes once on a word grid with Copy", async () => {
    signedInWith(true);
    mocks.api.regenerateBackupCodes.mockResolvedValue({ backup_codes: codes });
    render(<TwoFactorSection />);
    fireEvent.click(screen.getByRole("button", { name: "Make new codes…" }));
    const make = screen.getByRole("button", { name: "Make codes" }) as HTMLButtonElement;
    expect(make.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Code from your authenticator app, or a backup code"), {
      target: { value: " 123456 " },
    });
    fireEvent.click(make);
    await flush();
    expect(mocks.api.regenerateBackupCodes).toHaveBeenCalledWith("123456");
    for (const code of codes) expect(screen.getByText(code)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy the codes" })).toBeTruthy();
    const done = screen.getByRole("button", { name: "Done" }) as HTMLButtonElement;
    expect(done.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText("I saved these codes somewhere safe"));
    expect(done.disabled).toBe(false);
    fireEvent.click(done);
    await flush();
    for (const code of codes) expect(screen.queryByText(code)).toBeNull();
  });

  it("says why when the code is wrong, and keeps the old codes", async () => {
    signedInWith(true);
    mocks.api.regenerateBackupCodes.mockRejectedValue(
      new Error("That code didn't work. Check it and try again."),
    );
    render(<TwoFactorSection />);
    fireEvent.click(screen.getByRole("button", { name: "Make new codes…" }));
    fireEvent.change(screen.getByLabelText("Code from your authenticator app, or a backup code"), {
      target: { value: "000000" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Make codes" }));
    await flush();
    expect(screen.getByText("That code didn't work. Check it and try again.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Copy the codes" })).toBeNull();
  });
});
