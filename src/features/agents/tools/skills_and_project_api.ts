import { invoke } from "@/native/invoke";

export interface SharedSkillEntry {
  id: string;
  name: string;
  description: string;
  scope: string;
  path: string;
}

export interface MistyJsonConfig {
  scripts: {
    setup?: string | null;
    dev?: string | null;
    settle?: string | null;
  };
  worktree: {
    directory?: string | null;
    branchPrefix?: string | null;
    copyFiles: string[];
    symlinkFiles: string[];
  };
  cleanup: {
    maxWorktreeAgeDays?: number | null;
    autoPruneMerged: boolean;
    removeOnSettle: boolean;
  };
  keepDefaultBranchCurrent: boolean;
}

export const skillsAndProjectAPI = {
  discoverSkills: (folder?: string) =>
    invoke<SharedSkillEntry[]>("skills_discover", { folder: folder ?? null }),
  resolveOnePassword: (reference: string) =>
    invoke<string>("onepassword_resolve", { reference }),
  readMistyJson: (folder: string) =>
    invoke<MistyJsonConfig | null>("project_misty_json_read", { folder }),
  runMistyJsonScript: (folder: string, script: "setup" | "dev" | "settle") =>
    invoke<string>("project_misty_json_run", { folder, script }),
};
