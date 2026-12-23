import type { HostProviderStatus } from "../host/host_types";

/** The agents a Bot can run on, as its computer names them. */
export const BOT_PROVIDERS = [
  { id: "claude", name: "Claude Code" },
  { id: "codex", name: "Codex" },
  { id: "grok", name: "Grok" },
  { id: "gemini", name: "Gemini CLI" },
  { id: "opencode", name: "OpenCode" },
  { id: "cursor", name: "Cursor" },
  { id: "kiro", name: "Kiro" },
  { id: "pi", name: "Pi" },
] as const;

export const providerName = (id: string): string =>
  BOT_PROVIDERS.find((provider) => provider.id === id)?.name ?? id;

export interface ProviderState {
  label: string;
  tone?: "green" | "amber" | "red";
  /** The agent can't start until its owner does something on that computer. */
  blocked: boolean;
}

export function providerState(status: HostProviderStatus): ProviderState {
  if (!status.installed) return { label: "Not installed", tone: "red", blocked: true };
  switch (status.authState) {
    case "signed_in":
      return { label: "Signed in", tone: "green", blocked: false };
    case "signed_out":
      return { label: "Signed out", tone: "red", blocked: true };
    case "expired":
      return { label: "Sign-in expired", tone: "amber", blocked: true };
    default:
      return { label: "Unknown", blocked: false };
  }
}

/** Why a Bot's agent can't start on its computer, or null when it can. */
export function providerProblem(
  status: HostProviderStatus | null | undefined,
  provider: string,
  computer: string,
): string | null {
  if (!status || !providerState(status).blocked) return null;
  return status.setupHint || `Sign in to ${providerName(provider)} on ${computer} first.`;
}
