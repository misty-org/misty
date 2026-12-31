import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import { digest } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceRecoveryHelpers";
import { indexWorkspaceFiles, type WorkspaceRoot } from "./workspaceFilesHelpers";
import type { EditorSnapshot, EditorTabs } from "./editorTabs";

interface SavedEditorFile {
  hash: string;
  length: number;
  pinned: boolean;
  preview: boolean;
  active: boolean;
  line?: number;
  column?: number;
}
interface SavedEditor {
  files: SavedEditorFile[];
  explorerWidth?: number;
}
function position(n: unknown) {
  return typeof n === "number" && Number.isSafeInteger(n) && n > 0 && n < 100_000_000
    ? n
    : undefined;
}
function normalize(raw: unknown): SavedEditor | undefined {
  if (!raw || typeof raw !== "object") return;
  const { files, explorerWidth } = raw as Partial<SavedEditor>;
  const saved = normalizeFiles(files);
  if (!saved.length) return;
  return {
    files: saved,
    explorerWidth:
      typeof explorerWidth === "number" && explorerWidth >= 20 && explorerWidth <= 55
        ? explorerWidth
        : undefined,
  };
}
function normalizeFiles(files: unknown): SavedEditorFile[] {
  if (!Array.isArray(files)) return [];
  const saved: SavedEditorFile[] = [];
  for (const file of files.slice(0, 48)) {
    if (
      !file ||
      typeof file.hash !== "string" ||
      !/^[a-f0-9]{64}$/.test(file.hash) ||
      !position(file.length) ||
      file.length > 4096 ||
      saved.some((other) => other.hash === file.hash)
    )
      continue;
    saved.push({
      hash: file.hash,
      length: file.length,
      pinned: file.pinned === true,
      preview: file.preview === true,
      active: file.active === true,
      line: position(file.line),
      column: position(file.column),
    });
  }
  return saved;
}

const recovery = createDeviceSettingMap<SavedEditor>({
  scope: "shell.editor-tabs.v1",
  limit: 48,
  normalize,
});
// Start reading device settings before the person opens the file tree.
// No directory listing, grant request or file read happens during this step.
export function prepareEditorRecovery(key: string) {
  recovery.get(key);
}
const fileKey = (key: string, path: string) => digest(JSON.stringify([key, path]));
const writers = new Map<string, symbol>();

// Unlike the volatile session history, restart metadata contains neither
// filenames nor absolute paths, recent/closed files, content or unsaved text.
// File keys have meaning only against this view's freshly authorized index.
export async function saveEditorRecovery(key: string, snapshot: EditorSnapshot) {
  const ticket = Symbol();
  writers.set(key, ticket);
  try {
    const tabs = snapshot.tabs;
    if (!tabs?.files.length) {
      recovery.set(key, undefined);
      return;
    }
    const files = await Promise.all(
      tabs.files.slice(0, 48).map(async (tab) => ({
        hash: await fileKey(key, tab.relative),
        length: tab.relative.length,
        line: tab.line,
        column: tab.column,
        pinned: tab.pinned,
        preview: tab.preview,
        active: tabs.active === tab.relative,
      })),
    );
    if (writers.get(key) === ticket)
      recovery.set(key, normalize({ files, explorerWidth: snapshot.explorerWidth }));
  } catch {
    // Storage being inaccessible must not delay the editor or affect a draft.
  } finally {
    if (writers.get(key) === ticket) writers.delete(key);
  }
}

export async function restoreEditorRecovery(
  key: string,
  owner: WorkspaceRoot,
  signal: AbortSignal,
): Promise<EditorSnapshot | undefined> {
  if (signal.aborted) return;
  const saved = recovery.get(key);
  if (!saved) return;
  const lengths = new Set(saved.files.map((file) => file.length));
  const ids = new Set(saved.files.map((file) => file.hash));
  const files = (await indexWorkspaceFiles(owner)).filter((path) => lengths.has(path.length));
  const found = new Map<string, string>();
  // Bound simultaneous hashing on large checkouts. The index never contains
  // directories, ignored files or symlinks. project_read_file rechecks the grant.
  for (let start = 0; start < files.length && found.size < ids.size; start += 64) {
    if (signal.aborted) return;
    await Promise.all(
      files.slice(start, start + 64).map(async (path) => {
        const hash = await fileKey(key, path);
        if (ids.has(hash)) found.set(hash, path);
      }),
    );
  }
  if (signal.aborted) return;
  const reopen = (saved: readonly SavedEditorFile[]): EditorTabs => {
    const tabs = saved.flatMap(({ hash, line, column, pinned, preview }) => {
      const relative = found.get(hash);
      return relative
        ? [
            {
              relative,
              line,
              column,
              pinned,
              preview: preview && /\.(?:md|markdown|mdx)$/i.test(relative),
            },
          ]
        : [];
    });
    const active = saved.find((file) => file.active);
    return {
      files: tabs,
      active: (active && found.get(active.hash)) ?? tabs[0]?.relative,
      closed: [],
    };
  };
  return {
    explorerWidth: saved.explorerWidth,
    tabs: reopen(saved.files),
  };
}
