import type { AiInvocationDeviceContext } from "@misty/work/runs/invocation_types";
import type { RunDeviceContext } from "./run_contexts";

const browserOnly = (capabilities: unknown) =>
  Array.isArray(capabilities) &&
  capabilities.length > 0 &&
  capabilities.every((item) => typeof item === "string" && item.startsWith("browser."));

export function openedTabs(
  tabs: unknown,
  deviceId: string,
  count: number,
): AiInvocationDeviceContext[] | null {
  if (!Array.isArray(tabs) || tabs.length !== count || !deviceId) return null;
  const seen = new Set<string>();
  const out: AiInvocationDeviceContext[] = [];
  for (const raw of tabs as Array<Record<string, unknown>>) {
    const ref = typeof raw?.opaque_ref === "string" ? raw.opaque_ref.trim() : "";
    const metadata = raw?.metadata as Record<string, string | number | boolean> | undefined;
    if (
      raw?.device_id !== deviceId ||
      raw.kind !== "browser_tab" ||
      !ref ||
      ref.length > 256 ||
      seen.has(ref) ||
      !raw.run_grant ||
      !browserOnly(raw.capabilities) ||
      metadata?.app_id !== "browser"
    )
      return null;
    seen.add(ref);
    out.push({
      deviceId,
      kind: "browser_tab",
      opaqueRef: ref,
      displayName: typeof raw.display_name === "string" ? raw.display_name : "",
      capabilities: raw.capabilities as string[],
      metadata,
      runGrant: raw.run_grant as RunDeviceContext["runGrant"],
    });
  }
  return out;
}
