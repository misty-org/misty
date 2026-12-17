import { useContext, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Textarea,
  notify,
} from "@misty/ui";
import { isAPISessionTransitioning } from "@/api/client/session";
import {
  currentProfile,
  currentWindowId,
  spaceWindow,
  useProfileWindowStore,
  useSpaceWindowStore,
  useWorkspaceViewShown,
} from "@/features/app-windows";
import { agentAccountId, useAgentAccountId } from "@/features/agents/personal/agent_account";
import { SideChatAccess, sideScope } from "@/features/agents/conversations/view/side_chat_drafts";
import { useMistyDraftAttachments } from "@/features/agents/conversations/composer/draft_attachments";
import {
  maxMistyDraftAttachments,
  maxMistyTextBytes,
} from "@/features/agents/conversations/composer/misty_image_values";
import { useGlobalMistyAttachments } from "@/features/agents/conversations/composer/use_global_misty_attachments";
import {
  readTerminalSelection,
  TerminalDraftAccess,
  type TerminalSelection,
} from "./terminal_selection";

const report = (message: string) => {
  if (message) notify({ message, tone: "error" });
};

// Only the private agent chat's own tool panel provides a destination. Never
// route a shell selection through the global active chat or a human channel.
export function TerminalDraft({
  conversationId,
  children,
}: {
  conversationId: string;
  children: ReactNode;
}) {
  const target = useContext(SideChatAccess);
  const account = useAgentAccountId();
  const generation = useMistyDraftAttachments((s) => s.generation);
  const draftAccount = useMistyDraftAttachments((s) => s.accountId);
  const profile = useProfileWindowStore((s) => s.profile.id);
  const windowId = useProfileWindowStore((s) => s.windowId);
  const space = useSpaceWindowStore((s) => s.identity.spaceId);
  const shown = useWorkspaceViewShown();
  const [selection, setSelection] = useState<TerminalSelection>();
  const live = useRef("");
  const thread = target && sideScope(target);
  const scope =
    target?.single &&
    target.writable &&
    conversationId &&
    conversationId === target.origin.threadId &&
    account &&
    target.account === account &&
    draftAccount === account &&
    space &&
    space === target.origin.spaceId &&
    shown
      ? JSON.stringify([thread, generation, profile, windowId])
      : "";
  useLayoutEffect(() => {
    live.current = scope;
    setSelection(undefined);
    return () => {
      live.current = "";
    };
  }, [scope]);

  const owned = () =>
    !!scope &&
    !!target &&
    !isAPISessionTransitioning() &&
    agentAccountId() === account &&
    currentProfile().id === profile &&
    currentWindowId() === windowId &&
    spaceWindow().spaceId === space &&
    generation === useMistyDraftAttachments.getState().generation &&
    thread === sideScope(target);
  const { attachments, addFiles } = useGlobalMistyAttachments({
    sharedAccountId: account,
    activeConversationId: conversationId,
    newConversation: async () => conversationId,
    onError: report,
    canPrepare: owned,
  });

  const preview = (getTerminal: TerminalSelection["getTerminal"], raw: string) => {
    if (live.current !== scope || !owned()) return;
    if (raw.length > maxMistyTextBytes || new Blob([raw]).size > maxMistyTextBytes) {
      report("Select up to 1 MB of terminal output.");
      return;
    }
    const next = readTerminalSelection(getTerminal, raw);
    if (next) setSelection(next);
  };
  const attach = (file: File) => {
    if (!selection) return;
    setSelection(undefined);
    const terminal = selection.getTerminal();
    if (
      !owned() ||
      live.current !== scope ||
      terminal !== selection.owner ||
      (terminal.element &&
        (!terminal.element.isConnected || terminal.element.closest("[inert], [hidden]")))
    ) {
      report("Reopen the original terminal and select the text again.");
      return;
    }
    void addFiles([file]).catch(() => report("Could not attach the terminal selection."));
    if (terminal.getSelection() === selection.raw) terminal.clearSelection();
  };
  const restoreFocus = () => {
    if (!selection || !owned() || live.current !== scope) return;
    const terminal = selection.getTerminal();
    if (terminal !== selection.owner) return;
    const element = terminal.element;
    if (!element?.isConnected || element.closest('[inert], [hidden], [aria-hidden="true"]')) return;
    const doc = element.ownerDocument;
    if (!doc.activeElement || doc.activeElement === doc.body) terminal.focus();
  };

  return (
    <TerminalDraftAccess.Provider value={scope ? { scope, preview } : null}>
      {children}
      {scope && selection ? (
        <SelectionDialog
          selection={selection}
          full={attachments.length >= maxMistyDraftAttachments}
          attach={attach}
          close={() => setSelection(undefined)}
          restoreFocus={restoreFocus}
        />
      ) : null}
    </TerminalDraftAccess.Provider>
  );
}

function SelectionDialog({
  selection,
  full,
  attach,
  close,
  restoreFocus,
}: {
  selection: TerminalSelection;
  full: boolean;
  attach(file: File): void;
  close(): void;
  restoreFocus(): void;
}) {
  const [text, setText] = useState(selection.text);
  const error = full
    ? "Remove a file from this draft before adding another."
    : new Blob([text]).size > maxMistyTextBytes
      ? "Reduce the selection to 1 MB or less."
      : undefined;
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close();
      }}
    >
      <DialogContent
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          restoreFocus();
        }}
      >
        <DialogHeader>
          <DialogTitle>Add terminal selection to chat</DialogTitle>
          <DialogDescription>
            Remove any secrets before attaching. The text file stays on this device until you send
            the draft.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <Field label={selection.label} error={error}>
            <Textarea
              variant="code"
              className="max-h-64 overflow-y-auto"
              value={text}
              onChange={(event) => setText(event.target.value)}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button type="button" variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button
            type="button"
            variant="primary"
            disabled={Boolean(error) || !text.trim()}
            onClick={() => attach(new File([text], selection.filename, { type: "text/plain" }))}
          >
            Attach to draft
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
