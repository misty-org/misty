import type { MistyJsonConfig } from "@misty/work/git/repository_types";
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

export type { MistyJsonConfig };

export const skillsAndProjectAPI = {
  discoverSkills: (folder?: string) =>
    invoke<SharedSkillEntry[]>("skills_discover", { folder: folder ?? null }),
  discoverEngineSkills: (engine: string, folder?: string) =>
    invoke<SharedSkillEntry[]>("skills_discover", { engine, folder: folder || null }),
  readMistyJson: (folder: string) =>
    invoke<MistyJsonConfig | null>("project_misty_json_read", { folder }),
  runMistyJsonScript: (folder: string, script: "setup" | "dev" | "settle") =>
    invoke<string>("project_misty_json_run", { folder, script }),
};
