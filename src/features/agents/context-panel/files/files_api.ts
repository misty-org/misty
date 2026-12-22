import { invoke } from "@/native/invoke";
import { safeTauriAssetUrl } from "@/shared/platform/tauri";
import { agentAccountId } from "@/features/agents/personal/agent_account";

export interface DirEntry {
  name: string;
  isDir: boolean;
  size: number;
  mtimeMs: number;
  ignored?: boolean;
}

export interface FileContent {
  kind: "text" | "image" | "binary";
  text: string | null;
  size: number;
  mtimeMs: number;
  truncated: boolean;
}

interface FileOpResult {
  path: string;
  isDir: boolean;
}

export interface SearchHit {
  path: string;
  line: number;
  text: string;
}

export interface FileIndexEntry {
  rel: string;
  isDir: boolean;
}

const account = () => agentAccountId();

export function imageFileUrl(path: string, version?: number): string {
  const query = new URLSearchParams({ account: account() });
  if (version !== undefined) query.set("v", String(version));
  return `${safeTauriAssetUrl(path, "misty-file")}?${query}`;
}

export const filesAPI = {
  listDir: (path: string, gitIgnoreRoot?: string) =>
    invoke<DirEntry[]>("project_list_dir", { account: account(), path, gitIgnoreRoot }),
  readFile: (path: string) =>
    invoke<FileContent>("project_read_file", { account: account(), path }),
  writeFile: (path: string, content: string) =>
    invoke<void>("project_write_file", { account: account(), path, content }),
  createFile: (path: string) => invoke<void>("project_create_file", { account: account(), path }),
  trash: (path: string) => invoke<void>("project_trash", { account: account(), path }),
  paste: (source: string, targetDir: string) =>
    invoke<FileOpResult>("project_paste", { account: account(), source, targetDir }),
  searchText: (path: string, query: string) =>
    invoke<SearchHit[]>("project_search_text", { account: account(), path, query }),
  fileIndex: (path: string) =>
    invoke<FileIndexEntry[]>("project_file_index", { account: account(), path }),
  htmlPreview: (path: string) =>
    invoke<string>("project_html_preview_open", { account: account(), path }),
  reveal: (path: string) => invoke<void>("project_reveal", { account: account(), path }),
};
