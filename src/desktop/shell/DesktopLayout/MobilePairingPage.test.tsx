import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MobilePairingPage } from "./MobilePairingPage";

const mocks = vi.hoisted(() => ({
  openDeviceApproval: vi.fn(),
  start: vi.fn(),
  wait: vi.fn(),
  load: vi.fn(),
  signOut: vi.fn(),
  sessions: [
    {
      id: "ses_phone_1",
      name: "iPhone 16",
      client: "phone",
      platform: "ios",
      app_version: "0.1.0",
      second_factor: false,
      created_at: "2026-12-17T00:00:00Z",
      last_used_at: "2026-12-17T01:00:00Z",
      expires_at: "2027-01-17T00:00:00Z",
      current: false,
    },
  ],
}));

vi.mock("@/features/account", () => ({
  deviceCodePlaceholder: "XXXX-XXXX",
  formatDeviceCode: (raw: string) => {
    const clean = raw.toUpperCase().replace(/[^BCDFGHJKLMNPQRSTVWXZ]/g, "").slice(0, 8);
    return clean.length > 4 ? `${clean.slice(0, 4)}-${clean.slice(4)}` : clean;
  },
  isDeviceCode: (value: string) => /^[BCDFGHJKLMNPQRSTVWXZ]{4}-[BCDFGHJKLMNPQRSTVWXZ]{4}$/.test(value),
  openDeviceApproval: mocks.openDeviceApproval,
  deviceSignInAPI: {
    start: mocks.start,
    wait: mocks.wait,
  },
  useSessionsStore: (
    selector: (s: {
      sessions: typeof mocks.sessions;
      load: typeof mocks.load;
      signOut: typeof mocks.signOut;
    }) => unknown,
  ) =>
    selector({
      sessions: mocks.sessions,
      load: mocks.load,
      signOut: mocks.signOut,
    }),
}));

beforeEach(() => {
  vi.clearAllMocks();
  mocks.load.mockResolvedValue(mocks.sessions);
  mocks.signOut.mockResolvedValue(undefined);
  mocks.wait.mockReturnValue(new Promise(() => undefined));
  mocks.start.mockResolvedValue({
    id: "dsi_1",
    user_code: "BCDF-GHJK",
    verification_url: "misty://device?code=BCDF-GHJK",
    expires_in: 600,
  });
});

afterEach(() => cleanup());

describe("MobilePairingPage", () => {
  it("opens approval dialog for a valid XXXX-XXXX code", () => {
    render(<MobilePairingPage />);

    expect(screen.queryByText("Coming soon")).toBeNull();
    fireEvent.change(screen.getByLabelText("Pairing code"), { target: { value: "bcdfghjk" } });
    fireEvent.click(screen.getByRole("button", { name: "Approve code" }));

    expect(mocks.openDeviceApproval).toHaveBeenCalledWith("BCDF-GHJK");
  });

  it("generates a pairing QR code and revokes a paired phone session", async () => {
    render(<MobilePairingPage />);

    fireEvent.click(screen.getByRole("button", { name: "Generate pairing code" }));
    await waitFor(() => {
      expect(mocks.start).toHaveBeenCalledWith({ name: "Misty Mobile", client: "mobile" });
      expect(screen.getByText("BCDF-GHJK")).toBeTruthy();
      expect(screen.getByLabelText("Scan from Misty Mobile")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone 16" }));
    await waitFor(() => {
      expect(mocks.signOut).toHaveBeenCalledWith("ses_phone_1");
    });
  });
});
