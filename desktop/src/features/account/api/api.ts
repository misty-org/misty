import { cachedRequest } from "@/api/cache/cachedRequest";
import { httpRequest } from "@/api/client/http";
import {
  notifyAPISessionInvalid,
  readAPIAuthToken,
  readAPISessionGeneration,
} from "@/api/client/session";
import { resolveAPIBase } from "@/api/deployment/api";
import { desktopOs } from "@/shared/platform/desktopOs";
import { addRequestCorrelation } from "@/shared/platform/requestCorrelation";
import type { OwnerCodeAccount, ServerCapabilities } from "@misty/work/account/serverInfo";
import { readAvatarDecoration, type AvatarDecoration } from "@/shared/lib/avatarDecoration";
import { useUserStore } from "@/features/account/sessions/useUserStore";
import type {
  AccountDeviceRow,
  AccountMeResponse,
  AccountSessionRow,
  LoginResponse,
  ServerAlert,
  SetupKeyResponse,
} from "./accountTypes";
import {
  AccountAPIError,
  errorMessage,
  parseResponse,
  recordAccountAPIDebugEvent,
} from "./responses";

export { AccountAPIError, isAccountUnauthorizedError, SecondFactorRequired } from "./responses";
type AccountMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
export const accountAPI = {
  serverCapabilities,
  googleAvailable: async () => ({
    enabled: (await serverCapabilities()).google_sign_in !== false,
  }),
  beginGoogle: (reauthenticate = false, signal?: AbortSignal) =>
    requestJson<{ url: string; flow_token: string; expires_in: number }>(
      "POST",
      "/auth/google",
      { reauthenticate },
      signal,
    ),
  completeGoogle: (flowToken: string, signal?: AbortSignal, completionCode?: string) =>
    requestJson<
      LoginResponse | { status: "pending" | "confirm" } | { reauthentication_token: string }
    >(
      "POST",
      "/auth/google/complete",
      completionCode
        ? { flow_token: flowToken, completion_code: completionCode }
        : { flow_token: flowToken },
      signal,
    ),
  signIn: (email: string, password: string) =>
    requestJson<LoginResponse>("POST", "/login", {
      email,
      password,
    }),
  authProviders: () =>
    requestJson<{ email_code?: boolean; github?: boolean; apple?: boolean }>(
      "GET",
      "/auth/providers",
    ),
  beginOAuthProvider: (provider: "github" | "apple", signal?: AbortSignal) =>
    requestJson<{ url: string; flow_token: string; expires_in: number }>(
      "POST",
      `/auth/${provider}`,
      {},
      signal,
    ),
  completeOAuthProvider: (
    provider: "github" | "apple",
    flowToken: string,
    signal?: AbortSignal,
    completionCode?: string,
  ) =>
    requestJson<LoginResponse | { status: "pending" | "confirm" }>(
      "POST",
      `/auth/${provider}/complete`,
      completionCode
        ? { flow_token: flowToken, completion_code: completionCode }
        : { flow_token: flowToken },
      signal,
    ),
  startEmailCode: (email: string) =>
    requestJson<{ sent?: boolean }>("POST", "/auth/email-code/start", { email }),
  verifyEmailCode: (email: string, code: string) =>
    requestJson<LoginResponse>("POST", "/auth/email-code/verify", { email, code }),
  confirmationStatus: (email: string, password: string) =>
    requestJson<{ status: "confirm_email" | "confirmed" }>("POST", "/login", {
      email,
      password,
      waiting: true,
    }),
  register: (body: unknown) =>
    requestJson<LoginResponse | { status: "confirm_email" }>("POST", "/register", body),
  /** Makes the account that owns a server nobody owns yet, with the code the server gave once. */
  claimWithOwnerCode: (account: OwnerCodeAccount) =>
    requestJson<LoginResponse>("POST", "/auth/owner-code", account),
  answerSecondFactor: (challenge: string, code: string) =>
    requestJson<LoginResponse>("POST", "/auth/second-factor", { challenge, code }),
  startSecondFactor: (password?: string) =>
    requestJson<{ secret: string; uri: string }>(
      "POST",
      "/me/second-factor",
      password !== undefined ? { password } : undefined,
    ),
  confirmSecondFactor: (code: string) =>
    requestJson<{ backup_codes: string[]; signed_out?: number }>(
      "POST",
      "/me/second-factor/confirm",
      { code },
    ),
  removeSecondFactor: (code: string, password?: string) =>
    requestJson<unknown>("DELETE", "/me/second-factor", {
      code,
      ...(password !== undefined ? { password } : {}),
    }),
  regenerateBackupCodes: (code: string) =>
    requestJson<{ backup_codes: string[] }>("POST", "/me/second-factor/backup-codes", { code }),
  sessions: () => requestJson<{ sessions: AccountSessionRow[] }>("GET", "/me/sessions"),
  devices: () => requestJson<{ devices: AccountDeviceRow[] }>("GET", "/me/devices"),
  makeMainDevice: (id: string) =>
    requestJson<AccountDeviceRow>("PUT", `/me/devices/${encodeURIComponent(id)}/main`),
  renameDevice: (id: string, name: string) =>
    requestJson<AccountDeviceRow>("PATCH", `/me/devices/${encodeURIComponent(id)}`, { name }),
  notificationPreferences: () =>
    requestJson<{
      default?: Record<string, boolean>;
      hosts?: Record<string, Record<string, boolean>>;
      preferences?: {
        host_device_id: string;
        severities: Record<string, boolean>;
        updated_at?: string;
      }[];
    }>("GET", "/me/notification-preferences"),
  saveNotificationPreferences: (hostDeviceId: string, severities: Record<string, boolean>) =>
    requestJson<{
      host_device_id: string;
      severities: Record<string, boolean>;
      updated_at?: string;
    }>("PUT", "/me/notification-preferences", { host_device_id: hostDeviceId, severities }),
  deleteNotificationPreferences: (hostDeviceId: string) =>
    requestJson<void>(
      "DELETE",
      `/me/notification-preferences?host_device_id=${encodeURIComponent(hostDeviceId)}`,
    ),
  signOutSession: (id: string) =>
    requestJson<unknown>("DELETE", `/me/sessions/${encodeURIComponent(id)}`),
  signOutOtherSessions: () =>
    requestJson<{ signed_out: number }>("POST", "/me/sessions/sign-out-others"),
  redeemSetupKey: (setupKey: string) =>
    requestJson<SetupKeyResponse>("POST", "/setup-keys/redeem", { setup_key: setupKey }),
  changePassword: (currentPassword: string, newPassword: string, resetToken?: string) =>
    requestJson<{ status: string }>("PUT", "/me/password", {
      current_password: currentPassword,
      new_password: newPassword,
      ...(resetToken ? { reset_token: resetToken } : {}),
    }),
  serverAlerts: () => requestJson<{ alerts: ServerAlert[] }>("GET", "/server/alerts"),
  logout: () =>
    requestJson<{
      status?: string;
    }>("POST", "/logout"),
  me: () => requestJson<AccountMeResponse>("GET", "/me"),
  meCached: (onCached: (me: AccountMeResponse) => void) =>
    cachedRequest<AccountMeResponse>("/me", {
      onCached,
      init: { headers: clientHeaders() },
    }),
  updateUsername: (username: string) =>
    requestJson<{ username: string }>("PUT", "/me/username", { username }),
  updateProfile: (patch: {
    display_name?: string;
    about_me?: string;
    pronouns?: string;
    share_activity?: boolean;
  }) =>
    requestJson<{
      display_name: string;
      about_me: string;
      pronouns: string;
      share_activity: boolean;
    }>("PUT", "/me/profile", patch),
  setActivity: (activity: "" | "In a call" | "Working in Build") =>
    requestJson<{ activity: string }>("PUT", "/me/activity", { activity }),
  getPersonNote: (userId: string) =>
    requestJson<{ user_id: string; note: string }>(
      "GET",
      `/me/person-notes/${encodeURIComponent(userId)}`,
    ).then((res) => res.note ?? ""),
  setPersonNote: (userId: string, note: string) =>
    requestJson<{ user_id: string; note: string }>(
      "PUT",
      `/me/person-notes/${encodeURIComponent(userId)}`,
      { note },
    ).then((res) => res.note ?? ""),
  updateBuddyName: (buddyName: string) =>
    requestJson<{ buddy_name: string }>("PUT", "/me/buddy-name", { buddy_name: buddyName }),
  avatar: async (version?: number) => {
    const response = await accountAvatarRequest("GET", undefined, "/me/avatar", version);
    return response.blob();
  },
  uploadAvatar: async (png: Blob) => {
    const response = await accountAvatarRequest("PUT", png);
    return (await response.json()) as { avatar_version: number };
  },
  removeAvatar: async () => {
    const response = await accountAvatarRequest("DELETE");
    return (await response.json()) as { avatar_version: number };
  },
  setAvatarDecoration: async (decoration: AvatarDecoration) => {
    const result = await requestJson<{ avatar_decoration?: AvatarDecoration }>(
      "PUT",
      "/me/avatar/decoration",
      decoration,
    );
    const avatar_decoration = readAvatarDecoration(result?.avatar_decoration);
    useUserStore.getState().patchMe({ avatar_decoration });
    return avatar_decoration;
  },
  banner: async () => {
    const response = await accountAvatarRequest("GET", undefined, "/me/banner");
    return response.blob();
  },
  uploadBanner: async (png: Blob) => {
    const response = await accountAvatarRequest("PUT", png, "/me/banner");
    return (await response.json()) as { banner_version: number };
  },
  removeBanner: async () => {
    const response = await accountAvatarRequest("DELETE", undefined, "/me/banner");
    return (await response.json()) as { banner_version: number };
  },
  resolveBase: resolveAPIBase,
};
function serverCapabilities(): Promise<ServerCapabilities> {
  return requestJson<ServerCapabilities>("GET", "/server/capabilities");
}
async function requestJson<T>(
  method: AccountMethod,
  path: string,
  body?: unknown,
  signal?: AbortSignal,
): Promise<T> {
  const accountGeneration = readAPISessionGeneration();
  const apiBase = await resolveRequiredAccountAPIBase();
  assertAccountGeneration(accountGeneration);
  const url = `${apiBase}${path}`;
  try {
    const token = shouldAttachAuthToken(path) ? await readAPIAuthToken() : null;
    assertAccountGeneration(accountGeneration);
    const headers = addRequestCorrelation(requestHeaders(body, token) ?? new Headers());
    const response = await httpRequest(url, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      credentials: "include",
      signal,
    });
    assertAccountGeneration(accountGeneration);
    if (response.status === 401 && shouldAttachAuthToken(path) && !token) {
      notifyAPISessionInvalid();
    }
    const result = await parseResponse<T>(response, method, path, url);
    assertAccountGeneration(accountGeneration);
    return result;
  } catch (error) {
    if (error instanceof AccountAPIError || error instanceof AccountSessionChangedError)
      throw error;
    const message = apiBase
      ? `Could not reach Misty server at ${apiBase}. ${errorMessage(error)}`
      : `Missing Misty API base URL for ${method} ${path}.`;
    recordAccountAPIDebugEvent({
      level: "error",
      scope: "account-api",
      message,
      detail: `${method} ${url}`,
    });
    throw new Error(message);
  }
}
/** Asks with the session that is being signed in, which the rest of the app may not use yet. */
export const signingInRequest = <T>(path: string, init: RequestInit = {}): Promise<T> =>
  requestJson<T>(
    (init.method ?? "GET") as AccountMethod,
    path,
    typeof init.body === "string" ? JSON.parse(init.body) : undefined,
  );
async function accountAvatarRequest(
  method: "GET" | "PUT" | "DELETE",
  png?: Blob,
  path: "/me/avatar" | "/me/banner" = "/me/avatar",
  version?: number,
): Promise<Response> {
  const accountGeneration = readAPISessionGeneration();
  const apiBase = await resolveRequiredAccountAPIBase();
  assertAccountGeneration(accountGeneration);
  const token = await readAPIAuthToken();
  assertAccountGeneration(accountGeneration);
  const headers = addRequestCorrelation(requestHeaders(undefined, token) ?? new Headers());
  if (png) headers.set("Content-Type", "image/png");
  const response = await httpRequest(`${apiBase}${path}${version ? `?v=${version}` : ""}`, {
    method,
    headers,
    body: png,
    credentials: "include",
  });
  assertAccountGeneration(accountGeneration);
  if (!response.ok) {
    const message = (await response.text()).trim();
    assertAccountGeneration(accountGeneration);
    throw new AccountAPIError(
      message || `Profile image request failed (${response.status}).`,
      response.status,
    );
  }
  return response;
}
function assertAccountGeneration(expected: number): void {
  if (readAPISessionGeneration() !== expected) throw new AccountSessionChangedError();
}
function clientHeaders(): Headers {
  const headers = new Headers();
  headers.set("X-Misty-Platform", desktopOs());
  headers.set(
    "X-Misty-Release-Channel",
    import.meta.env.VITE_RELEASE_CHANNEL?.trim() ||
      (import.meta.env.DEV ? "development" : "production"),
  );
  return headers;
}
function requestHeaders(body: unknown, token: string | null): Headers | undefined {
  if (body === undefined && !token) return undefined;
  const headers = clientHeaders();
  if (body !== undefined) headers.set("Content-Type", "application/json");
  if (token) headers.set("Authorization", `Bearer ${token}`);
  return headers;
}
function shouldAttachAuthToken(path: string): boolean {
  return ![
    "/login",
    "/register",
    "/setup-keys/redeem",
    "/auth/google",
    "/auth/google/complete",
    "/auth/github",
    "/auth/github/complete",
    "/auth/apple",
    "/auth/apple/complete",
    "/auth/providers",
    "/auth/email-code/start",
    "/auth/email-code/verify",
    "/auth/owner-code",
    "/auth/second-factor",
    "/server/capabilities",
    "/logout",
  ].includes(path);
}
async function resolveRequiredAccountAPIBase(): Promise<string> {
  const base = await resolveAPIBase();
  if (!base) throw new Error("Misty server URL is not configured.");
  return base;
}
class AccountSessionChangedError extends Error {
  name = "AccountSessionChangedError";
  constructor() {
    super("The active Misty account changed before this request finished. Please try again.");
  }
}
