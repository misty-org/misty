import { useCallback, useLayoutEffect, type RefObject } from "react";
import type { WorkspaceEntry } from "@misty/ui";
import type { EditorBlockId, EditorWorkspaceLayout } from "@/features/editor";
import { useChatDrafts } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_drafts";
import { useWorkspaceAgentLauncher } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_agent_launcher";
import { useWorkspaceConversation } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_conversation";
import {
  takeWaitingDraft,
  useWaitingDraft,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/work_draft";
import type { WorkspaceSession } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import { useEditorAgentPrompts } from "./use_editor_agent_prompts";
import { useEditorTools } from "./use_editor_tools";

/** The workspace's chats, and the blocks they open. The same chats as in Work. */
export function useEditorChat({
  scope,
  entry,
  account,
  sessionsKey,
  folder,
  linked,
  live,
  target,
  areas,
  shown,
  focused,
  showBlock,
  textareaRef,
}: {
  scope: string;
  entry: WorkspaceEntry;
  account: string;
  sessionsKey: string;
  folder: string | undefined;
  /** The same folder before it was opened. */
  linked: string | undefined;
  live: WorkspaceSession | undefined;
  target: string | undefined;
  areas: EditorWorkspaceLayout["areas"];
  shown: boolean;
  focused: boolean;
  showBlock(block: EditorBlockId): void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const launcher = useWorkspaceAgentLauncher(account, scope, entry.id, folder, entry.name, linked);
  const chats = useChatDrafts(sessionsKey, launcher.options[0]?.value, target);
  const waitingDraft = useWaitingDraft(scope, entry.id);
  const composing = Boolean(chats.current);
  const { setPrompt } = chats;
  useLayoutEffect(() => {
    if (waitingDraft === undefined || !composing || live || !shown) return;
    const text = takeWaitingDraft(scope, entry.id);
    if (text) setPrompt((before) => (before.trim() ? `${before}\n\n${text}` : text));
  }, [waitingDraft, composing, live, shown, setPrompt, scope, entry.id]);

  const { effectiveConversationId: conversationId } = useWorkspaceConversation(
    entry.id,
    live?.target,
    account || "local",
  );
  const toolHost = useEditorTools({ areas, conversationId, focused, showBlock });

  const prompts = useEditorAgentPrompts({
    scope,
    workspaceId: entry.id,
    showBlock,
    focusComposer: useCallback(() => {
      requestAnimationFrame(() => textareaRef.current?.focus());
    }, [textareaRef]),
  });
  return { launcher, chats, conversationId, toolHost, prompts };
}
