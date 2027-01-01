import type {
  CompanionMood,
  BuddyEngineChoice,
  BuddyConfirmationRequest,
  BuddyMode,
  ScreenAnnotationItem,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";

import type { BuddyPermissions } from "@api/native/ipc/buddy";
export {
  buddyPermissionsAPI,
  type BuddyPermissionKind,
  type BuddyPermissions,
  type MicrophonePermissionState,
  type ScreenRecordingCheck,
} from "@api/native/ipc/buddy";

/** The chat Buddy is in, on screen and in its panel. The next message starts one when it has no ID. */
export interface BuddyChat {
  account: string;
  id: string;
  engine: string;
}

/** Something asked on screen, until a window has put it into its chat. */
export interface BuddyTurn {
  runId: string;
  prompt: string;
  startedAtMs: number;
  chat: BuddyChat;
}

export interface BuddySnapshot {
  visible: boolean;
  name?: string;
  busy: boolean;
  listening: boolean;
  status: string;
  answer: string;
  error: string;
  activeTool: string | null;
  companionMood: CompanionMood;
  pendingConfirmation: BuddyConfirmationRequest | null;
  engineId: string;
  chat: BuddyChat;
  turns: BuddyTurn[];
  availableEngines: BuddyEngineChoice[];
  mode: BuddyMode;
  driveConsent: boolean;
  privateMode: boolean;
  speakReplies: boolean;
  voiceAvailable: boolean;
  permissions: BuddyPermissions;
}

export interface BuddyConfigPatch {
  name?: string;
  engineId?: string;
  /** The person's default agent, which Buddy uses until they pick another one for it. */
  usualEngineId?: string;
  chat?: BuddyChat;
  /** The turns this window has put into their chat. */
  keptTurns?: string[];
  mode?: BuddyMode;
  driveConsent?: boolean;
  privateMode?: boolean;
  speakReplies?: boolean;
}

export interface ScreenAnnotationsSnapshot {
  items: ScreenAnnotationItem[];
}

export type WhisperServerMode = "external" | "cli";
export type WhisperServerProtocol = "auto" | "whisper_cpp" | "openai";

export interface WhisperServerConfig {
  mode: WhisperServerMode;
  url: string;
  protocol: WhisperServerProtocol;
  model: string;
  language: string;
  translateDrafts?: boolean;
  previewDrafts?: boolean;
}

export interface WhisperServerStatus {
  config: WhisperServerConfig;
  activeEndpoint: string | null;
  cliBinaryAvailable: boolean;
  installedModels: string[];
  reachable: boolean;
  probeLatencyMs: number | null;
  probeError: string | null;
}

export const buddyControls = {
  state: () => invoke<BuddySnapshot>("buddy_bar_state"),
  toggle: () => invoke<BuddySnapshot>("buddy_bar_toggle"),
  hide: () => invoke<BuddySnapshot>("buddy_bar_hide"),
  setConfig: (patch: BuddyConfigPatch) => invoke<BuddySnapshot>("buddy_bar_set_config", { patch }),
  run: (prompt: string) => invoke<BuddySnapshot>("buddy_bar_run", { prompt }),
  confirm: (id: string, approve: boolean) =>
    invoke<BuddySnapshot>("buddy_bar_confirm", { id, approve }),
  escape: () => invoke<BuddySnapshot>("buddy_bar_escape"),
  stop: () => invoke<BuddySnapshot>("buddy_bar_stop"),
  clearAnnotations: () => invoke<BuddySnapshot>("buddy_bar_clear_annotations"),
  resize: (height: number) => invoke<void>("buddy_bar_resize", { height }),
  voiceStart: () => invoke<BuddySnapshot>("buddy_bar_voice_start"),
  voiceStop: () => invoke<BuddySnapshot>("buddy_bar_voice_stop"),
  annotationsSnapshot: () => invoke<ScreenAnnotationsSnapshot>("buddy_annotations_snapshot"),
};

export const whisperServerAPI = {
  status: (probe = false) => invoke<WhisperServerStatus>("voice_whisper_server_status", { probe }),
  configure: (patch: Partial<WhisperServerConfig>) =>
    invoke<WhisperServerStatus>("voice_whisper_server_configure", { patch }),
};
