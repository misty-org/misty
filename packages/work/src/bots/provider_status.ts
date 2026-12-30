import { ENGINE_NAMES, engineName } from "../engines/engine_names";
import type { HostProviderStatus } from "../host/host_types";

/**
 * The agents a Bot can run on. Misty can switch off only these agents' own shell and file tools, so
 * the Bot's computer refuses any other.
 */
export const BOT_PROVIDERS = [
  { id: "claude", name: ENGINE_NAMES.claude },
  { id: "codex", name: ENGINE_NAMES.codex },
] as const;

export const providerName = (id: string): string =>
  BOT_PROVIDERS.find((provider) => provider.id === id)?.name ?? engineName(id);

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
