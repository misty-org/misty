/** What a computer's owner can set from another device. Turning access on, and widening what agents may do, isn't here. */
export const computerSettings = {
  "agents.default_engine": "string",
  "agents.resume_after_limit": "boolean",
  "agents.nested_worker_max_depth": "number",
  "agents.turn_token_cap": "number",
  "agents.turn_cost_cap": "number",
  "app.worktrees.start_from_remote": "boolean",
  "app.worktrees.branch_prefix": "string",
  "app.git.writing_style": "string",
  "app.git.templates": "boolean",
  "app.git.draft": "boolean",
  "app.git.merge": "string",
} as const;

type Kinds = { string: string; boolean: boolean; number: number };
export type ComputerSettingId = keyof typeof computerSettings;
export type ComputerSettings = {
  [Id in ComputerSettingId]: Kinds[(typeof computerSettings)[Id]];
};

/** An agent's command line app on a computer. */
export interface ComputerAgent {
  id: string;
  installed: boolean;
  version?: string;
  /** Left out when it couldn't be read. */
  signedIn?: boolean;
}

export interface RememberedApproval {
  id: string;
  agent: string;
  label: string;
  lastUsedAt?: string;
}

export interface AgentFolder {
  agentId: string;
  agent: string;
  path: string;
  allowed: "change" | "ask" | "read" | "never_change" | "nothing";
  computer: string | null;
  computerName: string | null;
}

export interface ControlLogEntry {
  at: number;
  /** The device that asked. */
  from: string;
  op: string;
  about: string;
  outcome: string;
}

export interface ComputerRequests {
  "computer.settings": {
    args: Record<string, never>;
    answer: {
      settings: ComputerSettings;
      /** The agents that can be the default one. */
      engines: { id: string; name: string }[];
      keepAwake: boolean;
    };
  };
  "computer.settings.change": {
    args: { id: ComputerSettingId; value: string | boolean | number } | { keepAwake: boolean };
    answer: null;
  };
  "computer.agents": { args: Record<string, never>; answer: { agents: ComputerAgent[] } };
  "computer.permissions": {
    args: Record<string, never>;
    answer: { approvals: RememberedApproval[]; folders: AgentFolder[] };
  };
  /** Takes back one approval or one folder. */
  "computer.permissions.forget": {
    args: { approval: string } | { agentId: string; path: string; computer: string | null };
    answer: null;
  };
  "computer.log": { args: Record<string, never>; answer: { entries: ControlLogEntry[] } };
  /** Stops this computer from taking anything more from other devices. It is turned on again only there. */
  "computer.access.off": { args: Record<string, never>; answer: null };
}
