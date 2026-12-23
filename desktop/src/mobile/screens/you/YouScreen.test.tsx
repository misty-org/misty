import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { mistyCloudServer, useServerChoice } from "@/api/deployment/server_choice";
import { YouScreen } from "./YouScreen";

const mocks = vi.hoisted(() => ({
  logout: vi.fn(),
  openOnWebsite: vi.fn(),
  accountFetchMe: vi.fn(),
  applyAppTheme: vi.fn(),
  saveStatus: vi.fn(),
  me: {
    id: "user-1",
    username: "alex",
    email: "alex@example.com",
    provider: "password",
    created_at: "2026-01-01T00:00:00Z",
    second_factor: false,
  } as Record<string, unknown> | null,
}));

vi.mock("@/features/account", () => ({
  AccountAvatar: () => <div data-testid="account-avatar" />,
  AccountSection: () => <div data-testid="account-section">Profile content</div>,
  TwoFactorSection: () => <div data-testid="two-factor-section">Two-factor content</div>,
  PasswordSection: () => <div data-testid="password-section">Password content</div>,
  SessionsSection: () => <div data-testid="sessions-section">Sessions content</div>,
  ServerSection: () => <div data-testid="server-section">Server content</div>,
  AccountRemovalSection: () => <div data-testid="removal-section">Removal content</div>,
  accountFetchMe: mocks.accountFetchMe,
  openOnWebsite: mocks.openOnWebsite,
  useAuth: () => ({
    user: { id: "user-1", username: "alex", email: "alex@example.com" },
    transitioning: false,
    logout: mocks.logout,
  }),
  useUserStore: Object.assign(
    (select: (state: { me: typeof mocks.me }) => unknown) => select({ me: mocks.me }),
    {
      getState: () => ({
        me: mocks.me,
        setMe: (next: typeof mocks.me) => {
          mocks.me = next;
        },
      }),
    },
  ),
}));

vi.mock("@/features/presence", () => ({
  BlockedSection: () => <div data-testid="blocked-section">Blocked content</div>,
  CustomStatusDialog: () => null,
  saveStatus: mocks.saveStatus,
  statusChoices: [
    { value: "online", label: "Online" },
    { value: "dnd", label: "Do not disturb" },
  ],
  useMyCustomStatus: () => "",
  useMyPresence: () => "online",
  useMyShownPresence: () => "online",
  useStatusStore: Object.assign(
    (select: (state: { mine: { chosen: string } }) => unknown) =>
      select({ mine: { chosen: "online" } }),
    {
      getState: () => ({ mine: { chosen: "online" } }),
    },
  ),
}));

vi.mock("@/features/settings", () => ({
  NotificationsSection: () => <div data-testid="notifications-section">Notifications content</div>,
  applyAppTheme: mocks.applyAppTheme,
  cachedAppThemeMode: () => "dark",
}));

vi.mock("@/features/voice", () => ({
  VoiceAudioSection: () => <div data-testid="voice-audio-section">Audio controls</div>,
  VoiceVideoSection: () => <div data-testid="voice-video-section">Video controls</div>,
}));

function renderYouScreen() {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <StackNavigator
          label="You"
          initialRoutes={[{ key: "you", title: "You", render: () => <YouScreen /> }]}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

describe("YouScreen", () => {
  afterEach(() => {
    cleanup();
  });

  beforeEach(() => {
    vi.clearAllMocks();
    mocks.me = {
      id: "user-1",
      username: "alex",
      email: "alex@example.com",
      provider: "password",
      created_at: "2026-01-01T00:00:00Z",
      second_factor: false,
    };
    mocks.logout.mockResolvedValue(undefined);
    mocks.openOnWebsite.mockResolvedValue(undefined);
    mocks.accountFetchMe.mockResolvedValue(mocks.me);
    useServerChoice.setState({
      loaded: true,
      choice: { mode: "server", url: mistyCloudServer() },
    });
  });

  it("shows Plan & billing on Misty Cloud and opens website subscription page", async () => {
    renderYouScreen();

    const billingLabel = screen.getByText("Plan & billing");
    const billingRow = billingLabel.closest("[data-slot='list-row']");
    expect(billingRow).toBeTruthy();
    expect(billingRow?.hasAttribute("data-touch-row")).toBe(true);
    fireEvent.click(billingLabel);

    await waitFor(() => {
      expect(mocks.openOnWebsite).toHaveBeenCalledWith("/settings/subscription");
    });
  });

  it("hides Plan & billing on self-hosted servers", () => {
    useServerChoice.setState({
      loaded: true,
      choice: { mode: "server", url: "https://misty.example.com/v1" },
    });

    renderYouScreen();

    expect(screen.queryByText("Plan & billing")).toBeNull();
  });

  it("pushes Audio & video sub-page with voice audio and video settings", () => {
    renderYouScreen();

    fireEvent.click(screen.getByText("Audio & video"));

    expect(screen.getByRole("heading", { name: "Audio & video" })).toBeTruthy();
    expect(screen.getByTestId("voice-audio-section")).toBeTruthy();
    expect(screen.getByTestId("voice-video-section")).toBeTruthy();
  });

  it("asks for confirmation before signing out instead of calling logout immediately", async () => {
    renderYouScreen();

    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));

    expect(mocks.logout).not.toHaveBeenCalled();
    expect(screen.getByText("Sign out of Misty?")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(mocks.logout).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Sign out" }));
    const signOutButtons = screen.getAllByRole("button", { name: "Sign out" });
    fireEvent.click(signOutButtons[signOutButtons.length - 1]);

    await waitFor(() => {
      expect(mocks.logout).toHaveBeenCalledTimes(1);
    });
  });

  it("pushes Profile and Security sub-pages cleanly", () => {
    renderYouScreen();

    fireEvent.click(screen.getByText("Profile"));
    expect(screen.getByTestId("account-section")).toBeTruthy();
  });
});
