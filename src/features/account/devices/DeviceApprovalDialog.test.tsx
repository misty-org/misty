import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { APIRequestError } from "@/api/client/errors";
import type * as UiModule from "@misty/ui";

const mocks = vi.hoisted(() => ({
  lookup: vi.fn(),
  approve: vi.fn(),
  refuse: vi.fn(),
  refresh: vi.fn(),
  notify: vi.fn(),
}));

vi.mock("./device_sign_in_api", () => ({
  deviceSignInAPI: { lookup: mocks.lookup, approve: mocks.approve, refuse: mocks.refuse },
  refreshSessions: mocks.refresh,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof UiModule>()),
  notify: mocks.notify,
}));

import { AuthContext } from "@/features/account/sessions/auth_state";
import type { AuthContextValue } from "@/features/account/sessions/auth_session";
import { DeviceApprovalDialog } from "./DeviceApprovalDialog";
import { openDeviceApproval, useDeviceApprovalStore } from "./device_approval_store";

const flush = async () => {
  for (let i = 0; i < 3; i++) await act(() => new Promise((resolve) => setTimeout(resolve, 0)));
};

function show() {
  render(
    <AuthContext.Provider value={{ user: { id: "u1" } } as unknown as AuthContextValue}>
      <DeviceApprovalDialog />
    </AuthContext.Provider>,
  );
}

const device = { name: "Studio Mac", created_at: "", expires_at: "" };

describe("signing in another device with its code", () => {
  beforeEach(() => {
    for (const fn of Object.values(mocks)) fn.mockReset();
    mocks.refuse.mockResolvedValue({});
    mocks.refresh.mockResolvedValue([]);
    useDeviceApprovalStore.setState({ open: false, code: "", request: 0 });
  });
  afterEach(cleanup);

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
    expect(mocks.lookup).toHaveBeenCalledWith("BCDF-GHJK");
    expect(screen.getByText("Sign in this device?")).toBeTruthy();
    expect(screen.getByText("Studio Mac")).toBeTruthy();
    mocks.approve.mockResolvedValueOnce({});
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await flush();
    expect(mocks.approve).toHaveBeenCalledWith("BCDF-GHJK");
    expect(mocks.notify).toHaveBeenCalledWith({ message: "Studio Mac is signed in" });
    expect(mocks.refresh).toHaveBeenCalledWith("u1");
    expect(useDeviceApprovalStore.getState().open).toBe(false);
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
