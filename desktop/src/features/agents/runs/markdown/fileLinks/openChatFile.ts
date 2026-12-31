import { revealInSystem } from "@/shared/platform/openExternalLink";
import { openFileTool } from "@/features/agents/toolHost";
import { useChatId } from "@/features/agents/conversations/state/chatMessages";
import { useChatFolder } from "@/features/agents/shared-folders/chatFolder";
import { resolveChatFileLink } from "./fileLinkResolution";
import { notify } from "@misty-ui/desktop";

export function useReplyFolder(): string {
  return useChatFolder(useChatId()).folder;
}

export function openChatFilePath(rawPath: string, folder: string): void {
  void resolveChatFileLink(rawPath, folder).then((path) => {
    if (path) openFileTool(path);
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
