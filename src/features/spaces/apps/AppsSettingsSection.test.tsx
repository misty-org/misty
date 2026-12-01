import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const notify = vi.fn();

vi.mock("@/native", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: (...args: unknown[]) => notify(...args),
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({ label, children }: { label: string; children: React.ReactNode }) => (
    <div>
      <span>{label}</span>
      {children}
    </div>
  ),
}));

import { AppsSettingsSection } from "./AppsSettingsSection";

beforeEach(() => {
  invoke.mockReset();
  notify.mockReset();
});

afterEach(cleanup);

describe("AppsSettingsSection", () => {
  it("asks before signing out of every app, then signs out", async () => {
    invoke.mockResolvedValue(undefined);
    render(<AppsSettingsSection />);
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    expect(await screen.findByText("Sign out of all apps?")).toBeTruthy();
    expect(invoke).not.toHaveBeenCalled();
    const confirm = screen.getAllByRole("button", { name: "Sign out" }).at(-1)!;
    fireEvent.click(confirm);
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({ message: "Signed out of all apps on this computer" }),
    );
    expect(invoke).toHaveBeenCalledWith("space_apps_sign_out");
    await waitFor(() => expect(screen.queryByText("Sign out of all apps?")).toBeNull());
  });

  it("keeps the question open and says why signing out failed", async () => {
    invoke.mockRejectedValue(new Error("keychain locked"));
    render(<AppsSettingsSection />);
    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    fireEvent.click((await screen.findAllByRole("button", { name: "Sign out" })).at(-1)!);
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({ message: "keychain locked", tone: "error" }),
    );
    expect(screen.getByText("Sign out of all apps?")).toBeTruthy();
  });

  it("makes apps ask again for the camera, microphone and location", async () => {
    invoke.mockResolvedValueOnce(undefined);
    render(<AppsSettingsSection />);
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    await waitFor(() =>
      expect(notify).toHaveBeenCalledWith({
        message: "Apps will ask again before using your camera, microphone or location",
      }),
    );
    expect(invoke).toHaveBeenCalledWith("space_apps_forget_permissions");
    invoke.mockRejectedValueOnce("denied");
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(notify).toHaveBeenCalledWith({ message: "denied", tone: "error" }));
  });
});
