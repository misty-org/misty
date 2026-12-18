import { apiRequest } from "@/api/client/request";
import { invoke } from "@/native/invoke";

export const OAUTH_BROKER_PROVIDERS = [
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
] as const;

export type OAuthBrokerProviderId = (typeof OAUTH_BROKER_PROVIDERS)[number];

export const FORGE_OAUTH_PROVIDERS = [
  "github",
  "gitlab",
  "bitbucket",
  "azure_devops",
  "gitea",
  "linear",
  "jira",
] as const;

export const BOT_OAUTH_PROVIDERS = ["slack", "discord", "lark", "google"] as const;

export const BYO_CONNECTOR_PROVIDERS = ["telegram", "whatsapp", "teams"] as const;
export type ByoConnectorProviderId = (typeof BYO_CONNECTOR_PROVIDERS)[number] | "twilio";

export const OAUTH_BROKER_PROVIDER_LABELS: Record<OAuthBrokerProviderId, string> = {
  github: "GitHub",
  gitlab: "GitLab",
  bitbucket: "Bitbucket",
  azure_devops: "Azure DevOps",
  gitea: "Gitea",
  linear: "Linear",
  jira: "Jira",
  slack: "Slack",
  discord: "Discord",
  telegram: "Telegram",
  lark: "Lark",
  google: "Google Workspace",
};

export const OAUTH_BROKER_ENV_PREFIXES: Record<OAuthBrokerProviderId, string> = {
  github: "MISTY_OAUTH_GITHUB",
  gitlab: "MISTY_OAUTH_GITLAB",
  bitbucket: "MISTY_OAUTH_BITBUCKET",
  azure_devops: "MISTY_OAUTH_AZURE_DEVOPS",
  gitea: "MISTY_OAUTH_GITEA",
  linear: "MISTY_OAUTH_LINEAR",
  jira: "MISTY_OAUTH_JIRA",
  slack: "MISTY_OAUTH_SLACK",
  discord: "MISTY_OAUTH_DISCORD",
  telegram: "MISTY_OAUTH_TELEGRAM",
  lark: "MISTY_OAUTH_LARK",
  google: "MISTY_OAUTH_GOOGLE",
};

export const GOOGLE_WORKSPACE_SCOPE_GROUPS = {
  profile: {
    label: "Profile",
    description: "Email address and basic profile",
    scopes: ["openid", "email", "profile"] as const,
    required: true,
  },
  gmail_readonly: {
    label: "Gmail (read)",
    description: "Read incoming emails and threads",
    scopes: ["https://www.googleapis.com/auth/gmail.readonly"] as const,
    required: false,
  },
  gmail_compose: {
    label: "Gmail (drafts)",
    description: "Create draft replies without sending automatically",
    scopes: ["https://www.googleapis.com/auth/gmail.compose"] as const,
    required: false,
  },
  calendar: {
    label: "Calendar",
    description: "Read and manage calendar events",
    scopes: ["https://www.googleapis.com/auth/calendar.events"] as const,
    required: false,
  },
  drive_readonly: {
    label: "Drive (read)",
    description: "Read files shared with you",
    scopes: ["https://www.googleapis.com/auth/drive.readonly"] as const,
    required: false,
  },
} as const;

export type GoogleWorkspaceScopeGroupId = keyof typeof GOOGLE_WORKSPACE_SCOPE_GROUPS;

export const GOOGLE_WORKSPACE_CONNECTOR_SPEC = {
  id: "google_workspace",
  provider: "google" as const,
  allowedHosts: [
    "gmail.googleapis.com",
    "www.googleapis.com",
    "calendar.googleapis.com",
    "docs.googleapis.com",
  ] as const,
};

export function buildGoogleWorkspaceScope(
  selected: readonly GoogleWorkspaceScopeGroupId[],
): string {
  const scopes = new Set<string>(GOOGLE_WORKSPACE_SCOPE_GROUPS.profile.scopes);
  for (const id of selected) {
    const group = GOOGLE_WORKSPACE_SCOPE_GROUPS[id];
    if (!group) continue;
    for (const scope of group.scopes) scopes.add(scope);
  }
  return Array.from(scopes).join(" ");
}

export const DEFAULT_OAUTH_REDIRECT_URI = "misty://oauth/callback";
export const OAUTH_CALLBACK_EVENT = "misty:oauth-callback";

export interface OAuthCallbackEventDetail {
  url: string;
  code: string;
  state: string;
  error: string;
}

export interface OAuthBrokerProvider {
  id: string;
  name: string;
  envPrefix: string;
  authMode: string;
  configured: boolean;
  supportsPkce: boolean;
  singleUseRefresh: boolean;
  defaultScopes: string[];
  callbackUrl: string;
}

export interface OAuthBrokerStartResponse {
  authorize_url: string;
  state: string;
  callback_url: string;
}

export interface NormalizedOAuthToken {
  access_token: string;
  refresh_token?: string;
  token_type: string;
  expires_in?: number;
  scope?: string;
}

export interface OAuthKeyringStatus {
  provider: string;
  connected: boolean;
  mode: string;
  protection: string;
}

export interface OAuthExchangeResult {
  status: OAuthKeyringStatus;
  tokenType: string;
  expiresIn?: number;
  scope?: string;
}

function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

export async function generatePkcePair(): Promise<{ verifier: string; challenge: string }> {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  const verifier = base64UrlEncode(bytes);
  const encoded = new TextEncoder().encode(verifier);
  const digest = await crypto.subtle.digest("SHA-256", encoded);
  const challenge = base64UrlEncode(new Uint8Array(digest));
  return { verifier, challenge };
}

export async function listOAuthBrokerProviders(
  signal?: AbortSignal,
): Promise<OAuthBrokerProvider[]> {
  const res = await apiRequest<{ providers?: OAuthBrokerProvider[] }>("/oauth/providers", {
    signal,
  });
  return Array.isArray(res?.providers) ? res.providers : [];
}

export function startOAuthBrokerFlow(
  provider: OAuthBrokerProviderId,
  options: {
    redirectUri?: string;
    scope?: string;
    codeChallenge?: string;
  } = {},
): Promise<OAuthBrokerStartResponse> {
  const params = new URLSearchParams();
  params.set("redirect_uri", options.redirectUri ?? DEFAULT_OAUTH_REDIRECT_URI);
  if (options.scope?.trim()) params.set("scope", options.scope.trim());
  if (options.codeChallenge?.trim()) params.set("code_challenge", options.codeChallenge.trim());
  return apiRequest<OAuthBrokerStartResponse>(
    `/oauth/providers/${encodeURIComponent(provider)}/start?${params.toString()}`,
    {
      headers: { Accept: "application/json" },
    },
  );
}

export function parseOAuthCallbackUrl(
  rawUrl: string,
  expectedState: string,
): { code: string; state: string } {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl.trim());
  } catch {
    throw new Error("Invalid OAuth callback URL.");
  }
  const isMistyCallback = parsed.protocol === "misty:" && parsed.hostname === "oauth";
  const isLoopbackHttp =
    parsed.protocol === "http:" &&
    (parsed.hostname === "127.0.0.1" || parsed.hostname === "localhost");
  if (!isMistyCallback && !isLoopbackHttp) {
    throw new Error("Callback URL must use misty://oauth/callback or localhost.");
  }
  const state = parsed.searchParams.get("state")?.trim() ?? "";
  if (!state || state !== expectedState) {
    throw new Error("OAuth state mismatch. Restart the sign-in flow.");
  }
  const oauthError = parsed.searchParams.get("error")?.trim();
  if (oauthError) {
    throw new Error(`Authorization failed: ${oauthError}`);
  }
  const code = parsed.searchParams.get("code")?.trim() ?? "";
  if (!code) {
    throw new Error("Callback URL did not include an authorization code.");
  }
  return { code, state };
}

export async function exchangeOAuthBrokerCode(
  provider: OAuthBrokerProviderId,
  input: {
    code: string;
    redirectUri?: string;
    codeVerifier?: string;
  },
): Promise<OAuthExchangeResult> {
  const token = await apiRequest<NormalizedOAuthToken>(
    `/oauth/providers/${encodeURIComponent(provider)}/exchange`,
    {
      method: "POST",
      body: JSON.stringify({
        code: input.code.trim(),
        ...(input.redirectUri ? { redirect_uri: input.redirectUri } : {}),
        ...(input.codeVerifier ? { code_verifier: input.codeVerifier } : {}),
      }),
    },
  );
  if (!token?.access_token) {
    throw new Error("OAuth broker did not return an access token.");
  }
  const status = await invoke<OAuthKeyringStatus>("ext_oauth_provider_set_token", {
    provider,
    accessToken: token.access_token,
    refreshToken: token.refresh_token ?? null,
  });
  return {
    status,
    tokenType: token.token_type || "Bearer",
    expiresIn: token.expires_in,
    scope: token.scope,
  };
}

export async function refreshOAuthBrokerToken(
  provider: OAuthBrokerProviderId,
  input: {
    refreshToken: string;
    scope?: string;
  },
): Promise<OAuthExchangeResult> {
  const token = await apiRequest<NormalizedOAuthToken>(
    `/oauth/providers/${encodeURIComponent(provider)}/refresh`,
    {
      method: "POST",
      body: JSON.stringify({
        refresh_token: input.refreshToken.trim(),
        ...(input.scope?.trim() ? { scope: input.scope.trim() } : {}),
      }),
    },
  );
  if (!token?.access_token) {
    throw new Error("OAuth broker did not return a refreshed access token.");
  }
  const status = await invoke<OAuthKeyringStatus>("ext_oauth_provider_set_token", {
    provider,
    accessToken: token.access_token,
    refreshToken: token.refresh_token ?? input.refreshToken,
  });
  return {
    status,
    tokenType: token.token_type || "Bearer",
    expiresIn: token.expires_in,
    scope: token.scope,
  };
}

export function getOAuthProviderStatus(
  provider: OAuthBrokerProviderId,
): Promise<OAuthKeyringStatus> {
  return invoke<OAuthKeyringStatus>("ext_oauth_provider_status", { provider });
}

export function disconnectOAuthProvider(provider: OAuthBrokerProviderId): Promise<void> {
  return invoke<void>("ext_oauth_provider_disconnect", { provider });
}

export function setByoProviderToken(
  provider: string,
  accessToken: string,
  refreshToken?: string | null,
): Promise<OAuthKeyringStatus> {
  return invoke<OAuthKeyringStatus>("ext_oauth_provider_set_token", {
    provider,
    accessToken,
    refreshToken: refreshToken ?? null,
  });
}

export function getByoProviderStatus(provider: string): Promise<OAuthKeyringStatus> {
  return invoke<OAuthKeyringStatus>("ext_oauth_provider_status", { provider });
}

export function disconnectByoProvider(provider: string): Promise<void> {
  return invoke<void>("ext_oauth_provider_disconnect", { provider });
}
