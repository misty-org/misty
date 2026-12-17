import type { ProjectSkillDraft } from "@misty/ui";
import { invoke } from "@/native/invoke";

export interface SharedSkillEntry {
  id: string;
  name: string;
  description: string;
  scope: string;
  path: string;
  insert?: string;
  updatedAt?: number;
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
  discoverEngineSkills: (engine: string, folder?: string) =>
    invoke<SharedSkillEntry[]>("skills_discover", { engine, folder: folder || null }),
  reviewSkill: (scope: string, folder: string | null, path: string, updatedAt: number) =>
    invoke<string>("skills_review", { scope, folder, path, updatedAt }),
  createProjectSkill: (scope: string, folder: string, request: ProjectSkillDraft) =>
    invoke<void>("skills_create_project", { scope, folder, request }),
  readMistyJson: (folder: string) =>
    invoke<MistyJsonConfig | null>("project_misty_json_read", { folder }),
  runMistyJsonScript: (folder: string, script: "setup" | "dev" | "settle") =>
    invoke<string>("project_misty_json_run", { folder, script }),
};
