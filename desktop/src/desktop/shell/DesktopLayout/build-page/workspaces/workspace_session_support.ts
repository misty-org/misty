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

/** Whether Misty can hold this chat. An older Misty had agents it could only show in a terminal. */
export function supportsStructuredSession(
  session: WorkspaceSession,
  registrySession: AgentSession | undefined,
  paired: ReturnType<typeof parsePairedTarget>,
): boolean {
  if (paired) return false;
  const provider = registrySession?.provider || session.provider;
  if (provider && !hasChat(provider)) return false;
  return !session.target.startsWith("bridge-");
}
