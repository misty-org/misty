import { askBuild } from "./build_requests";

/** Where a chat's commands run: the folder itself, a worktree of it, or a small computer of its own. */
export type RunPlace = "folder" | "worktree" | "machine";

/** Sizes the owner can pick. A machine moves up one size once when a command runs out of memory. */
export type MachineSize = "small" | "medium" | "large" | "extra_large";

export type MachineSizeInfo = {
  size: MachineSize;
  cpus: number;
  memory_mib: number;
  disk_mib: number;
  /** This computer has enough memory and disk for it. */
  fits: boolean;
};

export type MachineStage =
  | "none"
  | "getting"
  | "queued"
  | "starting"
  | "setting_up"
  | "running"
  | "sleeping"
  | "stopped"
  | "failed";

export type MachineState = {
  /** This computer can run one at all. When not, `reason` says why in words for the owner. */
  available: boolean;
  stage: MachineStage;
  /** Why it waits, failed or can't run. */
  reason: string;
  size: MachineSize;
  /** Set when a command ran out of memory and the machine moved up one size. */
  grew_from: MachineSize | null;
  bytes: number;
  got_bytes: number;
  download_bytes: number;
  /** How many machines run now and may run at once here, from the free memory. */
  running: number;
  most_running: number;
  taken_over: boolean;
  recording: boolean;
  /** Setup is still going on, and the agent can already read the code. */
  setting_up: boolean;
  last_saved_at: number | null;
  /** What couldn't be brought back after the machine was lost. Empty when nothing is missing. */
  missing: string[];
};

export type MachineRepository = { folder: string; name: string; checkout: string; main: boolean };

export type SetupVersion = {
  version: number;
  created_at: number;
  bytes: number;
  /** The setup file changed since this version was made. */
  outdated: boolean;
  current: boolean;
  state: "building" | "ready" | "failed";
  log: string;
};

export type SetupInfo = {
  /** The repository's own setup file, such as misty.json. Empty when it has none. */
  file: string;
  commands: string[];
  /** The owner has seen these commands and let them run. */
  approved: boolean;
  versions: SetupVersion[];
};

export type MachineSample = { at: number; cpu: number; memory_mib: number; disk_mib: number };

export type MachineProcess = {
  id: string;
  label: string;
  command: string;
  state: "running" | "ended" | "stopped";
  exit_code: number | null;
  started_at: number;
  ended_at: number | null;
  ports: number[];
};

export type PreviewState = "starting" | "ready" | "stopped" | "crashed";

export type MachinePreview = {
  id: string;
  label: string;
  /** The port inside the machine, and the one it has on this computer. No two chats share one. */
  port: number;
  local_port: number;
  url: string;
  state: PreviewState;
  process_id: string | null;
  why: string;
};

export type MachinePicture = { data: string; type: string; width: number; height: number };

export type MachineInput =
  | { kind: "click"; x: number; y: number; double?: boolean; right?: boolean }
  | { kind: "drag"; from: [number, number]; to: [number, number] }
  | { kind: "scroll"; x: number; y: number; steps: number }
  | { kind: "text"; text: string }
  | { kind: "key"; key: string };

export type MachineRecording = {
  id: string;
  label: string;
  started_at: number;
  seconds: number;
  /** Steps to jump to: what the agent or the owner did, and when in the recording. */
  steps: { at_seconds: number; label: string }[];
  /** On this computer only. */
  path: string;
};

/** A variable's value never leaves the computer it was typed on. */
export type MachineVariable = { name: string; updated_at: number };

export type MoveTarget = {
  id: string;
  name: string;
  kind: "computer" | "ssh";
  ready: boolean;
  why: string;
};

export type MoveResult = { target: string; left_behind: string[]; branch: string };

type InChat = { conversation: string };
const ask = <T>(name: string, fields: Record<string, unknown>, host?: string | null) =>
  askBuild<T>("machines", { ask: name, ...fields }, host);

export const machineState = (chat: InChat, host?: string | null) =>
  ask<MachineState>("state", chat, host);
export const machineSizes = (host?: string | null) =>
  ask<{ sizes: MachineSizeInfo[]; free_memory_mib: number }>("sizes", {}, host);
/** Where a chat runs. It can change only before the chat's first message, or by moving out of its machine. */
export const chatPlace = (chat: InChat, host?: string | null) =>
  ask<{ place: RunPlace; locked: boolean }>("place", chat, host);
export const chooseChatPlace = (
  chat: InChat & { folder: string; checkout: string; place: RunPlace; size?: MachineSize },
  host?: string | null,
) => ask<{ place: RunPlace }>("choose_place", chat, host);
export const folderPlace = (folder: string, host?: string | null) =>
  ask<{ place: RunPlace; size: MachineSize }>("folder_place", { folder }, host);
export const chooseFolderPlace = (
  choice: { folder: string; place: RunPlace; size?: MachineSize },
  host?: string | null,
) => ask<{ place: RunPlace; size: MachineSize }>("choose_folder_place", choice, host);
export const setMachineSize = (chat: InChat & { size: MachineSize }, host?: string | null) =>
  ask<MachineState>("set_size", chat, host);
export const startMachine = (chat: InChat, host?: string | null) =>
  ask<MachineState>("start", chat, host);
export const sleepMachine = (chat: InChat, host?: string | null) =>
  ask<MachineState>("sleep", chat, host);
/** Throws the machine away. What isn't in the chat's checkout is listed first in `missing` and needs `sure`. */
export const removeMachine = (chat: InChat & { sure: boolean }, host?: string | null) =>
  ask<MachineState>("remove", chat, host);

export const machineRepositories = (chat: InChat, host?: string | null) =>
  ask<{ repositories: MachineRepository[] }>("repositories", chat, host);
export const addMachineRepository = (chat: InChat & { folder: string }, host?: string | null) =>
  ask<{ repositories: MachineRepository[] }>("add_repository", chat, host);

export const setupInfo = (folder: string, host?: string | null) =>
  ask<SetupInfo>("setup", { folder }, host);
/** Only at the computer itself: its owner reads the commands before they run. */
export const approveSetup = (folder: string, commands: string[]) =>
  ask<SetupInfo>("approve_setup", { folder, commands });
export const rebuildSetup = (folder: string, host?: string | null) =>
  ask<SetupInfo>("rebuild_setup", { folder }, host);
export const restoreSetup = (folder: string, version: number, host?: string | null) =>
  ask<SetupInfo>("restore_setup", { folder, version }, host);

export const machineUsage = (chat: InChat & { since?: number }, host?: string | null) =>
  ask<{ samples: MachineSample[]; cpus: number; memory_mib: number; disk_mib: number }>(
    "usage",
    chat,
    host,
  );
export const machineProcesses = (chat: InChat, host?: string | null) =>
  ask<{ processes: MachineProcess[] }>("processes", chat, host);
export const processOutput = (
  chat: InChat & { process_id: string; offset?: number },
  host?: string | null,
) =>
  ask<{ text: string; next: number; state: MachineProcess["state"] }>("process_output", chat, host);
export const stopProcess = (chat: InChat & { process_id: string }, host?: string | null) =>
  ask<{ processes: MachineProcess[] }>("stop_process", chat, host);

export const openMachineTerminal = (
  chat: InChat & { cols: number; rows: number },
  host?: string | null,
) => ask<{ terminal_id: string }>("terminal_open", chat, host);
export const writeMachineTerminal = (
  chat: InChat & { terminal_id: string; data: string },
  host?: string | null,
) => ask<{ ok: true }>("terminal_write", chat, host);
/** Output is base64. The answer waits a moment for something new, so call it again with `next`. */
export const readMachineTerminal = (
  chat: InChat & { terminal_id: string; offset: number },
  host?: string | null,
) => ask<{ data: string; next: number; ended: boolean }>("terminal_read", chat, host);
export const resizeMachineTerminal = (
  chat: InChat & { terminal_id: string; cols: number; rows: number },
  host?: string | null,
) => ask<{ ok: true }>("terminal_resize", chat, host);
export const closeMachineTerminal = (
  chat: InChat & { terminal_id: string },
  host?: string | null,
) => ask<{ ok: true }>("terminal_close", chat, host);

export const machinePreviews = (chat: InChat, host?: string | null) =>
  ask<{ previews: MachinePreview[]; found_ports: number[] }>("previews", chat, host);
/** Runs the app and finds its port, or opens a port something already listens on. */
export const startPreview = (
  chat: InChat & { argv?: string[]; port?: number; label?: string },
  host?: string | null,
) => ask<MachinePreview>("start_preview", chat, host);
export const stopPreview = (chat: InChat & { preview_id: string }, host?: string | null) =>
  ask<{ previews: MachinePreview[] }>("stop_preview", chat, host);

export const machinePicture = (chat: InChat, host?: string | null) =>
  ask<{ picture: MachinePicture | null }>("picture", chat, host);
export const takeOverMachine = (chat: InChat & { on: boolean }, host?: string | null) =>
  ask<MachineState>("take_over", chat, host);
export const sendMachineInput = (chat: InChat & { input: MachineInput }, host?: string | null) =>
  ask<{ ok: true }>("input", chat, host);
export const recordMachine = (
  chat: InChat & { on: boolean; label?: string },
  host?: string | null,
) => ask<{ recordings: MachineRecording[] }>("record", chat, host);
export const machineRecordings = (chat: InChat, host?: string | null) =>
  ask<{ recordings: MachineRecording[] }>("recordings", chat, host);

/** Names only. A value goes in and never comes back out to a window. */
export const machineVariables = (folder: string, host?: string | null) =>
  ask<{ variables: MachineVariable[]; hosts: string[] }>("variables", { folder }, host);
/** Only at the computer itself. `value` null takes the variable away. */
export const setMachineVariable = (folder: string, name: string, value: string | null) =>
  ask<{ variables: MachineVariable[]; hosts: string[] }>("set_variable", { folder, name, value });
export const setMachineHosts = (folder: string, hosts: string[]) =>
  ask<{ variables: MachineVariable[]; hosts: string[] }>("set_hosts", { folder, hosts });

export const moveTargets = (chat: InChat) => ask<{ targets: MoveTarget[] }>("move_targets", chat);
/** Only the owner starts this, never Misty by itself. */
export const moveChat = (chat: InChat & { target: string }) => ask<MoveResult>("move", chat);

/** Development builds only. The file is used when its SHA-256 is the one given. */
export const loadMachineImage = (path: string, sha256: string) =>
  ask<{ name: string }>("load_image", { path, sha256 });
