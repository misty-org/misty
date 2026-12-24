import { devicePlatform } from "@misty/ui";
import { hasChat } from "@misty/work/engines/engine_names";
import type { AgentSession } from "@/features/sessions";
import type { parsePairedTarget } from "./execution_host_terminal";
import type { WorkspaceSession } from "./workspace_session_view";

/** This computer, as a chat's device picker names it. */
export function localPlatformInfo(): {
  platform: ReturnType<typeof devicePlatform>;
  label: string;
} {
  const raw =
    typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "";
  const lower = raw.toLowerCase();
  if (lower.includes("mac")) return { platform: devicePlatform("macos"), label: "Mac" };
  if (lower.includes("win")) return { platform: devicePlatform("windows"), label: "Windows" };
  return { platform: devicePlatform("linux"), label: "Linux" };
}

/** Whether a session speaks in structured turns, or only lives in its terminal. */
export function supportsStructuredSession(
  session: WorkspaceSession,
  registrySession: AgentSession | undefined,
  paired: ReturnType<typeof parsePairedTarget>,
): boolean {
  if (session.kind !== "agent") return false;
  if (paired) return false;
  const provider = registrySession?.provider || session.provider;
  if (provider && !hasChat(provider)) return false;
  if (session.target.startsWith("bridge-")) return false;
  if (
    session.mode === "terminal" &&
    registrySession &&
    registrySession.bindings.length > 0 &&
    registrySession.bindings.every((b) => b.kind === "terminal_pty") &&
    !registrySession.provider
  ) {
    return false;
  }
  return true;
}
