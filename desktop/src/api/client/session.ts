interface APISessionProvider {
  isTransitioning: () => boolean;
  readGeneration: () => number;
  readToken: (path?: string) => Promise<string | null>;
  requestCredentials?: () => RequestCredentials;
  isSignedOut?: () => boolean;
  readAccountId?: () => string;
}

export const apiSessionInvalidEvent = "misty:account-session-invalid";

let provider: APISessionProvider = {
  isTransitioning: () => false,
  readGeneration: () => 0,
  readToken: async () => "",
};

export function configureAPISession(next: APISessionProvider): void {
  provider = next;
}

export function isAPISessionTransitioning(): boolean {
  return provider.isTransitioning();
}

export function readAPISessionGeneration(): number {
  return provider.readGeneration();
}

export function readAPIAuthToken(path?: string): Promise<string | null> {
  return provider.readToken(path);
}

export function readAPIAccountId(): string {
  return provider.readAccountId?.() ?? "";
}

export function isAPISignedOut(): boolean {
  return provider.isSignedOut?.() ?? false;
}

export function apiRequestCredentials(): RequestCredentials {
  return provider.requestCredentials?.() ?? "include";
}

export function notifyAPISessionInvalid(): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(apiSessionInvalidEvent));
}
