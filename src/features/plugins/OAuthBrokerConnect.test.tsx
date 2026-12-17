import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { OAuthBrokerConnect } from "./OAuthBrokerConnect";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  invoke: vi.fn(),
  openExternalLink: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({ apiRequest: mocks.apiRequest }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: mocks.openExternalLink,
}));

beforeEach(() => {
  vi.clearAllMocks();
});

afterEach(() => cleanup());

describe("OAuthBrokerConnect", () => {
  it("shows CLI / PAT fallback guidance when server OAuth is unconfigured", async () => {
    mocks.apiRequest.mockResolvedValueOnce({
      providers: [{ id: "jira", name: "Jira", configured: false, supportsPkce: true }],
    });
    mocks.invoke.mockResolvedValueOnce({
      provider: "jira",
      connected: false,
      mode: "none",
      protection: "os-keyring",
    });

    render(<OAuthBrokerConnect provider="jira" />);
    await waitFor(() => expect(screen.getByText(/MISTY_OAUTH_JIRA_\*/)).toBeTruthy());
    expect(screen.getByText("CLI / PAT fallback")).toBeTruthy();
  });

  it("completes the PKCE OAuth flow and stores the token in OS keyring", async () => {
    mocks.apiRequest
      .mockResolvedValueOnce({
        providers: [{ id: "github", name: "GitHub", configured: true, supportsPkce: true }],
      })
      .mockResolvedValueOnce({
        authorize_url: "https://github.com/login/oauth/authorize?state=st-1",
        state: "st-1",
        callback_url: "https://api.mistysys.com/oauth/providers/github/callback",
      })
      .mockResolvedValueOnce({
        access_token: "gho_secret",
        token_type: "Bearer",
      });

    mocks.invoke
      .mockResolvedValueOnce({
        provider: "github",
        connected: false,
        mode: "none",
        protection: "os-keyring",
      })
      .mockResolvedValueOnce({
        provider: "github",
        connected: true,
        mode: "byo",
        protection: "os-keyring",
      });

    const onConnected = vi.fn();
    render(<OAuthBrokerConnect provider="github" onConnected={onConnected} />);

    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Connect with GitHub" })).toBeTruthy(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Connect with GitHub" }));

    await waitFor(() => expect(mocks.openExternalLink).toHaveBeenCalled());
    fireEvent.change(screen.getByLabelText("GitHub callback URL"), {
      target: { value: "misty://oauth/callback?code=code-42&state=st-1" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Complete" }));

    await waitFor(() => expect(screen.getByText("Connected")).toBeTruthy());
    expect(onConnected).toHaveBeenCalled();
  });
});
