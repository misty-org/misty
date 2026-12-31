import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { APIRequestError } from "@/api/client/errors";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import { useServerChoice } from "@/api/deployment/serverChoice";
import type * as UiModule from "@misty-ui/desktop";

const mocks = vi.hoisted(() => ({
  lookup: vi.fn(),
  approve: vi.fn(),
  refuse: vi.fn(),
  notify: vi.fn(),
  listConfirmations: vi.fn(),
}));

vi.mock("./deviceSignInApi", () => ({
  deviceSignInAPI: { lookup: mocks.lookup, approve: mocks.approve, refuse: mocks.refuse },
}));
vi.mock("@/features/account/api/deviceTrust", () => ({
  deviceTrustAPI: { listConfirmations: mocks.listConfirmations },
}));
vi.mock("@/shared/lib/agentControlPort", () => ({
  checkBiometricAvailability: () => Promise.resolve({ available: true }),
  signDeviceRecordWithBiometrics: vi.fn(),
}));
vi.mock("@/features/account/devices/confirmThisDevice", () => ({ useThisDevice: vi.fn() }));
vi.mock("@/features/account/settings/AccountRecoverySection", () => ({
  AccountRecoverySection: () => null,
}));
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
}));

import { DeviceApprovalDialog } from "./DeviceApprovalDialog";
import { openDeviceApproval, useDeviceApprovalStore } from "./deviceApprovalStore";

const flush = async () => {
  for (let i = 0; i < 3; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};

function show() {
  render(<DeviceApprovalDialog />);
}

const device = {
  name: "Studio Mac",
  created_at: new Date().toISOString(),
  expires_at: new Date(Date.now() + 600000).toISOString(),
};

describe("signing in another device with its code", () => {
  beforeEach(() => {
    for (const fn of Object.values(mocks)) fn.mockReset();
    mocks.refuse.mockResolvedValue({});
    mocks.listConfirmations.mockResolvedValue([]);
    useUserStore
      .getState()
      .setMe({ id: "alice", username: "Alice", email: "alice@example.test", created_at: "" });
    useServerChoice.setState({
      choice: { mode: "server", url: "https://misty.example.test/v1" },
      loaded: true,
    });
    useDeviceApprovalStore.setState({ open: false, code: "", linked: false, request: 0 });
  });
  afterEach(() => {
    cleanup();
    useUserStore.getState().clear();
    useServerChoice.setState({ choice: null, loaded: false });
    vi.useRealTimers();
  });

  it("checks a typed code, shows the device and signs it in", async () => {
    show();
    act(() => openDeviceApproval());
    const field = screen.getByLabelText("Code") as HTMLInputElement;
    const next = screen.getByRole("button", { name: "Continue" }) as HTMLButtonElement;
    expect(next.disabled).toBe(true);
    fireEvent.change(field, { target: { value: "bcdf ghjk" } });
    expect(field.value).toBe("BCDF-GHJK");
    mocks.lookup.mockResolvedValueOnce(device);
    fireEvent.click(next);
    await flush();
    expect(mocks.lookup).toHaveBeenCalledWith("BCDF-GHJK", expect.any(AbortSignal));
    expect(screen.getByText("Sign in this device?")).toBeTruthy();
    expect(screen.getByText("Studio Mac")).toBeTruthy();
    expect(screen.getByText("alice@example.test")).toBeTruthy();
    expect(screen.getByText("misty.example.test")).toBeTruthy();
    expect(screen.getByText("Expires")).toBeTruthy();
    mocks.approve.mockResolvedValueOnce({});
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await flush();
    expect(mocks.approve).toHaveBeenCalledWith("BCDF-GHJK");
    expect(mocks.notify).toHaveBeenCalledWith({ message: "Studio Mac is signed in" });
    expect(useDeviceApprovalStore.getState().open).toBe(false);
    expect(useDeviceApprovalStore.getState().code).toBe("");
  });

  it("dismisses a pending approval on server change without making either decision", async () => {
    mocks.lookup.mockResolvedValue(device);
    show();
    act(() => openDeviceApproval("BCDFGHJK"));
    await flush();
    expect(screen.getByRole("button", { name: "Approve" })).toBeTruthy();
    act(() =>
      useServerChoice.setState({ choice: { mode: "server", url: "https://other.test/v1" } }),
    );
    expect(useDeviceApprovalStore.getState()).toMatchObject({ open: false, code: "" });
    expect(mocks.approve).not.toHaveBeenCalled();
    expect(mocks.refuse).not.toHaveBeenCalled();
  });

  it("aborts a pending lookup on account change and discards late results", async () => {
    let complete!: (value: unknown) => void;
    mocks.lookup.mockReturnValueOnce(
      new Promise((resolve) => {
        complete = resolve;
      }),
    );
    show();
    act(() => openDeviceApproval("BCDFGHJK"));
    const signal = mocks.lookup.mock.calls[0]![1] as AbortSignal;
    act(() =>
      useUserStore
        .getState()
        .setMe({ id: "other", username: "Other", email: "other@example.test", created_at: "" }),
    );
    expect(signal.aborted).toBe(true);
    await act(async () => complete(device));
    expect(screen.queryByText("Studio Mac")).toBeNull();
    expect(mocks.approve).not.toHaveBeenCalled();
  });

  it("expires an open review without submitting it", async () => {
    vi.useFakeTimers();
    mocks.lookup.mockResolvedValue({
      ...device,
      expires_at: new Date(Date.now() + 1000).toISOString(),
    });
    show();
    await act(async () => openDeviceApproval("BCDFGHJK"));
    expect(screen.getByRole("button", { name: "Approve" })).toBeTruthy();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1100);
    });
    expect(screen.queryByRole("button", { name: "Approve" })).toBeNull();
    expect(screen.getByText(/That code expired/)).toBeTruthy();
    expect(mocks.approve).not.toHaveBeenCalled();
  });

  it("never closes a newer review after an earlier approval returns", async () => {
    let complete!: () => void;
    mocks.lookup.mockResolvedValue(device);
    mocks.approve.mockReturnValueOnce(
      new Promise<void>((resolve) => {
        complete = resolve;
      }),
    );
    show();
    act(() => openDeviceApproval("BCDFGHJK"));
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    act(() => openDeviceApproval("WDJBMJHT"));
    await flush();
    await act(async () => complete());
    expect(useDeviceApprovalStore.getState()).toMatchObject({ open: true, code: "WDJB-MJHT" });
    expect(mocks.notify).not.toHaveBeenCalled();
  });

  it("looks a linked code up at once and refuses it on cancel", async () => {
    mocks.lookup.mockResolvedValueOnce({ ...device, name: "" });
    show();
    act(() => openDeviceApproval("BCDFGHJK"));
    await flush();
    expect(screen.getByText("Unnamed device")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(mocks.refuse).toHaveBeenCalledWith("BCDF-GHJK");
    expect(useDeviceApprovalStore.getState().open).toBe(false);
  });

  it("says a wrong code is wrong and an unreachable check can be tried again", async () => {
    show();
    act(() => openDeviceApproval());
    const field = () => screen.getByLabelText("Code");
    fireEvent.change(field(), { target: { value: "BCDFGHJK" } });
    mocks.lookup.mockRejectedValueOnce(new APIRequestError("gone", 404));
    fireEvent.submit(field().closest("form")!);
    await flush();
    expect(screen.getByText("That code is wrong or has expired.")).toBeTruthy();
    fireEvent.change(field(), { target: { value: "BCDFGHJL" } });
    expect(screen.queryByText("That code is wrong or has expired.")).toBeNull();
    mocks.lookup.mockRejectedValueOnce(new Error("offline"));
    fireEvent.submit(field().closest("form")!);
    await flush();
    expect(screen.getByText("The code couldn't be checked. Try again.")).toBeTruthy();
  });

  const phone = {
    id: "dc_1",
    target_device_id: "dev-phone",
    target_name: "Alice's phone",
    target_platform: "ios",
    state: "pending",
    created_at: new Date().toISOString(),
    expires_at: new Date(Date.now() + 600000).toISOString(),
  };

  it("takes the code of a device that waits to be confirmed", async () => {
    mocks.lookup.mockRejectedValueOnce(new APIRequestError("gone", 404));
    mocks.listConfirmations.mockResolvedValueOnce([phone]);
    show();
    act(() => openDeviceApproval());
    const field = screen.getByLabelText("Code") as HTMLInputElement;
    fireEvent.change(field, { target: { value: "a7k2m9xe" } });
    fireEvent.submit(field.closest("form")!);
    await flush();
    expect(screen.getByText("Confirm new device")).toBeTruthy();
    const code = screen.getByLabelText("8-character confirmation code") as HTMLInputElement;
    expect(code.value).toBe("A7K2-M9XE");
  });

  it("never confirms a device with a code from a link", async () => {
    mocks.lookup.mockRejectedValueOnce(new APIRequestError("gone", 404));
    mocks.listConfirmations.mockResolvedValue([phone]);
    show();
    act(() => openDeviceApproval("BCDFGHJK", { linked: true }));
    await flush();
    expect(screen.queryByText("Confirm new device")).toBeNull();
    expect(mocks.listConfirmations).not.toHaveBeenCalled();
    expect(screen.getByText("That code is wrong or has expired.")).toBeTruthy();
  });

  it("says when the device couldn't be signed in", async () => {
    mocks.lookup.mockResolvedValueOnce(device);
    show();
    act(() => openDeviceApproval("BCDF-GHJK"));
    await flush();
    mocks.approve.mockRejectedValueOnce(new Error("x"));
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await flush();
    expect(mocks.notify).toHaveBeenCalledWith({
      message: "The device couldn't be signed in. Try again.",
      tone: "error",
    });
    expect(screen.getByText("Sign in this device?")).toBeTruthy();
  });

  it("closes without refusing anything before a device was found", () => {
    show();
    act(() => openDeviceApproval());
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(mocks.refuse).not.toHaveBeenCalled();
    expect(useDeviceApprovalStore.getState().open).toBe(false);
  });
});
