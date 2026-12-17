// T3 Code SideThreadPane.tsx at 3230a8a3, MIT © 2026 T3 Tools Inc.
// The side composer replaces the main composer, so preserve its exact-prompt
// guard here. Never use the parent conversation as a fallback.
import { ExternalLink, Square } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import { IconButton, useConfirmDelete } from "@misty/ui";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { runningPromptId, stopThreadTurn } from "@/features/agents/channel-threads/thread_runner";
import { useThreadStore } from "@/features/agents/channel-threads/thread_store";
import { mayStopTurn } from "@/features/agents/channel-threads/turn_stopper";
import type { SideChatTarget } from "@/features/agents/conversations/view/side_chat_drafts";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";
import { openPanelThread, panelIdentity, panelThread } from "./panel_thread";

export function SideThreadActions({
  target,
  threadId,
}: {
  target: SideChatTarget;
  threadId: string;
}) {
  const { account, origin } = target;
  const shown = useWorkspaceViewShown();
  const channel = useThreadStore((state) => state.channels[origin.channelId]);
  const open = useSideThread((state) => state.open);
  const { confirm, dialog } = useConfirmDelete();
  const identity = panelIdentity();
  const current = useRef(false);
  useLayoutEffect(() => {
    current.current = shown && target.writable;
    return () => {
      current.current = false;
    };
  }, [shown, target.writable]);
  const valid = () => {
    if (
      useSideThread.getState().open !== open ||
      open?.kind !== "thread" ||
      open.threadId !== threadId ||
      open.conversationId !== origin.threadId
    )
      return;
    return panelThread(target, threadId, identity);
  };
  const row = shown && channel && threadId !== origin.threadId ? valid() : undefined;
  if (!row) return null;
  const place = { ...origin, threadId };
  const prompt = () => {
    const known = valid();
    if (!known || known.importing || known.imported) return;
    const local = runningPromptId(threadId);
    if (
      !mayStopTurn(account, known, !!local) ||
      (known.lease_user_id && known.lease_user_id !== account) ||
      (known.run_sender_user_id && known.run_sender_user_id !== account) ||
      (local && known.run_message_id && known.run_message_id !== local)
    )
      return;
    if (local) return local;
    if (known.run_sender_user_id === account) return known.run_message_id;
  };
  const promptId = target.writable && prompt();
  const branch = open?.kind === "thread" && !!open.frame;
  return (
    <>
      {promptId ? (
        <IconButton
          label={branch ? "Stop branch turn" : "Stop side chat turn"}
          onClick={() => {
            void confirm({
              title: "Stop this turn?",
              what: branch
                ? "Only the current turn in this branch will stop. Queued steps and other branches can still run."
                : "Only the current turn in this side chat will stop. Other turns and queued steps can still run.",
              confirmLabel: "Stop turn",
              onConfirm: async () => {
                if (!current.current || prompt() !== promptId)
                  throw Error(
                    "This turn changed. Reopen the side chat to check which turn is running.",
                  );
                stopThreadTurn(place, promptId);
              },
            });
          }}
        >
          <Square />
        </IconButton>
      ) : null}
      <IconButton
        label="Open in main view"
        onClick={() => {
          if (valid()) openPanelThread(place);
        }}
      >
        <ExternalLink />
      </IconButton>
      {dialog}
    </>
  );
}
