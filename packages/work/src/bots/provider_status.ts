import type { HostProviderStatus } from "../host/host_types";

/**
 * The agents a Bot can run on. Misty can switch off only these agents' own shell and file tools, so
 * the Bot's computer refuses any other.
 */
export const BOT_PROVIDERS = [
  { id: "claude", name: "Claude Code" },
  { id: "codex", name: "Codex" },
] as const;

/** Agents a Bot could once be given, or that a computer still reports. */
const OTHER_NAMES: Readonly<Record<string, string>> = {
  grok: "Grok",
  gemini: "Gemini CLI",
  agy: "Antigravity",
  opencode: "OpenCode",
  cursor: "Cursor",
  kiro: "Kiro",
  pi: "Pi",
  copilot: "GitHub Copilot",
  fx: "fx",
  droid: "Droid",
  "qwen-code": "Qwen Code",
  kimi: "Kimi",
  goose: "Goose",
  codebuddy: "CodeBuddy",
  omp: "OMP",
  cline: "Cline",
  kilo: "Kilocode",
  devin: "Devin",
  hermes: "Hermes",
  aug: "Auggie",
  "mimo-code": "MiMo Code",
  dsh: "DeepSeek Harness",
  "qoder-cn": "Qoder CLI China",
  opencode2: "OpenCode 2",
};

export const providerName = (id: string): string =>
  BOT_PROVIDERS.find((provider) => provider.id === id)?.name ?? OTHER_NAMES[id] ?? id;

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
