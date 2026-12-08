// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { revealInSystem } from "@/shared/platform/open_external_link";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { useFilesStore } from "@/features/agents/context-panel/files/files_store";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useChatFolder } from "@/features/agents/shared-folders/chat_folder";
import { resolveChatFileLink } from "./file_link_resolution";
import { notify } from "@misty/ui";

export function useReplyFolder(): string {
  const conversationId = useMistyStore((state) => state.activeConversationId);
  return useChatFolder(conversationId).folder;
}

export function openChatFilePath(rawPath: string, folder: string): void {
  void resolveChatFileLink(rawPath, folder).then((path) => {
    if (!path) return;
    void useFilesStore.getState().openFile(path);
    useSidePanel.getState().open("files");
  });
}

export function revealChatFilePath(rawPath: string, folder: string): void {
  void resolveChatFileLink(rawPath, folder).then((path) => {
    if (!path) {
      notify({ message: "Couldn't find that file. It may have moved.", tone: "error" });
      return;
    }
    revealInSystem(path).catch(() =>
      notify({ message: "Couldn't show that file.", tone: "error" }),
    );
  });
}

export function copyChatFilePath(rawPath: string, folder: string): void {
  void resolveChatFileLink(rawPath, folder).then((path) => {
    const value = path ?? rawPath;
    const link = value.startsWith("/") ? `file://${encodeURI(value)}` : value;
    void navigator.clipboard.writeText(link).then(
      () => notify({ message: "Path copied" }),
      () => notify({ message: "Couldn't copy the path.", tone: "error" }),
    );
  });
}
