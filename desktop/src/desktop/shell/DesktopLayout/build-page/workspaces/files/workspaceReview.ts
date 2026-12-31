// Target the exact worktree copy. In Misty, mint a local-only intent at the editor gesture and
// recheck ownership around each asynchronous step.
import {
  currentWorkScope,
  openWorkDraft,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/workDraft";
import {
  documentKey,
  normalizedText,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspaceDrafts";
import { useFileTarget } from "./workspaceFileTarget";
import { readWorkspaceVersion, validRelative } from "./workspaceFilesHelpers";

const stale = "The workspace or file changed. Reopen this note on the latest text.";

export function createWorkspaceReview(onSubmit: (owner: EditorOwner, prompt: string) => void) {
  return function review(
    owner: EditorOwner,
    path: string,
    original: string,
    revision: string | undefined,
    text: string,
  ) {
    const source = useFileTarget.getState().source;
    const key = documentKey(owner, path);
    const draft = useWorkspaceDrafts.getState().drafts.get(key);
    const verify = () => {
      if (
        !validRelative(path) ||
        !source ||
        source !== useFileTarget.getState().source ||
        source.account !== owner.account ||
        source.id !== owner.workspaceId ||
        !(owner.viewId === source.viewId || owner.viewId.startsWith(`${source.viewId}::`)) ||
        source.root !== owner.root ||
        source.scope !== owner.scope ||
        owner.scope !== currentWorkScope() ||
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
      onSubmit(owner, prompt);
    };
  };
}

export const beginWorkspaceReview = createWorkspaceReview((owner, prompt) => {
  openWorkDraft(owner.workspaceId, prompt);
  useFileTarget.getState().source?.run?.("agent");
});
