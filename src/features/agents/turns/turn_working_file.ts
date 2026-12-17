// T3 Code DiffPanel.openDiffFilePrimaryAction and Orca combined-diff
// use-combined-diff-section-actions.openSection, adapted to Misty's native
// recorded-turn lookup. A display label or a patch header is never a grant.
import type { TurnReviewFile, TurnWorkingFileResolver } from "@misty/ui";
import {
  chatActivityAPI,
  type ChatChanges,
} from "@/features/agents/context-panel/chat_activity_api";
import { useEditorReveal } from "@/features/agents/context-panel/editor/editor_reveal";
import { useFilesStore } from "@/features/agents/context-panel/files/files_store";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";
import { useChatFolders } from "@/features/agents/shared-folders/chat_folder";
import type { Item } from "./turn_item_types";

interface Scope {
  account: string;
  conversationId: string;
  runId: string;
  items: readonly Item[];
  current(): boolean;
}

function validPath(path: string) {
  if (!path || /[\p{Cc}]/u.test(path)) return false;
  const windows = /^[a-z]:[\\/]/i.test(path);
  if (!windows && path.includes("\\")) return false;
  const suffix = windows ? path.slice(3).replaceAll("\\", "/") : path.replace(/^\//, "");
  return suffix
    .split("/")
    .every(
      (part) =>
        !!part &&
        part !== "." &&
        part !== ".." &&
        part.toLowerCase() !== ".git" &&
        !part.includes(":"),
    );
}

function captured(scope: Scope, file: TurnReviewFile) {
  const path = file.path;
  if (!validPath(path)) return false;
  let found = false;
  for (const item of scope.items) {
    if (item.status !== "completed") continue;
    if (item.type === "file_change") {
      if (item.changes.length) {
        const details = item.changes.filter((change) => change.path === path);
        if (!details.length) continue;
        if (
          details.some(
            (change) => change.kind === "delete" || change.kind === "move" || change.moveTo,
          )
        )
          return false;
      } else if (item.path !== path) continue;
    } else if (
      item.type === "tool" &&
      ["Edit", "Write", "MultiEdit", "NotebookEdit"].includes(item.name)
    ) {
      const input = item.input as { file_path?: unknown; notebook_path?: unknown } | null;
      if ((input?.file_path ?? input?.notebook_path) !== path) continue;
    } else continue;
    if (item.threadId !== scope.conversationId || item.turnId !== scope.runId) return false;
    found = true;
  }
  if (!found) return false;
  for (const input of file.changes) {
    if (input.path !== path) return false;
    if (!("patch" in input)) {
      if (input.after === null) return false;
      continue;
    }
    if (/^(?:deleted file mode |rename (?:from|to) )/m.test(input.patch)) return false;
    const headers = Array.from(input.patch.matchAll(/^\+\+\+ ([^\t\r\n]+)/gm));
    if (headers.length && !headers.some(([, header]) => header === path || header === "b/" + path))
      return false;
  }
  return true;
}

function turnNumber(changes: ChatChanges, runId: string) {
  const hits = changes.turns.filter((turn) => turn.runId === runId);
  const n = hits[0]?.n;
  if (
    hits.length !== 1 ||
    !Number.isSafeInteger(n) ||
    n < 1 ||
    n > changes.current ||
    changes.turns.filter((turn) => turn.n === n).length !== 1
  )
    return;
  return n;
}

function match(changes: ChatChanges, selected: string) {
  const matches = changes.places.flatMap((place) =>
    place.files
      .filter((file) => file.path === selected || file.relative === selected)
      .map((file) => ({ place, file })),
  );
  if (matches.length !== 1) return;
  const { place, file } = matches[0];
  const root = place.root;
  const windows = /^[a-z]:[\\/]/i.test(root);
  if (
    place.kind !== "chat" ||
    !(windows || root.startsWith("/")) ||
    !validPath(root) ||
    !validPath(file.relative) ||
    file.relative.startsWith("/") ||
    !validPath(file.path) ||
    file.deleted ||
    file.large ||
    file.binary ||
    file.after === null ||
    file.path !== root + (windows ? "\\" : "/") + file.relative ||
    changes.workingFile?.path !== file.path
  )
    return;
  return { path: file.path, root, content: changes.workingFile.content };
}

function folderMatches(conversationId: string, root: string) {
  const folders = useChatFolders.getState();
  const current = folders.byConversation[conversationId];
  return (
    !folders.failed[conversationId] &&
    (!current || (current.kind === "chat" && current.path === root))
  );
}

// The unscoped response supplies only the index. Never fall back to another
// turn's aggregate changes. The host verifies the recorded owner, current
// chat root and canonical file, and returns live text only for an explicit open.
export function turnWorkingFile(scope: Scope): TurnWorkingFileResolver {
  return async (file, selected) => {
    const { account, conversationId, runId } = scope;
    const current = () => selected() && scope.current();
    if (!account || !conversationId || !runId || !current() || !captured(scope, file)) return;
    const check = async (open: boolean, expected?: number) => {
      if (!current()) return;
      const n = turnNumber(await chatActivityAPI.changes(conversationId), runId);
      if (!current() || !n || (expected !== undefined && n !== expected)) return;
      const changes = await chatActivityAPI.changes(conversationId, n, {
        account,
        runId,
        path: file.path,
        open,
      });
      if (!current() || turnNumber(changes, runId) !== n) return;
      const hit = match(changes, file.path);
      if (!hit || !folderMatches(conversationId, hit.root)) return;
      const state = useFilesStore.getState();
      if (state.fileStates[hit.path]?.loading || Object.keys(state.dirtyPaths).length) return;
      return { ...hit, n };
    };
    const first = await check(false);
    if (!first || !current()) return;
    return async () => {
      if (!current() || !folderMatches(conversationId, first.root)) return false;
      const next = await check(true, first.n);
      if (
        !next ||
        !current() ||
        next.path !== first.path ||
        next.root !== first.root ||
        !folderMatches(conversationId, next.root)
      )
        return false;
      const { path, content } = next;
      if (
        !content ||
        content.kind !== "text" ||
        content.truncated ||
        typeof content.text !== "string"
      )
        return false;
      const firstPatch = file.changes[0];
      const patch = firstPatch && "patch" in firstPatch ? firstPatch.patch : "";
      const hunk =
        patch.split(/^\+\+\+ /m).length <= 2 &&
        /^@@ -\d+(?:,\d+)? \+(\d+)(?:,\d+)? @@/m.exec(patch);
      const line = hunk ? Number(hunk[1]) : 1;
      // Passing verified contents commits synchronously without a second
      // less restricted read. A dirty editor must never be unmounted.
      void useFilesStore.getState().openFile(path, content);
      const opened = useFilesStore.getState();
      if (opened.activeFilePath !== path || opened.fileStates[path]?.content !== content)
        return false;
      useEditorReveal.getState().reveal(path, Number.isSafeInteger(line) && line > 0 ? line : 1);
      useSidePanel.getState().open("files");
      return true;
    };
  };
}
