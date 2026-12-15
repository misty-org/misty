import { spaceChatPath } from "@/features/spaces/chat/chat_route";
import { notify } from "@misty/ui";

export interface ThreadLinkInput {
  spaceId: string;
  channelId: string;
  threadId: string;
  origin?: string;
}

export interface PromptLinkInput {
  spaceId: string;
  channelId?: string;
  prompt: string;
  origin?: string;
}

function defaultOrigin(explicit?: string): string {
  if (explicit) return explicit.replace(/\/$/, "");
  if (
    typeof window !== "undefined" &&
    window.location?.origin &&
    window.location.origin !== "null"
  ) {
    return window.location.origin.replace(/\/$/, "");
  }
  return "https://app.misty.local";
}

export function buildThreadLink(input: ThreadLinkInput): string {
  const base = defaultOrigin(input.origin);
  return (
    base +
    spaceChatPath(
      input.spaceId,
      new URLSearchParams({ conversation: input.channelId, thread: input.threadId }),
    )
  );
}

export function buildPromptLink(input: PromptLinkInput): string {
  const base = defaultOrigin(input.origin);
  const params = new URLSearchParams({ prompt: input.prompt });
  if (input.channelId) {
    params.set("conversation", input.channelId);
    return base + spaceChatPath(input.spaceId, params);
  }
  return `${base}/spaces/${encodeURIComponent(input.spaceId)}/ai?${params}`;
}

export async function copyShareLink(url: string, label = "Link"): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(url);
    notify({ message: `${label} copied to clipboard.` });
    return true;
  } catch {
    notify({ message: `Couldn't copy ${label.toLowerCase()}.`, tone: "error" });
    return false;
  }
}
