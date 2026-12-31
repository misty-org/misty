import { hasTauriInternals } from "@/shared/platform/tauri";
import { invoke } from "./invoke";

export interface ThreadForkRequest {
  sourceConversationId: string;
  targetConversationId: string;
  sourceEngine: string;
  targetEngine: string;
  sourceFolder: string;
  targetFolder: string;
  atRunId: string | null;
}

export interface ThreadForkResult {
  mode: "native_immediate" | "native_on_next_turn" | "seeded";
  nativeSessionId?: string;
  nativeTurnId?: string;
  nativeMessageId?: string;
  note?: string;
}

export interface ThreadForkCapabilities {
  hasNativeSession: boolean;
  supportsNativeFork: boolean;
  supportsCrossFolderNativeFork: boolean;
}

export async function threadForkCapabilities(
  conversationId: string,
  engine: string,
  folder: string,
): Promise<ThreadForkCapabilities> {
  const supportsNativeFork = engine === "claude" || engine === "codex";
  const supportsCrossFolderNativeFork = engine === "codex";
  if (!conversationId || !supportsNativeFork || !hasTauriInternals()) {
    return {
      hasNativeSession: false,
      supportsNativeFork,
      supportsCrossFolderNativeFork,
    };
  }
  return invoke<ThreadForkCapabilities>("thread_fork_capabilities", {
    conversationId,
    engine,
    folder,
  });
}

export async function threadForkPrepare(request: ThreadForkRequest): Promise<ThreadForkResult> {
  if (!hasTauriInternals()) {
    return {
      mode: "seeded",
      note: "Native session fork isn't available here; continuing from copied transcript history.",
    };
  }
  return invoke<ThreadForkResult>("thread_fork_prepare", { request });
}
