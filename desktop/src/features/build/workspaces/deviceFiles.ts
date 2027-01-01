import { Refused } from "@misty/agent-kit/host/refused";
import type { AppRequests } from "@misty/agent-kit/host/appRequests";
import { applyEdits, type WorkspaceFileRequests } from "@misty/core/files/workspaceFiles";
import { hasPendingChatEditsIn } from "@features/agents/projectRepository";
import { checkoutChanged } from "@shared/lib/checkoutUpdates";
import {
  hasDirtyAt,
  mutate,
  requireClosed,
  type Request as WriteRequest,
} from "./files/fileExplorerWrites";
import type { EditorOwner } from "./files/workspaceDrafts";
import {
  listWorkspaceDirectory,
  previewMimeType,
  readWorkspaceFile,
  readWorkspaceVersion,
  saveWorkspaceFile,
  searchWorkspaceFiles,
  workspaceAbsolutePath,
} from "./files/workspaceFilesHelpers";
import { openWorkspace, type Owner } from "./openWorkspace";

/** The largest file whose bytes fit in one answer. */
const LARGEST_BYTES = 1 << 20;
const MOST_HITS = 200;
const LONGEST_LINE = 400;

async function rootOf({ account, scope }: Owner, workspace: string): Promise<EditorOwner> {
  const { folder } = await openWorkspace(scope, account, workspace);
  if (!folder) throw new Refused("This workspace has no folder on that computer.");
  return { account, root: folder, scope, workspaceId: workspace, viewId: "other-device" };
}

/** Text as it is on disk again, after it was changed with `\n` line endings. */
const withEndingsOf = (disk: string, text: string) =>
  disk.includes("\r\n") && !/(^|[^\r])\n/.test(disk) ? text.replace(/\n/g, "\r\n") : text;

async function base64(blob: Blob) {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let binary = "";
  for (let at = 0; at < bytes.length; at += 0x8000)
    binary += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(binary);
}

/** What the owner's other devices can do with the files of a workspace here. */
export const fileAnswers: {
  [Op in keyof WorkspaceFileRequests]: (
    owner: Owner,
    args: AppRequests[Op]["args"],
  ) => Promise<AppRequests[Op]["answer"]>;
} = {
  "workspace.files.list": async (owner, { workspace, path }) => {
    const items = await listWorkspaceDirectory(await rootOf(owner, workspace), path);
    return {
      entries: items.map(({ name, isDir, ignored, mutationRevision }) => ({
        name,
        isDir,
        ignored,
        revision: mutationRevision,
      })),
    };
  },
  "workspace.files.read": async (owner, { workspace, path }) => {
    const root = await rootOf(owner, workspace);
    const { kind, text, size, mtimeMs, revision, truncated } = await readWorkspaceVersion(
      root,
      path,
    );
    const contents = { kind, size, changedAt: mtimeMs, revision, truncated };
    if (kind === "text") return { ...contents, text: (text ?? "").replace(/\r\n/g, "\n") };
    if (size > LARGEST_BYTES || (kind === "binary" && !previewMimeType(path))) return contents;
    const { blob } = await readWorkspaceFile(root, path);
    return blob ? { ...contents, data: await base64(blob) } : contents;
  },
  "workspace.files.save": async (owner, { workspace, path, revision, edits }) => {
    const root = await rootOf(owner, workspace);
    const absolute = workspaceAbsolutePath(root, path);
    if (hasDirtyAt(absolute))
      throw new Refused("This file has unsaved changes in Misty on that computer.");
    const now = await readWorkspaceVersion(root, path);
    if (now.kind !== "text" || now.truncated || now.text === null)
      throw new Refused("This file can only be changed on the computer.");
    if (now.revision !== revision)
      throw new Refused("This file changed on that computer after you opened it.", "changed");
    const made = applyEdits(now.text.replace(/\r\n/g, "\n"), edits);
    await saveWorkspaceFile(root, path, now.text, withEndingsOf(now.text, made));
    checkoutChanged(root.root);
    const saved = await readWorkspaceVersion(root, path);
    return { revision: saved.revision ?? "" };
  },
  "workspace.files.search": async (owner, { workspace, query }) => {
    const hits = await searchWorkspaceFiles(await rootOf(owner, workspace), query, {
      caseSensitive: false,
      wholeWord: false,
      regex: false,
      include: "",
      exclude: "",
    });
    return {
      hits: hits
        .slice(0, MOST_HITS)
        .map((hit) => ({ ...hit, text: hit.text.slice(0, LONGEST_LINE) })),
      more: hits.length > MOST_HITS,
    };
  },
  "workspace.files.change": async (owner, { workspace, change }) => {
    const root = await rootOf(owner, workspace);
    const { path: relative, ...rest } = change;
    if (change.action === "rename" || change.action === "trash") {
      requireClosed(root, relative);
      if (hasPendingChatEditsIn(workspaceAbsolutePath(root, relative)))
        throw new Refused("Save or discard the changes in open editors on that computer first.");
    }
    await mutate(root, { ...rest, relative } as WriteRequest);
    checkoutChanged(root.root);
    return { done: true };
  },
};
