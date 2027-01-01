import { invoke } from "@api/native/invoke";
import { agentAccountId } from "@features/agents/personal/agentAccount";

interface ProjectEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  heavy: boolean;
}

interface ProjectFile {
  kind: "text" | "binary";
  text: string;
  truncated: boolean;
}

const account = () => agentAccountId();

export const projectAPI = {
  listDir: (path: string) =>
    invoke<ProjectEntry[]>("project_list_dir", { account: account(), path }),
  readFile: (path: string) =>
    invoke<ProjectFile>("project_read_file", { account: account(), path }),
  writeFile: (path: string, content: string) =>
    invoke<void>("project_write_file", { account: account(), path, content }),
};

export const errorText = (reason: unknown) =>
  reason instanceof Error ? reason.message : String(reason);
