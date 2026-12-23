import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { digest } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_recovery";
import { indexWorkspaceFiles, type WorkspaceRoot } from "./workspace_files";
import type { EditorSnapshot, EditorTabs } from "./editor_tabs";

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
  split?: SavedEditorFile[];
  explorerWidth?: number;
}
function position(n: unknown) {
  return typeof n === "number" && Number.isSafeInteger(n) && n > 0 && n < 100_000_000
    ? n
    : undefined;
}
function normalize(raw: unknown): SavedEditor | undefined {
  if (!raw || typeof raw !== "object") return;
  const { files, split, explorerWidth } = raw as Partial<SavedEditor>;
  const saved = normalizeFiles(files);
  if (!saved.length) return;
  const beside = normalizeFiles(split);
  return {
    files: saved,
    ...(beside.length ? { split: beside } : {}),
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
    const describe = (open: EditorTabs) =>
      Promise.all(
        open.files.slice(0, 48).map(async (tab) => ({
          hash: await fileKey(key, tab.relative),
          length: tab.relative.length,
          line: tab.line,
          column: tab.column,
          pinned: tab.pinned,
          preview: tab.preview,
          active: open.active === tab.relative,
        })),
      );
    const files = await describe(tabs);
    const split = snapshot.split && (await describe(snapshot.split));
    if (writers.get(key) === ticket)
      recovery.set(key, normalize({ files, split, explorerWidth: snapshot.explorerWidth }));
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
  const every = [...saved.files, ...(saved.split ?? [])];
  const lengths = new Set(every.map((file) => file.length));
  const ids = new Set(every.map((file) => file.hash));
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
  const reopen = (files: readonly SavedEditorFile[]): EditorTabs => {
    const tabs = files.flatMap(({ hash, line, column, pinned, preview }) => {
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
    const active = files.find((file) => file.active);
    return {
      files: tabs,
      active: (active && found.get(active.hash)) ?? tabs[0]?.relative,
      closed: [],
    };
  };
  return {
    explorerWidth: saved.explorerWidth,
    tabs: reopen(saved.files),
    ...(saved.split ? { split: reopen(saved.split) } : {}),
  };
}
