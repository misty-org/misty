/** A step of an agent's run that may change files. Without an `item`, the run ended. */
export interface ProjectRunStep {
  runId: string;
  item: Record<string, unknown> | null;
}

export interface ProjectRunSteps {
  /** Where to go on from next time. */
  cursor: string;
  steps: ProjectRunStep[];
  /** Steps since the last time are gone, so what they did can't be told. */
  missed: boolean;
}

export interface ProjectFileBefore {
  path: string;
  /** `unknown` when it was there but isn't text, is very large, or git ignores it. */
  state: "text" | "absent" | "unknown";
  text?: string;
}

export interface ProjectRunFiles {
  /** The folder that the paths here start from. */
  folder: string;
  /** Where that is inside the folder that was asked about. */
  inside: string;
  /** How long ago the run began, in milliseconds. Clocks of two computers can differ. */
  age: number;
  files: ProjectFileBefore[];
  /** Every file that is different since the run began. Only known once it ended. */
  changed: string[];
}

export type ProjectRunRequest =
  /** Answers when an agent there does something to the project, or after some seconds. */
  | { op: "waitForRuns"; after?: string }
  /** What files were before one of that computer's runs. */
  | { op: "runFiles"; runId: string; paths: string[]; ended: boolean };

export type ProjectRunResponse =
  { kind: "runSteps"; data: ProjectRunSteps } | { kind: "runFiles"; data: ProjectRunFiles | null };
