import { invoke } from "@/shared/platform/native_invoke";
import type { MistyWorkerRuntime } from "./misty_manifest";

export const ELEVATED_TRUST_WARNING =
  "Elevated Trust: This extension runs a native or Node.js worker outside the Wasmtime sandbox. Install only from publishers you trust.";

export const ESCALATION_WARNING =
  "Permission escalation: This update requests additional capabilities or a higher-trust worker runtime and requires your explicit re-approval.";

export function isElevatedTrustRelease(
  profile: string,
  workerRuntime?: MistyWorkerRuntime,
): boolean {
  if (workerRuntime === "node" || workerRuntime === "native") return true;
  if (profile === "trusted-worker" && workerRuntime === undefined) return true;
  return false;
}

export function canonicalConsentKey(
  profile: string,
  workerRuntime: MistyWorkerRuntime | undefined,
  capabilities: readonly string[],
): string {
  const normalizedCaps = Array.from(
    new Set(capabilities.map((c) => c.trim()).filter(Boolean)),
  ).sort();
  return JSON.stringify({
    profile: profile.trim(),
    workerRuntime: workerRuntime ?? null,
    capabilities: normalizedCaps,
  });
}

export async function grantExtensionConsent(args: {
  installId: string;
  executionProfile: string;
  workerRuntime?: MistyWorkerRuntime;
  capabilities: readonly string[];
}): Promise<void> {
  try {
    await invoke("ext_consent_grant", {
      installId: args.installId,
      executionProfile: args.executionProfile,
      workerRuntime: args.workerRuntime ?? null,
      capabilities: args.capabilities.map((kind) => ({ kind })),
    });
  } catch {
    // Browser-only unit tests or non-Tauri preview environments may not expose host IPC.
  }
}
