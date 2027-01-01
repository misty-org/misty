/** A workflow as it is saved: blocks on a canvas and the lines between them. */
export interface Workflow {
  id: string;
  name: string;
  description: string;
  folderId: string | null;
  blocks: Record<string, Block>;
  edges: Edge[];
  variables: Variable[];
  locked: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface Block {
  id: string;
  type: string;
  name: string;
  position: { x: number; y: number };
  /** What its fields hold, by field ID. */
  values: Record<string, unknown>;
  enabled: boolean;
  locked?: boolean;
  /** The loop or parallel it stands in. */
  parentId?: string;
  /** Loops and parallels can be made larger. */
  size?: { width: number; height: number };
  retry?: { attempts: number; delayMs: number };
}

export interface Edge {
  id: string;
  source: string;
  /** `source`, `error`, `condition-<id>`, `route-<id>`, `inside` or `after`. */
  sourceHandle: string;
  target: string;
}

export type VariableType = "text" | "number" | "boolean" | "json";

export interface Variable {
  id: string;
  name: string;
  type: VariableType;
  value: string;
}

export type FieldType =
  | "short-input"
  | "long-input"
  | "code"
  | "dropdown"
  | "combobox"
  | "switch"
  | "slider"
  | "table"
  | "checkbox-list"
  | "account"
  | "inputs"
  | "conditions"
  | "routes"
  | "metrics"
  | "messages"
  | "tools"
  | "assignments"
  | "schedule"
  | "workflow"
  | "data-table"
  | "knowledge"
  | "file"
  | "agent"
  | "bot"
  | "model"
  | "rows"
  | "folders"
  | "note";

export interface Condition {
  field: string;
  value: unknown;
  not?: boolean;
  and?: Condition;
}

export interface Field {
  id: string;
  title: string;
  type: FieldType;
  options?: { id: string; label: string }[];
  placeholder?: string;
  description?: string;
  required?: boolean | Condition;
  condition?: Condition;
  /** Kept behind "More fields". */
  advanced?: boolean;
  /** The name a service's action knows it by. */
  canonical?: string;
  service?: string;
  default?: unknown;
  language?: string;
  password?: boolean;
  columns?: string[];
  rows?: number;
  min?: number;
  max?: number;
  step?: number;
  integer?: boolean;
  multiple?: boolean;
}

export interface Output {
  type?: string;
  description?: string;
}

export interface BlockForm {
  about?: string;
  fields: Field[];
  outputs: Record<string, Output>;
  /** What a service can do, by the value of its `operation` field. */
  actions?: Record<
    string,
    {
      label: string;
      tool?: string;
      description?: string;
      effect?: string;
      outputs?: Record<string, Output>;
    }
  >;
}

export type BlockGroup = "triggers" | "blocks" | "services";

export interface BlockKind {
  type: string;
  name: string;
  description: string;
  group: BlockGroup;
}

export interface CoreBlock extends BlockKind, BlockForm {}

export interface ServiceAccountField {
  id: string;
  label: string;
  secret?: boolean;
  optional?: boolean;
}

/** A service from the bundled catalogue, without its form. */
export interface ServiceInfo {
  type: string;
  name: string;
  description: string;
  /** Where the Integrations page lists it. */
  group: string;
  tint?: string;
  icon: string;
  actions: number;
  account?: ServiceAccountField[];
  /** Its sign-in tokens run out by themselves. */
  expires?: boolean;
}

export type RunTrigger =
  | "manual"
  | "schedule"
  | "chat"
  | "workflow"
  | "github"
  | "linear"
  | "slack"
  | "sentry"
  | "finished";
export type RunStatus = "running" | "waiting" | "done" | "failed" | "cancelled";

/** One block that ran. `key` tells its turns in a loop apart. */
export interface BlockLog {
  key: string;
  blockId: string;
  name: string;
  type: string;
  status: "running" | "waiting" | "done" | "failed" | "skipped";
  startedAt: number;
  endedAt?: number;
  input?: unknown;
  output?: unknown;
  error?: string;
  logs?: string[];
}

export interface RunRequest {
  runId: string;
  workflow: Workflow;
  input: Record<string, unknown>;
  trigger: RunTrigger;
  /** The trigger block it starts from. Without one, Start. */
  from?: string;
  /** What blocks already answered, by key: an earlier part of this run, or the run it repeats. */
  journal?: Record<string, unknown>;
  /** Stop once this block has run. */
  until?: string;
  depth?: number;
  /** It started with words other people wrote. An agent's tool that changes something then asks the person first. */
  outside?: boolean;
}

/** Which folder a chat works in, by where the work came from. */
export interface FolderRule {
  id: string;
  folder: string;
  when: "any" | "channel" | "label" | "project" | "repository";
  /** The names that fit, with commas between them. Not used by `any`. */
  is?: string;
}

export interface RunResult {
  status: "done" | "failed" | "cancelled";
  output?: unknown;
  error?: string;
}
