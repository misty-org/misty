import { FilePenLine } from "lucide-react";
import { useId, useRef } from "react";
import { ComposerMenuNote, MenuItem } from "@misty/ui";
import {
  assertDraftOwner,
  currentDraftOwner,
  saveAndShowLocalDraft,
} from "@/features/agents/conversations/ask/draft_records";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { readThreadDraft } from "./prompt_stash";

// Save an independent text copy. Keep the current composer, stash, quotes,
// browser and attachments intact. Do not imply those references were saved.
export function SaveLocalDraftItem({
  accountId,
  spaceId,
  scope,
  prompt,
  hasExtras,
  reportError,
}: {
  accountId: string;
  spaceId: string;
  scope: string;
  prompt: string;
  hasExtras: boolean;
  reportError: (message: string) => void;
}) {
  const saving = useRef(false);
  const note = useId();
  const save = async () => {
    if (saving.current || !prompt.trim() || hasExtras) return;
    const owner = currentDraftOwner();
    const verify = () => {
      const store = useMistyStore.getState();
      if (
        owner.account !== accountId ||
        owner.spaceId !== spaceId ||
        store.accountId !== accountId ||
        readThreadDraft(store, scope) !== prompt
      )
        throw Error("Reopen the original draft before saving.");
    };
    saving.current = true;
    try {
      await saveAndShowLocalDraft(owner, prompt, verify);
    } catch (error) {
      try {
        assertDraftOwner(owner);
        verify();
      } catch {
        return;
      }
      reportError(error instanceof Error ? error.message : "Couldn’t save this draft.");
    } finally {
      saving.current = false;
    }
  };
  return (
    <>
      <MenuItem
        icon={FilePenLine}
        label="Save local draft"
        aria-describedby={note}
        disabled={!prompt.trim() || hasExtras}
        reason={!hasExtras && !prompt.trim() ? "Write a prompt first." : undefined}
        onSelect={() => void save()}
      />
      <ComposerMenuNote id={note}>
        {hasExtras
          ? "Local drafts save text only. Detach the browser and use Stash prompt to keep files and quotes."
          : "Saves an encrypted copy of the prompt text on this Mac."}
      </ComposerMenuNote>
    </>
  );
}
