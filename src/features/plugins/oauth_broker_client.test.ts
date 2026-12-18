import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  DEFAULT_OAUTH_REDIRECT_URI,
  OAUTH_BROKER_PROVIDERS,
  buildGoogleWorkspaceScope,
  disconnectOAuthProvider,
  exchangeOAuthBrokerCode,
  generatePkcePair,
  getOAuthProviderStatus,
  listOAuthBrokerProviders,
  parseOAuthCallbackUrl,
  refreshOAuthBrokerToken,
  setByoProviderToken,
  startOAuthBrokerFlow,
} from "./oauth_broker_client";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  invoke: vi.fn(),
}));

vi.mock("@/api/client/request", () => ({ apiRequest: mocks.apiRequest }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));

beforeEach(() => {
  vi.clearAllMocks();
});

describe("oauth_broker_client", () => {
  it("lists all twelve OAuth broker providers from /oauth/providers and builds Google Workspace scopes", async () => {
    expect(OAUTH_BROKER_PROVIDERS).toEqual([
      "github",
      "gitlab",
      "bitbucket",
      "azure_devops",
      "gitea",
      "linear",
      "jira",
      "slack",
      "discord",
      "telegram",
      "lark",
      "google",
    ]);
    expect(buildGoogleWorkspaceScope(["calendar", "gmail_readonly"])).toBe(
      "openid email profile https://www.googleapis.com/auth/calendar.events https://www.googleapis.com/auth/gmail.readonly",
    );
    mocks.invoke.mockResolvedValueOnce({
      provider: "whatsapp",
      connected: true,
      mode: "byo",
      protection: "os-keyring",
    });
    await setByoProviderToken("whatsapp", "wa-token");
    expect(mocks.invoke).toHaveBeenCalledWith("ext_oauth_provider_set_token", {
      provider: "whatsapp",
      accessToken: "wa-token",
      refreshToken: null,
    });
    mocks.apiRequest.mockResolvedValueOnce({
      providers: [{ id: "github", name: "GitHub", configured: true }],
    });
    const rows = await listOAuthBrokerProviders();
    expect(mocks.apiRequest).toHaveBeenCalledWith("/oauth/providers", { signal: undefined });
    expect(rows[0].id).toBe("github");
  });

  it("generates a valid PKCE verifier/challenge pair and starts OAuth flow", async () => {
    const pkce = await generatePkcePair();
    expect(pkce.verifier.length).toBeGreaterThanOrEqual(43);
    expect(pkce.challenge.length).toBeGreaterThanOrEqual(43);
    expect(pkce.challenge).not.toContain("=");

    mocks.apiRequest.mockResolvedValueOnce({
      authorize_url: "https://github.com/login/oauth/authorize?state=abc",
      state: "abc",
      callback_url: "https://api.mistysys.com/oauth/providers/github/callback",
    });

    const started = await startOAuthBrokerFlow("github", {
      codeChallenge: pkce.challenge,
    });
    expect(started.state).toBe("abc");
    const [path, opts] = mocks.apiRequest.mock.calls[0];
    expect(path).toContain("/oauth/providers/github/start?");
    expect(path).toContain(encodeURIComponent(DEFAULT_OAUTH_REDIRECT_URI));
    expect(path).toContain(`code_challenge=${encodeURIComponent(pkce.challenge)}`);
    expect(opts.headers).toEqual({ Accept: "application/json" });
  });

  it("validates callback URL origin, state match, and error params", () => {
    expect(parseOAuthCallbackUrl("misty://oauth/callback?code=xyz&state=s1", "s1")).toEqual({
      code: "xyz",
      state: "s1",
    });
    expect(parseOAuthCallbackUrl("http://127.0.0.1:4321/cb?code=abc&state=s2", "s2")).toEqual({
      code: "abc",
      state: "s2",
    });

    expect(() => parseOAuthCallbackUrl("https://evil.example/cb?code=abc&state=s1", "s1")).toThrow(
      /Callback URL must use/,
    );
    expect(() =>
      parseOAuthCallbackUrl("misty://oauth/callback?code=abc&state=wrong", "s1"),
    ).toThrow(/state mismatch/i);
    expect(() =>
      parseOAuthCallbackUrl("misty://oauth/callback?error=access_denied&state=s1", "s1"),
    ).toThrow(/access_denied/);
  });

  it("exchanges and refreshes tokens through the broker and stores them in OS keyring", async () => {
    mocks.apiRequest.mockResolvedValueOnce({
      access_token: "tok-1",
      refresh_token: "ref-1",
      token_type: "Bearer",
      expires_in: 3600,
    });
    mocks.invoke.mockResolvedValueOnce({
      provider: "linear",
      connected: true,
      mode: "byo",
      protection: "os-keyring",
    });

    const exchanged = await exchangeOAuthBrokerCode("linear", {
      code: "code-123",
      codeVerifier: "ver-123",
    });
    expect(exchanged.status.connected).toBe(true);
    expect(mocks.invoke).toHaveBeenCalledWith("ext_oauth_provider_set_token", {
      provider: "linear",
      accessToken: "tok-1",
      refreshToken: "ref-1",
    });

    mocks.apiRequest.mockResolvedValueOnce({
      access_token: "tok-2",
      token_type: "Bearer",
    });
    mocks.invoke.mockResolvedValueOnce({
      provider: "linear",
      connected: true,
      mode: "byo",
      protection: "os-keyring",
    });

    await refreshOAuthBrokerToken("linear", { refreshToken: "ref-1" });
    expect(mocks.invoke).toHaveBeenLastCalledWith("ext_oauth_provider_set_token", {
      provider: "linear",
      accessToken: "tok-2",
      refreshToken: "ref-1",
    });

    mocks.invoke.mockResolvedValueOnce({ provider: "linear", connected: false });
    await getOAuthProviderStatus("linear");
    expect(mocks.invoke).toHaveBeenLastCalledWith("ext_oauth_provider_status", {
      provider: "linear",
    });

    mocks.invoke.mockResolvedValueOnce(undefined);
    await disconnectOAuthProvider("linear");
    expect(mocks.invoke).toHaveBeenLastCalledWith("ext_oauth_provider_disconnect", {
      provider: "linear",
    });
  });
});
