// Orca targets the exact worktree copy. In Misty, mint a local-only intent
// at the editor gesture and recheck ownership around each asynchronous step.
import { assertDraftOwner, currentDraftOwner, saveAndShowLocalDraft } from "@/features/agents";
import { currentWindowId } from "@/features/app-windows";
import { navigationKey } from "@/desktop/shell/DesktopLayout/shell_modes";
import {
  documentKey,
  normalizedText,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import { useFileTarget } from "./workspace_file_target";
import { readWorkspaceVersion, validRelative } from "./workspace_files";

const stale = "The workspace or file changed. Reopen this note on the latest text.";

export function beginWorkspaceReview(
  owner: EditorOwner,
  path: string,
  original: string,
  revision: string | undefined,
  text: string,
) {
  const target = currentDraftOwner();
  const source = useFileTarget.getState().source;
  const key = documentKey(owner, path);
  const draft = useWorkspaceDrafts.getState().drafts.get(key);
  const verify = () => {
    assertDraftOwner(target);
    if (
      !validRelative(path) ||
      !source ||
      source !== useFileTarget.getState().source ||
      source.account !== owner.account ||
      source.id !== owner.workspaceId ||
      source.viewId !== owner.viewId ||
      source.root !== owner.root ||
      source.scope !== owner.scope ||
      owner.account !== target.account ||
      owner.scope !==
        navigationKey(target.account, target.profile, currentWindowId(), target.spaceId) ||
      useWorkspaceDrafts.getState().drafts.get(key) !== draft ||
      draft?.external ||
      draft?.saving ||
      (draft && draft.original !== original) ||
      (draft?.text ?? normalizedText(original)) !== text
    )
      throw Error(stale);
  };
  verify();
  return async (prompt: string, current: () => boolean) => {
    const verifySource = () => {
      if (!current()) throw Error(stale);
      verify();
    };
    verifySource();
    const disk = await readWorkspaceVersion(owner, path).catch(() => undefined);
    verifySource();
    if (
      !disk ||
      disk.kind !== "text" ||
      disk.truncated ||
      disk.text !== original ||
      disk.revision !== revision
    ) {
      throw Error(stale);
    }
    // An independent encrypted record. The route contains only its opaque id.
    // Do not create a thread, choose an agent, or forward any launch action.
    await saveAndShowLocalDraft(target, prompt, verifySource);
  };
}
