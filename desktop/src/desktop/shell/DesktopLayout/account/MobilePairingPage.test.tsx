import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { MobilePairingSection } from "./MobilePairingSection";

const mocks = vi.hoisted(() => ({
  openDeviceApproval: vi.fn(),
  pairStart: vi.fn(),
  pairStatus: vi.fn(),
  pairApprove: vi.fn(),
  pairRefuse: vi.fn(),
  signDeviceRecordWithBiometrics: vi.fn(),
  hasAgentControl: true,
  load: vi.fn(),
  loadHosts: vi.fn(),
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

vi.mock("@/shared/lib/agent_control_port", () => ({
  agentControlPort: {
    maybe: () =>
      mocks.hasAgentControl
        ? { signDeviceRecordWithBiometrics: mocks.signDeviceRecordWithBiometrics }
        : null,
  },
  signDeviceRecordWithBiometrics: mocks.signDeviceRecordWithBiometrics,
}));

vi.mock("@/features/account", () => ({
  deviceCodePlaceholder: "XXXX-XXXX",
  formatDeviceCode: (raw: string) => {
    const clean = raw
      .toUpperCase()
      .replace(/[^BCDFGHJKLMNPQRSTVWXZ]/g, "")
      .slice(0, 8);
    return clean.length > 4 ? `${clean.slice(0, 4)}-${clean.slice(4)}` : clean;
  },
  isDeviceCode: (value: string) =>
    /^[BCDFGHJKLMNPQRSTVWXZ]{4}-[BCDFGHJKLMNPQRSTVWXZ]{4}$/.test(value),
  openDeviceApproval: mocks.openDeviceApproval,
  pairVerificationDigits: () => "47",
  phonePairingAPI: {
    start: mocks.pairStart,
    status: mocks.pairStatus,
    approve: mocks.pairApprove,
    refuse: mocks.pairRefuse,
  },
  useUserStore: (selector: (s: { me: { id: string }; accountId: string }) => unknown) =>
    selector({ me: { id: "usr_1" }, accountId: "usr_1" }),
  useHostsStore: (selector: (s: { load: typeof mocks.loadHosts }) => unknown) =>
    selector({ load: mocks.loadHosts }),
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
  mocks.hasAgentControl = true;
  mocks.load.mockResolvedValue(mocks.sessions);
  mocks.loadHosts.mockResolvedValue(undefined);
  mocks.signOut.mockResolvedValue(undefined);
  mocks.pairStart.mockResolvedValue({
    id: "dp_1234567890abcdef",
    code: "ABCD-2345",
    pairing_url: "misty://pair?code=ABCD-2345",
    expires_in: 120,
    expires_at: new Date(Date.now() + 120_000).toISOString(),
  });
  mocks.pairStatus.mockResolvedValue({
    id: "dp_1234567890abcdef",
    state: "waiting",
    expires_at: new Date(Date.now() + 120_000).toISOString(),
  });
  mocks.signDeviceRecordWithBiometrics.mockResolvedValue({
    signature: "signed-confirm-jwt",
    signerDeviceId: "dev_mac_1",
    signerJkt: "jkt_mac_1",
    issuedAt: 1_700_000_000,
  });
  mocks.pairApprove.mockResolvedValue({ state: "approved", confirmed: true });
  mocks.pairRefuse.mockResolvedValue({ state: "refused" });
});

afterEach(() => cleanup());

describe("MobilePairingSection", () => {
  it("opens approval dialog for a valid XXXX-XXXX manual code", async () => {
    render(<MobilePairingSection />);

    fireEvent.change(screen.getByLabelText("Pairing code"), { target: { value: "bcdfghjk" } });
    fireEvent.click(screen.getByRole("button", { name: "Approve code" }));

    expect(mocks.openDeviceApproval).toHaveBeenCalledWith("BCDF-GHJK");
  });

  it("displays a QR pairing code automatically and revokes a paired phone session", async () => {
    render(<MobilePairingSection />);

    await waitFor(() => {
      expect(mocks.pairStart).toHaveBeenCalledTimes(1);
      expect(screen.getByText("ABCD-2345")).toBeTruthy();
      expect(screen.getByLabelText("Scan from Misty Mobile")).toBeTruthy();
    });

    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone 16" }));
    await waitFor(() => {
      expect(mocks.signOut).toHaveBeenCalledWith("ses_phone_1");
    });
  });

  it("shows two-digit verification and signs misty.device.confirm.v1 on approve", async () => {
    mocks.pairStatus.mockResolvedValue({
      id: "dp_1234567890abcdef",
      state: "claimed",
      expires_at: new Date(Date.now() + 120_000).toISOString(),
      claim: {
        confirmation_id: "dc_1234567890abcdef",
        target_device_id: "dev_00000001-0000-4000-8000-000000000000",
        target_name: "iPhone",
        target_platform: "ios",
        user_present_jkt: "up_jkt_1",
        background_jkt: "bg_jkt_1",
        claimed_at: new Date().toISOString(),
        claim_expires_at: new Date(Date.now() + 180_000).toISOString(),
      },
    });

    render(<MobilePairingSection />);
    await waitFor(() => {
      expect(screen.getByText("ABCD-2345")).toBeTruthy();
    });

    await waitFor(
      () => {
        expect(screen.getByText("Does your phone show this number?")).toBeTruthy();
        expect(screen.getByText("47")).toBeTruthy();
      },
      { timeout: 3_000 },
    );

    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await waitFor(() => {
      expect(mocks.signDeviceRecordWithBiometrics).toHaveBeenCalledWith(
        expect.objectContaining({
          accountId: "usr_1",
          domain: "misty.device.confirm.v1",
          requireBiometric: true,
        }),
      );
      expect(mocks.pairApprove).toHaveBeenCalledWith("dp_1234567890abcdef", {
        signed_note: "signed-confirm-jwt",
      });
      expect(screen.getByText("Phone approved and trusted")).toBeTruthy();
    });
  });
});
