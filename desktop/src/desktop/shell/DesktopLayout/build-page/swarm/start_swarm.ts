import { create } from "zustand";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";

export interface SwarmStart {
  /** The chat that plans. */
  thread: BuildThread;
  /** Chats that join it from the start. */
  others: readonly BuildThread[];
  /** Opens the chat that plans, when it may not be on screen. */
  open?(thread: BuildThread): void;
}

export const useSwarmStart = create<{ start: SwarmStart | null }>(() => ({ start: null }));

export const openSwarmStart = (start: SwarmStart) => useSwarmStart.setState({ start });

// The coordinator's first message goes out in its own chat, as any message of its owner's does. It is kept until that
// chat is open, also when the window closes in between.
const firstMessages = createDeviceSettingMap<string>({
  scope: "shell.swarm-first-message.v1",
  normalize: (stored) => (typeof stored === "string" && stored ? stored : undefined),
});

export const useFirstMessage = firstMessages.useEntry;

export const keepFirstMessage = (conversation: string, text: string) =>
  firstMessages.set(conversation, text);

/** Takes the message, so that it goes out only once however many windows show the chat. */
export function takeFirstMessage(conversation: string): string | undefined {
  const text = firstMessages.get(conversation);
  if (text) firstMessages.set(conversation, undefined);
  return text;
}
